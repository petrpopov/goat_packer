//! Member A, the single lattice (design 2026-11-02, §9.2): every admissible lattice of one
//! rotation class with its exact best phases under the best tower anchor, the top lattices
//! and their top phases completed by the edge fill.
//!
//! The ranking never depends on the effort: lattices are ordered by their best score (then
//! enumeration order), a lattice's phases by score (then the histogram order), and a larger
//! effort only reads further down both lists. A candidate found at a low effort is therefore
//! among the candidates of every higher one, and the best candidate never gets worse.

use super::enumerate::{MAX_LATTICES, enumerate};
use super::hnf::Hnf;
use super::residue::{Phase, TowerBatches, TowerOrigins, histogram, phases_at_least};
use crate::layout::PixelPlacement;
use crate::pack::context::Ctx;
use crate::pack::edge_fill::edge_fill;
use crate::pack::select::{Candidate, Member};
use rayon::prelude::*;
use std::cmp::Reverse;

/// Lattices completed at full effort (design K).
pub const TOP_LATTICES: usize = 24;
/// Phases per lattice completed at full effort (design R).
pub const TOP_PHASES: usize = 6;
/// The effort at which the budget is full.
pub const FULL_EFFORT: usize = 64;
/// Tower anchors of the best candidates handed to the members that cannot scan them all.
pub const SHORTLIST_ANCHORS: usize = 3;

/// How far a run reads down the two ranked lists.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Budget {
    pub lattices: usize,
    pub phases: usize,
}

impl Budget {
    /// Grows with `effort` (1 = one phase of the best lattice, `FULL_EFFORT` and above = the
    /// design's K x R); never shrinks as effort grows.
    pub fn for_effort(effort: usize) -> Budget {
        let effort = effort.clamp(1, FULL_EFFORT);
        Budget {
            lattices: (TOP_LATTICES * effort).div_ceil(FULL_EFFORT),
            phases: (TOP_PHASES * effort).div_ceil(FULL_EFFORT),
        }
    }
}

/// A lattice with its best phases.
pub(crate) struct Scored {
    lattice: Hnf,
    phases: Vec<Phase>,
}

/// The best lattices of `class` with their best phases (member A's ranking). Members that
/// reuse the ranking (two blocks) take it from here instead of running it again.
pub(crate) fn rank_class(ctx: &Ctx, class: usize, budget: Budget) -> Vec<Scored> {
    ctx.prepare_no_fit();
    ranked_lattices(ctx, class, budget)
}

/// Single-lattice candidates of `class` (local id) over every tower anchor of `ctx` from its
/// ranking: one completed layout per (lattice, phase), in rank order.
pub(crate) fn complete_ranked(
    ctx: &Ctx,
    class: usize,
    scored: &[Scored],
    budget: Budget,
    cap: usize,
) -> Vec<Candidate> {
    let triples: Vec<(Hnf, Phase)> = scored
        .iter()
        .take(budget.lattices)
        .flat_map(|s| s.phases.iter().map(move |p| (s.lattice, *p)))
        .collect();
    triples
        .par_iter()
        .map(|(lattice, phase)| complete(ctx, class, lattice, phase, cap))
        .collect()
}

impl Scored {
    pub(crate) fn lattice(&self) -> Hnf {
        self.lattice
    }
}

/// Lattices scored per parallel step. A constant, not the thread count, so the set of
/// lattices scored never depends on the machine.
const SCORING_CHUNK: usize = 16;

/// The best `budget.lattices` lattices with their `budget.phases` best phases, best lattice
/// first (ties: enumeration order).
///
/// Two passes keep the tower rescoring cheap. First every lattice gets its best score alone
/// (no winning coset or anchor needed); a lattice scores at most its
/// plain best count, so lattices are taken in falling order of that count and the pass stops
/// once the next one cannot reach the current top. Then only the top lattices pay for their
/// full phase list. The histograms fold in parallel and are collected in enumeration order,
/// so the ranking is the sequential one for any thread count.
fn ranked_lattices(ctx: &Ctx, class: usize, budget: Budget) -> Vec<Scored> {
    let lattices = enumerate(ctx.no_fit(class, class), MAX_LATTICES);
    let base = &ctx.origins(class).allowed;
    let towers: Vec<TowerOrigins> = ctx
        .towers()
        .iter()
        .map(|tower| TowerOrigins::new(tower.forbidden(class)))
        .collect();
    let batches = TowerBatches::new(&towers);
    let plain_best: Vec<u32> = lattices
        .par_iter()
        .map(|lattice| histogram(base, lattice).into_iter().max().unwrap_or(0))
        .collect();
    let scores = top_lattices(&plain_best, budget.lattices, |i, floor| {
        if towers.is_empty() {
            return Some(plain_best[i]);
        }
        let counts = histogram(base, &lattices[i]);
        phases_at_least(&lattices[i], &counts, &batches, 1, floor)
            .first()
            .map(|p| p.score)
    });
    scores
        .par_iter()
        .map(|&(i, _)| {
            let lattice = lattices[i];
            let counts = histogram(base, &lattice);
            Scored {
                lattice,
                phases: phases_at_least(&lattice, &counts, &batches, budget.phases, 1),
            }
        })
        .collect()
}

