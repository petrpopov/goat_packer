//! The modelling step without a slicer (`--support-source model`): per rotation class the
//! supports come from the Organic ensemble or the Tree Hybrid envelope, grown by their margins,
//! the landing from the first-layer model and the prime tower from the tower model.

use goat_packer::{
    first_layer::landing,
    mesh_section::{BodyBands, body_print},
    object_print::{Margins, ObjectPrint, Realization},
    progress::{self, Stage, StageDetail},
    support_model::{
        cache::{EnvelopePart, envelope_key, load_envelope, store_envelope},
        envelope::{envelope, envelope_banded},
        flavour::Flavour,
        hybrid,
        precision::Precision,
        predict::{PredictInput, Prediction, predict},
        settings::{SupportSettings, check_supported},
    },
};

use rayon::prelude::*;

use crate::AppResult;
use crate::pack::job::Job;
use crate::pack::model::{ClassSummary, Modelled};
use crate::pack::plan::plan_of;
use crate::pack::tower::tower_spec;

/// Independent tree layers have no exact correspondence to the model's
/// layers. In offline mode, bound reach from entire contact regions on the
/// object's grid instead of synthesising an Organic tree on the wrong grid.
/// Do not change project settings, or bypass any other refusal.
fn independent_projection(job: &Job, s: &SupportSettings) -> Option<SupportSettings> {
    if job.args.support_source != super::args::SupportSource::Offline
        || job.flavour.flavour != Flavour::Bambu0209
        || !s.enable_support
        || !s.independent_support_layer_height
        || s.support_type != "tree(auto)"
        || !matches!(
            s.support_style.as_str(),
            "default" | "tree_organic" | "organic"
        )
        || s.support_interface_filament != 0
        || !s.on_build_plate_only
    {
        return None;
    }
    let mut projection = s.clone();
    projection.independent_support_layer_height = false;
    check_supported(&projection, job.flavour.flavour).ok()?;
    // Use the existing reach envelope, not the discrete branch generator.
    projection.support_style = "tree_hybrid".into();
    // Independent organic supports still use the Organic foot expansion,
    // not Hybrid's speed-based fallback.
    if projection.first_layer_expansion < 0. {
        projection.first_layer_expansion = goat_packer::support_model::base::AUTOMATIC_EXPANSION_MM;
    }
    Some(projection)
}

/// Predicts every rotation class of `rotations` and builds the plan.
pub fn modelled_plate(job: &Job, rotations: &[f64]) -> AppResult<Modelled> {
    #[cfg(target_family = "wasm")]
    if let Some(base) = super::web_tasks::completed_base(job, rotations)? {
        return Ok(base);
    }
    modelled_plate_at(job, rotations, job.args.precision, true)
}

