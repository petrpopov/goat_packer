//! Stage B5: organic smoothing (spec 03 §2). Every node is a sphere that is pushed away from
//! the object's radius-0 collision boundary where it digs in, and pulled toward the mean of
//! its neighbours' previous positions (half toward the parents, half toward the child);
//! Orca builds also keep each link within about one slow step. The update reads only the
//! previous iteration's positions, so the result does not depend on evaluation order.
//!
//! Constants (spec 03 §2.4): extra gap 0.1 mm, push cap 0.5 mm applied squared, smoothing
//! cap 0.2 mm at factor ½, stop when no sphere digs in deeper than 1e-4 mm or after 100
//! iterations.

mod contact;
pub(crate) mod obstacle;
mod spheres;

use std::sync::Arc;

use contact::Window;
use obstacle::SegmentGrid;
use spheres::{Sphere, Spheres};

use super::node::Node;
use super::stage_a::StageA;
use crate::polygon_ops::IntPoint;

const EXTRA_GAP_MM: f64 = 0.1;
const PUSH_CAP_MM: f64 = 0.5;
const SMOOTHING_CAP_MM: f64 = 0.2;
const SMOOTHING_FACTOR: f64 = 0.5;
const ENOUGH_MM: f64 = 1e-4;
const MAX_ITERATIONS: usize = 100;
const CELL_MM: f64 = 2.0;
/// Refill distance of the broad phase, not a change to the collision radius.
const WINDOW_PAD_MM: f64 = 0.5;

/// Smoothed centres per layer and node (same indexing as the graph) and the iterations run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Smoothed {
    pub centres: Vec<Vec<IntPoint>>,
    pub iterations: usize,
}

/// Runs the pass over the placed `layers`.
///
/// Spheres move only with their own tree (an update reads the sphere, its parents and its
/// child), so every tree is smoothed alone and the result is kept in the stage's memo: the
/// distinct graphs of an ensemble share most of their trees (P1S under 02.09: 10 044 trees
/// in 353 graphs, 1 479 distinct). Only the stop is common to the graph (no sphere of any
/// tree digs in deeper than `enough`); the trees record their depth per iteration, and a
/// graph that would stop before the last iteration is smoothed whole as before. Same bits
/// either way: a tree alone runs the very arithmetic it runs in its graph.
pub fn smooth(stage: &StageA, layers: &[Vec<Node>]) -> Smoothed {
    let mut spheres = Spheres::new(stage, layers);
    let mut obstacles: Vec<Option<Arc<SegmentGrid>>> = vec![None; stage.grid.len()];
    for sphere in &spheres.list {
        for layer in sphere.span.0..=sphere.span.1 {
            if obstacles[layer].is_none() {
                obstacles[layer] = Some(obstacle(stage, layer));
            }
        }
    }
    let rule = Rule::new(stage);
    let trees = spheres.trees();
    let runs: Vec<Arc<TreeRun>> = trees
        .iter()
        .map(|tree| {
            let (key, alone) = spheres.alone(tree);
            stage.memo.trees.get_or(key, || {
                let mut alone = alone;
                let depths = iterate(&rule, &mut alone, &obstacles, false).1;
                let positions = alone.iter().map(|sphere| sphere.position).collect();
                Arc::new(TreeRun { depths, positions })
            })
        })
        .collect();
    let stops_early = (0..MAX_ITERATIONS - 1)
        .any(|iteration| runs.iter().all(|run| run.depths[iteration] <= rule.enough));
    let iterations = if stops_early {
        iterate(&rule, &mut spheres.list, &obstacles, true).0
    } else {
        for (tree, run) in trees.iter().zip(&runs) {
            for (&id, &position) in tree.iter().zip(&run.positions) {
                spheres.list[id].position = position;
            }
        }
        MAX_ITERATIONS
    };
    let centres = layers
        .iter()
        .enumerate()
        .map(|(layer, nodes)| {
            (0..nodes.len())
                .map(|index| {
                    let sphere = &spheres.list[spheres.offsets[layer] + index];
                    IntPoint::new(
                        libm::round(sphere.position[0]) as i32,
                        libm::round(sphere.position[1]) as i32,
                    )
                })
                .collect()
        })
        .collect();
    Smoothed {
        centres,
        iterations,
    }
}

