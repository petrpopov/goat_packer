//! The lattice screen: turn the base geometry for support-free trials; otherwise compute
//! the supports for that orientation, including the flavour margins.
use super::{SCREEN_EFFORT, SCREEN_MEMBERS, TurnCount};
use crate::AppResult;
use crate::pack::args::{SupportSource, turned_rotations};
use crate::pack::from_model::modelled_plate_at;
use crate::pack::job::Job;
use crate::pack::model::Modelled;
use crate::pack::pack_cache::cached;
use crate::pack::plan::PackPlan;
use goat_packer::{
    PackOptions,
    pack::pack_members,
    progress::{self, Stage, StageDetail},
    support_model::precision::Precision,
};

pub(super) struct Screen {
    pub counts: Vec<TurnCount>,
    /// A fast job's finalist already has the requested precision. Keep just that model;
    /// don't rely on a disk cache to avoid rebuilding its trees (WASM/CLI without a cache).
    pub fast_finalist: Option<Modelled>,
}

pub(super) fn screen(job: &Job, turns: &[f64], base: &Modelled) -> AppResult<Screen> {
    let fast = job.args.precision == Precision::Fast;
    // A live probe may cover a project the model cannot even read. Its rotated geometry
    // is a screening proxy only; the caller will probe the finalist from scratch.
    let angle_model = base.source != SupportSource::Probe.as_str() && job.model_settings()?.enable_support;
    let mut counts = Vec::new();
    let mut winner: Option<(usize, Modelled)> = None;
    for (index, &turn) in turns.iter().enumerate() {
        // A worker score only ranks the shortlist. Finalists are still fully packed,
        // compared and validated by the ordinary Rust path, with the original tie order.
        #[cfg(target_family = "wasm")]
        if !super::super::auto_fit::eligible(job)
            && let Some(score) = crate::pack::web_tasks::completed_score(index, turn)?
        {
            counts.push(score);
            continue;
        }
        progress::stage_step(
            Stage::Orientation,
            &format!("screening plate turn {turn}°..."),
            None,
            &StageDetail::new(index, turns.len())
                .with("phase", "screen")
                .with("turn_deg", turn),
        );
        // A rigid turn is only for ranking, never for publishing. Even with supports off,
        // snapping a rotated mesh to the sectioner's nm grid need not give identical loops.
        let mut model = None;
        let rigid;
        let plan = if turn == 0. && (!angle_model || fast) {
            &base.plan
        } else if angle_model {
            let rotations = turned_rotations(&job.args.rotations, turn)?;
            model = Some(modelled_plate_at(job, &rotations, Precision::Fast, false)?);
            &model.as_ref().unwrap().plan
        } else {
            let p = &base.plan;
            rigid = PackPlan {
                prints: p.prints.iter().map(|p| p.turned(turn)).collect(),
                rules: p.rules.clone(),
                tower: p.tower.clone(),
                foreign_gaps: p.foreign_gaps,
            };
            &rigid
        };
        let options = PackOptions {
            resolutions: vec![job.args.resolution],
            attempts: SCREEN_EFFORT,
            ..plan.options(&job.args)
        };
        let count = cached(&job.args, plan, &options, &SCREEN_MEMBERS, || {
            pack_members(
                &plan.prints,
                &plan.rules,
                plan.tower.as_ref(),
                &options,
                &SCREEN_MEMBERS,
            )
        })
        .map_or(0, |o| o.placements.len());
        // Trials arrive in increasing turn order: first on a tie, just like `finalists`.
        if angle_model && fast && turn != 0. && winner.as_ref().is_none_or(|(held, _)| count > *held) {
            winner = model.map(|m| (count, m));
        }
        counts.push(TurnCount {
            turn_deg: turn,
            count,
        });
    }
    Ok(Screen {
        counts,
        fast_finalist: winner.map(|(_, m)| m),
    })
}
