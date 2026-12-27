//! Packs copies of one painted 3MF object onto a printer's bed, without slicing the plate.
//!
//! The pipeline, one module per step:
//! 1. `job`: command line, printer profile, plate rules and the facts read from the source.
//! 2. `model`: per rotation class a few slices of one object (`probe`, cached in
//!    `probe_cache`), turned into the class's print (`class_print`); the prime tower (`tower`).
//! 3. `prepare`: pack through the core's portfolio and order the copies (`order`).
//! 4. `assembly`: write the 3MF; `report` the state and the report.
//! 5. `verify` (only with `--verify` or `--finish-state`): slice the plate,
//!    check it, learn from a failure (`learn`) and pack again once; `time_report` /
//!    `time_window` fit a time window. Without `--verify`, `time_report` forecasts it before assembly.

pub mod args;
mod assembly;
mod auto_fit;
pub mod benchmark;
mod body_cache;
mod class_print;
mod from_model;
mod gaps;
mod job;
#[cfg(test)]
mod hybrid_tests;
mod learn;
mod loops_ops;
mod margins;
mod measured;
mod model;
mod order;
mod orientation;
mod own_gap;
mod pack_cache;
mod pack_steps;
mod plan;
mod prepare;
mod probe;
mod probe_cache;
mod report;
mod slicing;
mod source;
#[cfg(test)]
mod test_support;
mod time_report;
mod time_window;
mod tower;
mod verify;
#[cfg(target_family = "wasm")]
pub mod web_tasks;

use std::fs;
use crate::AppResult;

use goat_packer::progress::{self, Stage};

pub use args::{Args, Layout, TimeOptions};
pub use report::ColoredPackReport;
use job::Job;
use plan::PackState;
use prepare::prepare_plate;
use report::{ state_path, write_report, write_state};
use time_report::{heat_zone, report_time};
use verify::PlateRun;

/// Pack, validate and write a project; returns the same report that accompanies the 3MF.
pub fn run(mut args: Args) -> AppResult<ColoredPackReport> {
    args.cache_missed = Default::default();
    let mut job = Job::open(args)?;
    measured::check_export(&job)?;
    progress::plan(&stage_plan(&job));
    // `--finish-state`: the plate was packed by an earlier run; its plan and layout come back
    // from the state file and only the verification runs.
    let (state, verify) = match &job.args.finish_state {
        Some(path) => {
            let state = load_state(path)?;
            if let Some(width) = state.summary.auto_tower_width_mm {
                let setting = args::parse_tower_width(&width.to_string())?;
                if job.args.explicit_tower_width && job.args.tower_width != setting {
                    return Err("tower width differs from saved automatic layout".into());
                }
                let mut args = job.args.clone();
                args.tower_width = setting;
                job = Job::open(args)?;
            }
            (state, true)
        }
        None => {
            let state = if let Some(state) = auto_fit::automatic(&mut job)? {
                state
            } else {
                let base = prepare_plate(&job)?;
                auto_fit::challenge(&mut job, base)?
            };
            let verify = job.args.verify;
            (state, verify)
        }
    };
    if verify {
        finish_verified(&job, state)
    } else {
        finish_unverified(&job, state)
    }
}

/// The stages this run enters, for the webapp's «этап N из M» (`progress::plan`). The plate
/// slice and its check only when the run verifies (`--verify` or a finish-state
/// check job): the default job never slices the plate and must not promise it. A repack after
/// a failed check is not planned (it happens only on a finding).
fn stage_plan(job: &Job) -> Vec<Stage> {
    let finishing = job.args.finish_state.is_some();
    let verify = finishing || job.args.verify;
    let mut stages = Vec::new();
    if !finishing {
        // Known live-probe styles start at ProbeSlice. A model refusal can discover it later.
        stages.push(match job.args.support_source {
            _ if model::starts_with_probes(job) => Stage::ProbeSlice,
            _ if job.model_settings().is_ok_and(|s| !s.enable_support) => Stage::Geometry,
            _ => Stage::Modelling,
        });
        if !matches!(job.args.orientation, args::Orientation::Turn(_)) {
            stages.push(Stage::Orientation);
        }
        stages.push(Stage::Packing);
    }
    if !verify && job.window_s.is_some() { stages.push(Stage::Estimating); }
    stages.push(Stage::Assembling);
    if verify {
        stages.extend([Stage::FinalSlice, Stage::GcodeCheck]);
    }
    if verify && job.window_s.is_some() {
        stages.push(Stage::WindowSlice);
    }
    stages.push(Stage::Writing);
    stages
}

fn load_state(path: &std::path::Path) -> AppResult<PackState> {
    let state = PackState::from_json(&fs::read(path)?)
        .map_err(|error| format!("pack state {}: {error}", path.display()))?;
    println!(
        "verifying a packed plate of {} objects from {}",
        state.placements.len(),
        path.display()
    );
    Ok(state)
}

/// Writes the 3MF, the state and the report of a plate that is not sliced.
fn finish_unverified(job: &Job, state: PackState) -> AppResult<ColoredPackReport> {
    let mut run = PlateRun::new(job, state);
    let time = job.window_s.map(|window| time_report::forecast_window(&mut run,window)).transpose()?;
    run.build()?;
    let mut report = ColoredPackReport::of_packed_plate(job, &run.state)?;
    report.time = time;
    report.heat_zone = heat_zone(&run);
    write_state(job, &run.state)?;
    report.state_path = Some(state_path(job).display().to_string());
    write_report(job, &report)?;
    Ok(report)
}

/// Slices and checks the plate (repacking once when a slice teaches something), then writes
/// the state and the report.
fn finish_verified(job: &Job, state: PackState) -> AppResult<ColoredPackReport> {
    let mut run = PlateRun::new(job, state);
    let verified = run.verify()?;
    let time = report_time(&mut run, &verified)?;
    let mut report = ColoredPackReport::of_packed_plate(job, &run.state)?;
    report.repacked = run.repacked;
    report.final_sliced = true;
    report.support_collisions = verified.support_collisions;
    report.verification = Some(verified.verification);
    report.time = time;
    report.heat_zone = heat_zone(&run);
    // The state of the plate as written, so a later check starts from the same layout.
    write_state(job, &run.state)?;
    report.state_path = Some(state_path(job).display().to_string());
    write_report(job, &report)?;
    Ok(report)
}