/// One tree smoothed alone for every iteration: its deepest dig-in per iteration and its
/// final positions (in the order of `Spheres::alone`).
pub struct TreeRun {
    depths: Vec<f64>,
    positions: Vec<[f64; 2]>,
}

/// Runs the update on `list` (whole trees) up to `MAX_ITERATIONS` times; with `stop` it ends
/// after the first iteration where nothing dug in deeper than `enough`. The iterations run
/// and the deepest dig-in of each.
fn iterate(
    rule: &Rule,
    list: &mut [Sphere],
    obstacles: &[Option<Arc<SegmentGrid>>],
    stop: bool,
) -> (usize, Vec<f64>) {
    let mut depths = Vec::with_capacity(MAX_ITERATIONS);
    let mut windows: Vec<Window> = (0..list.len()).map(|_| Window::default()).collect();
    for _ in 0..MAX_ITERATIONS {
        let previous: Vec<[f64; 2]> = list.iter().map(|s| s.position).collect();
        let mut deepest: f64 = 0.0;
        for id in 0..list.len() {
            let sphere = &list[id];
            if sphere.locked {
                continue;
            }
            let (next, depth) = rule.update(
                sphere,
                previous[id],
                list,
                &previous,
                obstacles,
                &mut windows[id],
            );
            deepest = deepest.max(depth);
            list[id].position = next;
        }
        depths.push(deepest);
        if stop && deepest <= rule.enough {
            break;
        }
    }
    (depths.len(), depths)
}

/// The nearest-boundary grid of a layer's radius-0 collision area, built once per stage: every
/// member's smoothing asks for the same layers.
fn obstacle(stage: &StageA, layer: usize) -> Arc<SegmentGrid> {
    stage.memo.obstacles.get_or(layer as u128, || {
        let rings = stage.clearance.collision(0, layer, true);
        Arc::new(SegmentGrid::new(&rings, stage.derived.grid.scaled(CELL_MM)))
    })
}

/// The update rule's constants on the flavour grid.
struct Rule {
    layer: f64,
    extra_gap: f64,
    push_cap: f64,
    smoothing_cap: f64,
    enough: f64,
    slow_step: f64,
    anchored: bool,
    mm: f64,
}

impl Rule {
    fn new(stage: &StageA) -> Rule {
        let grid = stage.derived.grid;
        Rule {
            layer: stage.derived.layer_height as f64,
            extra_gap: grid.scaled(EXTRA_GAP_MM),
            push_cap: grid.scaled(PUSH_CAP_MM),
            smoothing_cap: grid.scaled(SMOOTHING_CAP_MM),
            enough: grid.scaled(ENOUGH_MM),
            slow_step: stage.derived.move_slow as f64,
            anchored: stage.flavour.smoothing_anchored(),
            mm: grid.scaled(1.0),
        }
    }

    /// The sphere's next position and how deep it dug in at its previous one.
    fn update(
        &self,
        sphere: &Sphere,
        at: [f64; 2],
        all: &[Sphere],
        previous: &[[f64; 2]],
        obstacles: &[Option<Arc<SegmentGrid>>],
        window: &mut Window,
    ) -> ([f64; 2], f64) {
        let (depth, away) = self.collision(sphere, at, obstacles, window);
        let mut pushed = at;
        if depth > 0.0 {
            let reach = (depth + self.extra_gap).min(self.push_cap);
            // The push is the square of the clamped value, in mm (spec 03 §2.4).
            let step = reach / self.mm * reach;
            pushed = [at[0] + away[0] * step, at[1] + away[1] * step];
        }
        if self.anchored {
            pushed = self.anchor_limit(sphere, all, previous, pushed, at);
        }
        let target = self.target(sphere, previous);
        let pull = limit_length(
            [
                SMOOTHING_FACTOR * (target[0] - pushed[0]),
                SMOOTHING_FACTOR * (target[1] - pushed[1]),
            ],
            self.smoothing_cap,
        );
        let mut next = [pushed[0] + pull[0], pushed[1] + pull[1]];
        if self.anchored {
            next = self.anchor_limit(sphere, all, previous, next, at);
        }
        (next, depth)
    }

