//! Single-user loopback API: no database, accounts, S3, or external runner required.
use crate::{
    catalog::{self, Catalog},
    config::Config,
    engine::{self, Live, Task},
    error::{Error, Result},
    request::{JobRequest, Kind},
};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    response::Response,
    routing::{get, post},
};
use chrono::Utc;
use serde_json::{Value as V, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
type S = Arc<Local>;
struct Local {
    config: Arc<Config>,
    catalog: Arc<Catalog>,
    jobs: Mutex<HashMap<String, Arc<Job>>>,
    slots: Arc<Semaphore>,
}
struct Job {
    dir: tempfile::TempDir,
    stop: Arc<AtomicBool>,
    cancelled: tokio::sync::Notify,
    live: Live,
    view: Mutex<V>,
    original: String,
    kind: Kind,
    profile: V,
    created: Instant,
}
impl Local {
    fn job(&self, id: &str) -> Result<Arc<Job>> {
        self.jobs
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(Error::missing)
    }
}
pub fn router(config: Arc<Config>, catalog: Arc<Catalog>) -> Router {
    let limit = config.max_upload as usize;
    let slots = Arc::new(Semaphore::new(config.parallel));
    let s = Arc::new(Local {
        config,
        catalog,
        jobs: Mutex::new(HashMap::new()),
        slots,
    });
    Router::new()
        .route(
            "/api/profiles",
            get(|State(s): State<S>| async move { Json(s.catalog.list()) }),
        )
        .route("/api/profiles/detect", post(detect))
        .route("/api/{kind}/jobs", post(start))
        .route("/api/jobs/{id}", get(status).delete(cancel))
        .route("/api/jobs/{id}/input", get(input))
        .route("/api/jobs/{id}/artifacts/{name}", get(artifact))
        .layer(DefaultBodyLimit::max(limit + (1 << 20)))
        .with_state(s)
}
struct Form {
    file: Option<(String, Bytes)>,
    params: V,
}
async fn form(mut m: Multipart, max: i64) -> Result<Form> {
    let mut params = json!({});
    let mut bed = json!({});
    let mut file = None;
    let mut parts = 0;
    while let Some(f) = m.next_field().await.map_err(Error::bad)? {
        parts += 1;
        if parts > 48 {
            return Err(Error::bad("Слишком много полей"));
        }
        let key = f.name().unwrap_or_default().to_owned();
        if key == "file" {
            let name = catalog::filename(f.file_name().unwrap_or_default())?;
            let bytes = f.bytes().await.map_err(Error::bad)?;
            if bytes.len() > max as usize {
                return Err(Error::big());
            }
            if file.replace((name, bytes)).is_some() {
                return Err(Error::bad("Нужен один файл"));
            }
        } else {
            let text = f.text().await.map_err(Error::bad)?;
            if text.len() > 1000 {
                return Err(Error::bad("Поле слишком длинное"));
            }
            if let Some(field) = key.strip_prefix("custom") {
                bed[field.to_lowercase()] = json!(text.parse::<f64>().map_err(Error::bad)?)
            } else {
                params[&key] = match key.as_str() {
                    "clearance" | "attempts" | "edgeMargin" | "towerWidth" | "timeWindowHours"
                    | "turnaroundMin" | "prepMin" | "changeSeconds" | "timeMarginPct"
                    | "orientationDeg" | "supportOverlapMm" | "amsCorrection" | "autoOrient" => {
                        serde_json::from_str(&text).map_err(Error::bad)?
                    }
                    _ => text.into(),
                }
            }
        }
    }
    if bed != json!({}) {
        params["customBed"] = bed
    }
    Ok(Form { file, params })
}
async fn inspected(c: Arc<Catalog>, name: String, bytes: Bytes) -> Result<V> {
    tokio::task::spawn_blocking(move || catalog::inspect(&c, &name, &bytes))
        .await
        .map_err(Error::internal)?
}
async fn detect(State(s): State<S>, m: Multipart) -> Result<Json<V>> {
    let (n, b) = form(m, s.config.max_upload)
        .await?
        .file
        .ok_or_else(|| Error::bad("Нет файла"))?;
    Ok(Json(inspected(s.catalog.clone(), n, b).await?))
}
async fn start(State(s): State<S>, Path(kind): Path<String>, m: Multipart) -> Result<Json<V>> {
    let mut f = form(m, s.config.max_upload).await?;
    f.params["kind"] = kind.to_uppercase().into();
    if f.file.is_some() {
        f.params["fileId"] = "local-upload".into()
    }
    let r: JobRequest = serde_json::from_value(f.params).map_err(Error::bad)?;
    r.validate()?;
    let dir = tempfile::Builder::new()
        .prefix("job-")
        .tempdir_in(&s.config.root)?;
    let (original, profile) = if let Some((n, b)) = f.file {
        let v = inspected(s.catalog.clone(), n.clone(), b.clone()).await?;
        let p = r.snapshot(&s.catalog, &v)?;
        tokio::fs::write(engine::input(dir.path(), &n), b).await?;
        (n, p)
    } else {
        let parent = s.job(r.pack_job_id.as_deref().unwrap_or_default())?;
        let name = PathBuf::from(&parent.original)
            .with_extension("3mf")
            .to_string_lossy()
            .into_owned();
        let p = {
            let v = parent.view.lock().unwrap();
            if parent.kind != Kind::Pack
                || v["status"] != "SUCCEEDED"
                || v["profile"]["id"] != r.profile_id
            {
                return Err(Error::bad("Нужна готовая упаковка того же принтера"));
            }
            parent.profile.clone()
        };
        tokio::fs::copy(
            parent.dir.path().join("packed.3mf"),
            dir.path().join("input.3mf"),
        )
        .await?;
        (name, p)
    };
    let id = crate::id();
    let view = json!({"jobId":id,"kind":kind,"status":"QUEUED","phase":"upload","phaseMessage":null,"progressPercent":0,"createdAt":Utc::now(),"finishedAt":null,"error":null,"artifacts":[],"pack":null,"schedule":null,"calibration":null,"originalName":original,"profile":catalog::dto(&profile),"params":r,"canManage":true});
    let job = Arc::new(Job {
        dir,
        live: Default::default(),
        stop: Default::default(),
        cancelled: Default::default(),
        view: Mutex::new(view),
        kind: r.kind,
        original: original.clone(),
        profile: profile.clone(),
        created: Instant::now(),
    });
    {
        let mut jobs = s.jobs.lock().unwrap();
        jobs.retain(|_, j| {
            j.created.elapsed() < Duration::from_secs(86400)
                || j.view.lock().unwrap()["finishedAt"].is_null()
        });
        if jobs.len() >= 200
            || jobs
                .values()
                .filter(|j| j.view.lock().unwrap()["finishedAt"].is_null())
                .count()
                >= s.config.max_queue as usize
        {
            return Err(Error::quota("Очередь заполнена"));
        }
        jobs.insert(id.clone(), job.clone());
    }
    let task = Task {
        sandboxed: false,
        request: r,
        profile,
        original,
        dir: job.dir.path().into(),
        cache: None,
    };
    let jid = id.clone();
    tokio::spawn(async move {
        let _slot = tokio::select! {
            _ = job.cancelled.notified() => return,
            slot = s.slots.clone().acquire_owned() => slot.unwrap(),
        };
        {
            let mut view = job.view.lock().unwrap();
            if job.stop.load(Ordering::Relaxed) {
                return;
            }
            view["status"] = "RUNNING".into();
        }
        let j = job.clone();
        let result = tokio::task::spawn_blocking(move || {
            task.run(&j.live, j.stop.clone(), s.config.threads, s.config.timeout)
        })
        .await;
        let mut v = job.view.lock().unwrap();
        v["finishedAt"] = json!(Utc::now());
        if job.stop.load(Ordering::Relaxed) {
            v["status"] = "CANCELLED".into();
            return;
        }
        match result {
            Ok(Ok(result)) => {
                v["status"] = "SUCCEEDED".into();
                v[job.kind.label()] = result;
                v["phase"] = "writing".into();
                v["progressPercent"] = 100.into();
                v["artifacts"]=json!(engine::artifacts(job.kind).iter().filter_map(|(name,path,_)|{let size=job.dir.path().join(path).symlink_metadata().ok()?;size.is_file().then(||json!({"name":name,"sizeBytes":size.len(),"downloadUrl":format!("/api/jobs/{jid}/artifacts/{name}")}))}).collect::<Vec<_>>())
            }
            err => {
                v["status"] = "FAILED".into();
                v["error"] = format!(
                    "{}",
                    match err {
                        Ok(Err(e)) => e.to_string(),
                        _ => "Ошибка исполнения".into(),
                    }
                )
                .into()
            }
        }
    });
    Ok(Json(json!({"jobId":id})))
}
async fn status(State(s): State<S>, Path(id): Path<String>) -> Result<Json<V>> {
    let j = s.job(&id)?;
    let mut v = j.view.lock().unwrap().clone();
    if v["status"] == "QUEUED" {
        let ahead = s
            .jobs
            .lock()
            .unwrap()
            .values()
            .filter(|other| {
                other.created < j.created && other.view.lock().unwrap()["status"] == "QUEUED"
            })
            .count();
        v["queuePosition"] = json!(ahead + 1);
    }
    let live = j.live.status();
    for key in ["stage", "layout", "phaseMessage"] {
        v[key] = live[key].clone()
    }
    if v["status"] == "RUNNING" {
        v["phase"] = live["phase"].clone();
        v["progressPercent"] = live["progressPercent"].clone()
    }
    Ok(Json(v))
}
async fn cancel(State(s): State<S>, Path(id): Path<String>) -> Result<Json<V>> {
    let mut jobs = s.jobs.lock().unwrap();
    let job = jobs.get(&id).ok_or_else(Error::missing)?;
    let mut view = job.view.lock().unwrap();
    if view["finishedAt"].is_null() {
        job.stop.store(true, Ordering::Relaxed);
        if view["status"] == "QUEUED" {
            view["status"] = "CANCELLED".into();
            view["finishedAt"] = json!(Utc::now());
            job.cancelled.notify_one();
        }
    } else {
        drop(view);
        jobs.remove(&id);
    }
    Ok(Json(json!({})))
}
async fn input(State(s): State<S>, Path(id): Path<String>) -> Result<Response> {
    let j = s.job(&id)?;
    crate::file_response(&engine::input(j.dir.path(), &j.original), &j.original).await
}
async fn artifact(State(s): State<S>, Path((id, n)): Path<(String, String)>) -> Result<Response> {
    let j = s.job(&id)?;
    if j.view.lock().unwrap()["status"] != "SUCCEEDED" {
        return Err(Error::missing());
    }
    let (_, p, _) = engine::artifacts(j.kind)
        .iter()
        .find(|(k, _, _)| *k == n)
        .ok_or_else(Error::missing)?;
    crate::file_response(
        &j.dir.path().join(p),
        &engine::download_name(&j.original, &n),
    )
    .await
}
