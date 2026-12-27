//! Score up to 64 neighbouring tower anchors with one lattice walk. Each
//! run of x in a row carries the anchors forbidding that origin. The sets
//! already include the plate clipping and the actual tower pixel phase.

use super::{PixelBox, TowerOrigins, Walker};

pub(in crate::pack::lattice) struct TowerBatches(Vec<Batch>);

struct Batch {
    bounds: Option<PixelBox>,
    valid: u64,
    // At a boundary, inclusive, the set of blocked anchors becomes mask.
    rows: Vec<Vec<(i32, u64)>>,
}

impl Batch {
    fn new(towers: &[TowerOrigins<'_>]) -> Self {
        let bounds = towers
            .iter()
            .filter_map(|t| t.bounds)
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
        let mut rows = Vec::new();
        if let Some((_, y0, _, y1)) = bounds {
            rows.resize_with((y1 - y0 + 1) as usize, Vec::new);
            for (i, tower) in towers.iter().enumerate() {
                let spans = &tower.set.spans;
                for (j, spans_row) in spans.rows.iter().enumerate() {
                    for &(x0, x1) in spans_row {
                        let row = &mut rows[(spans.min_y + j as i32 - y0) as usize];
                        row.push((x0, 1_u64 << i));
                        row.push((x1, 1_u64 << i));
                    }
                }
            }
            // Spans in an origin set are disjoint and half-open. At a
            // shared endpoint the last prefix includes every toggle there.
            for row in &mut rows {
                row.sort_unstable_by_key(|v| v.0);
                let mut mask = 0;
                for (_, change) in row {
                    mask ^= *change;
                    *change = mask;
                }
            }
        }
        Self {
            bounds,
            valid: u64::MAX >> (64 - towers.len()),
            rows,
        }
    }

    /// Minimum loss and first winning bit, or None when even the best
    /// anchor loses more than bound points.
    fn minimum(&self, lattice: &Walker, coset: usize, bound: u32) -> Option<(u32, usize)> {
        let Some(bounds) = self.bounds else {
            return Some((0, 0));
        };
        // One bit plane for each bit of 64 independent loss counters.
        // On the common zero-loss query, a single OR suffices.
        let mut planes = [0_u64; u32::BITS as usize];
        let mut used = 0;
        for (x, y) in lattice.points(coset, bounds) {
            let row = &self.rows[(y - bounds.1) as usize];
            let end = row.partition_point(|&(start, _)| start <= x);
            if end == 0 {
                continue;
            }
            let mut add = row[end - 1].1;
            if bound == 0 {
                planes[0] |= add;
                if planes[0] == self.valid {
                    return None;
                }
                used = 1;
            } else {
                let mut bit = 0;
                while add != 0 {
                    let carry = planes[bit] & add;
                    planes[bit] ^= add;
                    add = carry;
                    bit += 1;
                }
                used = used.max(bit);
            }
        }
        // Lexicographic minimum of the counters, most significant bit first.
        let mut tied = self.valid;
        let mut loss = 0;
        for bit in (0..used).rev() {
            let zeros = tied & !planes[bit];
            if zeros == 0 {
                loss |= 1 << bit;
            } else {
                tied = zeros;
            }
        }
        (loss <= bound).then_some((loss, tied.trailing_zeros() as usize))
    }
}

impl TowerBatches {
    pub(in crate::pack::lattice) fn new(towers: &[TowerOrigins<'_>]) -> Self {
        Self(towers.chunks(64).map(Batch::new).collect())
    }

    pub(super) fn smallest_loss(
        &self,
        lattice: &Walker,
        coset: usize,
        mut bound: u32,
    ) -> Option<(u32, Option<usize>)> {
        if self.0.is_empty() {
            return Some((0, None));
        }
        let mut best = None;
        for (i, batch) in self.0.iter().enumerate() {
            if let Some((loss, bit)) = batch.minimum(lattice, coset, bound) {
                best = Some((loss, Some(i * 64 + bit)));
                if loss == 0 {
                    break;
                }
                bound = loss - 1;
            }
        }
        best
    }
}
