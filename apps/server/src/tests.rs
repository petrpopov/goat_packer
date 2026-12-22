//! Contract checks without a socket, production profiles, a real slicer or PostgreSQL.
use super::*;
use crate::{
    catalog::{self, Catalog},
    request::{JobRequest, Kind},
};
use axum::{Router, body::to_bytes, http::Request};
use goat_packer::execution::Execution;
use serde_json::{Value, json};
use std::{fs, sync::atomic::AtomicBool, time::Instant};
use std::{
    io::{Cursor, Write},
    time::Duration,
};
use tower::ServiceExt;
fn profiles() -> Catalog {
    Catalog::load(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/profiles")
            .as_path(),
    )
    .unwrap()
}
fn archive(settings: Value, model: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default();
    for (n, v) in [
        ("Metadata/project_settings.config", settings.to_string()),
        ("3D/3dmodel.model", model.into()),
    ] {
        z.start_file(n, opt).unwrap();
        z.write_all(v.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}
#[test]
fn inspection_preserves_unknown_bed_coordinates_and_known_profile_precedence() {
    let c = profiles();
    let mut cfg = json!({"printer_model":"Other printer", "printable_area":["-10x5","190x5","190x155","-10x155"],"printable_height":"210"});
    let inspect =
        |v: &Value| catalog::inspect(&c, "part.3mf", &archive(v.clone(), "<model/>")).unwrap();
    let v = inspect(&cfg);
    assert_eq!(
        v["projectBed"]["printableArea"],
        json!([-10., 5., 190., 155.])
    );
    let req: JobRequest = serde_json::from_value(
        json!({"fileId":"input","customBed":{"width":200,"depth":150,"height":210,"margin":1}}),
    )
    .unwrap();
    let p = req.snapshot(&c, &v).unwrap();
    assert_eq!(p["printable_area"], v["projectBed"]["printableArea"]);
    cfg["printer_model"] = "Test Corner Bed 0.4 nozzle".into();
    let v = inspect(&cfg);
    assert_eq!(v["profileId"], "test_corner_bed");
    assert!(v["projectBed"].is_null());
    assert!(req.snapshot(&c, &v).is_err());
}
#[test]
fn project_settings_and_request_modes_are_validated_before_queueing() {
    let c = profiles();
    let archive = archive(json!({"post_process":["unsupported"]}), "<model/>");
    assert!(catalog::inspect(&c, "file.3mf", &archive).is_err());
    let mut r = JobRequest {
        file_id: Some("id".into()),
        profile_id: "test_corner_bed".into(),
        ..Default::default()
    };
    assert!(r.validate().is_ok());
    assert!(!r.auto_orient);
    assert_eq!(r.support_method, "auto");
    r.support_method = "probe".into();
    r.orientation_deg = Some(30.);
    assert!(r.validate().is_ok());
    r.auto_orient = true;
    assert!(r.validate().is_err());
    r.auto_orient = false;
    r.orientation_deg = Some(f64::NAN);
    assert!(r.validate().is_err());
    r.orientation_deg = None;
    r.support_method = "unknown".into();
    assert!(r.validate().is_err());
    r.support_method = "auto".into();
    r.auto_orient = true;
    assert!(r.validate().is_ok());
    assert_eq!(serde_json::to_value(&r).unwrap()["autoOrient"], true);
    r.pack_job_id = Some("previous".into());
    assert!(r.validate().is_err());
    r.file_id = None;
    assert!(r.validate().is_err());
    r.kind = Kind::Schedule;
    assert!(r.validate().is_err(), "angle search is pack-only");
    r.auto_orient = false;
    assert!(r.validate().is_ok());
    r.time_window_hours = Some(f64::NAN);
    assert!(r.validate().is_err());
}
fn config(root: &Path) -> Arc<Config> {
    Arc::new(Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        root: root.into(),
        profiles: root.into(),
        public: false,
        role: "all".into(),
        threads: 1,
        parallel: 1,
        timeout: Duration::from_secs(30),
        max_upload: 4 << 20,
        upload_budget: 128 << 20,
        max_queue: 2,
        storage_limit: 1 << 28,
        secure: false,
        limits: true,
        cache: false,
        trust_proxy: false,
        memory: 1 << 28,
        worker_id: "test".into(),
        global_seconds: 100,
        production: false,
    })
}
async fn body(app: Router, r: Request<Body>) -> (u16, Value) {
    let res = app.oneshot(r).await.unwrap();
    let status = res.status().as_u16();
    let b = to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&b).unwrap())
}
#[tokio::test]
async fn loopback_api_lists_profiles_detects_projects_and_bounds_access() {
    let tmp = tempfile::tempdir().unwrap();
    let app = local::router(config(tmp.path()), Arc::new(profiles()));
    let (st, p) = body(
        app.clone(),
        Request::get("/api/profiles").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(st, 200);
    assert!(
        p.as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "test_corner_bed" && p["bedWidthMm"] == 256.)
    );
    let mut form =
        b"--test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"p.3mf\"\r\n\r\n"
            .to_vec();
    form.extend(archive(
        json!({"printer_model":"Test Corner Bed"}),
        "<model/>",
    ));
    form.extend(b"\r\n--test--\r\n");
    let (st, v) = body(
        app.clone(),
        Request::post("/api/profiles/detect")
            .header("content-type", "multipart/form-data; boundary=test")
            .body(Body::from(form))
            .unwrap(),
    )
    .await;
    assert_eq!(st, 200);
    assert_eq!(v["profileId"], "test_corner_bed");
    assert_eq!(
        body(
            app,
            Request::get("/api/jobs/absent/input")
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        404
    );
}
#[test]
fn progress_tracks_attempts_without_sharing_jobs() {
    let a = engine::Live::default();
    let b = engine::Live::default();
    a.event(json!({"event":"plan","stages":["packing","writing"]}));
    for id in ["packing", "writing", "packing"] {
        a.event(json!({"event":"stage","stage":id,"message":"ok"}));
    }
    assert_eq!(a.status()["stage"]["attempt"], 2);
    assert_eq!(a.status()["stage"]["history"].as_array().unwrap().len(), 3);
    assert!(b.status()["stage"].is_null());
}

#[test]
fn cold_web_jobs_forecast_window_schedule_and_ams_without_child_processes() {
    use crate::{
        engine::{Live, Task},
        request::Kind,
    };
    use goat_packer::{
        first_layer::{ProjectSettings, SlicerBuild},
        print_forecast::project_prefixes,
        scheduler::object_count_3mf,
    };
    let project = include_bytes!("../../../tests/fixtures/native-p1s.3mf");
    let settings = ProjectSettings::from_json(
        &serde_json::from_slice(include_bytes!(
            "../../../tests/fixtures/native-p1s-settings.json"
        ))
        .unwrap(),
    );
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.3mf");
    fs::write(&source, project).unwrap();
    let first = project_prefixes(&source, &settings, SlicerBuild::BambuStudio, 0.).unwrap()[0]
        .slicer_total_seconds;
    let mut profile: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../tests/fixtures/profiles/corner_bed.json"
    ))
    .unwrap();
    goat_packer::project_settings_edit::edit_project_settings_in_3mf(&source, |settings| {
        settings["printer_model"] = profile["printer_name"].clone();
        Ok(())
    })
    .unwrap();
    profile["printable_area"] = json!([0, 0, 250, 176]);
    profile["exclusion_rectangles"] = json!([]);
    profile["filament_change_seconds"] = 70.into();
    let run = |request: JobRequest, name: &str, input: &std::path::Path| {
        let dir = root.path().join(name);
        fs::create_dir(&dir).unwrap();
        fs::copy(input, dir.join("input.3mf")).unwrap();
        let live = Live::default();
        let task = Task {
            request,
            sandboxed: false,
            profile: profile.clone(),
            dir: dir.clone(),
            original: "cube.3mf".into(),
            cache: None,
        };
        let info = task
            .run(
                &live,
                Arc::new(AtomicBool::new(false)),
                1,
                Duration::from_secs(90),
            )
            .unwrap();
        (info, live.status(), dir)
    };
    let time_budget = first as f64 * 1.6;
    let (info, progress, dir) = run(
        JobRequest {
            time_window_hours: Some(time_budget / 3600.),
            time_margin_pct: Some(0.),
            precision: "fast".into(),
            ..Default::default()
        },
        "pack",
        &source,
    );
    assert_eq!(info["time"]["source"], "model");
    assert_eq!(info["objectCount"], 1);
    assert!(info["time"]["fullCount"].as_u64().unwrap() > 1);
    assert!(info["time"]["correctedSeconds"].as_f64().unwrap() <= time_budget);
    let packed = dir.join("packed.3mf");
    assert_eq!(object_count_3mf(&packed).unwrap(), 1);
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("packed.verification.json")).unwrap()).unwrap();
    assert_eq!(report["final_sliced"], false);
    assert!(
        progress["stage"]["planned"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| !s.as_str().unwrap().contains("slice"))
    );
    let (info, progress, dir) = run(
        JobRequest {
            kind: Kind::Schedule,
            bench_mode: "full".into(),
            ..Default::default()
        },
        "schedule",
        &packed,
    );
    assert_eq!(info["source"], "model");
    assert_eq!(
        progress["stage"]["visited"],
        json!(["estimating", "scheduling"])
    );
    assert_eq!(progress["stage"]["visited"], progress["stage"]["planned"]);
    for name in ["schedule.csv", "schedule.xlsx", "plates.3mf", "report.json"] {
        assert!(dir.join(name).is_file());
    }
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["benchmarks"][0]["origin"], "Model");
    assert!(report["benchmarks"][0]["filament_grams"].as_f64().unwrap() > 0.);
    let (info, _, dir) = run(
        JobRequest {
            kind: Kind::Calibration,
            ..Default::default()
        },
        "calibration",
        &source,
    );
    assert_eq!(info["source"], "model");
    assert!(info["changesSliced"].is_null());
    assert_eq!(info["changesExpected"], 10);
    assert!(
        info["estimateBSeconds"].as_u64().unwrap() > info["estimateASeconds"].as_u64().unwrap()
    );
    for name in [
        "calib_A.3mf",
        "calib_B.3mf",
        "calibration.json",
        "instructions.md",
    ] {
        assert!(dir.join("out").join(name).is_file());
    }
}

