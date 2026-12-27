//! The native/web job on a new Tree Hybrid project. Only the fixture archive structure is
//! reused; the settings and the closed, overhanging geometry are generated here.
use super::{
    args::{Args, SupportSource},
    run,
    source::source_project_settings,
};
use goat_packer::support_model::hybrid;
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::Path,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn shelf() -> String {
    // Extrude an L profile: 8 mm post, 14 mm free arm with its underside 6 mm up.
    let profile = [(0, 0), (8, 0), (8, 6), (22, 6), (22, 9), (0, 9)];
    let mut vertices = String::new();
    for y in [0, 8] {
        for (x, z) in profile {
            vertices += &format!(r#"<vertex x="{x}" y="{y}" z="{z}"/>"#);
        }
    }
    let mut faces = Vec::new();
    for [a, b, c] in [[0, 1, 2], [0, 2, 5], [2, 3, 4], [2, 4, 5]] {
        faces.extend([[a, b, c], [a + 6, c + 6, b + 6]]);
    }
    for a in 0..6 {
        let b = (a + 1) % 6;
        faces.extend([[a, a + 6, b + 6], [a, b + 6, b]]);
    }
    let triangles: String = faces
        .iter()
        .map(|[a, b, c]| format!(r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#))
        .collect();
    format!(
        r#"<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1" type="model"><mesh><vertices>{vertices}</vertices><triangles>{triangles}</triangles></mesh></object></resources></model>"#
    )
}

fn project(path: &Path, object_options: &str) {
    let template = include_bytes!("../../../../tests/fixtures/bambu.3mf");
    let mut old = ZipArchive::new(Cursor::new(template)).unwrap();
    let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
    for i in 0..old.len() {
        let mut entry = old.by_index(i).unwrap();
        zip.start_file(entry.name(), SimpleFileOptions::default())
            .unwrap();
        let mut data = Vec::new();
        match entry.name() {
            "3D/Objects/mesh.model" => data = shelf().into_bytes(),
            "Metadata/model_settings.config" if !object_options.is_empty() => {
                let mut xml = String::new();
                entry.read_to_string(&mut xml).unwrap();
                data = xml.replacen("<part ", &format!("{object_options}<part "), 1).into_bytes();
            }
            "Metadata/project_settings.config" => data = serde_json::to_vec(&serde_json::json!({
                "printer_model": "Test Corner Bed", "layer_height":"0.25", "nozzle_diameter":["0.4"],
                "initial_layer_print_height":"0.25", "printable_area":["0x0","96x0","96x96","0x96"],
                "brim_type":"no_brim", "enable_prime_tower":"0", "enable_support":"1",
                "support_type":"tree(auto)", "support_style":"tree_hybrid", "support_on_build_plate_only":"1",
                "line_width":"0.42", "support_speed":["120"], "support_top_z_distance":"0.25"
            })).unwrap(),
            _ => { entry.read_to_end(&mut data).unwrap(); }
        }
        zip.write_all(&data).unwrap();
    }
    zip.finish().unwrap();
}

pub(super) fn shelf_args(dir: &Path) -> Args {
    let source = dir.join("shelf.3mf");
    project(&source, "");
    let output = dir.join("packed.3mf");
    let profile = dir.join("profile.json");
    let mut bed: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/profiles/corner_bed.json"
    ))
    .unwrap();
    bed["slicer_path"] = dir.join("no-such-slicer").to_str().unwrap().into();
    bed["printable_area"] = serde_json::json!([0, 0, 96, 96]);
    bed["purge_lines"] = serde_json::json!([]);
    fs::write(&profile, serde_json::to_vec(&bed).unwrap()).unwrap();
    let mut args = Args::new(source, profile, output.clone());
    args.slicer_flavour = Some("bambu-02.09".into());
    args.support_source = SupportSource::Model;
    args.cache_dir = Some(dir.join("cache"));
    args.max_objects = 3;
    args.resolutions = vec![0.5];
    args.resolution = 0.5;
    args.attempts = 16;
    args
}

#[test]
fn offline_tree_search_starts_from_an_unmeasured_generated_project() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    args.support_source = SupportSource::Offline;
    let source = &args.source_3mf;
    goat_packer::project_settings_edit::edit_project_settings_in_3mf(source, |s| {
        s["support_style"] = "tree_organic".into();
        s["support_type"] = "tree(manual)".into();
        Ok(())
    })
    .unwrap();
    let original = fs::read(source).unwrap();
    assert!(args.probe_library.is_none());
    let first = run(args.clone()).unwrap();
    assert_eq!(first.support_source, "model");
    assert!(!first.final_sliced && !first.pack_cached);
    assert_eq!(first.object_count, args.max_objects);
    assert!(first.auto_tower_width_mm.is_none());
    assert!(first.orientation.is_some());
    assert!(
        first
            .probes
            .iter()
            .all(|c| c.model.as_deref() == Some("organic_angle_refit"))
    );
    assert_eq!(fs::read(source).unwrap(), original);
    let cold = fs::read(&args.output).unwrap();
    let second = run(args.clone()).unwrap();
    assert!(second.pack_cached);
    assert_eq!(cold, fs::read(&args.output).unwrap());
}