/// `modelled_plate` drawn at `precision` whatever the job asks for: the plate orientation
/// search screens its turns with the fast model (`orientation`).
pub fn modelled_plate_at(
    job: &Job,
    rotations: &[f64],
    precision: Precision,
    announce_classes: bool,
) -> AppResult<Modelled> {
    let settings = job.model_settings()?;
    if let Some(measured) = super::measured::plate(job, rotations)? {
        if announce_classes {
            progress::stage(Stage::Modelling, "Using saved single-object support measurements", None, None);
        }
        return Ok(measured);
    }
    if announce_classes && let Some(warning) = super::job::flavour_warning(&job.args, &job.flavour)
    {
        eprintln!("warning: {warning}");
    }
    let projected = independent_projection(job, settings);
    let settings = projected.as_ref().unwrap_or(settings);
    let builds = job.flavour.support_builds();
    let fixed_margins = job
        .args
        .support_margins
        .map(|(first_layer_mm, band_mm)| Margins {
            first_layer_mm,
            band_mm,
        })
        .or_else(|| settings.is_tree_hybrid().then_some(hybrid::MARGINS));
    let count = rotations.len();
    // The classes are independent (own stage A, memo and cache entry): in parallel, so one
    // class's sequential stretches (stage A, the last descents, drawing tails) fill the other's
    // idle threads. P1S at 8 threads: the two classes took 7.7 + 7.3 s one after the other.
    let started = std::time::Instant::now();
    let classes: Vec<(ObjectPrint, ClassSummary)> = rotations
        .par_iter()
        .enumerate()
        .map(|(index, &rotation)| {
            if announce_classes {
                let (stage, action) = if settings.enable_support {
                    (Stage::Modelling, "predicting supports")
                } else {
                    (Stage::Geometry, "preparing model geometry")
                };
                progress::stage_step(
                    stage,
                    &format!("{action} (rotation {rotation}°)..."),
                    Some(1),
                    &StageDetail::new(index, count)
                        .with("rotation_deg", rotation)
                        .with("class", index + 1)
                        .with("classes", count),
                );
            }
            model_class(job, settings, &builds, fixed_margins, rotation, precision)
        })
        .collect::<AppResult<_>>()?;
    // Wall time: the classes overlap, their own seconds would count it twice.
    let seconds = started.elapsed().as_secs_f64();
    let (prints, mut summaries): (Vec<_>, Vec<_>) = classes.into_iter().unzip();
    if projected.is_some() {
        for summary in &mut summaries {
            summary.model = Some("independent_tree_envelope".into());
        }
    }
    let tower = tower_spec(job, &[])?;
    Ok(Modelled {
        plan: plan_of(job, prints, tower),
        source: super::args::SupportSource::Model.as_str(),
        summaries,
        probe_seconds: 0.0,
        model_seconds: if settings.enable_support {
            seconds
        } else {
            0.0
        },
    })
}

/// One rotation class: every build's prediction, the class print and its summary.
fn model_class(
    job: &Job,
    settings: &SupportSettings,
    builds: &[Flavour],
    fixed_margins: Option<Margins>,
    rotation: f64,
    precision: Precision,
) -> AppResult<(ObjectPrint, ClassSummary)> {
    if !settings.enable_support {
        // Rafts and section-changing options still matter, even with no trees.
        for &build in builds {
            check_supported(settings, build)?;
        }
        let print = super::body_cache::cached(job, rotation, || body_and_landing(job, rotation))?;
        return Ok((
            print,
            ClassSummary {
                rotation_deg: rotation,
                model: None,
                measured_with: None,
                runs: 0,
                saturated: true,
                cached: false,
                growth_mm2: Vec::new(),
                landing_outside_model_mm2: 0.0,
            },
        ));
    }
    let mut predictions = Vec::new();
    for &build in builds {
        let orders = job
            .args
            .support_orders
            .clone()
            .unwrap_or_else(|| build.default_orders().to_vec());
        let prediction = predict(&PredictInput {
            mesh: &job.mesh,
            settings,
            flavour: build,
            rotation_deg: rotation,
            cache_dir: job.args.cache_dir.as_deref(),
            orders: &orders,
            precision,
        })?;
        let method = if settings.is_tree_hybrid() {
            "Tree Hybrid reach envelope".to_owned()
        } else {
            format!(
                "{} distinct graphs of {} members",
                prediction.ensemble.graphs,
                prediction.ensemble.members.len()
            )
        };
        println!(
            "support model {}, rotation {rotation}°: {method} in {:.1} s{}",
            build.name(),
            prediction.seconds,
            if prediction.cached { " (cache)" } else { "" }
        );
        predictions.push((build, prediction));
    }
    let print = class_print(job, rotation, &predictions, fixed_margins)?;
    let summary = ClassSummary {
        rotation_deg: rotation,
        measured_with: None,
        model: settings.is_tree_hybrid().then(|| hybrid::METHOD.to_owned()),
        runs: predictions
            .iter()
            .map(|(_, prediction)| prediction.ensemble.members.len())
            .sum(),
        saturated: true,
        cached: predictions.iter().all(|(_, prediction)| prediction.cached),
        growth_mm2: Vec::new(),
        landing_outside_model_mm2: 0.0,
    };
    Ok((print, summary))
}

