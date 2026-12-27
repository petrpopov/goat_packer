//! The best joint phases of a double lattice, exactly (design 2026-11-02, §9.2, §9.3).
//!
//! A layout is class A on coset `a` of the lattice L and class B on coset `b`; every A-A and
//! B-B pair is legal by admissibility, and an A-B pair is legal iff the coset `b - a` has no
//! pixel of N_AB (and `a - b` none of N_BA). Folding both no-fit sets modulo L marks the
//! blocked cosets, and the histograms of the two base maps give each coset's free origins,
//! so the plain count of a pair is `count_a[a] + count_b[b]` and the best pairs are found
//! without placing anything.

use super::hnf::Hnf;
use super::residue::{TowerOrigins, histogram};
use crate::span_raster::SpanRaster;

/// A pair of cosets and the free origins they hold before the tower.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Pair {
    pub a: usize,
    pub b: usize,
    pub plain: u32,
}

/// The base maps and no-fit sets of the two classes.
pub(crate) struct Maps<'a> {
    pub base_a: &'a SpanRaster,
    pub base_b: &'a SpanRaster,
    pub ab: &'a SpanRaster,
    pub ba: &'a SpanRaster,
}

/// Work above which the pairs are found by scanning cosets in count order instead of per
/// relative shift (checks, a constant: never the thread count).
const SHIFT_SCAN_BUDGET: usize = 8_000_000;

/// The `limit` best legal coset pairs of `lattice`, by plain count, then the order the
/// search met them in (deterministic, independent of anything but the inputs).
pub(crate) fn best_pairs(maps: &Maps, lattice: &Hnf, limit: usize) -> Vec<Pair> {
    let count_a = histogram(maps.base_a, lattice);
    let count_b = histogram(maps.base_b, lattice);
    let blocked = Blocked {
        lattice: *lattice,
        ab: histogram(maps.ab, lattice),
        ba: histogram(maps.ba, lattice),
    };
    let shifts: Vec<usize> = (0..lattice.cosets())
        .filter(|&w| blocked.ab[w] == 0)
        .collect();
    if shifts.is_empty() {
        return Vec::new();
    }
    if shifts.len().saturating_mul(lattice.cosets()) <= SHIFT_SCAN_BUDGET {
        by_shift(&count_a, &count_b, &blocked, &shifts, limit)
    } else {
        by_count(&count_a, &count_b, &blocked, &shifts, limit)
    }
}

struct Blocked {
    lattice: Hnf,
    ab: Vec<u32>,
    ba: Vec<u32>,
}

impl Blocked {
    /// The coset `to - from`.
    fn difference(&self, to: usize, from: usize) -> usize {
        let s = self.lattice.s as usize;
        let point = |c: usize| ((c % s) as i32, (c / s) as i32);
        let (to, from) = (point(to), point(from));
        self.lattice.coset_of(to.0 - from.0, to.1 - from.1)
    }

    /// A on coset `a` and B on coset `b` never collide.
    fn legal(&self, a: usize, b: usize) -> bool {
        self.ab[self.difference(b, a)] == 0 && self.ba[self.difference(a, b)] == 0
    }
}

/// For each unblocked shift `w`, the best `a` (B then on `a + w`); the best `limit` of them.
fn by_shift(
    count_a: &[u32],
    count_b: &[u32],
    blocked: &Blocked,
    shifts: &[usize],
    limit: usize,
) -> Vec<Pair> {
    let mut top = Top::new(limit);
    for &w in shifts {
        if let Some(pair) = best_shift(count_a, count_b, blocked, w) {
            top.offer(pair);
        }
    }
    top.into_pairs()
}

/// Legality depends only on the relative shift. Within a row of the HNF
/// fundamental cell, adding that shift is a cyclic permutation of one B
/// row. Split at its wrap instead of doing signed divisions at every pixel.
fn best_shift(count_a: &[u32], count_b: &[u32], blocked: &Blocked, w: usize) -> Option<Pair> {
    if !blocked.legal(0, w) {
        return None;
    }
    let lattice = blocked.lattice;
    let s = lattice.s as usize;
    let mut best = None;
    let mut best_count = 0;
    for (row, left) in count_a.chunks_exact(s).enumerate() {
        let start = lattice.coset_of((w % s) as i32, (row + w / s) as i32);
        let offset = start % s;
        let (first, last) = left.split_at(s - offset);
        for (a0, b0, span) in [
            (row * s, start, first),
            ((row + 1) * s - offset, start - offset, last),
        ] {
            let right = &count_b[b0..b0 + span.len()];
            for (i, (&a, &b)) in span.iter().zip(right).enumerate() {
                let plain = a + b;
                if plain > best_count && a != 0 && b != 0 {
                    best_count = plain;
                    best = Some(Pair {
                        a: a0 + i,
                        b: b0 + i,
                        plain,
                    });
                }
            }
        }
    }
    best
}