    /// Deepest dig-in over the tested layers and the unit direction away from the boundary.
    fn collision(
        &self,
        sphere: &Sphere,
        at: [f64; 2],
        obstacles: &[Option<Arc<SegmentGrid>>],
        window: &mut Window,
    ) -> (f64, [f64; 2]) {
        let mut best = (0.0, [0.0, 0.0]);
        for &(layer, rho) in
            window.layers(sphere, at, WINDOW_PAD_MM * self.mm, self.layer, obstacles)
        {
            let grid = obstacles[layer].as_ref().expect("layer in the window");
            let Some((point, distance)) = grid.nearest(at, rho) else {
                continue;
            };
            let depth = rho - distance;
            if depth > best.0 {
                let away = if distance > 0.0 {
                    [(at[0] - point[0]) / distance, (at[1] - point[1]) / distance]
                } else {
                    [0.0, 0.0]
                };
                best = (depth, away);
            }
        }
        best
    }

    /// Mean of the parents (no child), or half parents and half child.
    fn target(&self, sphere: &Sphere, previous: &[[f64; 2]]) -> [f64; 2] {
        let count = sphere.parents.len().max(1) as f64;
        let mean = sphere.parents.iter().fold([0.0, 0.0], |sum, &p| {
            [sum[0] + previous[p][0], sum[1] + previous[p][1]]
        });
        let mean = [mean[0] / count, mean[1] / count];
        match sphere.child {
            Some(child) => [
                0.5 * mean[0] + 0.5 * previous[child][0],
                0.5 * mean[1] + 0.5 * previous[child][1],
            ],
            None => mean,
        }
    }

    /// Orca builds: a candidate may not leave the disc around a linked sphere's previous
    /// position whose radius is the larger of the allowed distance and the current one.
    fn anchor_limit(
        &self,
        sphere: &Sphere,
        all: &[Sphere],
        previous: &[[f64; 2]],
        mut candidate: [f64; 2],
        current: [f64; 2],
    ) -> [f64; 2] {
        if let Some(child) = sphere.child {
            let allowed = (all[child].radius - sphere.radius).max(0.0) + self.slow_step;
            candidate = project(candidate, previous[child], allowed, current);
        }
        for &parent in &sphere.parents {
            let allowed = (sphere.radius - all[parent].radius).max(0.0) + self.slow_step;
            candidate = project(candidate, previous[parent], allowed, current);
        }
        candidate
    }
}

fn limit_length(vector: [f64; 2], cap: f64) -> [f64; 2] {
    let length = libm::hypot(vector[0], vector[1]);
    if length > cap {
        [vector[0] / length * cap, vector[1] / length * cap]
    } else {
        vector
    }
}

fn project(candidate: [f64; 2], anchor: [f64; 2], allowed: f64, current: [f64; 2]) -> [f64; 2] {
    let reach = allowed.max(libm::hypot(current[0] - anchor[0], current[1] - anchor[1]));
    let offset = [candidate[0] - anchor[0], candidate[1] - anchor[1]];
    let length = libm::hypot(offset[0], offset[1]);
    if length > reach {
        [
            anchor[0] + offset[0] / length * reach,
            anchor[1] + offset[1] / length * reach,
        ]
    } else {
        candidate
    }
}
