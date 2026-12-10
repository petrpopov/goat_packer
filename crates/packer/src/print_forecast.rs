//! Cold-start estimates for an editable project, not measured toolpaths. One mesh analysis per
//! distinct shape/orientation and material assignment; bed preparation and AMS correction live
//! outside this module so the window and the planner cannot accidentally charge them twice.
mod object;
mod sections;
mod transfers;
use crate::{
    embedded_mesh::{ObjectMesh, ProjectMeshes},
    first_layer::{ProjectSettings, SlicerBuild},
    scheduler::SliceEstimate,
    tower_model::{
        FilamentSources, LayerOrdering, PlateFilaments, ToolSchedule, changes_per_layer,
    },
};
pub use object::ObjectTiming;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
pub type ForecastError = Box<dyn std::error::Error + Send + Sync>;

/// Aggregate extrusion/travel time per layer. Short-layer cooling and tool changes are paid
/// by the whole layer, not by each of its copies. Positions are in prefix (3MF build) order.
pub struct PlateTiming {
    seconds: Vec<f64>,
    tools: Vec<BTreeSet<u32>>,
    grams: f64,
    count: usize,
    // A by-object project finishes one object before starting the next: cooling, layer
    // changes and possible switches between objects must not be shared across the plate.
    sequential: bool,
    finished_s: f64,
    finished_model_s: f64,
    finished_changes: usize,
    last_tools: BTreeSet<u32>,
    previous: Option<[f64; 2]>,
    travel_speed: f64,
    travel_accel: f64,
    cooling: f64,
    purge_volume: f64,
    purge_flow: f64,
    density: f64,
    change_s: f64,
    startup_s: f64,
    ordering: LayerOrdering,
}
impl PlateTiming {
    pub fn new(s: &ProjectSettings, build: SlicerBuild, change_s: f64) -> Self {
        let flush = s
            .numbers("flush_volumes_matrix")
            .into_iter()
            .filter(|v| v.is_finite() && *v > 0.)
            .collect::<Vec<_>>();
        // Independent hotends do not flush the previous colour out of a shared nozzle.
        let independent = s.numbers("nozzle_diameter").len() > 1
            && s.flag("single_extruder_multi_material") == Some(false);
        let flush_mm3 = if independent || flush.is_empty() {
            0.
        } else {
            flush.iter().sum::<f64>() / flush.len() as f64
                * s.number("flush_multiplier").unwrap_or(1.).max(0.)
        };
        let prime = if s.flag("enable_prime_tower") == Some(true) {
            positive(s, "filament_prime_volume", positive(s, "prime_volume", 45.))
        } else {
            0.
        };
        // Preset startup compensation is per job; an optional operator prep is separate.
        // Only charge the initial load/final unload if the corresponding macro asks for one.
        let has_command = |key: &str, commands: &[&str]| {
            s.text(key)
                .unwrap_or("")
                .lines()
                .filter_map(|line| line.split(';').next()?.split_whitespace().next())
                .any(|word| commands.contains(&word))
        };
        let startup_s = s
            .number("machine_prepare_compensation_time")
            .unwrap_or(0.)
            .max(0.)
            + if has_command("machine_start_gcode", &["M620", "M701"]) {
                s.number("machine_load_filament_time").unwrap_or(0.).max(0.)
            } else {
                0.
            }
            + if has_command("machine_end_gcode", &["M620", "M702"]) {
                s.number("machine_unload_filament_time")
                    .unwrap_or(0.)
                    .max(0.)
            } else {
                0.
            };
        Self {
            startup_s,
            sequential: matches!(s.text("print_sequence"), Some("by object" | "by_object")),
            finished_s: 0.,
            finished_model_s: 0.,
            finished_changes: 0,
            last_tools: BTreeSet::new(),
            seconds: vec![],
            tools: vec![],
            grams: 0.,
            count: 0,
            previous: None,
            travel_speed: positive(s, "travel_speed", 150.),
            travel_accel: positive(
                s,
                "travel_acceleration",
                positive(s, "default_acceleration", 3000.),
            ),
            cooling: if s.flag("slow_down_for_layer_cooling") == Some(false) {
                0.
            } else {
                s.number("slow_down_layer_time").unwrap_or(0.).max(0.)
            },
            purge_volume: flush_mm3 + prime,
            purge_flow: positive(s, "filament_max_volumetric_speed", 12.),
            density: positive(s, "filament_density", 1.24),
            change_s: change_s
                + if independent {
                    s.number("machine_tool_change_time").unwrap_or(0.).max(0.)
                } else {
                    0.
                },
            ordering: LayerOrdering::of(build),
        }
    }
    pub fn append(
        &mut self,
        o: &ObjectTiming,
        xy: [f64; 2],
    ) -> Result<SliceEstimate, ForecastError> {
        crate::execution::checkpoint();
        self.count += 1;
        let travel = self.previous.map_or(0., |p| {
            motion(
                (p[0] - xy[0]).hypot(p[1] - xy[1]),
                self.travel_speed,
                self.travel_accel,
            )
        });
        self.previous = Some(xy);
        if self.sequential {
            self.seconds.clear();
            self.tools.clear();
        }
        if self.seconds.len() < o.layers.len() {
            self.seconds.resize(o.layers.len(), 0.);
            self.tools.resize_with(o.layers.len(), BTreeSet::new);
        }
        for (i, (seconds, tools)) in o.layers.iter().enumerate() {
            self.seconds[i] += seconds
                + if !self.sequential || i == 0 {
                    travel
                } else {
                    0.
                };
            self.tools[i].extend(tools);
        }
        self.grams += o.grams;
        let mut changes = changes_per_layer(&self.tools, self.ordering);
        if self.sequential
            && let (Some(first), Some(n)) = (self.tools.first(), changes.first_mut())
            && !self.last_tools.is_subset(first)
        {
            *n += 1;
        }
        let change_count = (self.finished_changes + changes.iter().sum::<usize>()) as u64;
        let model = self.finished_model_s + self.seconds.iter().sum::<f64>();
        let total: f64 = self.finished_s
            + self
                .seconds
                .iter()
                .zip(changes)
                .map(|(s, c)| {
                    (s + c as f64 * (self.change_s + self.purge_volume / self.purge_flow))
                        .max(self.cooling)
                })
                .sum::<f64>();
        if self.sequential {
            self.finished_changes = change_count as usize;
            self.finished_s = total;
            self.finished_model_s = model;
            self.last_tools = self.tools.last().cloned().unwrap_or_default();
        }
        let grams = self.grams + change_count as f64 * self.purge_volume * self.density / 1000.;
        let total = total + self.startup_s;
        // Bound conversion to integer seconds as well as additions in the downstream DP.
        if !(0. ..=u32::MAX as f64).contains(&total) || !grams.is_finite() {
            return Err("print time or filament estimate out of range".into());
        }
        Ok(SliceEstimate {
            object_count: self.count,
            model_seconds: model.ceil() as u64,
            slicer_total_seconds: total.ceil().max(1.) as u64,
            filament_changes: change_count,
            filament_grams: grams,
        })
    }
}
fn positive(s: &ProjectSettings, key: &str, default: f64) -> f64 {
    s.number(key)
        .filter(|v| v.is_finite() && *v > 0.)
        .unwrap_or(default)
}
fn motion(length: f64, speed: f64, accel: f64) -> f64 {
    let ramp = speed * speed / accel;
    if length <= ramp {
        2. * (length / accel).sqrt()
    } else {
        length / speed + speed / accel
    }
}

