//! Independent WASI instances for browsers without cross-origin isolation.
//! /parallel exists only in this invocation's virtual filesystem. The coordinator
//! passes results directly between workers; no partial plan enters persistent storage.
use super::args::SupportSource;
use super::from_model::{modelled_plate, modelled_plate_at};
use super::model::{ClassSummary, Modelled};
use super::orientation::{self, TurnCount};
use super::plan::plan_of;
use super::tower::tower_spec;
use super::{Args, Job};
use crate::AppResult;
use goat_packer::object_print::ObjectPrint;
use goat_packer::progress;
use std::fs;

pub fn execute(args: Args, task: &str) -> AppResult<()> {
    if args.support_source != SupportSource::Offline || args.verify || args.rotations.len() != 2
    {
        return Err("unsupported parallel job".into());
    }
    let job = Job::open(args)?;
    let index: usize = std::env::var("GOAT_WORKER_INDEX")?.parse()?;
    match task {
        "class" => {
            progress::plan(&super::stage_plan(&job));
            let rotation = *job.args.rotations.get(index).ok_or("unknown rotation")?;
            let model = modelled_plate_at(&job, &[rotation], job.args.precision, true)?;
            let single = (
                &model.plan.prints[0],
                &model.summaries[0],
                model.model_seconds,
            );
            fs::write(
                format!("/parallel/base-{index}"),
                serde_json::to_vec(&single)?,
            )?;
        }
        "turns" => {
            let base = modelled_plate(&job, &job.args.rotations)?;
            let (_, turns) = orientation::candidates(&job, &base)?;
            fs::write("/parallel/turns", serde_json::to_vec(&turns)?)?;
        }
        "screen" => {
            let base = modelled_plate(&job, &job.args.rotations)?;
            let turns: Vec<f64> = serde_json::from_slice(&fs::read("/parallel/turns")?)?;
            let turn = *turns.get(index).ok_or("unknown turn")?;
            let score = orientation::screen_one(&job, &base, turn)?;
            fs::write(
                format!("/parallel/score-{index}"),
                serde_json::to_vec(&score)?,
            )?;
        }
        _ => return Err("unknown browser task".into()),
    }
    Ok(())
}

pub(super) fn completed_base(job: &Job, rotations: &[f64]) -> AppResult<Option<Modelled>> {
    if !std::path::Path::new("/parallel/base-0").is_file() {
        return Ok(None);
    }
    // A measured pair must use the original tower and observations together.
    // Never combine a single measured class with a predicted neighbour.
    if super::measured::intersects_reference(job, rotations) {
        return Ok(None);
    }
    let mut prints = Vec::new();
    let mut summaries = Vec::new();
    let mut model_seconds = 0.0_f64;
    for (index, rotation) in rotations.iter().enumerate() {
        let bytes = fs::read(format!("/parallel/base-{index}"))?;
        let (print, summary, seconds): (ObjectPrint, ClassSummary, f64) =
            serde_json::from_slice(&bytes)?;
        if print.rotation_deg != *rotation || summary.rotation_deg != *rotation {
            return Err("mismatched browser rotation".into());
        }
        prints.push(print);
        summaries.push(summary);
        model_seconds = model_seconds.max(seconds);
    }
    Ok(Some(Modelled {
        plan: plan_of(job, prints, tower_spec(job, &[])?),
        source: SupportSource::Model.as_str(),
        summaries,
        model_seconds,
        probe_seconds: 0.,
    }))
}

pub(super) fn completed_score(index: usize, turn: f64) -> AppResult<Option<TurnCount>> {
    let path = format!("/parallel/score-{index}");
    if !std::path::Path::new(&path).is_file() {
        return Ok(None);
    }
    let score: TurnCount = serde_json::from_slice(&fs::read(path)?)?;
    if score.turn_deg != turn {
        return Err("mismatched browser turn".into());
    }
    Ok(Some(score))
}