/// The print of one class: body kinds from the mesh, landing from the first-layer model, the
/// supports from the union of every build's envelope, each build's ensemble grown by its own
/// margins (or all by `--support-margins`).
pub(super) fn class_print(
    job: &Job,
    rotation: f64,
    predictions: &[(Flavour, Prediction)],
    fixed_margins: Option<Margins>,
) -> AppResult<ObjectPrint> {
    let mut print = body_and_landing(job, rotation)?;
    let grown = class_envelope(job, predictions, fixed_margins)?;
    print.support_base = grown.base;
    print.support = grown.above_base;
    print.interface = grown.interface;
    print.provenance.flavour = predictions
        .iter()
        .map(|(build, _)| build.name())
        .collect::<Vec<_>>()
        .join("+");
    print.provenance.members = predictions
        .iter()
        .map(|(_, prediction)| prediction.ensemble.graphs)
        .sum();
    print.provenance.margins = fixed_margins.unwrap_or_else(|| job.flavour.margins());
    print.provenance.cache_key = predictions
        .iter()
        .map(|(_, prediction)| prediction.cache_key.as_str())
        .collect::<Vec<_>>()
        .join("+");
    Ok(print)
}

pub(super) fn body_and_landing(job: &Job, rotation: f64) -> AppResult<ObjectPrint> {
    let layer_height = job
        .settings
        .number("layer_height")
        .ok_or("the project has no layer_height")?;
    let first_height = job
        .settings
        .number("initial_layer_print_height")
        .unwrap_or(0.0);
    let bands = BodyBands::printed(layer_height.max(first_height));
    let mut print = body_print(&job.mesh, rotation, &bands);
    print.landing = landing(&job.mesh, &job.settings, job.build, rotation)?.loops;
    Ok(print)
}

/// The supports of one class: every build's ensemble grown by its margins, united. Growing is
/// most of a class on a model cache hit (2.4 s per P1S class at two threads), so with
/// `--cache-dir` the result is cached too, keyed by the ensembles and the margins.
fn class_envelope(
    job: &Job,
    predictions: &[(Flavour, Prediction)],
    fixed_margins: Option<Margins>,
) -> AppResult<Realization> {
    let first_layer_mm = |build: Flavour| {
        fixed_margins.map_or_else(|| build.first_layer_margin_mm(), |m| m.first_layer_mm)
    };
    let band_mm = |build: Flavour, band: usize| {
        fixed_margins.map_or_else(|| build.band_margin_mm(band), |m| m.band_mm)
    };
    // Supports off: no ensemble key, nothing worth caching.
    let key = job
        .args
        .cache_dir
        .as_deref()
        .filter(|_| predictions.iter().all(|(_, p)| !p.cache_key.is_empty()))
        .map(|dir| {
            let parts: Vec<EnvelopePart> = predictions
                .iter()
                .map(|(build, prediction)| {
                    let bands = prediction
                        .ensemble
                        .realizations
                        .iter()
                        .map(|member| member.support.len())
                        .max()
                        .unwrap_or(0);
                    EnvelopePart {
                        ensemble_key: &prediction.cache_key,
                        first_layer_mm: first_layer_mm(*build),
                        band_mm: (0..bands).map(|band| band_mm(*build, band)).collect(),
                    }
                })
                .collect();
            (dir, envelope_key(&parts))
        });
    if let Some((dir, key)) = &key
        && let Some(cached) = load_envelope(dir, key)
    {
        return Ok(cached);
    }
    let envelopes: Vec<Realization> = predictions
        .iter()
        .map(|(build, prediction)| {
            let members: Vec<_> = prediction.ensemble.realizations.iter().collect();
            envelope_banded(&members, first_layer_mm(*build), &|band| {
                band_mm(*build, band)
            })
        })
        .collect();
    let grown = match envelopes.as_slice() {
        [single] => single.clone(),
        all => envelope(&all.iter().collect::<Vec<_>>(), Margins::default()),
    };
    if let Some((dir, key)) = &key {
        store_envelope(dir, key, &grown)?;
    }
    Ok(grown)
}
