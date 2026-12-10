//! Cheap *ordering* of plate turns, not a way of placing a print. Enumerate dense lattices
//! once on the unturned class's own no-fit set. As the plate turn changes, rotate the short
//! basis vectors and count the best phase inside the new origin rectangle. No new trees,
//! no per-turn masks. The real pack has mixed classes, non-rigid supports, zones and a tower:
//! these counts are neither predictions to publish nor bounds to prune a real pack with.

use super::enumerate::enumerate;
use super::hnf::Hnf;
use super::residue::histogram;
use crate::geometry::{Point, Rect};
use crate::keepout::PlateRules;
use crate::kind_masks::{KindShapes, MaskRules};
use crate::object_print::ObjectPrint;
use crate::options::PackOptions;
use crate::pack::no_fit::no_fit;
use crate::span_raster::SpanRaster;

/// Sample not just the tightest contacts: a looser lattice may fit more near the bed edges.
const POOL: usize = 256;
const SAMPLE: usize = 48;

/// One geometric score per turn (degrees CCW from the supplied prints), in input order.
/// Classes compete individually. Only the full per-angle model can supply a printable layout.
pub fn estimate_turns(
    prints: &[ObjectPrint],
    rules: &PlateRules,
    options: &PackOptions,
    turns: &[f64],
) -> Vec<usize> {
    let bed = rules.printable_area;
    let (width, height) = (bed.max_x - bed.min_x, bed.max_y - bed.min_y);
    let mut scores = vec![0; turns.len()];
    let mask_rules = MaskRules {
        clearance_mm: options.clearance,
        foreign: options.foreign_gaps,
        body_rule: rules.body_rule,
        support_overlap_mm: options.support_overlap_mm,
    };
    for shapes in KindShapes::for_plate(prints, mask_rules) {
        let print = &shapes.print;
        let extent = shapes.extent_bounds();
        // Bound both the phase map and the no-fit enumeration, independently of mesh/bed size.
        let pixel = options
            .resolution
            .max(width.max(height) / 512.0)
            .max((extent.max_x - extent.min_x).max(extent.max_y - extent.min_y) / 96.0);
        let mask = shapes.rasterize(pixel);
        let all = enumerate(&no_fit(&mask, &mask), POOL);
        let bases: Vec<_> = all
            .iter()
            .step_by(all.len().div_ceil(SAMPLE).max(1))
            .map(Hnf::reduced)
            .collect();
        for (&deg, score) in turns.iter().zip(&mut scores) {
            crate::execution::checkpoint();
            let (sin, cos) = deg.to_radians().sin_cos();
            let turn = |p: &Point| Point {
                x: cos * p.x - sin * p.y,
                y: sin * p.x + cos * p.y,
            };
            let flat = [
                &print.silhouette,
                &print.landing,
                &print.brim,
                &print.support_base,
            ];
            let kinds = flat
                .into_iter()
                .chain(&print.body)
                .chain(&print.support)
                .chain(&print.interface);
            let material = bounds(kinds.flatten().flatten().map(turn));
            let parts = bounds(
                print
                    .part_hulls
                    .iter()
                    .chain(&print.silhouette)
                    .flatten()
                    .map(turn),
            );
            let span = |size: f64, lo: f64, hi: f64, part_lo: f64, part_hi: f64| {
                let left =
                    (rules.print_edge_reserve_mm - lo).max(rules.body_edge_band_mm - part_lo);
                let right = (size - rules.print_edge_reserve_mm - hi)
                    .min(size - rules.body_edge_band_mm - part_hi);
                ((right - left) / pixel).floor() as i32
            };
            let w = span(
                width,
                material.min_x,
                material.max_x,
                parts.min_x,
                parts.max_x,
            );
            let h = span(
                height,
                material.min_y,
                material.max_y,
                parts.min_y,
                parts.max_y,
            );
            if w < 0 || h < 0 || bases.is_empty() {
                continue;
            }
            // Every phase is tried, so the origin rectangle can start at zero.
            let free = SpanRaster::rect(0, 0, w, h);
            for &basis in &bases {
                let [u, v] = basis.map(|(x, y)| {
                    let p = turn(&Point {
                        x: f64::from(x),
                        y: f64::from(y),
                    });
                    (p.x.round() as i64, p.y.round() as i64)
                });
                if let Some(lattice) = Hnf::from_basis(u, v) {
                    let best = histogram(&free, &lattice).into_iter().max().unwrap_or(0);
                    *score = (*score).max(best as usize);
                }
            }
        }
    }
    scores
}

fn bounds(points: impl Iterator<Item = Point>) -> Rect {
    points.fold(
        Rect::new(
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |b, p| {
            Rect::new(
                b.min_x.min(p.x),
                b.min_y.min(p.y),
                b.max_x.max(p.x),
                b.max_y.max(p.y),
            )
        },
    )
}
