use super::sections::measure_sections;
use super::*;
use crate::tower_model::{bead_area, tool_schedule};

pub struct ObjectTiming {
    pub(super) layers: Vec<(f64, Vec<u32>)>,
    pub(super) grams: f64,
}

impl ObjectTiming {
    /// A time forecast can use nominal layer height for variable-height jobs; this never
    /// relaxes the support/tower model's independent checks on geometry used for packing.
    pub fn of(
        mesh: &ObjectMesh,
        sources: &FilamentSources,
        s: &ProjectSettings,
        build: SlicerBuild,
    ) -> Result<Self, ForecastError> {
        let h = s
            .number("layer_height")
            .ok_or("missing layer_height for print time forecast")?;
        if !h.is_finite()
            || h <= 0.
            || !mesh.height().is_finite()
            || !(0. ..=50_000.).contains(&(mesh.height() / h))
        {
            return Err("unsupported number of print layers".into());
        }
        let mut sources = sources.clone();
        sources.variable_layer_height = false;
        for r in &mut sources.layer_ranges {
            r.layer_height = None;
        }
        let schedule = tool_schedule(mesh, &sources, s, build)?;
        Self::with_schedule(mesh, s, &schedule)
    }
    /// Also used for the calibration cube, whose explicitly programmed tool switches are
    /// known (not inferred from mesh paint).
    pub fn with_schedule(
        mesh: &ObjectMesh,
        s: &ProjectSettings,
        schedule: &ToolSchedule,
    ) -> Result<Self, ForecastError> {
        let nozzle = positive(s, "nozzle_diameter", 0.4);
        let width = s
            .length_or_percent("line_width", nozzle)
            .filter(|v| *v > 0.)
            .unwrap_or(nozzle * 1.05);
        let role_width = |key: &str| {
            s.length_or_percent(key, nozzle)
                .filter(|x| *x > 0.)
                .unwrap_or(width)
        };
        let outer_width = role_width("outer_wall_line_width");
        let inner_width = role_width("inner_wall_line_width");
        let moves = super::transfers::Transfers::new(s);
        let walls = s.number("wall_loops").unwrap_or(2.).max(0.);
        let fill = (s.number("sparse_infill_density").unwrap_or(15.) / 100.).clamp(0., 1.);
        let (bottom, top) = (
            s.number("bottom_shell_layers").unwrap_or(3.) as usize,
            s.number("top_shell_layers").unwrap_or(4.) as usize,
        );
        let density = positive(s, "filament_density", 1.24);
        let flow = positive(s, "filament_max_volumetric_speed", 12.);
        let accel = positive(s, "default_acceleration", 3000.);
        let outer = positive(s, "outer_wall_speed", 60.);
        let inner = positive(s, "inner_wall_speed", 100.);
        let infill = positive(s, "sparse_infill_speed", 100.);
        let solid = positive(s, "internal_solid_infill_speed", 80.);
        let (support, reach) = support_volume(mesh, s, width);
        let branch_d = positive(s, "tree_support_branch_diameter", 2.)
            + reach
                * s.number("tree_support_branch_diameter_angle")
                    .unwrap_or(5.)
                    .clamp(0., 30.)
                    .to_radians()
                    .tan();
        let trees = s.text("support_type").is_some_and(|t| t.contains("tree"));
        let height = mesh.height();
        let mut layers = Vec::new();
        let mut volume = 0.;
        let planes: Vec<_> = schedule
            .layers
            .iter()
            .map(|l| (l.z_top.min(height) + l.z_bottom) * 0.5)
            .collect();
        let measures = measure_sections(mesh, &planes, width);
        for (i, (layer, section)) in schedule.layers.iter().zip(&measures).enumerate() {
            let (area, perimeter) = (section.area, section.perimeter);
            crate::execution::checkpoint();
            let h = layer.z_top.min(height) - layer.z_bottom;
            let wall_area = (perimeter
                * (outer_width * walls.min(1.) + inner_width * (walls - 1.).max(0.)))
            .min(area);
            let outer_area = (perimeter * outer_width).min(wall_area);
            let shell = i < bottom || schedule.layers.len() - i <= top;
            // Inclined floors/roofs have solid skin too, not just the first/last layers.
            let core = area - wall_area;
            let skin = if shell {
                core
            } else {
                (area
                    - measures[i - bottom.min(i)]
                        .area
                        .min(measures[i.saturating_add(top).min(measures.len() - 1)].area))
                .clamp(0., core)
            };
            let fill_area = skin + (core - skin) * fill;
            let vol = [
                outer_area * h,
                (wall_area - outer_area) * h,
                fill_area * h,
                support * h / height.max(h),
            ];
            volume += vol.iter().sum::<f64>();

            let speeds = [
                outer,
                inner,
                if shell { solid } else { infill },
                positive(s, "support_speed", 60.),
            ];
            let mut seconds = 0.;
            let widths = [
                outer_width,
                inner_width,
                role_width(if shell {
                    "internal_solid_infill_line_width"
                } else {
                    "sparse_infill_line_width"
                }),
                role_width("support_line_width"),
            ];
            let chord = if perimeter > 0. {
                (std::f64::consts::PI * area / perimeter).max(width)
            } else {
                width
            };
            let mut lengths = [0.; 4];
            for (k, (v, speed)) in vol.into_iter().zip(speeds).enumerate() {
                let bead = bead_area(widths[k].max(h), h);
                let feed = if i == 0 {
                    speed.min(positive(s, "initial_layer_speed", 30.))
                } else {
                    speed
                };
                // Lines accelerate and decelerate; the mean chord approximates turns without
                // constructing perimeters or a toolpath. The volumetric limit applies to all roles.
                let length = v / bead;
                lengths[k] = length;
                let n = (length / chord).ceil().max(1.);
                let role_accel = if i == 0 {
                    positive(s, "initial_layer_acceleration", accel)
                } else {
                    positive(
                        s,
                        [
                            "outer_wall_acceleration",
                            "inner_wall_acceleration",
                            "sparse_infill_acceleration",
                            "default_acceleration",
                        ][k],
                        accel,
                    )
                };
                seconds += n * motion(length / n, feed.min(flow / bead), role_accel);
            }
            let rings = section.contours as f64;
            // Mean infill chord πA/P (Crofton). Adjacent dense passes normally connect;
            // sparse passes, holes, disconnected skins and support branches need travel.
            let strokes = lengths[2] / chord;
            let separation = if shell {
                widths[2]
            } else {
                widths[2] / fill.max(0.01)
            };
            // End anchors can connect adjacent sparse strokes along the perimeter. One
            // connector joins two strokes; charge only reachable pairs, at most half.
            let anchor = s
                .length_or_percent("infill_anchor", widths[2])
                .unwrap_or(0.)
                .min(
                    s.length_or_percent("infill_anchor_max", widths[2])
                        .unwrap_or(f64::INFINITY),
                );
            let connected = if shell {
                0.
            } else {
                0.5 * (anchor / separation).clamp(0., 1.)
            };
            let turns = strokes
                * ((1. - connected) * moves.cost(separation.min(chord))
                    + connected * moves.cost(widths[2].min(chord)));
            let wall_transfers = rings * walls.min(1.) * moves.cost(chord)
                + (walls - 1.).max(0.) * rings * moves.cost(inner_width);
            let support_loops = lengths[3]
                / if trees {
                    std::f64::consts::PI * branch_d
                } else {
                    chord
                };
            seconds += turns + wall_transfers + support_loops * moves.cost(chord.max(branch_d));
            layers.push((seconds, layer.filaments.clone()));
        }
        if !(volume > 0. && volume.is_finite()) {
            return Err("cannot estimate a printable volume for this mesh".into());
        }
        Ok(Self {
            layers,
            grams: volume * density / 1000.,
        })
    }
}

