//! `--orientation auto`: the turn of the whole plate (every rotation class turned alike).
//!
//! A lattice is dense inside and loses copies along the bed edges, and how many depends on the
//! angle between the lattice and the edges: the U1 goat at 0.5 mm margins (2026-11-17) packs
//! 49 as a lattice at classes 0/180, 52 at 5/185, 51 at 325/145, and the count jumps between
//! neighbouring 5-degree turns (49..53 over the sweep), so the turn is searched, not derived.
//!
//! `auto` estimates every turn from the base classes' lattice vectors and bed edges, then
//! screens a bounded shortlist with *angle-specific* fast supports. Trees are not rotation-
//! equivariant: rigidly turning the base alone missed the U1's 5° peak. `exhaustive` keeps
//! the old fast-model screen of every turn. Both publish only real packs at job precision,
//! including turn zero; a geometrical estimate can never become a placement.

mod screen;
mod shortlist;

use goat_packer::{
    pack::{Member, PackOutcome},
    progress::{self, Stage, StageDetail},
};
use serde::{Deserialize, Serialize};

use crate::AppResult;
use crate::pack::args::{Orientation, SupportSource, turned_rotations};
use crate::pack::from_model::modelled_plate_at;
use crate::pack::gaps::GapVariant;
use crate::pack::job::Job;
use crate::pack::model::{Modelled, model_plate, probed_plate};
use crate::pack::prepare::pack_variants;

/// Step between screened turns, degrees. 10 degrees misses the best U1 turn (5/185: 52 regular
/// against 49-50 at 0 and 10).
const STEP_DEG: f64 = 5.0;

/// Screened turns besides 0 that are modelled and packed in full. Each costs a model and a
/// pack (U1 at two threads, precise: ~15 + ~22 s).
const FINALISTS: usize = 1;

/// The members a turn is screened with: the regular ones. They decide how the lattice meets
/// the edges; `Improve` and the sweeps cost most of a pack and follow the lattices' count.
const SCREEN_MEMBERS: [Member; 3] = [Member::Lattice, Member::DoubleLattice, Member::TwoBlock];

/// The lattice budget of a screen (`Budget::for_effort`; the full budget is 64).
const SCREEN_EFFORT: usize = 64;

/// One screened or packed turn.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TurnCount {
    pub turn_deg: f64,
    pub count: usize,
}

/// What the search did, for the report.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct OrientationReport {
    /// The turn of the published plate.
    pub turn_deg: f64,
    /// Approximate, single-class lattice counts before testing supports. Empty in exhaustive
    /// mode and in states written before the geometric screen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub estimated: Vec<TurnCount>,
    /// Lattice screen counts. For live probes only, the screen rigidly turns the baseline;
    /// its finalists in `packed` are independently sliced at their actual angles.
    pub screened: Vec<TurnCount>,
    /// The turns modelled and packed in full, with their counts.
    pub packed: Vec<TurnCount>,
    /// Full packs that failed at this angle (e.g. a long part on a narrow bed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
    pub screen_seconds: f64,
}

/// The search's result: the winning turn's model, outcome and gap variants, and the report.
pub struct Found {
    pub modelled: Modelled,
    pub outcome: PackOutcome,
    pub variants: Vec<GapVariant>,
    pub report: OrientationReport,
}

/// The same shortlist is used for serial and independent browser workers.
pub(super) fn candidates(job: &Job, base: &Modelled) -> AppResult<(Vec<TurnCount>, Vec<f64>)> {
    let live = base.source == SupportSource::Probe.as_str();
    let turns = screen_turns(&job.args.rotations);
    let pair = if job.args.orientation == Orientation::Exhaustive {
        (Vec::new(), turns)
    } else {
        progress::stage_step(
            Stage::Orientation,
            "estimating plate turns from lattice geometry...",
            None,
            &StageDetail::new(0, 1).with("phase", "estimate"),
        );
        let plan = &base.plan;
        let scores = goat_packer::pack::lattice::turn_score::estimate_turns(
            &plan.prints,
            &plan.rules,
            &plan.options(&job.args),
            &turns,
        );
        let estimated: Vec<_> = turns
            .into_iter()
            .zip(scores)
            .map(|(turn_deg, count)| TurnCount { turn_deg, count })
            .collect();
        let roof = (live || job.model_settings()?.enable_support)
            .then(|| job.flavour.flavour.roof_line_angle_degrees());
        let trials = shortlist::trial_turns(&estimated, &plan.prints[0].silhouette, roof);
        (estimated, trials)
    };
    Ok(pair)
}

#[cfg(target_family = "wasm")]
pub(super) fn screen_one(job: &Job, base: &Modelled, turn: f64) -> AppResult<TurnCount> {
    screen::screen(job, &[turn], base)?.counts.pop().ok_or_else(|| "empty turn result".into())
}