/// Cosets of A by falling count, each against the cosets of B by falling count, until no
/// pair can beat the `limit`-th found.
fn by_count(
    count_a: &[u32],
    count_b: &[u32],
    blocked: &Blocked,
    shifts: &[usize],
    limit: usize,
) -> Vec<Pair> {
    use std::cmp::Reverse;
    let order = |counts: &[u32]| {
        let mut order: Vec<usize> = (0..counts.len()).filter(|&c| counts[c] > 0).collect();
        order.sort_unstable_by_key(|&c| (Reverse(counts[c]), c));
        order
    };
    let (order_a, order_b) = (order(count_a), order(count_b));
    let Some(&best_b) = order_b.first() else {
        return Vec::new();
    };
    // A large part on a fine grid can have hundreds of thousands of
    // cosets and only a few dozen legal relative shifts. Scanning every
    // A x B pair on a plateau of equal counts then takes minutes. Use the
    // shorter list, retaining the exact B tie order in both paths.
    let legal: Vec<_> = shifts
        .iter()
        .copied()
        .filter(|&w| blocked.legal(0, w))
        .collect();
    if legal.is_empty() || limit == 0 {
        return vec![];
    }
    let lattice = blocked.lattice;
    let s = lattice.s as usize;
    let mut top = Top::new(limit);
    let mut candidates = Vec::new();
    let mut end = order_b.len();
    for &a in &order_a {
        let left = count_a[a];
        if top.cannot_beat(left + count_b[best_b]) {
            break;
        }
        // A's count cannot increase and the cutoff cannot decrease.
        if top.pairs.len() == limit {
            end = order_b[..end].partition_point(|&b| !top.cannot_beat(left + count_b[b]));
        }
        if legal.len() < end / 4 {
            candidates.clear();
            let (x, y) = (a % s, a / s);
            for &w in &legal {
                let b = lattice.coset_of((x + w % s) as i32, (y + w / s) as i32);
                if count_b[b] != 0 && !top.cannot_beat(left + count_b[b]) {
                    candidates.push(b);
                }
            }
            candidates.sort_unstable_by_key(|&b| (Reverse(count_b[b]), b));
            for &b in &candidates {
                let plain = left + count_b[b];
                if top.cannot_beat(plain) {
                    break;
                }
                top.offer(Pair { a, b, plain });
            }
        } else {
            for &b in &order_b[..end] {
                let plain = left + count_b[b];
                if top.cannot_beat(plain) {
                    break;
                }
                if blocked.legal(a, b) {
                    top.offer(Pair { a, b, plain });
                }
            }
        }
    }
    top.into_pairs()
}

/// The best `limit` pairs so far; a later pair of equal count never replaces an earlier.
struct Top {
    limit: usize,
    pairs: Vec<Pair>,
}

impl Top {
    fn new(limit: usize) -> Top {
        Top {
            limit,
            pairs: Vec::new(),
        }
    }

    fn cannot_beat(&self, plain: u32) -> bool {
        self.pairs.len() == self.limit && self.pairs.last().is_some_and(|p| plain <= p.plain)
    }

    fn offer(&mut self, pair: Pair) {
        if self.cannot_beat(pair.plain) {
            return;
        }
        let at = self.pairs.partition_point(|p| p.plain >= pair.plain);
        self.pairs.insert(at, pair);
        self.pairs.truncate(self.limit);
    }

    fn into_pairs(self) -> Vec<Pair> {
        self.pairs
    }
}

/// A pair's score under its best tower anchor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Scored {
    pub pair: Pair,
    pub score: u32,
    pub anchor: Option<usize>,
}

/// The towers' forbidden origins of both classes, per anchor.
pub(crate) struct AnchorLosses<'a> {
    pub a: Vec<TowerOrigins<'a>>,
    pub b: Vec<TowerOrigins<'a>>,
}

