//! Reproject a coarse proposal onto independent per-angle predictions.
//! The seed is not evidence that a layout fits. Keep the count and anchor,
//! solve every pair again, then run the ordinary raster and vector checks.
use super::{Field, grow, penetration::DepthTable, separate};
use crate::{
    ObjectPrint, PackOptions, PlateRules, Point, PrintPlacement, Rect,
    kind_masks::{OriginGrid, plate_zones},
    layout::PixelPlacement,
    pack::{Checks, Member, TowerSpec, fixed_context, print_placements},
};

/// Keep the proposal's count, not its geometry. A seed that cannot be
/// fitted to the actual prints at this resolution is rejected in full.
pub fn refit_layout(
    prints: &[ObjectPrint],
    rules: &PlateRules,
    tower: Option<&TowerSpec>,
    options: &PackOptions,
    seed: &[PrintPlacement],
    anchor: Option<Point>,
) -> Result<Vec<PrintPlacement>, String> {
    crate::pack::check_run(prints, options, &[Member::Improve])?;
    crate::validation::check_print_placements(seed, prints.len())?;
    let bed = rules.printable_area;
    let r = options.resolution;
    if seed.is_empty()
        || seed.len() > 512
        || prints.len() != 2
        || !r.is_finite()
        || r < 0.05
        || (bed.max_x - bed.min_x).max(bed.max_y - bed.min_y) / r > 7200.
        || (options.max_objects > 0 && seed.len() > options.max_objects)
    {
        return Err("unsupported refit dimensions".into());
    }
    let grid = OriginGrid {
        origin: Point {
            x: bed.min_x,
            y: bed.min_y,
        },
        resolution: r,
    };
    let zones = plate_zones(rules, None)?;
    let fixed = match (tower, anchor) {
        (None, None) => None,
        (Some(t), Some(p))
            if (t.anchor_range.min_x..=t.anchor_range.max_x).contains(&p.x)
                && (t.anchor_range.min_y..=t.anchor_range.max_y).contains(&p.y) =>
        {
            Some(TowerSpec {
                source_anchor: p,
                anchor_range: Rect::new(p.x, p.y, p.x, p.y),
                ..t.clone()
            })
        }
        _ => return Err("invalid tower anchor for refit".into()),
    };
    let ctx = fixed_context(prints, rules, fixed.as_ref(), options, &zones, grid)?;
    let slot = anchor.map(|_| 0);
    let mut free: Vec<_> = (0..prints.len()).map(|i| ctx.free_map(i, slot)).collect();
    // Branch rounding may split a pair of opposed trees differently.
    // The edge has no neighbouring print to clip that drift. Reserve the
    // extremes of *both* opposed feet, without mirroring the pair checks.
    for (i, map) in free.iter_mut().enumerate() {
        let other = &prints[1 - i];
        if other.support_base.iter().all(Vec::is_empty) {
            continue;
        }
        let reach = Rect::of_points(other.support_base.iter().flatten());
        let inset = rules.print_edge_reserve_mm;
        map.intersect_bounds(
            ((inset + reach.max_x) / r).ceil() as i32,
            ((inset + reach.max_y) / r).ceil() as i32,
            ((bed.max_x - bed.min_x - inset + reach.min_x) / r).floor() as i32,
            ((bed.max_y - bed.min_y - inset + reach.min_y) / r).floor() as i32,
        );
    }
    let mut items = Vec::with_capacity(seed.len());
    for p in seed {
        let x = ((p.x_mm - grid.origin.x) / r).round();
        let y = ((p.y_mm - grid.origin.y) / r).round();
        if x.abs() > 16384. || y.abs() > 16384. {
            return Err("refit origin too far outside bed".into());
        }
        let (x, y) = (x as i32, y as i32);
        let map = &free[p.print];
        let (x, y) = if map.contains(x, y) {
            (x, y)
        } else {
            // The new angle-specific foot may reach further towards the edge.
            let radius = (2.5 / r).ceil() as i32;
            let (_, x, y) = (-radius..=radius)
                .flat_map(|i| (-radius..=radius).map(move |j| (i * i + j * j, x + i, y + j)))
                .filter(|&(_, a, b)| map.contains(a, b))
                .min()
                .ok_or("no nearby free origin")?;
            (x, y)
        };
        items.push(PixelPlacement {
            class: p.print,
            x,
            y,
        });
    }
    let depth = DepthTable::new(&ctx);
    let field = Field {
        depth: &depth,
        free: &free,
    };
    if !separate::refit(&field, &mut items) || !grow::is_legal(&ctx, &field, &items) {
        return Err("refit did not converge".into());
    }
    let candidate = ctx.candidate(Member::Improve, slot, vec![], &items);
    let (checked, _) = Checks::new(prints, rules, options, &ctx)?
        .choose(vec![candidate])
        .map_err(|_| "refit failed independent validation")?;
    Ok(print_placements(&checked, &grid))
}
