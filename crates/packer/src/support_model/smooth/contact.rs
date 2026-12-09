//! A sphere usually stays in the same part of a tree for many smoothing iterations. Keep
//! only the layers where a boundary can be reached anywhere in a small XY window. This is
//! a broad phase: the surviving layers still use the original nearest-segment test and its
//! tie order, and leaving the window rebuilds the list before the sphere moves again.

use std::sync::Arc;

use super::{obstacle::SegmentGrid, spheres::Sphere};

#[derive(Default)]
pub(super) struct Window {
    bounds: Option<([f64; 2], [f64; 2])>,
    layers: Vec<(usize, f64)>,
}

impl Window {
    pub fn layers(
        &mut self,
        sphere: &Sphere,
        at: [f64; 2],
        pad: f64,
        layer_height: f64,
        obstacles: &[Option<Arc<SegmentGrid>>],
    ) -> &[(usize, f64)] {
        if self.bounds.is_some_and(|(lo, hi)| {
            lo[0] <= at[0] && at[0] <= hi[0] && lo[1] <= at[1] && at[1] <= hi[1]
        }) {
            return &self.layers;
        }
        let lo = at.map(|v| v - pad);
        let hi = at.map(|v| v + pad);
        self.layers.clear();
        for layer in sphere.span.0..=sphere.span.1 {
            let offset = (layer as f64 - sphere.layer as f64) * layer_height;
            let rho2 = sphere.radius * sphere.radius - offset * offset;
            if rho2 > 0.0
                && let Some(grid) = obstacles.get(layer).and_then(Option::as_ref)
            {
                let rho = libm::sqrt(rho2);
                if grid.can_reach(lo, hi, rho) {
                    self.layers.push((layer, rho));
                }
            }
        }
        self.bounds = Some((lo, hi));
        &self.layers
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polygon_ops::IntPoint;

    #[test]
    fn moving_and_refilling_a_window_keeps_every_exact_hit_in_order() {
        let wall = |x| {
            let ring = vec![
                IntPoint::new(x, -70),
                IntPoint::new(x + 25, 30),
                IntPoint::new(x, 65),
            ];
            Some(Arc::new(SegmentGrid::new(&[ring], 16.0)))
        };
        let obstacles = [
            wall(-800),
            wall(-40),
            None,
            wall(0),
            wall(0),
            Some(Arc::new(SegmentGrid::new(&[], 16.0))),
            wall(90),
            wall(1100),
        ];
        let sphere = Sphere {
            layer: 3,
            position: [0.0; 2],
            radius: 36.0,
            z: 0.0,
            locked: false,
            parents: vec![],
            child: None,
            span: (0, 7),
        };
        let mut window = Window::default();
        let mut total_hits = 0;
        // Forward and back, across grid and window boundaries. Equal walls also check that
        // retained layers are not reordered: the deepest-contact test breaks ties by layer.
        for x in (-140..=140).chain((-140..=140).rev()) {
            let at = [f64::from(x), f64::from(x % 11) - 0.25];
            let find = |(l, r): (usize, f64)| Some((l, obstacles[l].as_ref()?.nearest(at, r)?));
            let actual: Vec<_> = window
                .layers(&sphere, at, 12.0, 10.0, &obstacles)
                .iter()
                .copied()
                .filter_map(find)
                .collect();
            let expected: Vec<_> = (0..obstacles.len())
                .filter_map(|l| {
                    let dz = (l as f64 - sphere.layer as f64) * 10.0;
                    let r2 = sphere.radius * sphere.radius - dz * dz;
                    (r2 > 0.0).then(|| (l, libm::sqrt(r2)))
                })
                .filter_map(find)
                .collect();
            assert_eq!(actual, expected, "at {at:?}");
            total_hits += actual.len();
        }
        assert!(total_hits > 100);
    }
}
