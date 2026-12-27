//! Automatic, local-only pose and tower search for dense plates.
//! A rigid half turn is a cheap *seed*, not a prediction for the other
//! orientation. Before accepting a seed we rebuild both orientations
//! separately, resolve any conflicts and repeat both geometry checks.

use super::{
    args::{Layout, Orientation, SupportSource},
    from_model::{body_and_landing, class_print},
    gaps::GapVariant,
    job::Job,
    margins::{DELTA_BAND_MM, DELTA_FIRST_LAYER_MM},
    model::{ClassSummary, Modelled},
    orientation::{OrientationReport, TurnCount, principal_axis},
    plan::{PackPlan, PackState, plan_of},
    prepare::assemble_state,
    tower::tower_spec,
};
use crate::AppResult;
use goat_packer::{
    ObjectPrint, PackOptions,
    object_print::Margins,
    pack::{PackOutcome, improve::refit_layout},
    progress::{self, Stage, StageDetail},
    support_model::{
        flavour::Flavour,
        merge::MergeOrder,
        precision::Precision,
        predict::{PredictInput, nominal},
    },
    tower_model::DEFAULT_TOWER_WIDTH_MM,
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use std::time::Instant;

const METHOD: &str = "organic_angle_refit";
// Local correction is finer than the width search, not a dense 0.05 mm
// enumeration over the entire plate. Only the chosen anchor is rasterised.
const REFIT_MM: f64 = 0.05;
// Full anchor and sweep search on very large arrays is expensive. Keep the
// existing ladder for high-copy jobs rather than adding two more passes.
const MAX_TOWER_CHALLENGE: usize = 256;

fn requested(job: &Job) -> bool {
    let a = &job.args;
    a.support_source == SupportSource::Offline
        && a.layout == Layout::Dense
        && !a.explicit_tower_width
        && a.tower_width == Some(DEFAULT_TOWER_WIDTH_MM)
        && (a.orientation == Orientation::Auto
            || !a.explicit_orientation && a.orientation == Orientation::Turn(0.))
        && a.rotations == [0., 180.]
        && !a.explicit_resolutions
        && !a.explicit_foreign_gaps
        && a.support_orders.is_none()
        && a.support_margins.is_none()
        && a.finish_state.is_none()
        && a.prefer_regular == 0
        && job.window_s.is_none()
        && !super::measured::has_observations(job)
}

pub(super) fn eligible(job: &Job) -> bool {
    if !matches!(
        job.flavour.flavour,
        Flavour::Bambu0209 | Flavour::Snapmaker240
    ) || job.rules.support_clip_mm != 0.
        || !job.model_settings().is_ok_and(|s| {
            s.enable_support
                && !s.independent_support_layer_height
                && s.support_type == "tree(manual)"
                && matches!(
                    s.support_style.as_str(),
                    "tree_organic" | "organic" | "default"
                )
        })
        || !requested(job)
    {
        return false;
    }
    // Avoid allocating the high-resolution correction maps for a large
    // part or bed. The conventional model remains available in that case.
    let bed = job.rules.printable_area;
    let (lo, hi) = job.mesh.normal_bounds();
    (bed.max_x - bed.min_x).max(bed.max_y - bed.min_y) <= 7200. * REFIT_MM
        && (hi[0] - lo[0]).hypot(hi[1] - lo[1]) <= 160.
}

// The two diagonal directions of a triangular lattice relative to the
// part, not the axes of the file. Always give its unturned pair a chance.
fn turns(axis: Option<f64>) -> Vec<f64> {
    let mut list = vec![0.];
    for heading in [60., 120.] {
        let turn = (heading - axis.unwrap_or_default())
            .round()
            .rem_euclid(180.);
        if !list.contains(&turn) {
            list.push(turn);
        }
    }
    list
}

// A wider tower can be shorter. Sample both sides of the default and
// let the actual packing decide; ties retain the original width.
fn widths(default: f64, tower: bool) -> Vec<f64> {
    let mut widths = vec![default];
    if tower {
        for scale in [1.15, 0.85] {
            let width = (default * scale).round();
            if !widths.contains(&width) {
                widths.push(width);
            }
        }
    }
    widths
}

fn simulate(
    job: &Job,
    angle: f64,
    orders: &[MergeOrder],
) -> AppResult<(ObjectPrint, ClassSummary)> {
    let flavour = job.flavour.flavour;
    let prediction = nominal(&PredictInput {
        mesh: &job.mesh,
        settings: job.model_settings()?,
        flavour,
        rotation_deg: angle,
        cache_dir: job.args.cache_dir.as_deref(),
        orders,
        // The raster drawing conservatively encloses the same branch tubes.
        precision: Precision::Fast,
    })?;
    let info = ClassSummary {
        rotation_deg: angle,
        model: Some(METHOD.to_owned()),
        measured_with: None,
        runs: prediction.ensemble.members.len(),
        saturated: true,
        cached: prediction.cached,
        growth_mm2: Vec::new(),
        landing_outside_model_mm2: 0.,
    };
    // The provisional symmetric lattice uses the probe-sized buffer.
    // The final plan uses both merge orders at each real angle and
    // a separate one/two-bead uncertainty envelope. This is a geometric
    // estimate, not the conservative all-threshold model or a sliced plate.
    let bead = job.model_settings()?.nozzle_diameter.max(0.45);
    let margins = if flavour == Flavour::Snapmaker240 {
        // Vendor and upstream builds can displace an organic flange
        // by another bead. Reserve it also when ranking coarse seeds.
        Margins {
            first_layer_mm: flavour.first_layer_margin_mm() + bead.max(0.5),
            band_mm: 2. * bead.max(0.5),
        }
    } else if orders.len() > 1 {
        Margins {
            first_layer_mm: bead,
            band_mm: 2. * bead,
        }
    } else {
        Margins {
            first_layer_mm: DELTA_FIRST_LAYER_MM,
            band_mm: DELTA_BAND_MM,
        }
    };
    let print = class_print(job, angle, &[(flavour, prediction)], Some(margins))?;
    Ok((print, info))
}

fn proposal(job: &Job, turn: f64) -> AppResult<PackPlan> {
    if job.flavour.flavour == Flavour::Snapmaker240 {
        // Vendor trees are not reliably half-turn symmetric even for
        // coarse ranking. Use independent simulations for the seeds too.
        return Ok(guard(job, turn)?.plan);
    }
    let (a, _) = simulate(job, turn, &[MergeOrder::Along])?;
    let mut b = body_and_landing(job, turn + 180.)?;
    let estimate = a.turned(180.);
    b.support_base = estimate.support_base;
    b.support = estimate.support;
    b.interface = estimate.interface;
    let mut plan = plan_of(job, vec![a, b], None);
    plan.foreign_gaps = job.args.foreign_gaps[0];
    Ok(plan)
}

fn guard(job: &Job, turn: f64) -> AppResult<Modelled> {
    let started = Instant::now();
    let orders = &[MergeOrder::Along, MergeOrder::Against];
    let (a, info_a) = simulate(job, turn, orders)?;
    let (b, info_b) = simulate(job, turn + 180., orders)?;
    let mut plan = plan_of(job, vec![a, b], None);
    plan.foreign_gaps = job.args.foreign_gaps[0];
    Ok(Modelled {
        plan,
        summaries: vec![info_a, info_b],
        source: SupportSource::Model.as_str(),
        probe_seconds: 0.,
        model_seconds: started.elapsed().as_secs_f64(),
    })
}

#[derive(Serialize, Deserialize)]
struct Trial {
    width: f64,
    turn: f64,
    outcome: PackOutcome,
    #[serde(default)]
    levels: Vec<goat_packer::pack::LevelReport>,
}

fn solve(job: &Job, mut trial: Trial, mut model: Modelled) -> AppResult<PackState> {
    let started = Instant::now();
    let plan = &mut model.plan;
    plan.tower = predicted_tower(job)?;
    let options = PackOptions {
        resolution: REFIT_MM,
        resolutions: vec![REFIT_MM],
        ..plan.options(&job.args)
    };
    let out = &mut trial.outcome;
    out.levels = trial.levels;
    out.placements = refit_layout(
        &plan.prints,
        &plan.rules,
        plan.tower.as_ref(),
        &options,
        &out.placements,
        out.tower_anchor,
    )?;
    out.upper_bound = None;
    out.class_bounds.clear();
    out.resolution_mm = REFIT_MM;
    let count = out.placements.len();
    let wall_s = started.elapsed().as_secs_f64();
    out.levels.push(goat_packer::pack::LevelReport {
        resolution_mm: REFIT_MM,
        count,
        member: Some(out.member),
        upper_bound: None,
        wall_s,
        error: None,
    });
    let variants = vec![GapVariant {
        foreign_base_mm: plan.foreign_gaps.base_mm,
        foreign_band_mm: plan.foreign_gaps.band_mm,
        count,
        wall_s,
        error: None,
        levels: out.levels.clone(),
        clip_edge: None,
    }];
    let state = assemble_state(job, model, trial.outcome, variants, None, None)?;
    state
        .plan
        .validate(&job.args, &state.placements, state.tower_anchor)?;
    Ok(state)
}

fn candidates(job: &Job) -> AppResult<Vec<f64>> {
    // The Snapmaker calibration only covers the original half-turn pair.
    // On oblique roofs, vendor and upstream Orca can place a trunk on
    // different sides of a painted blocker. Search the tower, not the roof.
    if job.flavour.flavour == Flavour::Snapmaker240 {
        return Ok(vec![0.]);
    }
    let base = super::body_cache::cached(job, 0., || body_and_landing(job, 0.))?;
    Ok(turns(principal_axis(&base)))
}

fn predicted_tower(job: &Job) -> AppResult<Option<goat_packer::pack::TowerSpec>> {
    let mut shape = tower_spec(job, &[])?;
    if job.flavour.flavour == Flavour::Snapmaker240
        && let Some(tower) = shape.as_mut()
    {
        // The printer's two GUIs may snap the column differently.
        tower.body = tower.body.grown(job.profile.tower_line_width_mm);
    }
    Ok(shape)
}

fn towers(job: &Job) -> AppResult<Vec<(f64, Option<goat_packer::pack::TowerSpec>)>> {
    let base_tower = predicted_tower(job)?;
    let choices = widths(DEFAULT_TOWER_WIDTH_MM, base_tower.is_some());
    let mut widths = Vec::new();
    for width in choices {
        if width == DEFAULT_TOWER_WIDTH_MM {
            widths.push((width, base_tower.clone()));
            continue;
        }
        let mut args = job.args.clone();
        args.tower_width = Some(width);
        let Ok(variant) = Job::open(args) else {
            continue;
        };
        let Ok(tower) = predicted_tower(&variant) else {
            continue;
        };
        if tower.is_some() == base_tower.is_some() {
            widths.push((width, tower));
        }
    }
    Ok(widths)
}

#[derive(Serialize, Deserialize)]
struct Screen {
    turn: f64,
    trials: Vec<Trial>,
    missed: bool,
}

fn screen(
    job: &Job,
    turn: f64,
    widths: &[(f64, Option<goat_packer::pack::TowerSpec>)],
) -> AppResult<Screen> {
    let mut trials = Vec::new();
    let mut plan = proposal(job, turn)?;

    for (width, tower) in widths {
        plan.tower = tower.clone();
        if let Ok(outcome) = plan.pack_coarse(&job.args) {
            let n = outcome.placements.len();
            eprintln!("fit proposal: {turn}° / {width} mm -> {n}");

            trials.push(Trial {
                width: *width,
                turn,
                levels: outcome.levels.clone(),
                outcome,
            });
        }
    }

    let missed = job.args.cache_missed.load(Ordering::Relaxed);
    Ok(Screen {
        turn,
        trials,
        missed,
    })
}

#[cfg(target_family = "wasm")]
pub(super) fn worker(job: &Job, task: &str, index: usize) -> AppResult<()> {
    use std::fs;
    match task {
        "class" => {
            if index == 0 {
                progress::plan(&super::stage_plan(job));
                progress::stage(
                    Stage::Modelling,
                    "preparing automatic tree search",
                    None,
                    None,
                );
                fs::write("/parallel/turns", serde_json::to_vec(&candidates(job)?)?)?;
            }
            fs::write(format!("/parallel/base-{index}"), b"null")?;
        }
        "screen" => {
            let angles: Vec<f64> = serde_json::from_slice(&fs::read("/parallel/turns")?)?;
            let turn = *angles.get(index).ok_or("missing automatic angle")?;
            let trial = screen(job, turn, &towers(job)?).ok();
            fs::write(
                format!("/parallel/score-{index}"),
                serde_json::to_vec(&trial)?,
            )?;
        }
        _ => return Err("unknown automatic fit task".into()),
    }
    Ok(())
}

fn prepared(_index: usize, _turn: f64) -> Option<Screen> {
    #[cfg(target_family = "wasm")]
    {
        let bytes = std::fs::read(format!("/parallel/score-{_index}")).ok()?;
        let section: Screen = serde_json::from_slice(&bytes).ok()?;
        return (section.turn == _turn).then_some(section);
    }
    #[cfg(not(target_family = "wasm"))]
    None
}

pub(super) fn automatic(job: &mut Job) -> AppResult<Option<PackState>> {
    if !eligible(job) {
        return Ok(None);
    }
    let started = Instant::now();
    let angles = candidates(job)?;
    let widths = towers(job)?;
    let mut trials = Vec::new();
    let mut failures = Vec::new();
    let mut screened = Vec::new();
    for (i, &turn) in angles.iter().enumerate() {
        let result = match prepared(i, turn) {
            Some(score) => Ok(score),
            None => {
                progress::stage_step(
                    Stage::Orientation,
                    "searching angle and tower width",
                    None,
                    &StageDetail::new(i, angles.len())
                        .with("phase", "screen")
                        .with("turn_deg", turn),
                );
                screen(job, turn, &widths)
            }
        };
        let best = match result {
            Ok(result) => {
                if result.missed {
                    job.args.cache_missed.store(true, Ordering::Relaxed);
                }
                let best = result
                    .trials
                    .iter()
                    .map(|t| t.outcome.placements.len())
                    .max()
                    .unwrap_or_default();
                trials.extend(result.trials);
                best
            }
            Err(error) => {
                failures.push(format!("{turn}°: {error}"));
                0
            }
        };
        screened.push(TurnCount {
            turn_deg: turn,
            count: best,
        });
    }
    trials.sort_by_key(|t| std::cmp::Reverse(t.outcome.placements.len()));
    let screen_seconds = started.elapsed().as_secs_f64();
    let size = trials.len();
    for (i, trial) in trials.into_iter().enumerate() {
        let Trial { turn, width, .. } = trial;
        if !widths.iter().any(|(w, _)| *w == width) || !angles.contains(&turn) {
            continue;
        }
        progress::stage_step(
            Stage::Packing,
            "checking independent tree predictions",
            None,
            &StageDetail::new(i, size)
                .with("turn_deg", turn)
                .with("phase", "refine")
                .with("resolution_mm", REFIT_MM),
        );
        let mut args = job.args.clone();
        args.tower_width = Some(width);
        let Ok(variant) = Job::open(args) else {
            continue;
        };
        match guard(&variant, turn).and_then(|model| solve(&variant, trial, model)) {
            Ok(mut state) => {
                let count = state.placements.len();
                state.summary.auto_tower_width_mm = state.plan.tower.as_ref().map(|_| width);
                state.summary.orientation = Some(OrientationReport {
                    turn_deg: turn,
                    estimated: Vec::new(),
                    screened,
                    packed: vec![TurnCount {
                        turn_deg: turn,
                        count,
                    }],
                    failures,
                    screen_seconds,
                });
                eprintln!("automatic fit: {turn}°, tower width {width} mm, {count} copies");
                *job = variant;
                return Ok(Some(state));
            }
            Err(error) => {
                let reason = format!("refit {turn}° / {width} mm: {error}");
                eprintln!("{reason}");
                failures.push(reason);
            }
        }
    }
    Ok(None)
}

/// Ordinary projects keep their existing solution. A different tower can
/// replace it only if the elected turn fits strictly more copies, under the
/// same profile, keepouts, requested clearance, support and clip rules.
pub(super) fn challenge(job: &mut Job, mut state: PackState) -> AppResult<PackState> {
    if !requested(job)
        || state.plan.tower.is_none()
        || state.summary.support_source != SupportSource::Model.as_str()
        || state.plan.rules.support_clip_sides.iter().any(|&v| v)
        || state.placements.len() >= MAX_TOWER_CHALLENGE
        || job.args.max_objects != 0 && state.placements.len() >= job.args.max_objects
    {
        return Ok(state);
    }
    let mut selected = None;
    let widths = widths(DEFAULT_TOWER_WIDTH_MM, true);
    for width in widths.into_iter().skip(1) {
        let mut args = job.args.clone();
        args.tower_width = Some(width);
        let Ok(next) = Job::open(args) else { continue };
        let Ok(Some(tower)) = tower_spec(&next, &[]) else {
            continue;
        };
        let mut plan = state.plan.clone();
        plan.tower = Some(tower);
        let Ok(out) = plan.pack_coarse(&next.args) else {
            continue;
        };
        if out.placements.len() <= state.placements.len() {
            continue;
        }
        let model = Modelled {
            plan,
            summaries: state.summary.probes.clone(),
            source: SupportSource::Model.as_str(),
            probe_seconds: 0.,
            model_seconds: state.summary.model_seconds,
        };
        let turn = state.summary.orientation.as_ref().map(|o| o.turn_deg);
        let Ok((model, out, variants)) = super::prepare::pack_variants(&next, model, None) else {
            continue;
        };
        if out.placements.len() <= state.placements.len() {
            continue;
        }
        let mut orientation = state.summary.orientation.clone();
        if let Some(report) = &mut orientation {
            report.packed.push(TurnCount {
                turn_deg: turn.unwrap_or(0.),
                count: out.placements.len(),
            });
        }
        let Ok(mut better) = assemble_state(&next, model, out, variants, orientation, None) else {
            continue;
        };
        if better.placements.len() <= state.placements.len()
            || better
                .plan
                .validate(&next.args, &better.placements, better.tower_anchor)
                .is_err()
        {
            continue;
        }
        better.summary.auto_tower_width_mm = Some(width);
        selected = Some(next);
        state = better;
    }
    if let Some(next) = selected {
        *job = next;
    }
    Ok(state)
}

#[cfg(test)]
mod tests;
