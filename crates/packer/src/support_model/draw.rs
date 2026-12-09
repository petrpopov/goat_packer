//! Stage B6: the branches as per-layer polygons (spec 03 §3). Layer l is sliced at the
//! middle of its own height, so a tube between the nodes of layers l − 1 and l shows as an
//! ellipse centred between them (minor semi-axis the mean radius, major that over the cosine
//! of the tilt); a node where branches meet is a ball; a root on the bed is a hemisphere
//! (Bambu, Snapmaker) or a flat cylinder (Orca). Every slice loses the object's own radius-0
//! collision area, and the layer's union is closed over notches narrower than a line.

mod collect;
mod raster;
mod shapes;

use collect::{Collector, Solid, UnionPieces};
use shapes::{CHORD_TOLERANCE_MM, disc, slice_cylinder};

use super::flavour::{PlateFoot, RootCap};
use super::memo::Fingerprint;
use super::node::Node;
use super::precision::Precision;
use super::stage_a::StageA;
use crate::polygon_ops::{
    FillRule, IntPoint, Join, Ring, Rings, difference, offset, resolve, simplify, union_many,
};

/// Notches narrower than a support line are filled (spec 03 §3.7 step 2).
const NOTCH_CLOSING_MM: f64 = 0.42;

/// Pixel of the raster union (`Precision::Fast`), mm: 0.01 was no closer in plate counts
/// and slower.
const RASTER_PIXEL_MM: f64 = 0.02;

/// Pixels the raster layer is grown by before its outline is simplified by one pixel, so the
/// simplified outline still covers every pixel of the closed union.
const RASTER_SAFETY_PX: f64 = 1.5;

/// A bend whose sine is above this (about 10°) gets a ball at its joint.
const SHARP_BEND_SINE: f64 = 0.17;

/// Simplification tolerance of the layer outline, mm (spec 03 §3.7 step 3).
const SIMPLIFY_MM: f64 = 0.03;

/// `finish_layer` through the stage's memo: graphs that differ in a few merges still draw
/// most layers from the very same pieces.
fn finish_shared(stage: &StageA, layer: usize, rings: Vec<Ring>) -> Rings {
    if rings.is_empty() {
        return Rings::new();
    }
    let key = Fingerprint::new(LAYER_KEY)
        .int(layer as i64)
        .rings(&rings)
        .finish();
    stage
        .memo
        .layers
        .get_or(key, || finish_layer(stage, layer, rings))
}

/// The memo kind of a finished layer.
const LAYER_KEY: u8 = 3;

/// The fingerprint kind of a piece (or piece list) `draw_union` has taken.
const PIECE_KEY: u8 = 7;

/// The tube slices of every layer, trimmed and closed, in the object frame.
pub fn draw(stage: &StageA, layers: &[Vec<Node>], centres: &[Vec<IntPoint>]) -> Vec<Rings> {
    let pieces = Pieces::new(stage, layers, centres);
    let mut slices: Vec<Vec<Ring>> = vec![Vec::new(); layers.len()];
    pieces.collect(&mut slices);
    slices
        .into_iter()
        .enumerate()
        .map(|(layer, rings)| finish_shared(stage, layer, rings))
        .collect()
}

/// The tube slices of several graphs drawn as ONE layer set: every graph's pieces, each
/// distinct ring once, finished per layer (in parallel over the layers). The distinct graphs
/// of an ensemble share most of their pieces (P1S under 02.09: 677 k nodes of 180 graphs,
/// 92 k distinct after smoothing), and the packer only reads their union: drawing each
/// graph and uniting the results did the same unions 180 times and then once more over
/// nearly coincident outlines. Trimming commutes with the union and the notch closing is
/// monotone, so the layers cover the union of the graphs drawn one by one up to the outline
/// simplification (it may close a notch between pieces of different graphs; that only adds
/// area). Layer 0 is also returned per graph (each distinct piece list once, finished):
/// the base grows from it through free space (`base::first_layer_base`), and a sliver the
/// union's simplification shaves off one graph's root can seed 2 mm of that graph's flange.
pub struct UnionDrawing {
    pub layers: Vec<Rings>,
    /// Layer 0 of every distinct root piece list, finished as `draw` finishes it.
    pub roots: Vec<Rings>,
}

pub fn draw_union(
    stage: &StageA,
    graphs: &[(&[Vec<Node>], &[Vec<IntPoint>])],
    precision: Precision,
) -> UnionDrawing {
    union_drawing(stage, graphs, precision, true)
}

