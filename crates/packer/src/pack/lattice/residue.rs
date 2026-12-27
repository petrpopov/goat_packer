//! The best phase of a lattice, exactly (design 2026-11-02, §9.2, §9.3).
//!
//! Every translation of a lattice is a coset of it. For an admissible lattice all points of
//! one coset are legal neighbours, so the layout a coset gives has as many copies as the
//! coset has free origins. Folding the feasible-origin bitmap modulo the lattice (one pass
//! over its free spans) counts every coset at once. The tower is a removable set of origins:
//! its anchor changes the count of a coset only by the coset's points inside it, which a few
//! lookups give, and only cosets whose plain count can still beat the current top need them.

mod batches;
pub(super) use batches::TowerBatches;

use super::hnf::{Hnf, PixelBox, Walker};
use crate::kind_masks::OriginSet;
use crate::span_raster::SpanRaster;

/// Free origins per coset of `lattice`, indexed by `Hnf::coset_of`. `free` is the base map of
/// the class (plate zones only).
pub(crate) fn histogram(free: &SpanRaster, lattice: &Hnf) -> Vec<u32> {
    let (s, t, h) = (lattice.s as usize, i64::from(lattice.t), lattice.h);
    let mut counts = vec![0u32; lattice.cosets()];
    for (index, spans) in free.rows.iter().enumerate() {
        let y = free.min_y + index as i32;
        let (row, r) = (y.div_euclid(h), y.rem_euclid(h) as usize);
        let line = &mut counts[r * s..(r + 1) * s];
        let shear = i64::from(row) * t;
        for &(start, end) in spans {
            let first = (i64::from(start) - shear).rem_euclid(s as i64) as usize;
            mark_cyclic(line, first, (end - start) as usize);
        }
    }
    for line in counts.chunks_exact_mut(s) {
        let mut count = 0u32;
        for delta in line {
            count = count.wrapping_add(*delta);
            *delta = count;
        }
    }
    counts
}

/// Record a cyclic span in the row's difference array. Whole turns raise the whole row;
/// the tail has at most two endpoints and, if it wraps, also raises the row at zero. One
/// prefix sum after *all* spans gives the same counts without touching every covered coset
/// per span. Deltas can be negative, so additions are explicitly modulo 2^32; the prefix
/// represents the original u32 count, not a saturated or approximate count.
fn mark_cyclic(line: &mut [u32], first: usize, len: usize) {
    let s = line.len();
    let (turns, rest) = ((len / s) as u32, len % s);
    line[0] = line[0].wrapping_add(turns);
    if rest == 0 {
        return;
    }
    line[first] = line[first].wrapping_add(1);
    let end = first + rest;
    if end < s {
        line[end] = line[end].wrapping_sub(1);
    } else if end > s {
        line[0] = line[0].wrapping_add(1);
        line[end - s] = line[end - s].wrapping_sub(1);
    }
}

/// The origins an anchor's tower takes out of a class, with the box around them.
pub struct TowerOrigins<'a> {
    set: &'a OriginSet,
    bounds: Option<PixelBox>,
}

impl<'a> TowerOrigins<'a> {
    pub fn new(set: &'a OriginSet) -> TowerOrigins<'a> {
        let rows = &set.spans.rows;
        let mut bounds: Option<PixelBox> = None;
        for (index, row) in rows.iter().enumerate().filter(|(_, r)| !r.is_empty()) {
            let y = set.spans.min_y + index as i32;
            let (x0, x1) = (row[0].0, row[row.len() - 1].1 - 1);
            bounds =
                Some(bounds.map_or((x0, y, x1, y), |(a, b, c, _)| (a.min(x0), b, c.max(x1), y)));
        }
        TowerOrigins { set, bounds }
    }

    /// Points of `coset` the tower removes, counted up to `cutoff` (a caller that only
    /// wants to know whether the loss is below it stops there).
    pub fn loss(&self, lattice: &Walker, coset: usize, cutoff: u32) -> u32 {
        let Some(bounds) = self.bounds else {
            return 0;
        };
        lattice
            .points(coset, bounds)
            .filter(|&(x, y)| self.set.contains(x, y))
            .take(cutoff as usize)
            .count() as u32
    }
}

/// One phase worth trying: its coset, its exact count with the tower at `anchor`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Phase {
    pub coset: usize,
    pub score: u32,
    /// Index into the caller's tower list; `None` without a tower.
    pub anchor: Option<usize>,
}

