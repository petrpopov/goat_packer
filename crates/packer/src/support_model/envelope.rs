//! The support envelope (design §5.5): the union of the ensemble's realizations per kind and
//! band, grown by the margin δ that covers what the model does not reproduce. δ describes the
//! slicer, not the printer, and is not the pair gap between neighbours.

use rayon::prelude::*;

use crate::object_print::{Loops, Margins, Realization};
use crate::polygon_ops::{Grid, Join, Rings, islands, offset, union_all};

/// The working grid of loop operations: nanometres cover any plate exactly.
const UNITS: Grid = Grid::Nanometre;

/// Arc tolerance of the margin growth, mm.
const ARC_TOLERANCE_MM: f64 = 0.01;

/// The union of `members` per kind and band with every kind grown by its margin: the first
/// layer's base by δ_L1, the bands (support, above the base, interface) by δ_band.
pub fn envelope(members: &[&Realization], margins: Margins) -> Realization {
    envelope_banded(members, margins.first_layer_mm, &|_| margins.band_mm)
}

/// `envelope` with a margin per absolute band (`band_margin_mm(k)`).
pub fn envelope_banded(
    members: &[&Realization],
    first_layer_mm: f64,
    band_margin_mm: &(dyn Fn(usize) -> f64 + Sync),
) -> Realization {
    let bands = members
        .iter()
        .map(|member| member.support.len())
        .max()
        .unwrap_or(0);
    // Bands are independent: in parallel (4 s per class on one thread for a P1S goat).
    type Kind = fn(&Realization) -> &[Loops];
    let band_union = |pick: Kind, band: usize| {
        let parts: Vec<Rings> = members
            .iter()
            .filter_map(|member| pick(member).get(band))
            .map(rings_of)
            .collect();
        loops_of(&grown(union_all(parts.iter()), band_margin_mm(band)))
    };
    let support: Vec<_> = (0..bands)
        .into_par_iter()
        .map(|band| band_union(|m| &m.support, band))
        .collect();
    // Measured realizations are accepted too: compare their actual inputs, not just the
    // band number. One distinct member (or a missing band) must still get its own union.
    let above_base = (0..bands)
        .into_par_iter()
        .map(|band| {
            if members
                .iter()
                .all(|m| m.support.get(band) == m.above_base.get(band))
            {
                support[band].clone()
            } else {
                band_union(|m| &m.above_base, band)
            }
        })
        .collect();
    let base: Vec<Rings> = members
        .iter()
        .map(|member| rings_of(&member.base))
        .collect();
    let landing: Vec<Rings> = members
        .iter()
        .map(|member| rings_of(&member.landing))
        .collect();
    Realization {
        member: 0,
        landing: loops_of(&union_all(landing.iter())),
        base: loops_of(&grown(union_all(base.iter()), first_layer_mm)),
        above_base,
        support,
        interface: (0..bands)
            .into_par_iter()
            .map(|band| band_union(|m| &m.interface, band))
            .collect(),
    }
}

/// Holes filled: the gaps inside a footprint are no room for a neighbour.
fn rings_of(loops: &Loops) -> Rings {
    exterior(UNITS.rings(loops))
}

fn exterior(rings: Rings) -> Rings {
    islands(&rings)
        .into_iter()
        .filter_map(|island| island.into_iter().next())
        .collect()
}

fn grown(rings: Rings, margin_mm: f64) -> Rings {
    if margin_mm <= 0.0 || rings.is_empty() {
        return exterior(rings);
    }
    exterior(offset(
        &exterior(rings),
        UNITS.scaled(margin_mm),
        Join::Round(UNITS.scaled(ARC_TOLERANCE_MM)),
    ))
}

fn loops_of(rings: &Rings) -> Loops {
    UNITS.loops(&exterior(rings.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;

    fn square(x0: f64, x1: f64) -> Loops {
        let p = |x: f64, y: f64| Point { x, y };
        vec![vec![
            p(x0, 0.0),
            p(x1, 0.0),
            p(x1, 10.0),
            p(x0, 10.0),
            p(x0, 0.0),
        ]]
    }

    fn member(base: Loops) -> Realization {
        Realization {
            base: base.clone(),
            above_base: vec![Loops::new(), base.clone()],
            support: vec![base.clone(), base.clone()],
            interface: vec![Loops::new(), Loops::new()],
            ..Realization::default()
        }
    }

    #[test]
    fn reuse_requires_all_members_to_have_the_same_material_in_that_band() {
        let a = member(square(-10.0, -5.0));
        let mut b = member(square(5.0, 10.0));
        b.above_base[1] = square(20.0, 30.0);
        for omit_second in [false, true] {
            if omit_second {
                b.above_base.pop();
            }
            // Put the known above-base inputs in the support slots as an independent union.
            let support_only = |m: &Realization| Realization {
                support: m.above_base.clone(),
                ..Realization::default()
            };
            let expected =
                envelope_banded(&[&support_only(&a), &support_only(&b)], 0.2, &|k| k as f64);
            let actual = envelope_banded(&[&a, &b], 0.2, &|k| k as f64);
            assert_eq!(actual.above_base, expected.support);
            assert_ne!(actual.above_base[1], actual.support[1]);
        }
    }

    #[test]
    fn the_envelope_unions_the_members_and_grows_by_the_margins() {
        let (a, b) = (member(square(0.0, 10.0)), member(square(20.0, 30.0)));
        let margins = Margins {
            first_layer_mm: 1.0,
            band_mm: 2.0,
        };
        let merged = envelope(&[&a, &b], margins);
        let width = |loops: &Loops| {
            let xs = loops.iter().flatten().map(|p| p.x);
            xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min)
        };
        assert!(
            (width(&merged.base) - 32.0).abs() < 0.05,
            "{}",
            width(&merged.base)
        );
        assert!((width(&merged.support[1]) - 34.0).abs() < 0.05);
        assert!(merged.interface[1].is_empty());
    }
}
