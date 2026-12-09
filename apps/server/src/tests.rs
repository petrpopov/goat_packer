//! Contract checks without a socket, production profiles, a real slicer or PostgreSQL.
use super::*;
use crate::{
    catalog::{self, Catalog},
    request::{JobRequest, Kind},
};
use axum::{Router, body::to_bytes, http::Request};
use serde_json::{Value, json};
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
    r.pack_job_id = Some("previous".into());
    assert!(r.validate().is_err());
    r.file_id = None;
    assert!(r.validate().is_err());
    r.kind = Kind::Schedule;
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
        max_queue: 2,
        storage_limit: 1 << 28,
        secure: false,
        limits: true,
        cache: false,
        proof: false,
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
