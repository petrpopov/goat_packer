//! Guided local search that removes overlaps (after Umetani et al. 2009 and Umetani and
//! Murakami 2022): the copies move by coordinate descent on the weighted sum of
//! penetration depths, every copy stays on a free origin of its class, and when a whole sweep
//! finds no better position the weights of the overlapping pairs grow in proportion to their
//! depth, so the pairs that resist get more attention. No random numbers: the order of the
//! copies rotates with the iteration and ties keep the first position found. (The prototype
//! also jumped to a strided grid of the window every few iterations; that cost a hundred
//! times a line search and found nothing the tries from other insertion origins do not.)

use super::penetration::DepthTable;
use crate::layout::PixelPlacement;
use crate::pack::free_map::FreeMap;

/// A move shifts one copy along one axis by at most this many pixels (or turns its class).
const MOVE_RADIUS: i32 = 10;
/// A try ends when the total overlap has not reached a new low for this many iterations.
const STALL_ITERATIONS: usize = 80;
/// A move must lower the weighted cost by more than this.
const EPSILON: f32 = 1e-6;

/// What the search needs to know about the run.
pub(super) struct Field<'a> {
    pub(super) depth: &'a DepthTable,
    /// Free origins per class (plate zones and the tower at the layout's anchor).
    pub(super) free: &'a [FreeMap],
}

impl Field<'_> {
    /// The copies of `items` close enough to a copy near `(x, y)` to overlap it, `skip`
    /// excluded.
    pub(super) fn neighbours(
        &self,
        items: &[PixelPlacement],
        x: i32,
        y: i32,
        slack: i32,
        skip: Option<usize>,
    ) -> Vec<usize> {
        self.near(items, x, y, slack, skip).collect()
    }

    /// `neighbours` in index order, without collecting them: the search asks for them at
    /// every step and a fresh `Vec` per call was a visible share of `separate`.
    fn near<'i>(
        &self,
        items: &'i [PixelPlacement],
        x: i32,
        y: i32,
        slack: i32,
        skip: Option<usize>,
    ) -> impl Iterator<Item = usize> + 'i {
        let reach = self.depth.reach() + slack;
        (0..items.len())
            .filter(move |&j| Some(j) != skip)
            .filter(move |&j| (items[j].x - x).abs() <= reach && (items[j].y - y).abs() <= reach)
    }

    /// Sum of depths of a copy of `class` at `(x, y)` against `near`.
    #[inline]
    pub(super) fn overlap(
        &self,
        items: &[PixelPlacement],
        near: &[usize],
        class: usize,
        x: i32,
        y: i32,
    ) -> u32 {
        near.iter()
            .map(|&j| {
                let o = items[j];
                self.depth.at(o.class, class, x - o.x, y - o.y)
            })
            .sum()
    }

    fn weighted<const FIT: bool>(
        &self,
        items: &[PixelPlacement],
        weights: &Weights,
        i: usize,
        near: &[usize],
        at: PixelPlacement,
    ) -> f32 {
        near.iter()
            .map(|&j| {
                let o = items[j];
                let d = self.depth.at(o.class, at.class, at.x - o.x, at.y - o.y);
                if d == 0 {
                    0.0
                } else {
                    penalty::<FIT>(d) * weights.get(i, j)
                }
            })
            .sum()
    }

    /// `weighted` when it is below `limit`, else `None`. The terms are never negative, so a
    /// partial sum at the limit already decides: the scan stops there, with the same answer.
    fn weighted_below<const FIT: bool>(
        &self,
        items: &[PixelPlacement],
        weights: &Weights,
        i: usize,
        near: &[usize],
        at: PixelPlacement,
        limit: f32,
    ) -> Option<f32> {
        // `-0.0` is where `Iterator::sum` of floats starts.
        let mut sum = -0.0f32;
        for &j in near {
            let o = items[j];
            let d = self.depth.at(o.class, at.class, at.x - o.x, at.y - o.y);
            if d != 0 {
                sum += penalty::<FIT>(d) * weights.get(i, j);
                if sum >= limit {
                    return None;
                }
            }
        }
        (sum < limit).then_some(sum)
    }
}

// A refit starts with many small conflicts at once. A quadratic penalty
// prefers spreading the residual error over pushing one pair deep inside.
fn penalty<const FIT: bool>(d: u32) -> f32 {
    if FIT { (d as f32).powi(2) } else { d as f32 }
}

/// Symmetric pair weights, initially 1. Most insertions touch only a few
/// neighbours, so allocate rows only for copies that actually need a penalty.
struct Weights(Vec<Vec<f32>>);

impl Weights {
    fn new(n: usize) -> Weights {
        Weights(vec![Vec::new(); n])
    }

    fn get(&self, i: usize, j: usize) -> f32 {
        self.0[i].get(j).copied().unwrap_or(1.)
    }

    fn grow(&mut self, i: usize, j: usize, by: f32) {
        let n = self.0.len();
        for (a, b) in [(i, j), (j, i)] {
            if self.0[a].is_empty() {
                self.0[a].resize(n, 1.);
            }
            self.0[a][b] += by;
        }
    }
}

/// Tries to resolve every overlap within `max_iters` iterations. Every copy is
/// mobile, in index order. On success `items` holds the legal layout.
pub(super) fn separate(field: &Field, items: &mut [PixelPlacement], max_iters: usize) -> bool {
    resolve::<false>(field, items, max_iters)
}

pub(super) fn refit(field: &Field, items: &mut [PixelPlacement]) -> bool {
    resolve::<true>(field, items, 2500)
}

