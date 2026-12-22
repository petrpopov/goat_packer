use super::*;
use crate::pack::{
    hybrid_tests::shelf_args,
    margins::{DELTA_BAND_MM, DELTA_FIRST_LAYER_MM},
    run,
};
use goat_packer::{Point, project_settings_edit::edit_project_settings_in_3mf};
use std::io::Read;

// Stand-ins for the union of three agreeing single-object observations at each rotation.
// Asymmetry matters: substituting the 0° foot (even rigidly rotated) at 180° is wrong.
fn observations() -> Vec<ClassProbe> {
    let square = |x: f64, r: f64| {
        vec![vec![
            Point { x: x - r, y: -r },
            Point { x: x + r, y: -r },
            Point { x: x + r, y: r },
            Point { x: x - r, y: r },
            Point { x: x - r, y: -r },
        ]]
    };
    [(0., -3.), (180., 6.)]
        .into_iter()
        .map(|(rotation_deg, x)| ClassProbe {
            rotation_deg,
            producer: Some("BambuStudio 02.09.02.62".into()),
            runs: 3,
            saturated: true,
            growth_mm2: vec![4., 0., 0.],
            cache_key: format!("test-{rotation_deg}"),
            landing: square(0., 1.),
            base: square(x, 1.5),
            above_base: vec![square(x, 1.)],
            interface: vec![square(x, 0.75)],
            ..Default::default()
        })
        .collect()
}

fn member(path: &Path, name: &str) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut bytes = vec![];
    zip.by_name(name).ok()?.read_to_end(&mut bytes).unwrap();
    Some(bytes)
}

#[test]
fn portable_and_library_probes_build_the_same_plan_as_live_probes_without_slicing() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    args.cache_dir = None;
    let source = args.source_3mf.clone();
    let portable = temp.path().join("shelf-measured.3mf");
    args.probe_library = Some(temp.path().join("references"));
    let original = Job::open(args.clone()).unwrap();
    let observations = observations();
    let live_plan = plate_from_probes(&original, &observations, false)
        .unwrap()
        .plan;
    export(&original, &portable, &observations).unwrap();
    for name in [
        "3D/Objects/mesh.model",
        "Metadata/model_settings.config",
        "Metadata/project_settings.config",
    ] {
        assert_eq!(
            member(&source, name).unwrap(),
            member(&portable, name).unwrap()
        );
    }
    args.support_source = SupportSource::Offline;
    let from_library = Job::open(args.clone()).unwrap();
    let plan = plate(&from_library, &[0., 180.]).unwrap().unwrap().plan;
    assert_eq!(
        serde_json::to_value(&plan).unwrap(),
        serde_json::to_value(&live_plan).unwrap()
    );
    args.source_3mf = portable.clone();
    args.probe_library = None; // Exactly the browser/public worker case; the slicer does not exist either.
    let from_upload = Job::open(args.clone()).unwrap();
    let single = plate(&from_upload, &[180.]).unwrap().unwrap();
    assert_eq!(
        single.plan.prints[0].support_base,
        live_plan.prints[1].support_base
    );
    assert_ne!(
        single.plan.prints[0].support_base,
        live_plan.prints[0].support_base
    );
    assert!(plate(&from_upload, &[0., 90.]).unwrap().is_none());
    let report = run(args.clone()).unwrap();
    assert_eq!(report.support_source, SOURCE);
    assert_eq!(report.target_slicer, "Bambu Studio 02.09.02.62");
    assert!(report.supports_detected && !report.final_sliced);
    assert!(
        report
            .probes
            .iter()
            .all(|p| p.cached && p.runs == 3 && p.model.as_deref() == Some(METHOD))
    );
    assert_eq!(
        (report.margins_mm.first_layer, report.margins_mm.bands),
        (DELTA_FIRST_LAYER_MM, DELTA_BAND_MM)
    );
    assert!(member(&args.output, archive::ENTRY).is_none());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &member(&args.output, "Metadata/project_settings.config").unwrap()
        )
        .unwrap()["support_style"],
        "tree_hybrid"
    );
    // Material/toolpath settings are part of the key, layout knobs are not.
    args.clearance += 0.25;
    assert!(reference(&Job::open(args.clone()).unwrap()).is_some());
    args.tower_width = Some(30.);
    assert!(reference(&Job::open(args.clone()).unwrap()).is_none());
    args.tower_width = Some(20.);
    args.support_source = SupportSource::Model;
    assert!(reference(&Job::open(args.clone()).unwrap()).is_none());
    args.support_source = SupportSource::Offline;
    edit_project_settings_in_3mf(&portable, |v| {
        v["support_speed"] = serde_json::json!(["80"]);
        Ok(())
    })
    .unwrap();
    let changed = run(args).unwrap();
    assert_eq!(changed.support_source, "model");
    assert!(changed.probes.iter().all(|p| p.runs == 0));
}