/// `pairs` scored under the anchor that loses the fewest origins (the first on ties), best
/// score first (ties keep the plain order). Without anchors the plain count is the score.
pub(crate) fn rescore(lattice: &Hnf, pairs: &[Pair], towers: &AnchorLosses) -> Vec<Scored> {
    let walker = lattice.walker();
    let mut scored: Vec<Scored> = pairs
        .iter()
        .map(|&pair| {
            // The first anchor wins equal losses. Stop counting as soon as
            // this anchor cannot improve, and stop scanning on a perfect fit.
            let mut loss = u32::MAX;
            let mut anchor = None;
            for (i, (a, b)) in towers.a.iter().zip(&towers.b).enumerate() {
                let left = a.loss(&walker, pair.a, loss);
                if left >= loss {
                    continue;
                }
                let total = left + b.loss(&walker, pair.b, loss - left);
                if total < loss {
                    loss = total;
                    anchor = Some(i);
                    if loss == 0 {
                        break;
                    }
                }
            }
            if anchor.is_none() {
                loss = 0;
            }
            Scored {
                pair,
                score: pair.plain.saturating_sub(loss),
                anchor,
            }
        })
        .collect();
    scored.sort_by_key(|s| std::cmp::Reverse(s.score));
    scored
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifted_rows_match_individual_cosets_including_wrap_and_ties() {
        for (s, h) in [(1, 7), (4, 1), (6, 5), (17, 8)] {
            for t in 0..s {
                let lattice = Hnf { s, h, t };
                let n = lattice.cosets();
                let counts = |k| (0..n).map(|i| ((i * k + 1) % 5) as u32).collect::<Vec<_>>();
                let (a, b) = (counts(3), counts(7));
                let blocked = Blocked {
                    lattice,
                    ab: (0..n).map(|i| u32::from(i % 11 == 3)).collect(),
                    ba: (0..n).map(|i| u32::from(i % 7 == 1)).collect(),
                };
                for shift in 0..n {
                    let mut expected = None;
                    for (i, &left) in a.iter().enumerate() {
                        let j = lattice.coset_of(
                            ((i % s as usize) + (shift % s as usize)) as i32,
                            ((i / s as usize) + (shift / s as usize)) as i32,
                        );
                        let plain = left + b[j];
                        if left > 0
                            && b[j] > 0
                            && blocked.legal(i, j)
                            && expected.is_none_or(|p: Pair| p.plain < plain)
                        {
                            expected = Some(Pair { a: i, b: j, plain });
                        }
                    }
                    assert_eq!(best_shift(&a, &b, &blocked, shift), expected);
                }
            }
        }
    }
}

#[cfg(test)]
mod count_tests {
    use super::*;
    #[test]
    fn sparse_shift_scan_keeps_the_count_order_even_on_ties() {
        for (s, h, t) in [(97, 1, 0), (7, 37, 5), (1, 127, 0), (43, 9, 17)] {
            let lattice = Hnf { s, h, t };
            let n = lattice.cosets();
            let counts = |k| (0..n).map(|i| ((i * k + 1) % 4) as u32).collect::<Vec<_>>();
            let (a, b) = (counts(3), counts(7));
            let blocked = Blocked {
                lattice,
                ab: (0..n).map(|i| u32::from(i % 41 != 0)).collect(),
                ba: (0..n).map(|i| u32::from(i % 7 == 1)).collect(),
            };
            let shifts: Vec<_> = (0..n).filter(|&w| blocked.ab[w] == 0).collect();
            let mut legal = vec![];
            for (i, &left) in a.iter().enumerate() {
                for (j, &right) in b.iter().enumerate() {
                    if left > 0 && right > 0 && blocked.legal(i, j) {
                        legal.push(Pair {
                            a: i,
                            b: j,
                            plain: left + right,
                        });
                    }
                }
            }
            legal.sort_by_key(|p| {
                (
                    std::cmp::Reverse(p.plain),
                    std::cmp::Reverse(a[p.a]),
                    p.a,
                    p.b,
                )
            });
            for limit in [1, 12, 48, 2048] {
                assert_eq!(
                    by_count(&a, &b, &blocked, &shifts, limit),
                    &legal[..limit.min(legal.len())]
                );
            }
        }
    }
}
