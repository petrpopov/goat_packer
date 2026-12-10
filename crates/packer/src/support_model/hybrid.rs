//! Bambu Tree Hybrid: a packing envelope, not an Organic realization. Broad contact patches
//! can print as scaffolds; smaller ones can become trees. Keep the **whole** overhang, then
//! sweep possible trunk positions towards the bed. The sweep reserves straight columns, room
//! to converge towards other contacts and room to deflect around the object's cross sections.
//! It estimates occupancy, not toolpaths. Calibration and limits: `docs/tree-hybrid.md`.

use std::ops::Range;

use super::{StageA, bands::exterior_loops, settings::SupportSettings};
use crate::mesh_section::convex_hull;
use crate::object_print::{Margins, Realization, layer_bands};
use crate::polygon_ops::{
    FillRule, Grid, Join, Rings, intersection, offset, resolve, union, union_all,
};

/// Method name recorded in each rotation class's report and saved state.
pub const METHOD: &str = "tree_hybrid_envelope";

/// Default errors of the Hybrid envelope, independent of the Organic ensemble's errors.
pub const MARGINS: Margins = Margins {
    first_layer_mm: 2.0,
    band_mm: 3.0,
};

/// Bambu Hybrid's automatic foot width is limited to 1..10 mm. With no speed in the
/// project, reserve the upper limit instead of guessing the system preset's speed.
const AUTO_FOOT_CAP_MM: f64 = 10.0;

/// Estimate the automatic foot separately for each trunk family. A round section of radius
/// r has second moment πr⁴/4; its overturning load thus scales as speed × height² / r³.
/// Unlike Organic this is *not* a fixed 2 mm. Since a group may contain younger branches,
/// take the peak of h²/(radius + taper·h)³ on [0, height]. Non-circular or clipped sections
/// can differ: the base margin is calibrated on the resulting whole footprint.
fn foot_width(settings: &SupportSettings, height: f64, radius: f64, taper: f64) -> f64 {
    if settings.first_layer_expansion >= 0.0 {
        return settings.first_layer_expansion;
    }
    let Some(speed) = settings
        .hybrid_speed_mm_s
        .filter(|v| v.is_finite() && *v > 0.0)
    else {
        return AUTO_FOOT_CAP_MM;
    };
    let h = if taper > 0.0 {
        height.min(2.0 * radius / taper)
    } else {
        height
    };
    let r = radius + h * taper;
    let width = speed * h * h / (240.0 * std::f64::consts::PI * r * r * r);
    width.clamp(1.0, AUTO_FOOT_CAP_MM)
}

/// Keep work per slab bounded even on a tall model with contacts at every height. Contacts
/// entering one height bucket share its *oldest* age (wider trunk); they never enter early.
const MAX_HEIGHT_GROUPS: usize = 16;
const ARC_TOLERANCE_MM: f64 = 0.02;

struct Front {
    bucket: usize,
    top_mm: f64,
    axes: Rings,
}

/// Group consecutive layers only if they feed exactly the same absolute bands. In particular
/// a boundary-crossing layer feeds both, and layer zero always has its own slab for the brim.
fn slabs(stage: &StageA) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut previous = None;
    for (i, l) in stage.grid.layers.iter().enumerate() {
        let bands = layer_bands(l.bottom, l.top);
        if i != 1 && previous.as_ref() == Some(&bands) {
            ranges.last_mut().unwrap().end = i + 1;
        } else {
            ranges.push(i..i + 1);
        }
        previous = Some(bands);
    }
    ranges
}

fn hull(grid: Grid, rings: &Rings) -> Rings {
    let points = grid.loops(rings).into_iter().flatten().collect::<Vec<_>>();
    convex_hull(&points)
        .map(|p| grid.ring(&p))
        .into_iter()
        .collect()
}

fn grow(grid: Grid, rings: &Rings, mm: f64) -> Rings {
    offset(
        rings,
        grid.scaled(mm),
        Join::Round(grid.scaled(ARC_TOLERANCE_MM)),
    )
}

/// Contacts of this slab, or those whose interface stack reaches it (`extra` layers below
/// the contact). The shared stage accounts for painted/volume enforcement and blockers.
fn contacts(stage: &StageA, layers: &Range<usize>, extra: usize) -> Rings {
    let raw = &stage.overhangs.handoff;
    let bound = |i: usize| i.saturating_add(stage.derived.z_delta).min(raw.len());
    union_all(&raw[bound(layers.start)..bound(layers.end.saturating_add(extra))])
}

