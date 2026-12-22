//! Reuse an actual, angle-specific Bambu tree support probe union without a runtime slicer.
//! No placements or bed rules are imported. The old probe path still builds the landing,
//! tower, margins and prints; the current job still packs and validates them from scratch.
mod archive;
#[cfg(test)]
mod tests;

use std::{fs, path::Path};

use super::{
    args::{Orientation, SupportSource},
    job::Job,
    model::{Modelled, plate_from_probes},
    probe::{ClassProbe, MAX_RUNS, MIN_RUNS},
};
use crate::AppResult;
use goat_packer::support_model::{flavour::Flavour, settings::check_supported};
use serde::{Deserialize, Serialize};

pub(super) const SOURCE: &str = "saved_probe";
pub(super) const METHOD: &str = "tree_hybrid_measured";
const VERSION: u32 = 1;
const MAX_BYTES: u64 = 16 << 20;

#[derive(Deserialize, Serialize)]
pub(super) struct Reference {
    version: u32,
    identity: String,
    classes: Vec<ClassProbe>,
}

/// The producer is an observation, not the Application that happened to save the input.
pub(super) fn producer(gcode: &[u8]) -> Option<String> {
    gcode.split(|&b| b == b'\n').take(12).find_map(|line| {
        let s = std::str::from_utf8(line).ok()?.trim().strip_prefix("; ")?;
        supported_producer(s).then(|| s.to_owned())
    })
}

fn supported_producer(s: &str) -> bool {
    let Some(tail) = s.strip_prefix("BambuStudio 02.09.") else {
        return false;
    };
    let mut fields = tail.split('.');
    (0..2).all(|_| {
        fields
            .next()
            .is_some_and(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit()))
    }) && fields.next().is_none()
}

fn eligible(job: &Job) -> bool {
    job.flavour.flavour == Flavour::Bambu0209
        && !job.flavour.approximated
        && job.profile.slicer_kind == "bambu"
        && job.model_settings().is_ok_and(|s| {
            s.enable_support
                && (s.is_tree_hybrid() || s.support_style == "tree_organic")
                && check_supported(s, job.flavour.flavour).is_ok()
        })
}

pub(super) fn check_export(job: &Job) -> AppResult<()> {
    if let Some(path) = &job.args.export_probes {
        if cfg!(target_family = "wasm") {
            return Err("--export-probes needs a native CLI with the desktop slicer".into());
        }
        if job.args.support_source != SupportSource::Probe
            || job.args.finish_state.is_some()
            || !matches!(job.args.orientation, Orientation::Turn(_))
            || !eligible(job)
        {
            return Err("--export-probes needs a fresh --support-source probe run at fixed rotations on a supported Bambu 02.09 Tree Hybrid or Organic project".into());
        }
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("3mf"))
            || path.exists()
            || path == &job.args.output
            || path == &job.args.source_3mf
        {
            return Err(
                "--export-probes needs a NEW .3mf file, distinct from the source and packed output"
                    .into(),
            );
        }
    }
    Ok(())
}

fn valid(job: &Job, probes: &[ClassProbe]) -> bool {
    let [x0, y0, x1, y1] = job.profile.printable_area;
    let limit = (x1 - x0).max(y1 - y0);
    // Probes are sliced at fixed layer heights. Both integer ranges and geometry must be
    // bounded before they reach polygon and band operations (including from an upload).
    let Some(settings) = job.model_settings().ok() else {
        return false;
    };
    let Ok(grid) = goat_packer::support_model::layers::LayerGrid::new(settings, job.mesh.height())
    else {
        return false;
    };
    let Some(last) = grid.layers.last() else {
        return false;
    };
    let height = last.top + 0.001; // Layer heights in G-code are rounded.
    let max_layers = grid.len();
    let max_bands = *goat_packer::object_print::layer_bands(0., height).end() + 1;
    if probes.len() > 360 {
        return false;
    }
    let Some(build) = probes
        .first()
        .and_then(|p| p.producer.as_deref())
        .filter(|s| supported_producer(s))
    else {
        return false;
    };
    probes.iter().enumerate().all(|(i, p)| {
        let loops_ok = |loops: &goat_packer::object_print::Loops| {
            loops.iter().all(|ring| {
                ring.len() >= 4 && ring.first() == ring.last()
                    && ring
                        .iter()
                        .all(|v| v.x.abs() <= limit && v.y.abs() <= limit)
            })
        };
        p.producer.as_deref() == Some(build)
            && (0.0..360.).contains(&p.rotation_deg)
            && probes[..i].iter().all(|q| q.rotation_deg != p.rotation_deg)
            && (MIN_RUNS..=MAX_RUNS).contains(&p.runs)
            && p.saturated == super::probe::is_saturated(&p.growth_mm2)
            && (p.saturated || p.runs == MAX_RUNS)
            && p.growth_mm2.len() == p.runs
            && p.growth_mm2.iter().all(|v| v.is_finite() && *v >= 0.)
            && !p.landing.is_empty()
            && loops_ok(&p.landing)
            && !p.base.is_empty()
            && loops_ok(&p.base)
            && p.above_base.iter().any(|b| !b.is_empty())
            && p.above_base.len() <= max_bands
            && p.interface.len() == p.above_base.len()
            && p.above_base.iter().chain(&p.interface).all(loops_ok)
            && p.tower.iter().all(|l| {
                (1..=max_layers).contains(&l.layer) && l.z <= height
                    && l.z > l.z_bottom
                    && l.z_bottom >= 0.
                    && l.extent.min_x < l.extent.max_x
                    && l.extent.min_y < l.extent.max_y
                    // Keep the *shape* at its original anchor, not a bed feasibility
                    // requirement: a brim can cross the edge before the packer moves it.
                    && l.extent.min_x >= x0 - limit && l.extent.max_x <= x1 + limit
                    && l.extent.min_y >= y0 - limit && l.extent.max_y <= y1 + limit
                    && l.extent.max_x - l.extent.min_x <= limit && l.extent.max_y - l.extent.min_y <= limit
            })
            && p.tower
                .windows(2)
                .all(|w| w[0].layer < w[1].layer && w[0].z < w[1].z)
    })
}