#[test]
fn independent_tree_reach_preserves_the_original_slicer_settings() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    args.support_source = SupportSource::Offline;
    goat_packer::project_settings_edit::edit_project_settings_in_3mf(&args.source_3mf, |s| {
        s["support_style"] = "default".into();
        s["independent_support_layer_height"] = "1".into();
        Ok(())
    })
    .unwrap();
    let result = run(args.clone()).unwrap();
    assert_eq!(result.support_source, "model");
    assert!(result.supports_detected && !result.final_sliced);
    assert!(
        result
            .probes
            .iter()
            .all(|c| c.model.as_deref() == Some("independent_tree_envelope"))
    );
    let checked = source_project_settings(&args.output).unwrap();
    assert_eq!(checked["independent_support_layer_height"], "1");
    assert_eq!(checked["support_style"], "default");
    assert_eq!(checked["support_type"], "tree(auto)");
    goat_packer::project_settings_edit::edit_project_settings_in_3mf(&args.source_3mf, |s| {
        s["raft_layers"] = "2".into();
        Ok(())
    })
    .unwrap();
    assert!(run(args).unwrap_err().to_string().contains("raft_layers"));
}

#[test]
fn tree_hybrid_packs_without_a_slicer_and_preserves_the_project_style() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    let output = args.output.clone();
    let report = run(args.clone()).unwrap();
    assert_eq!(report.object_count, 3);
    assert_eq!(report.support_source, "model");
    assert!(report.supports_detected && !report.final_sliced);
    assert!(
        report
            .probes
            .iter()
            .all(|c| !c.cached && c.runs == 0 && c.model.as_deref() == Some(hybrid::METHOD))
    );
    assert_eq!(
        report.margins_mm.first_layer,
        hybrid::MARGINS.first_layer_mm
    );
    assert_eq!(report.margins_mm.bands, hybrid::MARGINS.band_mm);
    let settings = source_project_settings(&output).unwrap();
    assert_eq!(settings["enable_support"], "1");
    assert_eq!(settings["support_style"], "tree_hybrid");
    // Explicit model-only mode remains usable offline; a manual margin changes only the grown
    // envelope, not the cached raw prediction. No installed slicer on either pass.
    args.support_source = SupportSource::Model;
    args.support_margins = Some((1., 4.));
    let warm = run(args).unwrap();
    assert_eq!(warm.support_source, "model");
    assert!(warm.probes.iter().all(|c| c.cached));
    assert_eq!(
        (warm.margins_mm.first_layer, warm.margins_mm.bands),
        (1., 4.)
    );
}

