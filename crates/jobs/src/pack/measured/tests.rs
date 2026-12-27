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

#[test]
fn offline_auto_uses_complete_observations_without_a_predicted_screen() {
    // A user loading the original file should get the same measurements as
    // the portable file. Do not silently rotate a measured tree to 0/180.
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    args.probe_library = Some(temp.path().join("measurements"));
    args.support_source = SupportSource::Offline;
    args.orientation = Orientation::Auto;
    edit_project_settings_in_3mf(&args.source_3mf, |v| {
        v["support_style"] = serde_json::json!("tree_organic");
        v["support_type"] = serde_json::json!("tree(manual)");
        Ok(())
    })
    .unwrap();
    let original = Job::open(args.clone()).unwrap();
    let path = temp.path().join("measured.3mf");
    let mut obs = observations();
    for p in &mut obs {
        p.rotation_deg += 37.;
    }
    export(&original, &path, &obs).unwrap();
    let from_library = run(args.clone()).unwrap();
    let report = from_library.orientation.as_ref().unwrap();
    assert_eq!(report.turn_deg, 37.);
    assert!(report.screened.is_empty());
    assert_eq!(report.packed.len(), 1);
    assert_eq!(from_library.support_source, SOURCE);
    assert_eq!(
        from_library.levels.len(),
        1,
        "custom resolution must stay unchanged"
    );
    args.probe_library = None;
    args.source_3mf = path;
    let portable = run(args).unwrap();
    assert_eq!(portable.object_count, from_library.object_count);
    assert_eq!(portable.orientation.unwrap().turn_deg, 37.);
}

#[test]
fn a_four_angle_library_can_also_serve_the_standard_pair() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    args.support_source = SupportSource::Offline;
    args.orientation = Orientation::Auto;
    let original = Job::open(args.clone()).unwrap();
    let mut probes = observations();
    probes.extend(observations().into_iter().map(|mut p| {
        p.rotation_deg += 60.;
        p
    }));
    args.source_3mf = temp.path().join("four.3mf");
    export(&original, &args.source_3mf, &probes).unwrap();
    for pair in [vec![0., 180.], vec![0., 180., 60., 240.]] {
        args.rotations = pair.clone();
        let job = Job::open(args.clone()).unwrap();
        assert_eq!(calibrated_turn(&job), Some(0.));
        let plan = plate(&job, &pair).unwrap().unwrap().plan;
        assert_eq!(plan.prints.len(), pair.len());
    }
    args.rotations = vec![0., 180., 90., 270.];
    let incompatible = Job::open(args).unwrap();
    assert!(calibrated_turn(&incompatible).is_none());
    assert!(
        plate(&incompatible, &incompatible.args.rotations)
            .unwrap()
            .is_none()
    );
}

#[test]
fn omitted_offline_angle_reuses_a_measured_pair_but_typed_zero_stays_fixed() {
    use crate::pack::args::parse_args_from;
    let temp = tempfile::tempdir().unwrap();
    let args = shelf_args(temp.path());
    let path = temp.path().join("measured.3mf");
    let mut obs = observations();
    for p in &mut obs {
        p.rotation_deg += 37.;
    }
    export(&Job::open(args.clone()).unwrap(), &path, &obs).unwrap();
    let simulate = |input: &Path, extra: &[&str]| {
        let flags = [
            "--source",
            input.to_str().unwrap(),
            "--profile",
            args.profile_path.to_str().unwrap(),
            "--output",
            args.output.to_str().unwrap(),
            "--slicer-flavour",
            "bambu-02.09",
            "--support-source",
            "offline",
            "--max-objects",
            "3",
            "--resolution",
            "0.5",
        ];
        let parsed = parse_args_from(
            flags
                .into_iter()
                .chain(extra.iter().copied())
                .map(str::to_owned),
        )
        .unwrap();
        run(parsed).unwrap()
    };
    let blank = simulate(&path, &[]);
    assert_eq!(blank.support_source, SOURCE);
    assert_eq!(blank.orientation.unwrap().turn_deg, 37.);
    for explicit in [
        simulate(&path, &["--orientation", "0"]),
        simulate(&args.source_3mf, &[]),
    ] {
        assert_eq!(explicit.support_source, "model");
        assert!(explicit.orientation.is_none());
    }
}