pub(super) fn realization(stage: &StageA, settings: &SupportSettings) -> Realization {
    let d = &stage.derived;
    let grid = d.grid;
    let layers = &stage.grid.layers;
    let Some(last) = layers.last() else {
        return Realization::default();
    };
    let bands = *layer_bands(last.bottom, last.top).end() + 1;
    let mut trunks = vec![Rings::new(); bands];
    let mut roofs = vec![Rings::new(); bands];
    let mut base = Rings::new();
    let mut fronts = Vec::<Front>::new();
    let mut attraction = Rings::new();
    let slabs = slabs(stage);
    let bucket_size = slabs.len().div_ceil(MAX_HEIGHT_GROUPS);
    let radius = grid.mm(d.branch_radius.max(d.tip_radius) as f64);
    let half_line = grid.mm(d.line_width as f64) * 0.5;
    let contact_rim =
        settings.support_expansion.max(0.0) + grid.mm(d.tip_radius as f64) + half_line;
    let travel = libm::tan(d.branch_angle);
    let taper = d.radius_growth / d.layer_height as f64;

    for (index, slab) in slabs.iter().enumerate().rev() {
        let bottom = layers[slab.start].bottom;
        let top = layers[slab.end - 1].top;
        let seeds = contacts(stage, slab, 0);
        if !seeds.is_empty() {
            let axes = grow(grid, &seeds, contact_rim);
            attraction = hull(grid, &union(&attraction, &axes));
            let bucket = index / bucket_size;
            if let Some(f) = fronts.last_mut().filter(|f| f.bucket == bucket) {
                f.axes = union(&f.axes, &axes);
            } else {
                fronts.push(Front {
                    bucket,
                    top_mm: top,
                    axes,
                });
            }
        }
        if fronts.is_empty() {
            continue;
        }
        let body = hull(grid, &stage.sections.area[slab.clone()].concat());
        let is_base = slab.start == 0;
        let gap = if is_base {
            settings.first_layer_gap.max(settings.xy_distance)
        } else {
            settings.xy_distance
        };
        let mut pieces = Rings::new();
        let mut widest_foot: f64 = 0.0;
        for f in &mut fronts {
            let r = radius + (f.top_mm - bottom) * taper;
            // No sideways search in empty space just because a branch *could* tilt: Hybrid
            // leans towards other tips or away from an obstruction. Keep earlier detours too.
            let domain = union(&attraction, &grow(grid, &body, gap + r));
            let reach = grow(grid, &f.axes, (top - bottom) * travel);
            f.axes = union(&f.axes, &intersection(&reach, &domain));
            let section = grow(grid, &f.axes, r + half_line);
            if is_base {
                let width = foot_width(settings, f.top_mm, radius, taper);
                base.extend(grow(grid, &section, width));
                widest_foot = widest_foot.max(width);
            }
            pieces.extend(section);
        }
        // A flat Hybrid roof is a sheet, not a few Organic tip lines. Include the contact
        // layer and the interface under it, even where individual trunks would be narrower.
        let roof = if d.roof_layers > 0 {
            grow(grid, &contacts(stage, slab, d.roof_layers), contact_rim)
        } else {
            Rings::new()
        };
        pieces.extend_from_slice(&roof);
        let material = resolve(&pieces, FillRule::NonZero);
        if is_base {
            // Also cover a flat scaffold that terminates on the plate. The flange never
            // feeds the upper support/body rule, even when layer one is in the same band.
            base.extend(grow(grid, &roof, widest_foot));
        }
        for band in layer_bands(bottom, top) {
            if !is_base {
                trunks[band].extend_from_slice(&material);
            }
            roofs[band].extend_from_slice(&roof);
        }
    }
    let mut out = Realization {
        base: exterior_loops(stage, &base),
        ..Realization::default()
    };
    for (band, (trunk, roof)) in trunks.iter().zip(&roofs).enumerate() {
        let upper = exterior_loops(stage, trunk);
        out.support
            .push(if layer_bands(0.0, layers[0].top).contains(&band) {
                exterior_loops(stage, &union(trunk, &base))
            } else {
                upper.clone()
            });
        out.above_base.push(upper);
        out.interface.push(exterior_loops(stage, roof));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support_model::settings::ProjectConfig;

    #[test]
    fn automatic_feet_depend_on_speed_height_and_thickness_but_never_exceed_the_cap() {
        let mut settings = SupportSettings::from_config(&ProjectConfig::from_json(
            r#"{"nozzle_diameter":"0.4","layer_height":"0.2","enable_support":"1","support_style":"tree_hybrid","support_speed":["120","80"]}"#
        ).unwrap()).unwrap();
        let normal = foot_width(&settings, 20., 1., 0.1);
        assert!(normal > 1.0 && normal < AUTO_FOOT_CAP_MM);
        assert!(foot_width(&settings, 10., 1., 0.1) < normal);
        assert!(foot_width(&settings, 20., 2., 0.1) < normal);
        assert!(foot_width(&settings, 50., 1., 0.1) >= normal);
        settings.hybrid_speed_mm_s = Some(180.);
        assert!(foot_width(&settings, 20., 1., 0.1) > normal);
        assert_eq!(foot_width(&settings, 100., 1., 0.), AUTO_FOOT_CAP_MM);
        settings.hybrid_speed_mm_s = None;
        assert_eq!(foot_width(&settings, 4., 1., 0.), AUTO_FOOT_CAP_MM);
        settings.first_layer_expansion = 12.;
        assert_eq!(
            foot_width(&settings, 4., 1., 0.),
            12.,
            "do not cap an explicit width"
        );
    }
}