/// The ensemble realization replaces layer zero by the flanges grown per graph, so does not
/// consume the combined closed layer there. It still needs every individual root list.
pub(super) fn draw_for_bands(
    stage: &StageA,
    graphs: &[(&[Vec<Node>], &[Vec<IntPoint>])],
    precision: Precision,
) -> UnionDrawing {
    union_drawing(stage, graphs, precision, false)
}

fn union_drawing(
    stage: &StageA,
    graphs: &[(&[Vec<Node>], &[Vec<IntPoint>])],
    precision: Precision,
    include_base: bool,
) -> UnionDrawing {
    use rayon::prelude::*;
    let mut collected = UnionPieces::default();
    let mut seen_roots = std::collections::HashSet::new();
    let mut root_lists = Vec::new();
    for &(layers, centres) in graphs {
        collected.begin_graph(layers.len());
        Pieces::new(stage, layers, centres).collect(&mut collected);
        let order = &collected.root_order;
        if !order.is_empty() && !seen_roots.contains(order) {
            seen_roots.insert(order.clone());
            root_lists.push(
                order
                    .iter()
                    .map(|&i| collected.slices[0][i].clone())
                    .collect(),
            );
        }
    }
    let mut slices = std::mem::take(&mut collected.slices);
    drop(collected);
    if !include_base && let Some(base) = slices.first_mut() {
        base.clear();
    }
    let layers = slices
        .into_par_iter()
        .enumerate()
        .map(|(layer, rings)| match precision {
            Precision::Precise => closed_layer(stage, layer, rings),
            Precision::Fast => raster_layer(stage, layer, rings),
        })
        .collect();
    let roots = root_lists
        .into_par_iter()
        .map(|rings| finish_shared(stage, 0, rings))
        .collect();
    UnionDrawing { layers, roots }
}

/// Everything the slices of one drawing need.
struct Pieces<'a> {
    stage: &'a StageA,
    layers: &'a [Vec<Node>],
    centres: &'a [Vec<IntPoint>],
    /// `child[l][i]`: the node of layer l − 1 below node i of layer l.
    child: Vec<Vec<Option<usize>>>,
    /// Slice height of every layer and the layer's print height, units.
    slice_z: Vec<f64>,
    top_z: Vec<f64>,
    tolerance: f64,
}