fn load(job: &Job) -> AppResult<Option<Reference>> {
    let library = job.args.probe_library.as_deref().filter(|d| d.is_dir());
    let mut input = archive::open(job)?;
    if library.is_none() && input.index_for_name(archive::ENTRY).is_none() {
        return Ok(None);
    }
    let id = archive::identity(job, &mut input)?;
    let bytes = match input.index_for_name(archive::ENTRY) {
        Some(i) => archive::read(input.by_index(i)?)?,
        None => {
            let path = library.unwrap().join(format!("hybrid-{id}.json"));
            match fs::File::open(path) {
                Ok(f) => archive::read(f)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.into()),
            }
        }
    };
    let reference: Reference = serde_json::from_slice(&bytes)?;
    if reference.version != VERSION || reference.identity != id || !valid(job, &reference.classes) {
        return Err("observations do not match this project, target, settings or supported measurement format".into());
    }
    Ok(Some(reference))
}

impl Reference {
    fn at(&self, rotation: f64) -> Option<&ClassProbe> {
        self.classes.iter().find(|p| p.rotation_deg == rotation)
    }
    fn covers(&self, rotations: &[f64]) -> bool {
        rotations.iter().all(|&r| self.at(r).is_some())
    }
}

fn reference(job: &Job) -> Option<&Reference> {
    if job.args.support_source != SupportSource::Offline || job.args.support_margins.is_some()
        || !eligible(job)
    {
        return None;
    }
    job.measured.get_or_init(|| match load(job) {
        Ok(data) => data,
        Err(e) => { eprintln!("warning: ignoring saved support observations ({e}); using the support model"); None }
    }).as_ref()
}

#[cfg(target_family = "wasm")]
pub(super) fn intersects_reference(job: &Job, rotations: &[f64]) -> bool {
    reference(job).is_some_and(|r| rotations.iter().any(|&a| r.at(a).is_some()))
}

/// A complete measured turn deserves a full solve, even if the rough lattice
/// estimate ranked it poorly. Limit extra work to one turn per uploaded archive.
pub(super) fn saved_turn(job: &Job) -> Option<f64> {
    let saved = reference(job)?;
    let base = &job.args.rotations;
    if saved.covers(base) {
        return None;
    }
    let first = *base.first()?;
    saved.classes.iter().find_map(|probe| {
        let turn = (probe.rotation_deg - first).rem_euclid(360.);
        let angles = super::args::turned_rotations(base, turn).ok()?;
        saved.covers(&angles).then_some(turn)
    })
}

/// All classes or none: never turn a measured foot to an unmeasured angle, never mix
/// model margins and probe margins without saying so. `model` remains strictly predicted.
pub(super) fn plate(job: &Job, rotations: &[f64]) -> AppResult<Option<Modelled>> {
    let Some(reference) = reference(job).filter(|r| r.covers(rotations)) else {
        return Ok(None);
    };
    let probes: Vec<_> = rotations
        .iter()
        .map(|&r| {
            let mut p = reference.at(r).unwrap().clone();
            p.cached = true;
            p
        })
        .collect();
    plate_from_probes(job, &probes, true).map(Some)
}

// Only the desktop can *create* observations. In particular do not link tempfile's native
// no-clobber publication (WASI path_link) into the read-only browser packer.
#[cfg(target_family = "wasm")]
pub(super) fn export(_: &Job, _: &Path, _: &[ClassProbe]) -> AppResult<()> {
    Err("portable support observations are exported by the native CLI".into())
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn export(job: &Job, path: &Path, probes: &[ClassProbe]) -> AppResult<()> {
    if !valid(job, probes) {
        return Err(
            "cannot export: incomplete observations or not measured with Bambu Studio 02.09".into(),
        );
    }
    let mut input = archive::open(job)?;
    let identity = archive::identity(job, &mut input)?;
    let data = serde_json::to_vec(&Reference {
        version: VERSION,
        identity: identity.clone(),
        classes: probes.to_vec(),
    })?;
    if data.len() as u64 > MAX_BYTES {
        return Err("observations exceed the 16 MiB portable reference limit; export fewer rotation classes".into());
    }
    archive::write_project(path, input, &data)?;
    if let Some(dir) = &job.args.probe_library {
        fs::create_dir_all(dir)?;
        let dest = dir.join(format!("hybrid-{identity}.json"));
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        std::io::Write::write_all(&mut tmp, &data)?;
        tmp.persist(dest)?;
    }
    println!(
        "wrote single-object project with measured supports: {}",
        path.display()
    );
    Ok(())
}