#[test]
fn new_project_uses_its_effective_style_and_never_substitutes_an_envelope_for_missing_probes() {
    use super::{job::Job, model::starts_with_probes, probe::probe_centre, probe_cache::cache_key};
    let tmp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(tmp.path());
    args.support_source = SupportSource::Auto;
    let load = || Job::open(args.clone()).unwrap();
    let baseline = load();
    assert!(starts_with_probes(&baseline));
    let first_key = cache_key(&baseline, 0., probe_centre(&baseline)).unwrap();
    // Select live probes even though the envelope could pack this particular project.
    let error = run(args.clone()).err().expect("missing slicer").to_string();
    assert!(error.contains("no-such-slicer"), "{error}");
    project(
        &args.source_3mf,
        r#"<metadata key="support_style" value="tree_organic"/>"#,
    );
    let changed = load();
    assert!(!starts_with_probes(&changed));
    assert_ne!(
        first_key,
        cache_key(&changed, 0., probe_centre(&changed)).unwrap()
    );
    project(
        &args.source_3mf,
        r#"<metadata key="enable_support" value="0"/>"#,
    );
    assert!(!starts_with_probes(&load()));
}

// A deterministic G-code producer, not an installed slicer. Exercise the entire cold
// auto path on a generated mesh, including the winning plate and a warm repeat.
#[cfg(unix)]
#[test]
fn auto_measures_the_baseline_and_finalist_and_reuses_only_angle_specific_probes() {
    use super::args::Orientation;
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(tmp.path());
    args.support_source = SupportSource::Auto;
    args.orientation = Orientation::Auto;
    let producer = tmp.path().join("gcode-producer");
    let calls = tmp.path().join("calls");
    fs::write(
        &producer,
        r##"#!/bin/sh
set -eu
[ "$1 $2 $3 $4 $5" = '--arrange 0 --slice 1 --outputdir' ]
case "$7" in */probe_*.3mf|*/probe_*_cli.3mf) ;; *) exit 2 ;; esac
printf '%s\n' "$7" >> "${0%/*}/calls"
cat > "$6/plate.gcode" <<'GCODE'
; CHANGE_LAYER
; Z_HEIGHT: 0.25
; OBJECT_ID: 1
; LINE_WIDTH: 0.4
; FEATURE: Outer wall
G1 X45 Y45
G1 X51 Y45 E1
; FEATURE: Support
G1 X54 Y46
G1 X54 Y50 E1
; CHANGE_LAYER
; Z_HEIGHT: 0.5
; OBJECT_ID: 1
; FEATURE: Support interface
G1 X54 Y46
G1 X54 Y50 E1
GCODE
"##,
    )
    .unwrap();
    fs::set_permissions(&producer, fs::Permissions::from_mode(0o700)).unwrap();
    let mut bed: serde_json::Value =
        serde_json::from_slice(&fs::read(&args.profile_path).unwrap()).unwrap();
    bed["slicer_path"] = producer.to_str().unwrap().into();
    fs::write(&args.profile_path, serde_json::to_vec(&bed).unwrap()).unwrap();
    let cold = run(args.clone()).unwrap();
    assert_eq!(cold.support_source, "probe");
    assert!(cold.supports_detected && !cold.final_sliced);
    assert!(cold.probes.iter().all(|p| p.runs == 3 && !p.cached));
    let packed = &cold.orientation.as_ref().unwrap().packed;
    assert_eq!(packed.len(), 2);
    assert_eq!(packed[0].turn_deg, 0.);
    assert!(cold.object_count >= packed[0].count);
    let log = fs::read_to_string(&calls).unwrap();
    let distinct = log.lines().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        distinct.len(),
        4,
        "each of two turns has two actual probe projects"
    );
    assert_eq!(log.lines().count(), 12);
    let warm = run(args).unwrap();
    assert!(warm.probes.iter().all(|p| p.cached));
    assert_eq!(cold.object_count, warm.object_count);
    assert_eq!(fs::read_to_string(calls).unwrap(), log);
}
