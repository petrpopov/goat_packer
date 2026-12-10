//! Non-extruding moves between disjoint strokes. A layer's XY extrusion time alone misses
//! the cost of Z/E axes accelerating to a stop on every retraction, particularly on trees.
use super::{ProjectSettings, motion, positive};
pub(super) struct Transfers {
    retract: f64,
    min_travel: f64,
    v: f64,
    a: f64,
}
impl Transfers {
    pub fn new(s: &ProjectSettings) -> Self {
        let value = |k: &str, d: f64| {
            s.number(&format!("filament_{k}"))
                .or_else(|| s.number(k))
                .filter(|n| n.is_finite() && *n >= 0.)
                .unwrap_or(d)
        };
        let length = value("retraction_length", 0.8);
        let lift = value("z_hop", 0.);
        let speed = value("retraction_speed", 30.).max(1.);
        let unretract = value("deretraction_speed", speed);
        let v_z = positive(s, "machine_max_speed_z", 10.);
        let a_z = positive(s, "machine_max_acceleration_z", 100.);
        let a_e = positive(s, "machine_max_acceleration_retracting", 1500.);
        let v_e = positive(s, "machine_max_speed_e", speed);
        let retract = if length > 0. {
            motion(length, speed.min(v_e), a_e)
                + motion(
                    length,
                    (if unretract > 0. { unretract } else { speed }).min(v_e),
                    a_e,
                )
                + 2. * motion(lift, v_z, a_z)
        } else {
            0.
        };
        Self {
            retract,
            min_travel: value("retraction_minimum_travel", 1.),
            v: positive(s, "travel_speed", 150.),
            a: positive(
                s,
                "travel_acceleration",
                positive(s, "default_acceleration", 3000.),
            ),
        }
    }
    pub fn cost(&self, distance: f64) -> f64 {
        motion(distance, self.v, self.a)
            + if distance >= self.min_travel {
                self.retract
            } else {
                0.
            }
    }
}