#[test]
fn web_context_without_slicer_capability_refuses_commands() {
    let dir = tempfile::tempdir().unwrap();
    let cx = Execution {
        on_event: Arc::new(|_| {}),
        cancelled: Arc::new(AtomicBool::new(false)),
        deadline: Instant::now() + Duration::from_secs(5),
        directory: dir.path().into(),
        slicer_program: None,
    };
    let mut allowed = cx.clone();
    allowed.slicer_program = Some(dir.path().join("slicer"));
    allowed.enter(|| {
        assert!(goat_packer::execution::program_allowed(
            dir.path().join("slicer").as_os_str()
        ));
        assert!(!goat_packer::execution::program_allowed(
            dir.path().join("other").as_os_str()
        ));
        assert!(!goat_packer::execution::program_allowed(
            std::ffi::OsStr::new("slicer")
        ));
    });
    cx.enter(|| {
        let e = goat_packer::process_output::bounded_output(&mut std::process::Command::new(
            dir.path().join("not-installed"),
        ))
        .unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
    });
}

#[test]
fn long_display_names_survive_upload_and_keep_a_portable_download_suffix() {
    let original = format!("{}.3mf", "деталь".repeat(40));
    assert_eq!(catalog::filename(&original).unwrap(), original);
    let download = engine::download_name(&original, "packed.3mf");
    assert!(download.len() <= 255 && download.ends_with("-packed.3mf"));
    assert!(catalog::filename(&format!("{}.3mf", "d".repeat(252))).is_err());
}
