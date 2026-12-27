//! Where one more copy could be squeezed in. Sum the depth stencils into the
//! sampled plate instead of finding neighbours at every origin. We need only
//! a few minima, not a bucket entry for every pixel of every class.

use super::separate::Field;
use super::windows::Window;
use crate::layout::PixelPlacement;

/// Two tries start at least this far apart (max norm, pixels).
const SPREAD: usize = 12;
/// Origins above this cost never start a try. Saturating the sum at u16::MAX
/// therefore cannot change an accepted cost.
const MAX_COST: u16 = 300;
/// Sample every second pixel, starting at the window's lower left.
const STEP: usize = 2;

pub(super) fn cheapest_spots(
    field: &Field,
    items: &[PixelPlacement],
    area: Window,
    limit: usize,
) -> Vec<(u32, PixelPlacement)> {
    let mut picked = Vec::new();
    if limit == 0 || area.x1 < area.x0 || area.y1 < area.y0 {
        return picked;
    }
    let width = (area.x1 - area.x0) as usize / STEP + 1;
    let height = (area.y1 - area.y0) as usize / STEP + 1;
    let len = width * height;
    let mut costs = vec![0_u16; len * field.depth.classes()];
    let x = |col: usize| area.x0 + (col * STEP) as i32;
    let y = |row: usize| area.y0 + (row * STEP) as i32;
    let mut minima = Vec::with_capacity(height * field.depth.classes());
    for (class, grid) in costs.chunks_exact_mut(len).enumerate() {
        for p in items {
            field.depth.add_sampled::<STEP>(p, class, area, width, grid);
        }
        // Keep only the cheapest available origin per row. Mark blocked cells
        // once: later picks need only rescan rows hit by the exclusion square.
        for (row, cells) in grid.chunks_exact_mut(width).enumerate() {
            for (col, value) in cells.iter_mut().enumerate() {
                if *value <= MAX_COST && !field.free[class].contains(x(col), y(row)) {
                    *value = u16::MAX;
                }
            }
            minima.push(*cells.iter().min().unwrap());
        }
    }

    let radius = (SPREAD - 1) / STEP;
    while picked.len() < limit {
        let Some(&cost) = minima.iter().min().filter(|&&c| c <= MAX_COST) else {
            break;
        };
        // Same ties as the exhaustive scan: lower y, then lower x, then class.
        let (row, col, class) = minima
            .iter()
            .enumerate()
            .filter(|&(_, &v)| v == cost)
            .map(|(i, _)| {
                let cells = &costs[i * width..(i + 1) * width];
                (
                    i % height,
                    cells.iter().position(|&v| v == cost).unwrap(),
                    i / height,
                )
            })
            .min()
            .unwrap();
        picked.push((
            u32::from(cost),
            PixelPlacement {
                class,
                x: x(col),
                y: y(row),
            },
        ));
        if picked.len() == limit {
            break;
        }
        for (class, grid) in costs.chunks_exact_mut(len).enumerate() {
            for r in row.saturating_sub(radius)..=(row + radius).min(height - 1) {
                let cells = &mut grid[r * width..(r + 1) * width];
                cells[col.saturating_sub(radius)..=(col + radius).min(width - 1)].fill(u16::MAX);
                minima[class * height + r] = *cells.iter().min().unwrap();
            }
        }
    }
    picked
}
