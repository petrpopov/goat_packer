//! The modelling step: one probe per rotation class, turned into the class's print, and the
//! prime tower the probes and the target GUI's model agree on.

use goat_packer::support_model::SupportError;
use serde::{Deserialize, Serialize};

use crate::AppResult;
use crate::pack::args::SupportSource;
use crate::pack::class_print::class_print;
use crate::pack::from_model::modelled_plate;
use crate::pack::job::Job;
use crate::pack::plan::{PackPlan, plan_of};
use crate::pack::probe::{ClassStep, probe_class};
use crate::pack::tower::tower_spec;

/// What one class's probe did, for the report.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ClassSummary {
    pub rotation_deg: f64,
    /// A non-ensemble model, when used. Older states have no method field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// For portable probes, the exact build observed in their G-code headers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured_with: Option<String>,
    /// Slices or ensemble members run (neither for a Hybrid envelope).
    pub runs: usize,
    /// The last runs added nothing; false = the run limit stopped the probe.
    pub saturated: bool,
    pub cached: bool,
    /// Area added to the union by each run, mm² (the largest band).
    pub growth_mm2: Vec<f64>,
    /// Printed first layer outside the first-layer model's landing, mm².
    pub landing_outside_model_mm2: f64,
}

pub struct Modelled {
    pub plan: PackPlan,
    /// Actual geometry source, independent of the requested fallback policy.
    pub source: &'static str,
    pub summaries: Vec<ClassSummary>,
    /// Seconds of slicing the probes took (0 when cached): scales later progress estimates.
    pub probe_seconds: f64,
    /// Seconds the support model took (0 for probes; the cache's own time on a hit).
    pub model_seconds: f64,
}

/// Live measurements are the default for Hybrid and explicit-interface Organic, regardless of mesh, bed,
/// slicer flavour and whether optional offline observations exist. A failed parse is dealt
/// with by the normal `Unsupported` fallback; a broken archive/mesh is still an error.
fn auto_probes(job: &Job) -> bool {
    if job.args.support_source != SupportSource::Auto {
        return false;
    }
    // A single-extruder Orca tower depends on the flush volume. If the
    // tower model cannot size it, native Auto must measure rather than
    // silently treating the unknown tower as an empty one.
    if job.build == goat_packer::first_layer::SlicerBuild::Orca25
        && job.settings.flag("single_extruder_multi_material") == Some(true)
        && job.settings.flag("enable_prime_tower") == Some(true)
        && job.settings.texts("filament_colour").len() > 1
    {
        return true;
    }
    job.model_settings().is_ok_and(|s| {
        s.enable_support
            && (s.is_tree_hybrid()
                || (matches!(s.support_style.as_str(), "tree_organic" | "organic")
                    && s.support_interface_filament != 0))
    })
}

pub(super) fn starts_with_probes(job: &Job) -> bool {
    job.args.support_source == SupportSource::Probe || auto_probes(job)
}

/// The same dispatch for a fixed turn and for the baseline of orientation search.
pub fn model_plate(job: &Job, rotations: &[f64]) -> AppResult<Modelled> {
    if starts_with_probes(job) {
        return probed_plate(job, rotations);
    }
    match modelled_plate(job, rotations) {
        Err(error) if job.args.support_source == SupportSource::Auto && refused(&*error) => {
            eprintln!(
                "warning: the support model does not cover this project ({error}); probing with the slicer"
            );
            probed_plate(job, rotations)
        }
        other => other,
    }
}

/// The model refused the project's settings (it never guesses outside its specs).
fn refused(error: &(dyn std::error::Error + 'static)) -> bool {
    matches!(
        error.downcast_ref::<SupportError>(),
        Some(SupportError::Unsupported { .. })
    )
}

pub(super) fn probed_plate(job: &Job, rotations: &[f64]) -> AppResult<Modelled> {
    let mut probes = Vec::new();
    for (index, &rotation) in rotations.iter().enumerate() {
        probes.push(probe_class(
            job,
            rotation,
            ClassStep {
                index,
                count: rotations.len(),
            },
        )?);
    }
    if let Some(path) = &job.args.export_probes {
        super::measured::export(job, path, &probes)?;
    }
    plate_from_probes(job, &probes, false)
}

/// Live and saved probes go through the same margins, landing, tower and collision rules.
pub(super) fn plate_from_probes(
    job: &Job,
    probes: &[super::probe::ClassProbe],
    saved: bool,
) -> AppResult<Modelled> {
    let mut prints = Vec::new();
    let mut summaries = Vec::new();
    for probe in probes {
        let (print, check) = class_print(job, probe, &probe.cache_key)?;
        summaries.push(ClassSummary {
            rotation_deg: probe.rotation_deg,
            model: saved.then(|| {
                if job.model_settings().is_ok_and(|s| !s.is_tree_hybrid()) {
                    "tree_organic_measured".to_owned()
                } else {
                    super::measured::METHOD.to_owned()
                }
            }),
            measured_with: probe.producer.clone(),
            runs: probe.runs,
            saturated: probe.saturated,
            cached: probe.cached,
            growth_mm2: probe.growth_mm2.clone(),
            landing_outside_model_mm2: check.probe_landing_outside_model_mm2,
        });
        prints.push(print);
    }
    // A reference can add measured tower material, not discard a tower the current
    // project predicts. The native live-probe policy is unchanged.
    let tower = if saved && probes.iter().all(|p| p.tower.is_empty()) {
        tower_spec(job, &[])?
    } else {
        tower_spec(job, probes)?
    };
    let probe_seconds = probes
        .iter()
        .filter(|probe| !probe.cached && probe.runs > 0)
        .map(|probe| probe.seconds / probe.runs as f64)
        .fold(0.0, f64::max);
    Ok(Modelled {
        plan: plan_of(job, prints, tower),
        source: if saved {
            super::measured::SOURCE
        } else {
            SupportSource::Probe.as_str()
        },
        summaries,
        probe_seconds,
        model_seconds: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_refusal_of_the_model_falls_back_to_probes() {
        let boxed =
            |error: SupportError| -> Box<dyn std::error::Error + Send + Sync> { Box::new(error) };
        assert!(refused(&*boxed(SupportError::unsupported(
            "raft_layers",
            "2",
            "rafts"
        ))));
        assert!(!refused(&*boxed(SupportError::Invalid(
            "broken mesh".to_owned()
        ))));
        let other: Box<dyn std::error::Error + Send + Sync> = "slicer missing".into();
        assert!(!refused(&*other));
    }
}
