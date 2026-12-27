//! Pick a few genuinely different trials. Edge/roof alignments are relative to the *part*,
//! not the uploaded XY angle. They hedge against precisely what a rigid lattice estimate
//! misses: a tree changing when the slicer's bed-aligned roof lines cross the part differently.
use super::{STEP_DEG, TurnCount};
use goat_packer::object_print::Loops;
use std::cmp::Reverse;

const TRIALS: usize = 4;

/// The major principal axis of the filled silhouette, mod 180°. Integrate signed triangle
/// moments around the rings, not the vertex cloud (tessellation density is arbitrary).
/// Model silhouettes have consistently wound outer/hole rings. Nearly isotropic outlines
/// have no useful heading: their slots go to the lattice ranking instead.
pub(super) fn heading(rings: &Loops) -> Option<f64> {
    let (mut area, mut x, mut y, mut xx, mut yy, mut xy) = (0., 0., 0., 0., 0., 0.);
    for ring in rings {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let cross = a.x * b.y - a.y * b.x;
            area += cross / 2.;
            x += cross * (a.x + b.x) / 6.;
            y += cross * (a.y + b.y) / 6.;
            xx += cross * (a.x * a.x + a.x * b.x + b.x * b.x) / 12.;
            yy += cross * (a.y * a.y + a.y * b.y + b.y * b.y) / 12.;
            xy += cross * (2. * a.x * a.y + a.x * b.y + a.y * b.x + 2. * b.x * b.y) / 24.;
        }
    }
    if area.abs() < f64::EPSILON {
        return None;
    }
    let xx = xx / area - (x / area).powi(2);
    let yy = yy / area - (y / area).powi(2);
    let xy = xy / area - (x / area) * (y / area);
    let anisotropy = (xx - yy).hypot(2. * xy);
    (anisotropy > 0.03 * (xx + yy)).then(|| 0.5 * (2. * xy).atan2(xx - yy).to_degrees())
}

/// Screen angles that align the part to the two bed edges and (when there are supports) the
/// slicer's roof lines. Spend the remaining slots on high lattice scores away from turns
/// already tried. Turn zero is always packed separately, never consumes a trial slot.
pub(super) fn trial_turns(
    estimated: &[TurnCount],
    silhouette: &Loops,
    roof: Option<f64>,
) -> Vec<f64> {
    let n = estimated.len();
    if n < 2 {
        return vec![];
    }
    let mut keep = vec![0];
    if let Some(axis) = heading(silhouette) {
        // A principal axis is unoriented; a 90°-symmetric class set repeats even sooner.
        let repeat = n.min((180. / STEP_DEG) as usize);
        for target in [Some(0.), Some(90.), roof].into_iter().flatten() {
            let step = ((target - axis) / STEP_DEG).round() as isize;
            let from = step.rem_euclid(repeat as isize) as usize;
            let i = (from..n)
                .step_by(repeat)
                .min_by_key(|&i| (Reverse(estimated[i].count), i))
                .unwrap();
            if !keep.contains(&i) {
                keep.push(i);
            }
        }
    }
    // Without trees the rigid lattice estimate is especially informative. Test its first
    // peak before spending slots on separation: shifting across an equal-score plateau
    // just to be farther from an edge alignment can cost a copy in the full pack.
    if roof.is_none()
        && let Some(i) = (1..n).max_by_key(|&i| (estimated[i].count, Reverse(i)))
        && !keep.contains(&i)
    {
        keep.push(i);
    }
    while keep.len() <= TRIALS && keep.len() < n {
        let separation = |i: usize| {
            keep.iter()
                .map(|&j| {
                    let d = i.abs_diff(j);
                    d.min(n - d)
                })
                .min()
                .unwrap()
        };
        let best = (1..n)
            .filter(|i| !keep.contains(i))
            .max_by_key(|&i| {
                let d = separation(i);
                (d >= 2, estimated[i].count, d, Reverse(i))
            })
            .unwrap();
        keep.push(best);
    }
    keep.sort_unstable();
    keep[1..].iter().map(|&i| estimated[i].turn_deg).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use goat_packer::Point;

    fn polygon(w: f64, h: f64, deg: f64) -> Loops {
        let (s, c) = deg.to_radians().sin_cos();
        // Offset rectangle; subdividing one edge must not bias the principal axis.
        vec![
            [(-w, -h), (0., -h), (0.5 * w, -h), (w, -h), (w, h), (-w, h)]
                .map(|(x, y)| Point {
                    x: 17. + c * x - s * y,
                    y: 29. + s * x + c * y,
                })
                .to_vec(),
        ]
    }
    fn estimates(steps: usize) -> Vec<TurnCount> {
        (0..steps)
            .map(|i| TurnCount {
                turn_deg: i as f64 * STEP_DEG,
                count: 10,
            })
            .collect()
    }
    #[test]
    fn axis_candidates_follow_the_uploaded_mesh_even_with_a_poor_lattice_score() {
        let mut scores = estimates(36);
        scores[21].count = 20; // a distant geometric peak
        for (input, aligned, roof) in [(-16., 15., 60.), (24., 155., 20.)] {
            let outline = polygon(12., 3., input);
            let turns = trial_turns(&scores, &outline, Some(45.));
            assert_eq!(turns.len(), TRIALS);
            for want in [aligned, roof, 105.] {
                assert!(turns.contains(&want), "{turns:?}");
            }
        }
        let mut outline = polygon(9., 4., 34.);
        outline[0].reverse();
        assert!((heading(&outline).unwrap() - 34.).abs() < 1e-8);
        assert_eq!(heading(&polygon(3., 3., 15.)), None);
        assert_eq!(heading(&vec![]), None);
    }
    #[test]
    fn constant_scores_still_give_distinct_trials_across_the_period() {
        for n in [1, 2, 18, 36, 72] {
            let turns = trial_turns(&estimates(n), &vec![], None);
            assert_eq!(turns.len(), TRIALS.min(n - 1));
            assert!(turns.iter().all(|&t| t > 0. && t < n as f64 * STEP_DEG));
            assert!(turns.windows(2).all(|w| w[0] < w[1]));
            if n > 2 {
                assert!(turns.contains(&(n as f64 * STEP_DEG / 2.)));
            }
        }
    }
}
