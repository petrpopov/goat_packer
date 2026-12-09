//! Suppress repeated solids *before* tessellating them. Inputs are exact on the stage grid;
//! the second, ring-level filter still catches different solids that give the same slice.

use std::collections::{HashMap, HashSet, hash_map::Entry};

use super::{Fingerprint, PIECE_KEY};
use crate::polygon_ops::{IntPoint, Ring, Rings};

/// Everything a solid's slices depend on within one stage (plane heights and tolerances
/// are shared). The tube's mean radius is keyed by its unmodified `f64` bits.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(super) enum Solid {
    Root(IntPoint, i64),
    Tube(usize, IntPoint, IntPoint, u64),
    Ball(usize, IntPoint, i64),
    Foot(usize, IntPoint, i64),
}

pub(super) trait Collector {
    fn len(&self) -> usize;
    fn solid(&mut self, key: Solid, draw: impl FnOnce(&mut dyn FnMut(usize, Ring)));
}

/// A single graph needs every slice, including repeated rings.
impl Collector for Vec<Rings> {
    fn len(&self) -> usize {
        Vec::len(self)
    }

    fn solid(&mut self, _: Solid, draw: impl FnOnce(&mut dyn FnMut(usize, Ring))) {
        draw(&mut |layer, ring| self[layer].push(ring));
    }
}

/// Per-stage union inputs in original graph/node/piece order. Only layer zero also needs
/// the complete (ordered, non-deduplicated) list per graph, to grow its own flange.
#[derive(Default)]
pub(super) struct UnionPieces {
    pub slices: Vec<Rings>,
    seen: Vec<HashSet<u128>>,
    roots: HashMap<u128, usize>,
    // Same solid in a shorter graph may not draw as many layers.
    taken: HashMap<(usize, Solid), Option<usize>>,
    limit: usize,
    pub root_order: Vec<usize>,
}

impl UnionPieces {
    pub fn begin_graph(&mut self, layers: usize) {
        self.limit = layers;
        if layers > self.slices.len() {
            self.slices.resize_with(layers, Rings::new);
            self.seen.resize_with(layers, HashSet::new);
        }
        self.root_order.clear();
    }
}

impl Collector for UnionPieces {
    fn len(&self) -> usize {
        self.limit
    }

    fn solid(&mut self, key: Solid, draw: impl FnOnce(&mut dyn FnMut(usize, Ring))) {
        let root = self.taken.entry((self.limit, key)).or_insert_with(|| {
            let mut root = None;
            draw(&mut |layer, ring| {
                let hash = Fingerprint::new(PIECE_KEY).ring(&ring).finish();
                if layer == 0 {
                    let index = match self.roots.entry(hash) {
                        Entry::Occupied(entry) => *entry.get(),
                        Entry::Vacant(entry) => {
                            let i = self.slices[0].len();
                            self.slices[0].push(ring);
                            *entry.insert(i)
                        }
                    };
                    debug_assert!(root.is_none(), "one slice per solid per layer");
                    root = Some(index);
                } else if self.seen[layer].insert(hash) {
                    self.slices[layer].push(ring);
                }
            });
            root
        });
        if let Some(i) = *root {
            self.root_order.push(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solids_replay_in_root_order_and_a_taller_graph_gets_its_remaining_slices() {
        let a = IntPoint::new(0, 0);
        let b = IntPoint::new(10, 0);
        let tube = Solid::Tube(1, a, b, 5f64.to_bits());
        let rim = vec![a, b, IntPoint::new(10, 10)];
        let other = vec![a, b, IntPoint::new(5, 10)];
        let mut pieces = UnionPieces::default();
        let mut tube_calls = 0;
        for height in [1, 3, 3] {
            pieces.begin_graph(height);
            for i in 0..3 {
                if i == 1 {
                    pieces.solid(Solid::Root(b, 5), |emit| emit(0, other.clone()));
                } else {
                    pieces.solid(tube, |emit| {
                        tube_calls += 1;
                        for layer in 0..height {
                            emit(layer, rim.clone());
                        }
                    });
                }
            }
            // A different primitive (a plate foot) draws exactly the tube's root ring.
            pieces.solid(Solid::Foot(0, a, 5), |emit| emit(0, rim.clone()));
            assert_eq!(pieces.root_order, [0, 1, 0, 0]);
            assert_eq!(pieces.slices[0], [rim.clone(), other.clone()]);
        }
        assert_eq!(tube_calls, 2);
        assert_eq!(pieces.slices[1..], [vec![rim.clone()], vec![rim]]);
    }
}