impl<'a> Pieces<'a> {
    fn new(stage: &'a StageA, layers: &'a [Vec<Node>], centres: &'a [Vec<IntPoint>]) -> Pieces<'a> {
        let grid = stage.derived.grid;
        let mut child: Vec<Vec<Option<usize>>> =
            layers.iter().map(|nodes| vec![None; nodes.len()]).collect();
        for layer in 0..layers.len().saturating_sub(1) {
            for (index, node) in layers[layer].iter().enumerate() {
                for &parent in &node.parents {
                    child[layer + 1][parent] = Some(index);
                }
            }
        }
        let top_z: Vec<f64> = stage
            .grid
            .layers
            .iter()
            .map(|layer| grid.scaled(layer.top))
            .collect();
        let slice_z = (0..top_z.len())
            .map(|layer| {
                let below = if layer == 0 { 0.0 } else { top_z[layer - 1] };
                0.5 * (below + top_z[layer])
            })
            .collect();
        Pieces {
            stage,
            layers,
            centres,
            child,
            slice_z,
            top_z,
            tolerance: grid.scaled(CHORD_TOLERANCE_MM),
        }
    }

    fn position(&self, layer: usize, index: usize) -> [f64; 2] {
        let point = self.centres[layer][index];
        [f64::from(point.x), f64::from(point.y)]
    }

    fn collect(&self, out: &mut impl Collector) {
        for (layer, nodes) in self.layers.iter().enumerate() {
            for (index, node) in nodes.iter().enumerate() {
                self.add_node(out, layer, index, node);
                if let Some(foot) = self.stage.flavour.plate_foot() {
                    self.add_plate_foot(out, foot, layer, index, node);
                }
            }
        }
    }

    fn add_node(&self, out: &mut impl Collector, layer: usize, index: usize, node: &Node) {
        let radius = node.real_radius(&self.stage.derived);
        let here = self.centres[layer][index];
        if layer == 0 {
            out.solid(Solid::Root(here, radius), |emit| {
                emit(
                    0,
                    self.root_disc(self.position(layer, index), radius as f64),
                );
            });
        }
        if let Some(below) = self.child[layer][index] {
            let other = self.centres[layer - 1][below];
            let other_radius = self.layers[layer - 1][below].real_radius(&self.stage.derived);
            let mean = 0.5 * (radius as f64 + other_radius as f64);
            let limit = out.len();
            out.solid(Solid::Tube(layer, here, other, mean.to_bits()), |emit| {
                self.add_tube(emit, limit, layer, self.position(layer, index), mean, below);
            });
        }
        // A ball where branches meet or a branch bends sharply closes the wedge gaps between
        // straight pieces (a gentle bend leaves none worth a polygon); a tip has no upper half
        // to draw, and its piece already ends at it.
        let bends =
            node.parents.len() == 1 && self.bend(layer, index, node.parents[0]) > SHARP_BEND_SINE;
        if node.parents.len() >= 2 || bends {
            let limit = out.len();
            out.solid(Solid::Ball(layer, here, radius), |emit| {
                self.add_ball(
                    emit,
                    limit,
                    layer,
                    self.position(layer, index),
                    radius as f64,
                );
            });
        }
    }

    /// Sine of the angle between the piece below the node and the piece above it (0 when the
    /// node has no piece on one side).
    fn bend(&self, layer: usize, index: usize, parent: usize) -> f64 {
        let Some(below) = self.child[layer][index] else {
            return 0.0;
        };
        let (a, b, c) = (
            self.position(layer - 1, below),
            self.position(layer, index),
            self.position(layer + 1, parent),
        );
        let (z0, z1, z2) = (
            self.top_z[layer - 1],
            self.top_z[layer],
            self.top_z[layer + 1],
        );
        let first = [b[0] - a[0], b[1] - a[1], z1 - z0];
        let second = [c[0] - b[0], c[1] - b[1], z2 - z1];
        let cross = [
            first[1] * second[2] - first[2] * second[1],
            first[2] * second[0] - first[0] * second[2],
            first[0] * second[1] - first[1] * second[0],
        ];
        let norm = |v: [f64; 3]| libm::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
        norm(cross) / (norm(first) * norm(second)).max(f64::MIN_POSITIVE)
    }

    /// The root's slice at the middle of layer 0 (spec 03 §3.3).
    fn root_disc(&self, at: [f64; 2], radius: f64) -> Ring {
        let reach = match self.stage.flavour.root_cap() {
            RootCap::FlatFoot => radius,
            RootCap::Hemisphere => {
                let drop = self.top_z[0] - self.slice_z[0];
                libm::sqrt((radius * radius - drop * drop).max(0.0))
            }
        };
        disc(at, reach, self.tolerance)
    }

    /// The straight piece between node `below` of layer l − 1 and the node at `here`, sliced
    /// at every layer whose plane it can reach (a tilted piece reaches r·sin φ above and below
    /// its ends).
    fn add_tube(
        &self,
        emit: &mut dyn FnMut(usize, Ring),
        limit: usize,
        layer: usize,
        here: [f64; 2],
        mean: f64,
        below: usize,
    ) {
        let other_at = self.position(layer - 1, below);
        let (z_from, z_to) = (self.top_z[layer - 1], self.top_z[layer]);
        let sideways = libm::hypot(here[0] - other_at[0], here[1] - other_at[1]);
        let tilt = sideways / libm::hypot(z_to - z_from, sideways);
        let (low, high) = (z_from - mean * tilt, z_to + mean * tilt);
        let first = self.slice_z.partition_point(|&z| z < low);
        let last = self.slice_z.partition_point(|&z| z <= high);
        for index in first..last.min(limit) {
            let piece = slice_cylinder(
                other_at,
                z_from,
                here,
                z_to,
                mean,
                self.slice_z[index],
                self.tolerance,
            );
            if let Some(ring) = piece {
                emit(index, ring);
            }
        }
    }

    /// The 02.09 foot flare (`Flavour::plate_foot`) under a tree that stands on the bed: one
    /// per piece of branch leaving the lowest node upward, each piece followed while its nodes
    /// have one parent (up to and including a node where branches meet). The flare is a disc
    /// per layer around the node centre, unioned with the tube, so it never narrows the tube.
    fn add_plate_foot(
        &self,
        out: &mut impl Collector,
        foot: PlateFoot,
        layer: usize,
        index: usize,
        node: &Node,
    ) {
        if self.child[layer][index].is_some() || node.parents.is_empty() || !node.to_bed {
            return;
        }
        let derived = &self.stage.derived;
        let grid = derived.grid;
        let root_radius = node.real_radius(derived) as f64;
        let cap = derived.foot_radius as f64;
        if root_radius <= 0.0 || root_radius >= cap {
            return;
        }
        let extra = grid.scaled(foot.extra_mm);
        let per_layer =
            libm::tan(foot.mean_slope_degrees.to_radians()) * derived.layer_height as f64;
        let widest = extra.min(cap - root_radius);
        let needed = libm::ceil(widest / per_layer) as usize;
        for &first in &node.parents {
            let path = self.piece_upward(layer, index, first);
            let top = needed.min(path.len() - 1);
            if top == 0 {
                continue;
            }
            let (top_layer, top_index) = path[top];
            let trunk = self.layers[top_layer][top_index].real_radius(derived) as f64;
            let height = (top_layer - layer) as f64;
            let at_bed = cap
                .min(trunk + extra)
                .min(libm::round(trunk + height * per_layer));
            if at_bed <= root_radius || at_bed <= trunk {
                continue;
            }
            for &(step_layer, step_index) in &path[..=top] {
                let t = (step_layer - layer) as f64 / height;
                let ease = 1.0 - (1.0 - t) * (1.0 - t);
                let radius = libm::round(at_bed + ease * (trunk - at_bed));
                if radius > 0.0 {
                    let centre = self.centres[step_layer][step_index];
                    out.solid(Solid::Foot(step_layer, centre, radius as i64), |emit| {
                        let at = self.position(step_layer, step_index);
                        emit(step_layer, disc(at, radius, (radius / 100.0).max(1.0)));
                    });
                }
            }
        }
    }

    /// The nodes from (`layer`, `index`) up through its parent `first` while every node has
    /// one parent; a node with more parents (or none) ends it and is included.
    fn piece_upward(&self, layer: usize, index: usize, first: usize) -> Vec<(usize, usize)> {
        let mut path = vec![(layer, index), (layer + 1, first)];
        let (mut at_layer, mut at_index) = (layer + 1, first);
        loop {
            let parents = &self.layers[at_layer][at_index].parents;
            if parents.len() != 1 {
                return path;
            }
            at_layer += 1;
            at_index = parents[0];
            path.push((at_layer, at_index));
        }
    }

    fn add_ball(
        &self,
        emit: &mut dyn FnMut(usize, Ring),
        limit: usize,
        layer: usize,
        at: [f64; 2],
        radius: f64,
    ) {
        let centre_z = self.top_z[layer];
        for index in 0..limit {
            let offset = (self.slice_z[index] - centre_z).abs();
            if offset < radius {
                let reach = libm::sqrt(radius * radius - offset * offset);
                emit(index, disc(at, reach, self.tolerance));
            }
        }
    }
}

fn finish_layer(stage: &StageA, layer: usize, rings: Vec<Ring>) -> Rings {
    simplify(
        &closed_layer(stage, layer, rings),
        stage.derived.grid.scaled(SIMPLIFY_MM),
        stage.flavour.strictly_simple(),
    )
}

/// The united pieces of a layer, trimmed by the object and closed over narrow notches: the
/// layer before the slicer's simplification. The union of many graphs stops here: S(τ) of
/// the union drops slivers narrower than 2τ that one graph's own outline still holds (up
/// to 0.7 mm long on a P1S layer), while the unsimplified union covers every graph's
/// simplified layer within 0.02 mm.
fn closed_layer(stage: &StageA, layer: usize, rings: Vec<Ring>) -> Rings {
    if rings.is_empty() {
        return Rings::new();
    }
    let grid = stage.derived.grid;
    let united = union_many(&rings);
    let collision = stage.clearance.collision(0, layer, true);
    let trimmed = difference(&united, &collision);
    let half = 0.5 * grid.scaled(NOTCH_CLOSING_MM);
    let round = Join::Round(grid.scaled(shapes::CHORD_TOLERANCE_MM));
    let closed = offset(&offset(&trimmed, half, round), -half, round);
    difference(
        &resolve(&[trimmed, closed].concat(), FillRule::NonZero),
        &collision,
    )
}

/// `closed_layer` on a raster (`Precision::Fast`): the pieces' pixel cover, closed over the
/// same notches, grown by `RASTER_SAFETY_PX` and simplified within a pixel, then trimmed by
/// the object. A superset of `closed_layer`: the cover and every step after it only add, and
/// closing the untrimmed union covers the closing of the trimmed one.
fn raster_layer(stage: &StageA, layer: usize, rings: Vec<Ring>) -> Rings {
    if rings.is_empty() {
        return Rings::new();
    }
    let grid = stage.derived.grid;
    let pixel = grid.scaled(RASTER_PIXEL_MM).round() as i64;
    let radius = 0.5 * grid.scaled(NOTCH_CLOSING_MM) / pixel as f64;
    let outline = raster::cover(&rings, pixel)
        .closed(radius)
        .dilated(RASTER_SAFETY_PX)
        .outline(pixel);
    let simplified = simplify(&outline, pixel as f64, stage.flavour.strictly_simple());
    difference(&simplified, &stage.clearance.collision(0, layer, true))
}