/// The top `limit` by exact score, then enumeration index. `plain_best` bounds the score
/// before the tower is taken out; `score(i, floor)` is exact at or above `floor`, else None.
fn top_lattices(
    plain_best: &[u32],
    limit: usize,
    score: impl Fn(usize, u32) -> Option<u32> + Sync,
) -> Vec<(usize, u32)> {
    if limit == 0 {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..plain_best.len())
        .filter(|&i| plain_best[i] > 0)
        .collect();
    order.sort_by_key(|&i| (Reverse(plain_best[i]), i));
    let mut scores: Vec<(usize, u32)> = Vec::new();
    let key = |(index, score)| (Reverse(score), index);
    for chunk in order.chunks(SCORING_CHUNK) {
        // A tower can only lower a plain score. Even a tie cannot enter the top K if it
        // comes later in enumeration order. The remaining chunks have no better plain key.
        let cutoff = scores.get(limit - 1).copied();
        let contenders = chunk
            .partition_point(|&i| cutoff.is_none_or(|last| key((i, plain_best[i])) < key(last)));
        if contenders == 0 {
            break;
        }
        let batch: Vec<(usize, u32)> = chunk[..contenders]
            .par_iter()
            .filter_map(|&i| {
                // A later index needs one more copy; its plain key already passed the cutoff.
                let floor = cutoff.map_or(1, |(j, n)| n + u32::from(i > j));
                Some((i, score(i, floor)?))
            })
            .collect();
        scores.extend(batch);
        scores.sort_unstable_by_key(|&entry| key(entry));
        scores.truncate(limit);
    }
    scores
}

/// The layout of one lattice phase at its anchor, completed from the corners.
fn complete(ctx: &Ctx, class: usize, lattice: &Hnf, phase: &Phase, cap: usize) -> Candidate {
    let seed = lattice_points(ctx, class, lattice, phase.coset, phase.anchor, cap);
    let filled = edge_fill(ctx, phase.anchor, &seed, cap);
    let detail = [
        class as i32,
        lattice.s,
        lattice.t,
        lattice.h,
        phase.coset as i32,
        filled.corner as i32,
    ];
    ctx.candidate(
        Member::Lattice,
        phase.anchor,
        detail.iter().map(|&v| i64::from(v)).collect(),
        &filled.layout,
    )
}

/// The coset's points the class may take (base map minus the tower), rows from the bottom,
/// at most `cap` of them when set.
pub(super) fn lattice_points(
    ctx: &Ctx,
    class: usize,
    lattice: &Hnf,
    coset: usize,
    anchor: Option<usize>,
    cap: usize,
) -> Vec<PixelPlacement> {
    let Some(bounds) = ctx.origins(class).bounds() else {
        return Vec::new();
    };
    let tower = anchor.map(|a| ctx.towers()[a].forbidden(class));
    let free = lattice
        .points_in(coset, bounds)
        .into_iter()
        .filter(|&(x, y)| ctx.origins(class).contains(x, y))
        .filter(|&(x, y)| tower.is_none_or(|set| !set.contains(x, y)))
        .map(|(x, y)| PixelPlacement { class, x, y });
    if cap == 0 {
        free.collect()
    } else {
        free.take(cap).collect()
    }
}

/// The anchors of the best `SHORTLIST_ANCHORS` candidates, best first, without repeats: the
/// tower positions worth running the members that cannot scan every anchor at.
pub(crate) fn best_anchors(candidates: &[Candidate]) -> Vec<usize> {
    let mut ranked: Vec<&Candidate> = candidates.iter().collect();
    ranked.sort_by(|a, b| a.key.cmp(&b.key));
    let mut anchors: Vec<usize> = Vec::new();
    for anchor in ranked.iter().filter_map(|c| c.anchor) {
        if !anchors.contains(&anchor) && anchors.len() < SHORTLIST_ANCHORS {
            anchors.push(anchor);
        }
    }
    anchors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_ranking_matches_exhaustive_scoring_including_ties() {
        // The high indices are scored first (better before the tower), but many drop to
        // 10. A later *chunk* can still beat that cutoff on enumeration index alone.
        let plain: Vec<u32> = (0..80).map(|i| if i < 32 { 10 } else { 12 }).collect();
        let score = |i: usize| match i % 7 {
            0 => None,
            1 => Some(plain[i]),
            2 => Some(8),
            _ => Some(10),
        };
        let mut all: Vec<_> = (0..plain.len())
            .filter_map(|i| Some((i, score(i)?)))
            .collect();
        all.sort_by_key(|&(i, n)| (Reverse(n), i));
        for limit in [0, 1, 8, 16, 24, 80] {
            assert_eq!(
                top_lattices(&plain, limit, |i, floor| score(i).filter(|&n| n >= floor)),
                all[..limit.min(all.len())]
            );
        }
    }

    #[test]
    fn the_budget_only_grows_with_effort() {
        let budgets: Vec<Budget> = (0..=80).map(Budget::for_effort).collect();
        assert!(
            budgets
                .windows(2)
                .all(|w| { w[0].lattices <= w[1].lattices && w[0].phases <= w[1].phases })
        );
        assert_eq!(
            budgets[0],
            Budget {
                lattices: 1,
                phases: 1
            }
        );
        assert_eq!(
            budgets[64],
            Budget {
                lattices: TOP_LATTICES,
                phases: TOP_PHASES
            }
        );
        assert_eq!(budgets[80], budgets[64]);
    }
}