fn resolve<const FIT: bool>(field: &Field, items: &mut [PixelPlacement], max_iters: usize) -> bool {
    let patience = if FIT { 250 } else { STALL_ITERATIONS };
    let mut weights = Weights::new(items.len());
    let mut totals: Vec<_> = (0..items.len())
        .map(|i| overlap_of(field, items, i))
        .collect();
    // Total overlap (each pair counted from both sides) of the best iteration so far.
    let (mut best_total, mut best_iteration) = (u32::MAX, 0);
    // Scratch buffers reused by every iteration.
    let (mut colliding, mut near): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for iteration in 0..max_iters {
        crate::execution::checkpoint();
        colliding.clear();
        let mut total = 0u32;
        for (i, &overlap) in totals.iter().enumerate() {
            if overlap > 0 {
                colliding.push(i);
                total += overlap;
            }
        }
        if colliding.is_empty() {
            return true;
        }
        if total < best_total {
            (best_total, best_iteration) = (total, iteration);
        } else if iteration - best_iteration > patience {
            return false;
        }
        let mut improved = false;
        for k in 0..colliding.len() {
            let i = colliding[(k + iteration) % colliding.len()];
            let old = items[i];
            if totals[i] != 0 && move_item::<FIT>(field, items, &weights, i, &mut near) {
                update_overlaps(field, items, i, old, &near, &mut totals);
                improved = true;
            }
        }
        if !improved {
            grow_weights(field, items, &colliding, &mut weights);
        }
    }
    totals.iter().all(|&d| d == 0)
}

/// Only pairs incident to the moved copy can change. `near` already
/// covers both positions, including any class change in the line search.
/// Keep both directions explicit, just as a full recount would.
pub(super) fn update_overlaps(
    field: &Field,
    items: &[PixelPlacement],
    i: usize,
    old: PixelPlacement,
    near: &[usize],
    totals: &mut [u32],
) {
    let new = items[i];
    totals[i] = 0;
    for &j in near {
        let p = items[j];
        let from = |a: PixelPlacement| field.depth.at(a.class, p.class, p.x - a.x, p.y - a.y);
        totals[j] = totals[j] - from(old) + from(new);
        totals[i] += field.depth.at(p.class, new.class, new.x - p.x, new.y - p.y);
    }
}

pub(super) fn overlap_of(field: &Field, items: &[PixelPlacement], i: usize) -> u32 {
    let at = items[i];
    field
        .near(items, at.x, at.y, 0, Some(i))
        .map(|j| {
            let o = items[j];
            field.depth.at(o.class, at.class, at.x - o.x, at.y - o.y)
        })
        .sum()
}

/// Coordinate descent step of copy `i`: the best position on the x line through it (every
/// class), then on the y line. True when the copy moved. `near` is a scratch buffer.
fn move_item<const FIT: bool>(
    field: &Field,
    items: &mut [PixelPlacement],
    weights: &Weights,
    i: usize,
    near: &mut Vec<usize>,
) -> bool {
    let start = items[i];
    let radius = if FIT { 18 } else { MOVE_RADIUS };
    near.clear();
    near.extend(field.near(items, start.x, start.y, 2 * radius, Some(i)));
    let near = near.as_slice();
    let mut best = (field.weighted::<FIT>(items, weights, i, near, start), start);
    for axis in 0..if FIT { 4 } else { 2 } {
        let at = if FIT { start } else { best.1 };
        let line = (-radius..=radius).flat_map(|d| {
            (0..field.depth.classes()).map(move |class| {
                let (dx, dy) = match axis {
                    0 => (d, 0),
                    1 => (0, d),
                    2 => (d, d),
                    _ => (d, -d),
                };
                PixelPlacement {
                    class,
                    x: at.x + dx,
                    y: at.y + dy,
                }
            })
        });
        consider::<FIT>(field, items, weights, i, near, line, &mut best);
    }
    items[i] = best.1;
    best.1 != start
}

/// Lowers `best` to the first strictly cheaper free position of `positions`.
fn consider<const FIT: bool>(
    field: &Field,
    items: &[PixelPlacement],
    weights: &Weights,
    i: usize,
    near: &[usize],
    positions: impl Iterator<Item = PixelPlacement>,
    best: &mut (f32, PixelPlacement),
) {
    for p in positions {
        if best.0 <= EPSILON {
            break;
        }
        if p == best.1 || !field.free[p.class].contains(p.x, p.y) {
            continue;
        }
        if let Some(cost) =
            field.weighted_below::<FIT>(items, weights, i, near, p, best.0 - EPSILON)
        {
            *best = (cost, p);
        }
    }
}

/// The penalty step: every overlapping pair grows by its depth over the
/// deepest depth.
fn grow_weights(
    field: &Field,
    items: &[PixelPlacement],
    colliding: &[usize],
    weights: &mut Weights,
) {
    let mut pairs = Vec::new();
    for &i in colliding {
        for j in field.near(items, items[i].x, items[i].y, 0, Some(i)) {
            if j < i {
                continue;
            }
            let (a, b) = (items[j], items[i]);
            let d = field.depth.at(a.class, b.class, b.x - a.x, b.y - a.y);
            if d > 0 {
                pairs.push((i, j, d));
            }
        }
    }
    let Some(deepest) = pairs.iter().map(|p| p.2).max() else {
        return;
    };
    for (i, j, d) in pairs {
        weights.grow(i, j, d as f32 / deepest as f32);
    }
}