/// Screens the turns of the job's classes, packs the unturned plate and the best screened
/// turns in full, and keeps the best pack.
pub fn search(job: &Job) -> AppResult<Found> {
    let base = model_plate(job, &job.args.rotations)?;
    // Never use a rigidly turned probe for the final pack. Use it only to rank potential
    // turns, so an auto job needs at most one extra set of single-object slices.
    let live = base.source == SupportSource::Probe.as_str();
    let started = std::time::Instant::now();
    let (estimated, trials) = candidates(job, &base)?;
    let screen::Screen {
        counts: screened,
        mut fast_finalist,
    } = screen::screen(job, &trials, &base)?;
    let screen_seconds = started.elapsed().as_secs_f64();
    let mut finalists = finalists(&screened);
    // Append after the screening winner: fast_finalist belongs to that winner.
    if let Some(turn) = super::measured::saved_turn(job)
        && !finalists.contains(&turn)
    {
        finalists.push(turn);
    }
    eprintln!(
        "orientation: screened {} turns in {:.1} s ({}); packing turns {:?} in full",
        screened.len(),
        screen_seconds,
        screened
            .iter()
            .map(|t| format!("{}°: {}", t.turn_deg, t.count))
            .collect::<Vec<_>>()
            .join(", "),
        finalists,
    );
    let mut best: Option<(f64, Modelled, PackOutcome, Vec<GapVariant>)> = None;
    let mut packed = Vec::new();
    let mut models = vec![(0., base)];
    let mut failures = Vec::new();
    for &turn in finalists.iter().skip(1) {
        progress::stage_step(
            Stage::Orientation,
            &format!("preparing finalist at {turn}°..."),
            None,
            &StageDetail::new(trials.len(), trials.len() + 1)
                .with("phase", "finalist")
                .with("turn_deg", turn),
        );
        let rotations = turned_rotations(&job.args.rotations, turn)?;
        let model = match fast_finalist.take() {
            Some(model) => Ok(model),
            None if live => probed_plate(job, &rotations),
            None => modelled_plate_at(
                job,
                &rotations,
                job.args.precision,
                false,
            ),
        };
        match model {
            Ok(model) => models.push((turn, model)),
            // Some angles cannot even be sliced on this bed. Keep the measured baseline.
            Err(error) if live => failures.push(format!("turn {turn}°: {error}")),
            Err(error) => return Err(error),
        }
    }
    for (index, (turn, model)) in models.into_iter().enumerate() {
        let (modelled, outcome, variants) =
            match pack_variants(job, model, Some((index, finalists.len(), turn))) {
                Ok(packed) => packed,
                Err(error) => {
                    // A long part may fit at only one angle. Never discard a valid baseline
                    // because its challenger couldn't pack (or vice versa).
                    let message = format!("turn {turn}°: {error}");
                    eprintln!("orientation: {message}");
                    failures.push(message);
                    continue;
                }
            };
        eprintln!(
            "orientation: turn {turn}° packs {}",
            outcome.placements.len()
        );
        packed.push(TurnCount {
            turn_deg: turn,
            count: outcome.placements.len(),
        });
        // Strictly better only: on a tie the earlier turn stays, and turn 0 comes first.
        if best
            .as_ref()
            .is_none_or(|(_, _, held, _)| outranks(&outcome, held))
        {
            best = Some((turn, modelled, outcome, variants));
        }
    }
    let (turn_deg, modelled, outcome, variants) = best.ok_or_else(|| failures.join("; "))?;
    Ok(Found {
        modelled,
        outcome,
        variants,
        report: OrientationReport {
            turn_deg,
            estimated,
            screened,
            packed,
            failures,
            screen_seconds,
        },
    })
}

/// True when `a` ranks above `b`: more copies with a regular layout's head start, then more
/// copies.
fn outranks(a: &PackOutcome, b: &PackOutcome) -> bool {
    (a.key.preferred, a.key.count) > (b.key.preferred, b.key.count)
}

/// The turns worth screening: every `STEP_DEG` up to the symmetry of the class set (0/180
/// repeats after 180 degrees: turning it by 180 swaps the classes).
fn screen_turns(rotations: &[f64]) -> Vec<f64> {
    let period = [90.0, 180.0]
        .into_iter()
        .find(|&p| same_set(rotations, p))
        .unwrap_or(360.0);
    let steps = (period / STEP_DEG).round() as usize;
    (0..steps).map(|i| i as f64 * STEP_DEG).collect()
}

/// Whether turning `rotations` by `turn` gives the same set of classes.
fn same_set(rotations: &[f64], turn: f64) -> bool {
    let close = |a: f64, b: f64| {
        let d = (a - b).rem_euclid(360.0);
        d < 1e-6 || 360.0 - d < 1e-6
    };
    rotations
        .iter()
        .all(|&r| rotations.iter().any(|&q| close(r + turn, q)))
}

/// Turn 0, then the `FINALISTS` best screened other turns (more copies first, then the
/// smaller turn).
fn finalists(screened: &[TurnCount]) -> Vec<f64> {
    let mut others: Vec<&TurnCount> = screened.iter().filter(|t| t.turn_deg != 0.0).collect();
    others.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then(a.turn_deg.total_cmp(&b.turn_deg))
    });
    std::iter::once(0.0)
        .chain(others.into_iter().take(FINALISTS).map(|t| t.turn_deg))
        .collect()
}

#[cfg(test)]
mod tests;