#[test]
fn refuse_malformed_incomplete_or_wrong_build_observations_and_unrelated_exports() {
    assert_eq!(
        producer(b"; HEADER_BLOCK_START\n; BambuStudio 02.09.02.62\r\n").as_deref(),
        Some("BambuStudio 02.09.02.62")
    );
    for s in [
        "BambuStudio 02.08.02.62",
        "BambuStudio 02.09.00",
        "OrcaSlicer 02.09.02.62",
        "BambuStudio 02.09.02.62 extra",
    ] {
        assert!(producer(format!("; {s}\n").as_bytes()).is_none());
    }
    let temp = tempfile::tempdir().unwrap();
    let args = shelf_args(temp.path());
    let job = Job::open(args.clone()).unwrap();
    let mut obs = observations();
    assert!(valid(&job, &obs));
    obs[0].producer = None;
    assert!(!valid(&job, &obs));
    obs = observations();
    obs[0].runs = 1;
    assert!(!valid(&job, &obs));
    obs = observations();
    obs[1].rotation_deg = 0.;
    assert!(!valid(&job, &obs));
    obs = observations();
    obs[0].above_base[0][0][1].x = f64::INFINITY;
    assert!(!valid(&job, &obs));
    obs = observations();
    obs[0]
        .tower
        .push(goat_packer::gcode_collisions::TowerLayer {
            layer: 1,
            z_bottom: 0.,
            z: 0.25,
            extent: goat_packer::Rect::new(89., 80., 98., 90.),
        });
    assert!(
        valid(&job, &obs),
        "an observed brim can cross the *original* edge"
    );
    assert!(archive::read(std::io::repeat(0).take(MAX_BYTES + 1)).is_err());
    let mut args = args;
    args.export_probes = Some(temp.path().join("new.3mf"));
    assert!(check_export(&Job::open(args.clone()).unwrap()).is_err());
    args.support_source = SupportSource::Probe;
    assert!(check_export(&Job::open(args.clone()).unwrap()).is_ok());
    args.export_probes = Some(args.source_3mf.clone());
    assert!(check_export(&Job::open(args).unwrap()).is_err());
}

#[test]
fn organic_measurements_are_angle_specific_and_reachable_by_auto_search() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    edit_project_settings_in_3mf(&args.source_3mf, |v| {
        v["support_style"] = serde_json::json!("tree_organic");
        Ok(())
    })
    .unwrap();
    args.support_source = SupportSource::Offline;
    let original = Job::open(args.clone()).unwrap();
    let portable = temp.path().join("organic.3mf");
    let mut obs = observations();
    for p in &mut obs {
        p.rotation_deg += 30.;
    }
    export(&original, &portable, &obs).unwrap();
    args.source_3mf = portable;
    let job = Job::open(args).unwrap();
    assert_eq!(saved_turn(&job), Some(30.));
    assert!(plate(&job, &[0., 180.]).unwrap().is_none());
    let saved = plate(&job, &[30., 210.]).unwrap().unwrap();
    assert!(
        saved
            .summaries
            .iter()
            .all(|s| s.model.as_deref() == Some("tree_organic_measured"))
    );
}

#[test]
fn native_auto_preserves_slicer_priority_for_organic_interface_material() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    edit_project_settings_in_3mf(&args.source_3mf, |v| {
        v["support_style"] = serde_json::json!("tree_organic");
        v["support_interface_filament"] = serde_json::json!("1");
        Ok(())
    })
    .unwrap();
    for (source, expected) in [
        (SupportSource::Auto, true),
        (SupportSource::Offline, false),
        (SupportSource::Model, false),
    ] {
        args.support_source = source;
        let job = Job::open(args.clone()).unwrap();
        assert_eq!(crate::pack::model::starts_with_probes(&job), expected);
    }
}