/// Approximate sparse support by downward-facing projected facets and their clearance above
/// the bed. Never treat the packing safety envelope (a union of alternative trees) as plastic.
fn support_volume(mesh: &ObjectMesh, s: &ProjectSettings, width: f64) -> (f64, f64) {
    if s.flag("enable_support") != Some(true) {
        return (0., 0.);
    }
    let angle = positive(s, "support_threshold_angle", 35.).to_radians();
    let density = width / (positive(s, "support_base_pattern_spacing", 2.5) + width);
    let mut volume = 0.;
    let mut moment = 0.;
    for part in mesh.normal_parts() {
        for i in 0..part.triangles.len() {
            let [a, b, c] = part.corners(i);
            let sub = |p: [f64; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
            let (u, v) = (sub(b), sub(c));
            let nz = (u[0] * v[1] - u[1] * v[0]) * if part.mirrored { -1. } else { 1. };
            let side = (u[1] * v[2] - u[2] * v[1]).hypot(u[2] * v[0] - u[0] * v[2]);
            if nz < 0. && side <= -nz * angle.tan() {
                let z = ((a[2] + b[2] + c[2]) / 3.).max(0.);
                let vol = -nz * 0.5 * z * density;
                volume += vol;
                moment += vol * z;
            }
        }
    }
    (volume, if volume > 0. { moment / volume } else { 0. })
}
