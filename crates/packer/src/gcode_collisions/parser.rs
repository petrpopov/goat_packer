//! The material view of a sliced plate: every object's printed lines layer by layer, their
//! extents, the first layer, and support lines that touch a foreign body. The G-code itself is
//! walked by `reader`; this module only decides what the lines mean.

use std::collections::BTreeMap;

use super::reader::{Extrusion, ExtrusionSink, Role, read};
use super::touching::{
    FIRST_LAYER_BASE_OVERLAP_MM, GAP_STATISTIC_REACH_MM, Line, TOUCH_EPSILON_MM, layer_collisions,
};
use super::types::{ObjectFirstLayer, Strip, SupportCollision};
use crate::geometry::Rect;

/// What reading one plate found, per labelled object.
#[derive(Default)]
pub(super) struct Parser {
    pub(super) labels: Vec<String>,
    /// Layers seen.
    pub(super) layer: usize,
    lines: Vec<Line>,
    pub(super) first_layer: Vec<ObjectFirstLayer>,
    pub(super) collisions: BTreeMap<(usize, usize), SupportCollision>,
    /// Touching pairs by object index until the labels are known: first layer, last layer,
    /// layers, smallest gap.
    touching: BTreeMap<(usize, usize), (usize, usize, usize, f64)>,
    first_strips: Vec<Vec<Strip>>,
    pub(super) labelled_lines: usize,
    /// Smallest support-to-foreign-body gap above the first layer among pairs closer than
    /// `GAP_STATISTIC_REACH_MM`.
    pub(super) min_support_gap_mm: Option<f64>,
    pub(super) extents: Vec<Option<Rect>>,
}

/// A support line or a first-layer wall used to reconstruct one object.
pub(crate) struct KeptLine {
    /// 1-based layer; 1 is the printed first layer.
    pub(crate) layer: usize,
    pub(crate) z: f64,
    /// The previous layer's height: the layer occupies `(z_bottom, z]`.
    pub(crate) z_bottom: f64,
    pub(crate) strip: Strip,
    pub(crate) interface: bool,
}

// Both the contact checker and the measurement reader ignore machine
// start G-code and travel-smeared un-retractions, not real printed lines.
fn printed_object(extrusion: &Extrusion) -> Option<usize> {
    extrusion
        .object
        .filter(|_| extrusion.layer > 0 && !extrusion.is_smear())
}

impl ExtrusionSink for Parser {
    fn extrusion(&mut self, extrusion: &Extrusion) {
        let Some(object) = printed_object(extrusion) else {
            return;
        };
        self.grow_to(object);
        let extent = extrusion.extent.grown(extrusion.width * 0.5);
        let known = &mut self.extents[object];
        *known = Some(known.map_or(extent, |seen| seen.union(extent)));
        for pair in extrusion.path.windows(2) {
            self.ink(object, extrusion, pair[0], pair[1]);
        }
    }

    fn layer_done(&mut self, layer: usize) {
        self.layer = self.layer.max(layer);
        let lines = std::mem::take(&mut self.lines);
        if layer == 0 || lines.is_empty() {
            return;
        }
        for (support_object, body_object, gap) in layer_collisions(&lines, GAP_STATISTIC_REACH_MM) {
            if layer > 1 {
                let seen = self.min_support_gap_mm.unwrap_or(f64::INFINITY);
                self.min_support_gap_mm = Some(seen.min(gap));
            }
            // The wider search only feeds the statistic; failures stay contact-only.
            if gap >= TOUCH_EPSILON_MM {
                continue;
            }
            if layer == 1 && gap >= -FIRST_LAYER_BASE_OVERLAP_MM {
                continue;
            }
            self.touching
                .entry((support_object, body_object))
                .and_modify(|seen| {
                    seen.1 = layer;
                    seen.2 += 1;
                    seen.3 = seen.3.min(gap);
                })
                .or_insert((layer, layer, 1, gap));
        }
    }
}

impl Parser {
    fn grow_to(&mut self, object: usize) {
        if self.extents.len() <= object {
            self.extents.resize(object + 1, None);
            self.first_strips.resize_with(object + 1, Vec::new);
        }
    }

    fn ink(&mut self, object: usize, extrusion: &Extrusion, from: (f64, f64), to: (f64, f64)) {
        let support = extrusion.role.is_support();
        self.labelled_lines += 1;
        if extrusion.layer == 1 {
            self.first_strips[object].push(Strip {
                from,
                to,
                width: extrusion.width,
                support,
            });
        }
        self.lines.push(Line {
            object,
            from,
            to,
            width: extrusion.width,
            support,
        });
    }

    /// Names everything by label once the whole plate is read.
    fn finish(&mut self, labels: Vec<String>) {
        if !labels.is_empty() {
            self.grow_to(labels.len() - 1);
        }
        let strips = std::mem::take(&mut self.first_strips);
        self.first_layer = labels
            .iter()
            .zip(strips)
            .map(|(label, strips)| ObjectFirstLayer {
                label: label.clone(),
                strips,
            })
            .collect();
        self.collisions = std::mem::take(&mut self.touching)
            .into_iter()
            .map(|((support, body), (first, last, layers, gap))| {
                let collision = SupportCollision {
                    support_object: labels[support].clone(),
                    body_object: labels[body].clone(),
                    first_layer: first,
                    last_layer: last,
                    layers,
                    min_gap_mm: gap,
                };
                ((support, body), collision)
            })
            .collect();
        self.labels = labels;
    }
}

pub(super) fn extents_of(parser: &Parser) -> Vec<(String, Rect)> {
    parser
        .labels
        .iter()
        .zip(&parser.extents)
        .filter_map(|(label, extent)| Some((label.clone(), (*extent)?)))
        .collect()
}

pub(super) fn parse(gcode: &[u8]) -> Parser {
    let mut parser = Parser::default();
    let labels = read(gcode, &mut parser);
    parser.finish(labels);
    parser
}

/// The footprint reader needs the first-layer landing and every support
/// line, but not the upper walls. Bucket once in print order instead of
/// storing every move and rescanning the entire plate for each copy.
/// The full contact and extent checks above still receive every layer.
#[derive(Default)]
struct Footprints(Vec<Vec<KeptLine>>);

impl ExtrusionSink for Footprints {
    fn extrusion(&mut self, extrusion: &Extrusion) {
        let support = extrusion.role.is_support();
        if !support && extrusion.layer != 1 {
            return;
        }
        let Some(object) = printed_object(extrusion) else {
            return;
        };
        if object >= self.0.len() {
            self.0.resize_with(object + 1, Vec::new);
        }
        self.0[object].extend(extrusion.path.windows(2).map(|p| KeptLine {
            layer: extrusion.layer,
            z: extrusion.z,
            z_bottom: extrusion.z_bottom,
            strip: Strip {
                from: p[0],
                to: p[1],
                width: extrusion.width,
                support,
            },
            interface: extrusion.role == Role::SupportInterface,
        }));
    }
}

pub(crate) fn object_lines(gcode: &[u8]) -> (Vec<String>, Vec<Vec<KeptLine>>) {
    let mut footprints = Footprints::default();
    let labels = read(gcode, &mut footprints);
    footprints.0.resize_with(labels.len(), Vec::new);
    (labels, footprints.0)
}
