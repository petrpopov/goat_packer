//! The prime tower the packer reserves: the union of what the probes' slices printed and what
//! the target GUI's tower model predicts (design §6). Where the slicer that ran differs from
//! the GUI the plate is opened in (U1: vanilla Orca prints 9.5 mm of depth, the Snapmaker GUI
//! 16.1), the larger one counts.

use goat_packer::{
    Point, Rect,
    first_layer::SlicerBuild,
    gcode_collisions::{TowerLayer, TowerLines},
    object_print::layer_bands,
    pack::TowerSpec,
    plate_centre::gui_tower_anchor_range,
    project_settings_edit::edit_project_settings_in_3mf,
    tower_model::{
        TowerPlate, TowerPrint, ToolSchedule, force_tower_shape, printed_tower,
        read_filament_sources, tool_schedule,
    },
};

use crate::AppResult;
use crate::pack::job::Job;
use crate::pack::probe::ClassProbe;

/// A chamfer ring narrower than this is no ring: the column's own line-width noise, mm.
const CHAMFER_MIN_MM: f64 = 0.05;
/// z that identifies one tower layer when two sources are merged, as an integer of this step.
const LAYER_KEY_STEP_MM: f64 = 1e-3;

/// A tower relative to its anchor: the column, the first-layer brim and the chamfer rings
/// (layers above the first that are wider than the column).
#[derive(Clone, Debug, PartialEq)]
struct Shape {
    body: Rect,
    brim_mm: f64,
    rings: Vec<Ring>,
    top_z: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Ring {
    z_bottom: f64,
    z_top: f64,
    width_mm: f64,
}

/// Writes the forced tower shape (`--tower-width`) into a copy of the project: the output 3MF
/// and every probe copy, so each slice prints the tower the plan reserved. The second
/// documented exception to "project_settings.config is copied byte-for-byte", after the
/// tower position.
pub fn apply_tower_shape(job: &Job, project: &std::path::Path) -> AppResult<()> {
    let Some(width) = job.args.tower_width else {
        return Ok(());
    };
    edit_project_settings_in_3mf(project, |settings| {
        force_tower_shape(settings, job.build, width);
        Ok(())
    })?;
    Ok(())
}

/// The tower to reserve, `None` when the slicer printed none.
pub fn tower_spec(job: &Job, probes: &[ClassProbe]) -> AppResult<Option<TowerSpec>> {
    let layers = union_layers(probes);
    let (model, compatible) = model_tower(job, probes.is_empty())?;
    if layers.is_empty() {
        // Without probes (`--support-source model`) the tower model alone decides; with
        // probes, a slice that printed no tower means there is none.
        let Some(print) = model.as_ref().filter(|_| probes.is_empty()) else {
            println!("no prime/wipe tower in the probe slices; packing without a tower");
            return Ok(None);
        };
        return model_only_spec(job, print, compatible.as_ref());
    }
    let anchor = job
        .tower_anchor
        .unwrap_or((layers[0].extent.min_x, layers[0].extent.min_y));
    let measured = measured_shape(&layers, anchor);
    let shape = match &model {
        Some(print) => merged(&measured, &model_shape(print)),
        None => measured.clone(),
    };
    let anchor_range = if job.build == SlicerBuild::Orca25 && model.is_none() {
        // The fallback GUI estimate is not a measured tower. In particular
        // a single-extruder purge can be deeper than the nominal width.
        // Outside its own range Orca can relocate the tower across the bed.
        let extent = goat_packer::tower_model::TowerExtent {
            width: shape.body.max_x - shape.body.min_x,
            depth: shape.body.max_y - shape.body.min_y,
            brim_reach: shape.brim_mm,
        };
        goat_packer::tower_model::anchor_range(
            job.build,
            &job.settings,
            extent,
            job.profile.printable_bed(),
            job.mesh.height(),
            job.settings.texts("filament_colour").len(),
        )
        .ok_or("no position for the measured tower in the Orca anchor range")?
    } else {
        anchor_range(job, model.as_ref())?
    };
    println!(
        "prime tower: column {:.1}x{:.1} mm, brim {:.1} mm, {} chamfer rings, top z {:.1} (probes: \
         {:.1}x{:.1}); anchor range x [{:.1}, {:.1}], y [{:.1}, {:.1}]",
        shape.body.max_x - shape.body.min_x,
        shape.body.max_y - shape.body.min_y,
        shape.brim_mm,
        shape.rings.len(),
        shape.top_z,
        measured.body.max_x - measured.body.min_x,
        measured.body.max_y - measured.body.min_y,
        anchor_range.min_x,
        anchor_range.max_x,
        anchor_range.min_y,
        anchor_range.max_y,
    );
    Ok(Some(TowerSpec {
        body: shape.body,
        brim_l0_mm: shape.brim_mm,
        chamfer: chamfer_entries(&shape.rings),
        // The GUI the plate is opened in decides whether a support over the brim warns.
        brim_conflicts: job.flavour.flavour.conflict_tower_lines() != TowerLines::None,
        top_z_mm: shape.top_z,
        anchor_range,
        source_anchor: Point {
            x: anchor.0,
            y: anchor.1,
        },
    }))
}

/// A plate for two compatible slicers needs the larger footprint, but
/// the *intersection* of the positions their GUIs will leave alone.
fn model_only_spec(
    job: &Job,
    print: &TowerPrint,
    compatible: Option<&TowerPrint>,
) -> AppResult<Option<TowerSpec>> {
    let mut shape = model_shape(print);
    let mut anchor_range = anchor_range(job, Some(print))?;
    if let Some(other) = compatible {
        shape = merged(&shape, &model_shape(other));
        let b = other.anchor_range.ok_or("no position for the Orca tower")?;
        let a = anchor_range;
        anchor_range = Rect::new(
            a.min_x.max(b.min_x),
            a.min_y.max(b.min_y),
            a.max_x.min(b.max_x),
            a.max_y.min(b.max_y),
        );
        if anchor_range.min_x > anchor_range.max_x || anchor_range.min_y > anchor_range.max_y {
            return Err("no common tower position for the target OrcaSlicer builds".into());
        }
    }
    let anchor = job
        .tower_anchor
        .unwrap_or((anchor_range.min_x, anchor_range.min_y));
    println!(
        "prime tower (model): column {:.1}x{:.1} mm, brim {:.1} mm, {} chamfer rings, top z {:.1}; \
         anchor range x [{:.1}, {:.1}], y [{:.1}, {:.1}]",
        shape.body.max_x - shape.body.min_x,
        shape.body.max_y - shape.body.min_y,
        shape.brim_mm,
        shape.rings.len(),
        shape.top_z,
        anchor_range.min_x,
        anchor_range.max_x,
        anchor_range.min_y,
        anchor_range.max_y,
    );
    Ok(Some(TowerSpec {
        body: shape.body,
        brim_l0_mm: shape.brim_mm,
        chamfer: chamfer_entries(&shape.rings),
        brim_conflicts: job.flavour.flavour.conflict_tower_lines() != TowerLines::None,
        top_z_mm: shape.top_z,
        anchor_range,
        source_anchor: Point {
            x: anchor.0,
            y: anchor.1,
        },
    }))
}

/// Orca 2.5 writes the actual (possibly snapped/relocated) position
/// into its header. Only trust coordinates corroborated by the printed
/// first layer. The first pair is for this plate; later lines can be lists.
pub(super) fn observed_anchor(gcode: &[u8], layers: &[TowerLayer]) -> Option<Point> {
    let first = layers.first()?.extent;
    let header = &gcode[..gcode.len().min(1024 * 1024)];
    let coordinate = |prefix: &[u8]| {
        header.split(|b| *b == b'\n').find_map(|line| {
            let raw = std::str::from_utf8(line.strip_prefix(prefix)?).ok()?;
            raw.split(',').next()?.trim().parse::<f64>().ok()
        })
    };
    let x = coordinate(b"; wipe_tower_x = ")?;
    let y = coordinate(b"; wipe_tower_y = ")?;
    (x >= first.min_x && x <= first.max_x && y >= first.min_y && y <= first.max_y)
        .then_some(Point { x, y })
}

/// A relocated tower is not a wider tower. Freeze its observed anchor
/// for the retry instead of reserving a phantom rectangle spanning both
/// positions. The retry must still be sliced and verified as usual.
pub(super) fn learn_at_anchor(
    spec: &TowerSpec,
    layers: &[TowerLayer],
    requested: Point,
    observed: Option<Point>,
) -> AppResult<TowerSpec> {
    if let Some(at) = observed
        && (at.x - requested.x).abs().max((at.y - requested.y).abs())
            > goat_packer::tower_model::ORCA25_SNAP_MM
    {
        let r = spec.anchor_range;
        if at.x < r.min_x || at.x > r.max_x || at.y < r.min_y || at.y > r.max_y {
            return Err("slicer relocated the tower outside its allowed range".into());
        }
        let mut retry = widened(spec, layers, at);
        retry.source_anchor = at;
        retry.anchor_range = Rect::new(at.x, at.y, at.x, at.y);
        return Ok(retry);
    }
    Ok(widened(spec, layers, requested))
}

/// `spec` widened to cover a tower another slice printed at `anchor`: the larger column,
/// brim and rings, the same merge as the probes and the model.
pub fn widened(spec: &TowerSpec, layers: &[TowerLayer], anchor: Point) -> TowerSpec {
    let printed = measured_shape(layers, (anchor.x, anchor.y));
    let shape = merged(&spec_shape(spec), &printed);
    TowerSpec {
        body: shape.body,
        brim_l0_mm: shape.brim_mm,
        chamfer: chamfer_entries(&shape.rings),
        top_z_mm: shape.top_z,
        ..spec.clone()
    }
}

/// The shape a spec describes (a ring entry is a point in z, which `chamfer_entries` keeps).
fn spec_shape(spec: &TowerSpec) -> Shape {
    Shape {
        body: spec.body,
        brim_mm: spec.brim_l0_mm,
        rings: spec
            .chamfer
            .iter()
            .map(|&[z, width_mm]| Ring {
                z_bottom: z,
                z_top: z,
                width_mm,
            })
            .collect(),
        top_z: spec.top_z_mm,
    }
}

/// Per layer index, the union of every probe's layer.
fn union_layers(probes: &[ClassProbe]) -> Vec<TowerLayer> {
    let mut layers: Vec<TowerLayer> = Vec::new();
    for layer in probes.iter().flat_map(|probe| &probe.tower) {
        match layers.iter_mut().find(|known| known.layer == layer.layer) {
            Some(known) => known.extent = known.extent.union(layer.extent),
            None => layers.push(*layer),
        }
    }
    layers.sort_by_key(|layer| layer.layer);
    layers
}

/// The column is the union of the upper half of the layers (as `gui_checks` reads it: the
/// brim and the chamfer only ever make the lower layers wider); the first layer's excess is
/// the brim, a later layer's the ring on it.
fn measured_shape(layers: &[TowerLayer], anchor: (f64, f64)) -> Shape {
    let relative = |layer: &TowerLayer| layer.extent.translated(-anchor.0, -anchor.1);
    let half = layers.len() / 2;
    let body = layers[half..]
        .iter()
        .map(relative)
        .reduce(Rect::union)
        .expect("a tower has layers");
    let rings = layers[1..half.max(1)]
        .iter()
        .filter_map(|layer| {
            let width_mm = excess(relative(layer), body);
            (width_mm > CHAMFER_MIN_MM).then_some(Ring {
                z_bottom: layer.z_bottom,
                z_top: layer.z,
                width_mm,
            })
        })
        .collect();
    Shape {
        body,
        brim_mm: excess(relative(&layers[0]), body),
        rings,
        top_z: layers[layers.len() - 1].z,
    }
}

/// How far `outer` reaches past `inner` on its worst side, never negative.
fn excess(outer: Rect, inner: Rect) -> f64 {
    [
        inner.min_x - outer.min_x,
        inner.min_y - outer.min_y,
        outer.max_x - inner.max_x,
        outer.max_y - inner.max_y,
    ]
    .into_iter()
    .fold(0.0, f64::max)
}

/// Unrecognised Orca versions already ask the support model to cover
/// both calibrated releases. Apply that same rule to the prime tower.
fn companion_build(job: &Job) -> Option<SlicerBuild> {
    job.flavour
        .support_builds()
        .into_iter()
        .find(|&f| f != job.flavour.flavour)
        .and_then(|f| SlicerBuild::from_name(f.name()))
}

/// The GUI's tower and, when needed, the second build of the same family.
fn model_tower(job: &Job, no_probes: bool) -> AppResult<(Option<TowerPrint>, Option<TowerPrint>)> {
    let build = job.build;
    let sources = read_filament_sources(&job.args.source_3mf)
        .map_err(|error| error.to_string())
        .and_then(|sources| {
            tool_schedule(&job.mesh, &sources, &job.settings, build).map_err(|e| e.to_string())
        })
        .and_then(|schedule: ToolSchedule| {
            let plate = TowerPlate {
                printable: job.profile.printable_bed(),
                object_height: job.mesh.height(),
            };
            let gui = printed_tower(&job.settings, &schedule, build, &plate)
                .map_err(|e| e.to_string())?;
            // Orca 2.4/2.5 share colour coding and change ordering, but
            // not minimum purge depth or anchor clamping. Live probes
            // and explicitly pinned builds remain authoritative.
            let compatible = if no_probes
                && gui.is_some()
                && let Some(other) = companion_build(job)
            {
                match printed_tower(&job.settings, &schedule, other, &plate) {
                    Ok(tower) => tower,
                    Err(reason) => {
                        eprintln!("note: secondary tower model unavailable: {reason}");
                        None
                    }
                }
            } else {
                None
            };
            Ok((gui, compatible))
        });
    match sources {
        Ok(print) => Ok(print),
        Err(reason) => {
            // A newly supported pinned interface must never silently lose its tower.
            if no_probes
                && job.settings.flag("enable_support") == Some(true)
                && job.settings.number("support_interface_filament").unwrap_or(0.0) != 0.0
            {
                return Err(reason.into());
            }
            eprintln!("note: tower model skipped, the probes' tower stands alone: {reason}");
            Ok((None, None))
        }
    }
}

fn model_shape(print: &TowerPrint) -> Shape {
    let zones = print.body_zones((0.0, 0.0));
    let body = Rect::of_points(zones[0].loops.iter().flatten());
    let rings = print
        .chamfer
        .iter()
        .map(|ring| Ring {
            z_bottom: ring.z_bottom,
            z_top: ring.z_top,
            width_mm: ring.reach_mm,
        })
        .collect();
    Shape {
        body,
        brim_mm: print.l0_brim_mm,
        rings,
        top_z: print.height,
    }
}

/// Everything either shape covers: the union of the columns, the larger brim, each layer's
/// wider ring and the higher top.
fn merged(a: &Shape, b: &Shape) -> Shape {
    let mut rings = a.rings.clone();
    for ring in &b.rings {
        let key = |ring: &Ring| (ring.z_top / LAYER_KEY_STEP_MM).round() as i64;
        match rings.iter_mut().find(|known| key(known) == key(ring)) {
            Some(known) => known.width_mm = known.width_mm.max(ring.width_mm),
            None => rings.push(*ring),
        }
    }
    rings.sort_by(|x, y| x.z_top.total_cmp(&y.z_top));
    Shape {
        body: a.body.union(b.body),
        brim_mm: a.brim_mm.max(b.brim_mm),
        rings,
        top_z: a.top_z.max(b.top_z),
    }
}

/// `TowerSpec` has one entry per `[z, width]` and tests a ring at that z only, so a layer
/// that straddles a 2 mm band edge (1.88-2.16) becomes one entry in each band it meets.
fn chamfer_entries(rings: &[Ring]) -> Vec<[f64; 2]> {
    let mut entries = Vec::new();
    for ring in rings {
        for band in layer_bands(ring.z_bottom, ring.z_top) {
            let (from, to) = goat_packer::object_print::band_z_range(band);
            let overlap = (ring.z_bottom.max(from), ring.z_top.min(to));
            entries.push([(overlap.0 + overlap.1) * 0.5, ring.width_mm]);
        }
    }
    entries
}

/// Where the target GUI keeps a stored tower: the model's range, or (a model that refused
/// the project) the GUI estimate alone.
fn anchor_range(job: &Job, model: Option<&TowerPrint>) -> AppResult<Rect> {
    let range = match model {
        Some(print) => print.anchor_range,
        None => {
            let settings = serde_json::from_slice(&job.settings_bytes)?;
            gui_tower_anchor_range(
                &settings,
                &job.profile.slicer_kind,
                job.profile.printable_bed(),
                job.mesh.height(),
            )
        }
    };
    range.ok_or_else(|| {
        format!(
            "no tower position is inside the range the {} GUI keeps; the plate is too small \
             for the prime tower",
            job.flavour.flavour.name()
        )
        .into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_orca_project_build_uses_both_tower_models_unless_pinned() {
        use goat_packer::support_model::flavour::Flavour;
        let dir = tempfile::tempdir().unwrap();
        let mut job = crate::pack::test_support::test_job(dir.path());
        job.flavour =
            Flavour::resolve(None, Some("BambuStudio-2.3.6"), Some("snapmaker-orca-2.4")).unwrap();
        assert_eq!(job.flavour.flavour, Flavour::Orca242);
        assert_eq!(companion_build(&job), Some(SlicerBuild::Orca25));
        job.flavour.pinned = true;
        assert_eq!(companion_build(&job), None);
        job.flavour = Flavour::resolve(None, Some("Snapmaker_Orca-2.4.0"), None).unwrap();
        assert_eq!(companion_build(&job), None);
    }

    #[test]
    fn modelled_tower_covers_both_columns_within_both_anchor_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let job = crate::pack::test_support::test_job(dir.path());
        let tower = |depth: f64, range: Rect| TowerPrint {
            build: SlicerBuild::Orca24,
            outline: goat_packer::tower_model::rectangle(20., depth),
            body_size: (20., depth),
            box_size: (20., depth),
            line_width: 0.5,
            height: 7.,
            first_layer_height: 0.2,
            l0_brim_mm: 4.9,
            chamfer: vec![],
            source_anchor: (6., 6.),
            anchor_range: Some(range),
            max_changes: 1,
        };
        let gui = tower(5., Rect::new(6., 6., 34., 48.));
        let cli = tower(8., Rect::new(5.9, 5.9, 33.6, 45.));
        let both = model_only_spec(&job, &gui, Some(&cli)).unwrap().unwrap();
        assert_eq!(both.anchor_range, Rect::new(6., 6., 33.6, 45.));
        assert_eq!(both.body, model_shape(&cli).body);
        let only = model_only_spec(&job, &gui, None).unwrap().unwrap();
        assert_eq!(only.body, model_shape(&gui).body);
        assert_eq!(Some(only.anchor_range), gui.anchor_range);
        let disjoint = tower(8., Rect::new(1., 1., 5., 5.));
        assert!(model_only_spec(&job, &gui, Some(&disjoint)).is_err());
    }

    fn layer(index: usize, z_bottom: f64, z: f64, extent: Rect) -> TowerLayer {
        TowerLayer {
            layer: index,
            z_bottom,
            z,
            extent,
        }
    }

    /// A 10x8 column at (100, 50) with a 3 mm brim on layer 1 and a 1 mm ring on layer 2.
    fn goat_like() -> Vec<TowerLayer> {
        let column = Rect::new(100.0, 50.0, 110.0, 58.0);
        let mut layers = vec![
            layer(1, 0.0, 0.2, column.grown(3.0)),
            layer(2, 0.2, 0.48, column.grown(1.0)),
        ];
        layers.extend((3..=10).map(|i| layer(i, 0.2 + 0.28 * (i - 2) as f64, 0.2 + 0.28 * (i - 1) as f64, column)));
        layers
    }

    #[test]
    fn the_column_is_the_upper_half_and_the_lower_layers_are_brim_and_rings() {
        let shape = measured_shape(&goat_like(), (100.0, 50.0));
        assert_eq!(shape.body, Rect::new(0.0, 0.0, 10.0, 8.0));
        assert!((shape.brim_mm - 3.0).abs() < 1e-9);
        assert_eq!(shape.rings.len(), 1);
        assert!((shape.rings[0].width_mm - 1.0).abs() < 1e-9);
        assert!((shape.top_z - 2.72).abs() < 1e-9);
    }

    #[test]
    fn the_merge_keeps_the_wider_column_ring_and_brim() {
        let measured = measured_shape(&goat_like(), (100.0, 50.0));
        let model = Shape {
            body: Rect::new(0.0, 0.0, 10.0, 16.0),
            brim_mm: 2.0,
            rings: vec![
                Ring { z_bottom: 0.2, z_top: 0.48, width_mm: 1.5 },
                Ring { z_bottom: 0.48, z_top: 0.76, width_mm: 0.5 },
            ],
            top_z: 2.0,
        };
        let both = merged(&measured, &model);
        assert_eq!(both.body, Rect::new(0.0, 0.0, 10.0, 16.0));
        assert!((both.brim_mm - 3.0).abs() < 1e-9);
        let widths: Vec<f64> = both.rings.iter().map(|ring| ring.width_mm).collect();
        assert_eq!(widths, vec![1.5, 0.5]);
        assert!((both.top_z - 2.72).abs() < 1e-9);
    }

    #[test]
    fn a_ring_over_a_band_edge_is_an_entry_in_each_band_it_meets() {
        let ring = Ring { z_bottom: 1.88, z_top: 2.16, width_mm: 1.2 };
        let entries = chamfer_entries(&[ring]);
        assert_eq!(entries.len(), 2);
        assert!(entries[0][0] > 1.88 && entries[0][0] < 2.0);
        assert!(entries[1][0] > 2.0 && entries[1][0] < 2.16);
        assert!(entries.iter().all(|entry| entry[1] == 1.2));
    }

    #[test]
    fn orca_relocation_does_not_turn_the_distance_between_anchors_into_a_tower() {
        let layers = [
            TowerLayer {
                layer: 1,
                z_bottom: 0.,
                z: 0.2,
                extent: Rect::new(197., 117., 223., 143.),
            },
            TowerLayer {
                layer: 2,
                z_bottom: 0.2,
                z: 0.4,
                extent: Rect::new(200., 120., 220., 140.),
            },
        ];
        let header =
            b"; wipe_tower_x = 200.000\n; wipe_tower_x = 200,50\n; wipe_tower_y = 120.000\r\n";
        let at = observed_anchor(header, &layers).unwrap();
        assert_eq!(at, Point { x: 200., y: 120. });
        assert!(
            observed_anchor(b"; wipe_tower_x = NaN\n; wipe_tower_y = 120\n", &layers).is_none()
        );
        assert!(observed_anchor(b"; wipe_tower_x = 4\n; wipe_tower_y = 120\n", &layers).is_none());
        let original = Point { x: 4., y: 230. };
        let spec = TowerSpec {
            body: Rect::new(0., 0., 20., 20.),
            brim_l0_mm: 3.,
            chamfer: vec![],
            brim_conflicts: true,
            top_z_mm: 1.,
            source_anchor: original,
            anchor_range: Rect::new(4., 4., 232., 232.),
        };
        let retry = learn_at_anchor(&spec, &layers, original, Some(at)).unwrap();
        assert_eq!(retry.body, spec.body);
        assert_eq!(retry.source_anchor, at);
        assert_eq!(retry.anchor_range, Rect::new(200., 120., 200., 120.));
    }
}