/// The `limit` best phases of a lattice under the best anchor each, by score then by the
/// order of the plain counts (count descending, coset ascending). `towers` is one entry per
/// anchor. A phase takes the first anchor that loses the fewest points.
///
/// Exact and incremental: cosets are met by falling plain count, a coset's score is its
/// count minus its smallest loss, and the scan stops at the first coset whose plain count
/// cannot beat the `limit`-th score so far (a tie keeps the earlier coset).
pub fn best_phases(
    lattice: &Hnf,
    counts: &[u32],
    towers: &[TowerOrigins<'_>],
    limit: usize,
) -> Vec<Phase> {
    phases_at_least(lattice, counts, &TowerBatches::new(towers), limit, 1)
}

/// The same ranking with a known minimum competitive score. The tower only removes
/// points: a lower plain count need not be sorted or checked at any anchor.
pub(super) fn phases_at_least(
    lattice: &Hnf,
    counts: &[u32],
    towers: &TowerBatches,
    limit: usize,
    floor: u32,
) -> Vec<Phase> {
    debug_assert!(floor > 0);
    let walker = lattice.walker();
    let mut order: Vec<u32> = (0..counts.len() as u32)
        .filter(|&c| counts[c as usize] >= floor)
        .collect();
    order.sort_unstable_by_key(|&c| (std::cmp::Reverse(counts[c as usize]), c));
    let mut top: Vec<Phase> = Vec::new();
    for coset in order.into_iter().map(|c| c as usize) {
        let plain = counts[coset];
        if top.len() == limit && top.last().is_some_and(|last| plain <= last.score) {
            break;
        }
        // Only a loss below this keeps the coset in the top `limit`.
        let bound = match top.last() {
            Some(last) if top.len() == limit => plain - last.score - 1,
            _ => plain - floor,
        };
        let Some((loss, anchor)) = towers.smallest_loss(&walker, coset, bound) else {
            continue;
        };
        let score = plain - loss;
        let at = top.partition_point(|p| p.score >= score);
        top.insert(
            at,
            Phase {
                coset,
                score,
                anchor,
            },
        );
        top.truncate(limit);
    }
    top
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A notched box of free origins crossing several spans per row.
    fn free() -> SpanRaster {
        let rect = SpanRaster::rect(-9, -7, 60, 41);
        rect.difference(&SpanRaster::rect(10, 5, 24, 20))
            .difference(&SpanRaster::rect(-3, 30, 70, 31))
    }

    /// A tower's origin set: the part of the box that is in the base map, as the context
    /// builds it.
    fn tower_set(rect: SpanRaster) -> OriginSet {
        let free = free();
        OriginSet {
            spans: free.difference(&free.difference(&rect)),
        }
    }

    fn brute(free: &SpanRaster, lattice: &Hnf) -> Vec<u32> {
        let mut counts = vec![0u32; lattice.cosets()];
        for y in -20..60 {
            for x in -30..90 {
                if free.contains(x, y) {
                    counts[lattice.coset_of(x, y)] += 1;
                }
            }
        }
        counts
    }

    #[test]
    fn tower_batches_match_every_scalar_cutoff_and_the_first_equal_anchor() {
        let sets: Vec<_> = (0..139)
            .map(|i| {
                let x = i * 7 % 52 - 13;
                let y = i * 13 % 34 - 4;
                tower_set(SpanRaster::rect(x, y, x + 17, y + 15))
            })
            .collect();
        for n in [0, 1, 21, 64, 65, 128, sets.len()] {
            let towers: Vec<_> = sets[..n].iter().map(TowerOrigins::new).collect();
            let batches = TowerBatches::new(&towers);
            for basis in [((1, 0), (0, 1)), ((7, 2), (-3, 6)), ((16, 5), (4, 17))] {
                let lattice = Hnf::from_basis(basis.0, basis.1).unwrap();
                let walker = lattice.walker();
                for coset in 0..lattice.cosets() {
                    let exact = towers
                        .iter()
                        .enumerate()
                        .map(|(i, t)| (t.loss(&walker, coset, u32::MAX), Some(i)))
                        .min()
                        .unwrap_or((0, None));
                    for cap in [0, 1, 2, 4, u32::MAX] {
                        assert_eq!(
                            batches.smallest_loss(&walker, coset, cap),
                            (exact.0 <= cap).then_some(exact)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_folded_histogram_equals_a_brute_force_count() {
        for basis in [
            ((1, 0), (0, 3)), // only whole turns
            ((7, 2), (-3, 6)),
            ((5, 0), (2, 9)),
            ((90, 0), (0, 1)),
            ((13, 4), (4, 13)),
        ] {
            let lattice = Hnf::from_basis(basis.0, basis.1).unwrap();
            assert_eq!(
                histogram(&free(), &lattice),
                brute(&free(), &lattice),
                "{basis:?}"
            );
        }
    }

    #[test]
    fn rescoring_with_a_tower_equals_a_full_recount() {
        let free = free();
        let lattice = Hnf::from_basis((7, 2), (-3, 6)).unwrap();
        let counts = histogram(&free, &lattice);
        let sets = [
            tower_set(SpanRaster::rect(0, 0, 20, 14)),
            tower_set(SpanRaster::rect(30, 10, 55, 40)),
            OriginSet::default(),
        ];
        let towers: Vec<TowerOrigins> = sets.iter().map(TowerOrigins::new).collect();
        for (index, set) in sets.iter().enumerate() {
            let recount = histogram(&free.difference(&set.spans), &lattice);
            let expected_best = *recount.iter().max().unwrap();
            let phases = best_phases(&lattice, &counts, &towers[index..=index], 3);
            assert_eq!(phases[0].score, expected_best, "anchor {index}");
            for p in &phases {
                assert_eq!(p.score, recount[p.coset]);
            }
            assert!(phases.windows(2).all(|w| w[0].score >= w[1].score));
        }
    }

    #[test]
    fn the_best_anchor_per_phase_is_the_first_with_the_smallest_loss() {
        let free = free();
        let lattice = Hnf::from_basis((7, 2), (-3, 6)).unwrap();
        let counts = histogram(&free, &lattice);
        let sets = [
            tower_set(SpanRaster::rect(0, 0, 20, 14)),
            tower_set(SpanRaster::rect(30, 10, 55, 40)),
        ];
        let towers: Vec<TowerOrigins> = sets.iter().map(TowerOrigins::new).collect();
        let phases = best_phases(&lattice, &counts, &towers, 5);
        for p in phases {
            let losses: Vec<u32> = towers
                .iter()
                .map(|t| t.loss(&lattice.walker(), p.coset, u32::MAX))
                .collect();
            let min = *losses.iter().min().unwrap();
            assert_eq!(p.score, counts[p.coset] - min);
            assert_eq!(p.anchor, losses.iter().position(|&l| l == min));
        }
    }

    #[test]
    fn a_competitive_floor_keeps_the_same_phases_and_anchors() {
        let free = free();
        let lattice = Hnf::from_basis((7, 2), (-3, 6)).unwrap();
        let counts = histogram(&free, &lattice);
        let sets = [
            tower_set(SpanRaster::rect(0, 0, 20, 14)),
            tower_set(SpanRaster::rect(30, 10, 55, 40)),
        ];
        let towers = sets.each_ref().map(TowerOrigins::new);
        // Independent score of every phase and anchor after taking out the tower.
        let exact = sets
            .each_ref()
            .map(|t| histogram(&free.difference(&t.spans), &lattice));
        let mut phases: Vec<_> = (0..counts.len())
            .map(|coset| {
                let anchor = usize::from(exact[1][coset] > exact[0][coset]);
                Phase {
                    coset,
                    score: exact[anchor][coset],
                    anchor: Some(anchor),
                }
            })
            .collect();
        phases.sort_by_key(|p| {
            (
                std::cmp::Reverse(p.score),
                std::cmp::Reverse(counts[p.coset]),
                p.coset,
            )
        });
        for floor in 1..=*counts.iter().max().unwrap() + 1 {
            let expected: Vec<_> = phases
                .iter()
                .copied()
                .filter(|p| p.score >= floor)
                .take(4)
                .collect();
            assert_eq!(
                phases_at_least(&lattice, &counts, &TowerBatches::new(&towers), 4, floor),
                expected
            );
        }
    }

    #[test]
    fn a_larger_limit_extends_the_prefix() {
        let free = free();
        let lattice = Hnf::from_basis((11, 3), (-2, 8)).unwrap();
        let counts = histogram(&free, &lattice);
        let set = tower_set(SpanRaster::rect(0, 0, 25, 25));
        let towers = [TowerOrigins::new(&set)];
        let few = best_phases(&lattice, &counts, &towers, 3);
        let many = best_phases(&lattice, &counts, &towers, 9);
        assert_eq!(few, many[..3]);
    }
}