#[test]
fn a_newer_patch_may_use_same_series_measurements_but_not_predictions_of_another_family() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    args.support_source = SupportSource::Offline;
    let mut job = Job::open(args).unwrap();
    job.flavour.approximated = true;
    assert!(!patch_compatible(&job, Some("BambuStudio-02.10.01.01")));
    assert!(!patch_compatible(&job, Some("OrcaSlicer-2.5.1")));
    assert!(patch_compatible(&job, Some("BambuStudio-02.09.02.62")));
    job.flavour.flavour = Flavour::Bambu0208;
    assert!(!patch_compatible(&job, Some("BambuStudio-02.09.02.62")));
}

#[test]
fn precise_measured_manual_trees_get_an_extra_level_unless_overridden() {
    use crate::pack::args::parse_args_from;
    let temp = tempfile::tempdir().unwrap();
    let args = shelf_args(temp.path());
    edit_project_settings_in_3mf(&args.source_3mf, |v| {
        v["support_style"] = serde_json::json!("tree_organic");
        v["support_type"] = serde_json::json!("tree(manual)");
        Ok(())
    })
    .unwrap();
    let levels = |extra: &[&str]| {
        let options = [
            "--source",
            args.source_3mf.to_str().unwrap(),
            "--output",
            args.output.to_str().unwrap(),
            "--profile",
            args.profile_path.to_str().unwrap(),
            "--slicer-flavour",
            "bambu-02.09",
            "--support-source",
            "probe",
        ];
        let a = parse_args_from(options.iter().chain(extra).map(|s| s.to_string())).unwrap();
        Job::open(a).unwrap().args.resolutions
    };
    assert_eq!(levels(&[]), [0.25, 0.2, 0.16]);
    assert_eq!(levels(&["--precision", "fast"]), [0.25]);
    assert_eq!(levels(&["--resolutions", "0.25,0.2"]), [0.25, 0.2]);
    assert_eq!(levels(&["--resolution", "0.5"]), [0.5]);
    assert_eq!(levels(&["--layout", "grid"]), [0.25, 0.2]);
}

#[test]
fn actual_banded_measurements_can_cover_independently_spaced_tree_layers() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    edit_project_settings_in_3mf(&args.source_3mf, |v| {
        v["support_style"] = serde_json::json!("default");
        v["independent_support_layer_height"] = serde_json::json!("1");
        Ok(())
    })
    .unwrap();
    args.support_source = SupportSource::Probe;
    args.export_probes = Some(temp.path().join("observed.3mf"));
    let job = Job::open(args.clone()).unwrap();
    let observations = observations();
    assert!(check_export(&job).is_ok());
    assert_eq!(job.args.foreign_gaps[0].base_mm, job.args.clearance);
    export(&job, args.export_probes.as_ref().unwrap(), &observations).unwrap();
    args.source_3mf = args.export_probes.take().unwrap();
    args.support_source = SupportSource::Offline;
    let input = Job::open(args.clone()).unwrap();
    assert_eq!(input.args.foreign_gaps[0].base_mm, input.args.clearance);
    assert!(plate(&input, &[0., 180.]).unwrap().is_some());
    args.support_source = SupportSource::Model;
    assert!(
        run(args).is_err(),
        "still cannot predict an independent layer grid"
    );
}

#[test]
fn observed_orca_trees_are_bound_to_the_actual_slicer_family() {
    let banner =
        b"; HEADER_BLOCK_START\n; generated by OrcaSlicer 2.5.1 on 2026-12-27 at 14:59:00\n";
    assert_eq!(producer(banner).as_deref(), Some("OrcaSlicer 2.5.1"));
    for s in [
        "OrcaSlicer 2.5.1",
        "generated by OrcaSlicer 2.5.1-dev on today",
        "generated by OrcaSlicer 2.4.0 on today",
    ] {
        assert!(producer(format!("; {s}\n").as_bytes()).is_none());
    }
    let temp = tempfile::tempdir().unwrap();
    let mut args = shelf_args(temp.path());
    edit_project_settings_in_3mf(&args.source_3mf, |v| {
        v["support_style"] = serde_json::json!("organic");
        v["support_type"] = serde_json::json!("tree(manual)");
        Ok(())
    })
    .unwrap();
    args.support_source = SupportSource::Probe;
    args.export_probes = Some(temp.path().join("observed.3mf"));
    let mut job = Job::open(args).unwrap();
    let mut data = observations();
    for probe in &mut data {
        probe.producer = producer(banner);
    }
    assert!(
        !valid(&job, &data),
        "never import Orca feet into a Bambu project"
    );
    job.profile.slicer_kind = "orca".to_owned();
    job.flavour.flavour = Flavour::Snapmaker240;
    assert!(
        !valid(&job, &observations()),
        "never import Bambu feet into an Orca project"
    );
    assert!(check_export(&job).is_ok());
    assert!(valid(&job, &data));
}