/// Forecast each prefix of the actual plate (including mixed-object plates), without writing
/// subsets or repeatedly scanning their triangles. Different parts' extruders matter even
/// when two build resources reference the same external mesh.
pub fn project_prefixes(
    path: &Path,
    settings: &ProjectSettings,
    build: SlicerBuild,
    change_s: f64,
) -> Result<Vec<SliceEstimate>, ForecastError> {
    let mut meshes = ProjectMeshes::open(path)?;
    let filaments = PlateFilaments::open(path)?;
    let mut shapes = BTreeMap::new();
    let mut plate = PlateTiming::new(settings, build, change_s);
    let mut out = Vec::new();
    for i in 0..meshes.len() {
        crate::execution::checkpoint();
        let (id, transform) = meshes.item(i)?;
        let sources = filaments.for_object(id)?;
        let variants = shapes
            .entry(meshes.shape_key(i)?)
            .or_insert_with(Vec::<(FilamentSources, ObjectTiming, [f64; 2])>::new);
        let ix = match variants
            .iter()
            .position(|(existing, _, _)| existing == &sources)
        {
            Some(ix) => ix,
            None => {
                let mesh = meshes.mesh(i)?;
                let offset = [
                    mesh.frame_origin[0] - transform[3][0],
                    mesh.frame_origin[1] - transform[3][1],
                ];
                variants.push((
                    sources.clone(),
                    ObjectTiming::of(&mesh, &sources, settings, build)?,
                    offset,
                ));
                variants.len() - 1
            }
        };
        let (_, timing, offset) = &variants[ix];
        out.push(plate.append(
            timing,
            [transform[3][0] + offset[0], transform[3][1] + offset[1]],
        )?);
    }
    if out.is_empty() {
        return Err("empty print plate".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ams_calibration::cube_mesh,
        embedded_mesh::{Part, PartKind},
        tower_model::ToolLayer,
    };
    use serde_json::json;
    fn settings() -> ProjectSettings {
        ProjectSettings::from_json(
            &json!({"layer_height":"0.2","initial_layer_print_height":"0.2","line_width":"0.42","nozzle_diameter":["0.4"],"sparse_infill_density":"100%","filament_density":["1.2"],"enable_support":"0","slow_down_for_layer_cooling":"0"}),
        )
    }
    fn cube(side: f64, height: f64, kind: PartKind) -> Part {
        let (v, t) = cube_mesh(side, height);
        Part {
            vertices: v,
            triangles: t.into_iter().map(|t| t.map(|n| n as u32)).collect(),
            kind,
            ..Part::default()
        }
    }
    #[test]
    fn solid_grams_follow_volume_with_and_without_a_negative_volume() {
        for (negative, volume) in [
            (false, 10. * 10. * 1.07),
            (true, (10. * 10. - 4. * 4.) * 1.07),
        ] {
            let mut parts = vec![cube(10., 1.07, PartKind::Normal)];
            if negative {
                parts.push(cube(4., 1.07, PartKind::Negative));
            }
            let mesh = ObjectMesh::from_plate_parts(parts).unwrap();
            let object = ObjectTiming::of(
                &mesh,
                &FilamentSources {
                    object_filament: 1,
                    ..Default::default()
                },
                &settings(),
                SlicerBuild::Orca24,
            )
            .unwrap();
            let estimate = PlateTiming::new(&settings(), SlicerBuild::Orca24, 60.)
                .append(&object, [0.; 2])
                .unwrap();
            assert!((estimate.filament_grams - volume * 1.2 / 1000.).abs() < 1e-8);
            assert_eq!(estimate.filament_changes, 0);
        }
    }
    #[test]
    fn a_second_object_costs_material_and_travel_not_another_ams_change() {
        let mesh = ObjectMesh::from_plate_parts(vec![cube(10., 0.4, PartKind::Normal)]).unwrap();
        let schedule = ToolSchedule {
            used: vec![1, 2],
            layers: vec![
                ToolLayer {
                    z_bottom: 0.,
                    z_top: 0.2,
                    filaments: vec![1],
                    changes: 0,
                },
                ToolLayer {
                    z_bottom: 0.2,
                    z_top: 0.4,
                    filaments: vec![2],
                    changes: 1,
                },
            ],
        };
        let object = ObjectTiming::with_schedule(&mesh, &settings(), &schedule).unwrap();
        let mut plate = PlateTiming::new(&settings(), SlicerBuild::BambuStudio, 80.);
        let a = plate.append(&object, [1., 1.]).unwrap();
        let b = plate.append(&object, [111., 111.]).unwrap();
        assert_eq!((a.filament_changes, b.filament_changes), (1, 1));
        assert_eq!(b.filament_grams, 2. * a.filament_grams);
        assert!(
            b.slicer_total_seconds > a.slicer_total_seconds
                && b.slicer_total_seconds < 2 * a.slicer_total_seconds
        );
    }
    #[test]
    fn a_tool_changer_never_flushes_a_shared_nozzle_and_startup_is_once_even_by_object() {
        let base = json!({"print_sequence":"by object","nozzle_diameter":["0.4","0.4"],"single_extruder_multi_material":"0","flush_volumes_matrix":[0,100,100,0],"machine_prepare_compensation_time":"120"});
        let s = ProjectSettings::from_json(&base);
        let o = ObjectTiming {
            layers: vec![(20., vec![1]), (20., vec![2])],
            grams: 3.,
        };
        let mut p = PlateTiming::new(&s, SlicerBuild::Orca24, 0.);
        let a = p.append(&o, [0.; 2]).unwrap();
        let b = p.append(&o, [0.; 2]).unwrap();
        assert_eq!((a.slicer_total_seconds, b.slicer_total_seconds), (160, 200));
        assert_eq!((a.filament_grams, b.filament_grams), (3., 6.));
        assert_eq!((a.filament_changes, b.filament_changes), (1, 3));
    }
}
