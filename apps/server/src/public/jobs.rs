use super::*;
use crate::{catalog, request::JobRequest};
use auth::Actor;
use axum::{
    extract::{Path, Query},
    http::HeaderMap,
    routing::post,
};
use chrono::{DateTime, Utc};
#[derive(sqlx::FromRow)]
pub(super) struct Job {
    pub profile_id: String,
    pub id: String,
    pub owner_id: String,
    pub kind: String,
    pub status: String,
    pub input_blob_id: String,
    pub original_name: String,
    pub profile_json: String,
    pub params_json: String,
    pub phase: String,
    pub progress: i32,
    pub message: Option<String>,
    pub error: Option<String>,
    pub result_json: Option<String>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub stage_json: Option<String>,
    pub layout_json: Option<String>,
    pub fence: i64,
    pub reserved_bytes: i64,
}
#[derive(sqlx::FromRow)]
struct File {
    id: String,
    download_name: String,
    size_bytes: i64,
    object_key: String,
}
async fn create(
    State(s): State<S>,
    a: Actor,
    h: HeaderMap,
    Json(r): Json<JobRequest>,
) -> Result<Data> {
    r.validate()?;
    let key = h
        .get("Idempotency-Key")
        .and_then(|v| v.to_str().ok())
        .filter(|k| {
            (8..=100).contains(&k.len())
                && k.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        })
        .ok_or_else(|| Error::bad("Нужен Idempotency-Key"))?;
    let hash = auth::hash(serde_json::to_vec(&r).map_err(Error::internal)?);
    let mut tx = s.locked().await?;
    s.admit(&mut tx).await?;
    let existing: Option<(String, String, String)> = sqlx::query_as(
        "select id,request_hash,params_json from queue_jobs where owner_id=$1 and request_key=$2",
    )
    .bind(&a.id)
    .bind(key)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id, digest, params)) = existing {
        if digest != hash
            && serde_json::from_str::<JobRequest>(&params)
                .ok()
                .and_then(|p| serde_json::to_value(p).ok())
                != serde_json::to_value(&r).ok()
        {
            return Err(Error::conflict("Ключ уже использован для другого запроса"));
        }
        return Ok(Json(json!({"jobId":id})));
    }
    let (blob, original, profile) = if let Some(f) = &r.file_id {
        let u: uploads::Upload = sqlx::query_as(
            "select * from uploads where id=$1 and owner_id=$2
         and state='READY' and (expires_at is null or expires_at>now())",
        )
        .bind(f)
        .bind(&a.id)
        .fetch_one(&mut *tx)
        .await?;
        let profile = r.snapshot(&s.catalog, &u.info())?;
        (
            u.blob_id.ok_or_else(Error::missing)?,
            u.original_name,
            profile,
        )
    } else {
        let p: Job = sqlx::query_as(
            "select * from queue_jobs where id=$1 and owner_id=$2
         and status='SUCCEEDED' and kind='PACK' and profile_id=$3
         and (expires_at is null or expires_at>now())",
        )
        .bind(&r.pack_job_id)
        .bind(&a.id)
        .bind(&r.profile_id)
        .fetch_one(&mut *tx)
        .await?;
        let f: File =
            sqlx::query_as("select * from artifacts where job_id=$1 and name='packed.3mf'")
                .bind(p.id)
                .fetch_one(&mut *tx)
                .await?;
        let blob:String=sqlx::query_scalar("insert into blobs(id,sha256,size_bytes,object_key,created_at) values($1,$2,$3,$4,now())
         on conflict(object_key) do update set object_key=excluded.object_key
         returning id").bind(crate::id()).bind(format!("artifact:{}",f.id)).bind(f.size_bytes).bind(f.object_key).fetch_one(&mut *tx).await?;
        (
            blob,
            std::path::Path::new(&p.original_name)
                .with_extension("3mf")
                .to_string_lossy()
                .to_string(),
            serde_json::from_str(&p.profile_json).map_err(Error::internal)?,
        )
    };
    // Legacy benchMode values are accepted, but every web request uses the same native forecast.
    let reserved = 50_i64 << 20;
    maintenance::space(&s, &mut tx, &a, reserved).await?;
    let queued:i64=sqlx::query_scalar("select count(*) from queue_jobs where status in ('QUEUED','LOST','RETRY_WAIT','RUNNING','FINALIZING')").fetch_one(&mut *tx).await?;
    if queued >= s.cfg.max_queue {
        return Err(Error(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            "QUEUE_BUSY",
            "Очередь заполнена".into(),
        ));
    }
    let seconds = s.cfg.timeout.as_secs() as i64;
    let day: chrono::NaiveDate = sqlx::query_scalar("select current_date")
        .fetch_one(&mut *tx)
        .await?;
    if s.cfg.limits {
        let (active,daily):(i64,i64)=sqlx::query_as("select count(*) filter(where status in ('QUEUED','LOST','RETRY_WAIT','RUNNING','FINALIZING')),count(*)
         filter(where created_at>now()-interval '1 day') from queue_jobs
         where owner_id=$1").bind(&a.id).fetch_one(&mut *tx).await?;
        if active >= 4 || daily >= 10 {
            return Err(Error::quota("Достигнут лимит задач"));
        }
    }
    for (owner, limit) in [("GLOBAL", s.cfg.global_seconds), (&a.id, 10800)] {
        let used: i64 = sqlx::query_scalar(
            "insert into compute_budgets(owner_id,day,reserved_seconds) values($1,$2,$3)
         on conflict(owner_id,day) do update set
         reserved_seconds=compute_budgets.reserved_seconds+excluded.reserved_seconds
         returning reserved_seconds+used_seconds",
        )
        .bind(owner)
        .bind(day)
        .bind(seconds)
        .fetch_one(&mut *tx)
        .await?;
        if s.cfg.limits && used > limit {
            return Err(Error::quota("Исчерпан суточный вычислительный бюджет"));
        }
    }
    let id = crate::id();
    let token = auth::token();
    sqlx::query("insert into
         queue_jobs(id,owner_id,kind,status,input_blob_id,original_name,profile_id,profile_json,params_json,request_key,request_hash,read_token_hash,phase,created_at,reserved_bytes,compute_reserved_seconds,budget_day)
         values($1,$2,$3,'QUEUED',$4,$5,$6,$7,$8,$9,$10,$11,'upload',now(),$12,$13,$14)").bind(&id).bind(&a.id).bind(r.kind.label().to_uppercase()).bind(blob).bind(original).bind(profile["id"].as_str().ok_or_else(Error::missing)?).bind(profile.to_string()).bind(serde_json::to_string(&r).map_err(Error::internal)?).bind(key).bind(hash).bind(auth::hash(&token)).bind(reserved).bind(seconds).bind(day).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(json!({"jobId":id,"readToken":token})))
}
fn header_token(h: &HeaderMap) -> Option<&str> {
    h.get("X-Job-Token")?
        .to_str()
        .ok()
        .filter(|s| s.len() <= 100)
}
async fn readable(db: &PgPool, a: &Actor, id: &str, t: Option<&str>) -> Result<Job> {
    Ok(sqlx::query_as(
        "select j.* from queue_jobs j join principals p on p.id=j.owner_id
         where j.id=$1 and not p.blocked and (j.expires_at is null or j.expires_at>now())
         and (j.owner_id=$2 or j.read_token_hash=$3 or exists(select 1
         from read_grants g where g.job_id=j.id and g.owner_id=$2
         and g.expires_at>now()))",
    )
    .bind(id)
    .bind(&a.id)
    .bind(t.map(auth::hash))
    .fetch_one(db)
    .await?)
}
fn decoded(s: &Option<String>) -> Value {
    s.as_deref()
        .and_then(|x| serde_json::from_str(x).ok())
        .unwrap_or_default()
}
async fn view(s: &S, a: &Actor, j: Job, debug: bool, detail: bool) -> Result<Value> {
    let files: Vec<File> = sqlx::query_as(
        "select * from artifacts where job_id=$1 and ($2 or not debug) order by name",
    )
    .bind(&j.id)
    .bind(debug)
    .fetch_all(&s.db)
    .await?;
    let status = j.status.as_str();
    let position: Option<i64> = if matches!(status, "QUEUED" | "RETRY_WAIT" | "LOST") {
        Some(
            sqlx::query_scalar::<_, i64>(
                "select count(*)+1 from queue_jobs where status in ('QUEUED','RETRY_WAIT','LOST')
         and (created_at,id)<($1,$2)",
            )
            .bind(j.created_at)
            .bind(&j.id)
            .fetch_one(&s.db)
            .await?,
        )
    } else {
        None
    };
    let kind = j.kind.to_lowercase();
    let result = decoded(&j.result_json);
    let mut stage = decoded(&j.stage_json);
    if !stage.is_null() {
        if let Some(t) = stage["startedAtMs"].as_i64() {
            stage["elapsedSeconds"] =
                ((j.finished_at.unwrap_or_else(Utc::now).timestamp_millis() - t).max(0) / 1000)
                    .into()
        }
    }
    let mut v = json!({"jobId":j.id,"canManage":a.id==j.owner_id,"originalName":j.original_name,"kind":kind,"status":status,"phase":j.phase,"progressPercent":j.progress,"phaseMessage":j.message,"error":j.error,"createdAt":j.created_at,"finishedAt":j.finished_at,"expiresAt":j.expires_at,"queuePosition":position,"stage":stage,"artifacts":files.into_iter().map(|f|json!({"id":f.id,"name":f.download_name,"sizeBytes":f.size_bytes,"downloadUrl":format!("/api/v2/jobs/{}/artifacts/{}/download",j.id,f.id)})).collect::<Vec<_>>(),"pack":null,"schedule":null,"calibration":null});
    if let Some(position) = position {
        let load = wait::Load::read(s, &j.kind, &j.profile_id, None).await?;
        let seconds = load.seconds(position - 1);
        v["estimatedWaitSeconds"] = json!(seconds);
        v["estimatedWaitFromSeconds"] = json!(seconds.map(|s| s / 2));
        v["estimatedWaitToSeconds"] = json!(seconds.map(|s| s * 2 + 10));
        v["estimateReason"] = json!(if load.slots == 0 {
            "Нет доступных исполнителей или очередь на паузе"
        } else if seconds.is_none() {
            "Недостаточно измерений для надёжной оценки"
        } else {
            "Приблизительно по медиане последних задач"
        });
    }
    v[&kind] = result;
    if detail {
        v["layout"] = decoded(&j.layout_json);
        if j.kind == "PACK" {
            v["profile"] =
                catalog::dto(&serde_json::from_str(&j.profile_json).map_err(Error::internal)?);
            v["params"] = serde_json::from_str(&j.params_json).map_err(Error::internal)?
        }
    }
    Ok(v)
}
async fn get_job(
    State(s): State<S>,
    a: Actor,
    Path(id): Path<String>,
    Query(q): Query<Filter>,
    h: HeaderMap,
) -> Result<Data> {
    let j = readable(&s.db, &a, &id, header_token(&h)).await?;
    Ok(Json(view(&s, &a, j, q.debug, true).await?))
}
async fn list(State(s): State<S>, a: Actor, Query(q): Query<Filter>) -> Result<Data> {
    let total: i64 = sqlx::query_scalar("select count(*) from queue_jobs where owner_id=$1")
        .bind(&a.id)
        .fetch_one(&s.db)
        .await?;
    let rows: Vec<Job> = sqlx::query_as(
        "select * from queue_jobs where owner_id=$1 order by created_at desc,id limit 20 offset $2",
    )
    .bind(&a.id)
    .bind(q.offset(20)?)
    .fetch_all(&s.db)
    .await?;
    let mut v = vec![];
    for j in rows {
        v.push(view(&s, &a, j, false, false).await?)
    }
    Ok(Json(json!({"items":v,"total":total})))
}
async fn remove(State(s): State<S>, a: Actor, Path(id): Path<String>) -> Result<Data> {
    stop_or_delete(&s, a, id, true).await
}

async fn cancel(State(s): State<S>, a: Actor, Path(id): Path<String>) -> Result<Data> {
    stop_or_delete(&s, a, id, false).await
}

// A stale Cancel click must never delete a result that just finished.
async fn stop_or_delete(s: &S, a: Actor, id: String, delete_finished: bool) -> Result<Data> {
    let mut tx = s.locked().await?;
    let status: String =
        sqlx::query_scalar("select status from queue_jobs where id=$1 and owner_id=$2 for update")
            .bind(&id)
            .bind(&a.id)
            .fetch_one(&mut *tx)
            .await?;
    match status.as_str() {
        "QUEUED" | "LOST" | "RETRY_WAIT" => {
            maintenance::finish(&mut tx, &id, "CANCELLED", None, None).await?
        }
        "RUNNING" | "FINALIZING" => {
            sqlx::query("update queue_jobs set cancel_requested=true where id=$1")
                .bind(&id)
                .execute(&mut *tx)
                .await?;
        }
        _ if delete_finished => maintenance::delete_job(&mut tx, &id).await?,
        _ => {}
    };
    tx.commit().await?;
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Access {
    job_id: String,
    token: String,
}
async fn grant(State(s): State<S>, a: Actor, Json(v): Json<Access>) -> Result<Data> {
    let mut tx = s.locked().await?;
    sqlx::query("insert into read_grants(owner_id,job_id,expires_at) select $1,j.id,coalesce(j.expires_at,now()+interval
         '1 day') from queue_jobs j join principals p on p.id=j.owner_id
         where j.id=$2 and not p.blocked and (j.expires_at is null or j.expires_at>now())
         and j.read_token_hash=$3 on conflict(owner_id,job_id) do update
         set expires_at=excluded.expires_at returning job_id").bind(&a.id).bind(v.job_id).bind(auth::hash(v.token)).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(json!({})))
}
async fn share(State(s): State<S>, a: Actor, Path(id): Path<String>) -> Result<Data> {
    let mut tx = s.locked().await?;
    let t = auth::token();
    sqlx::query(
        "update queue_jobs set read_token_hash=$3 where id=$1 and owner_id=$2 returning id",
    )
    .bind(&id)
    .bind(a.id)
    .bind(auth::hash(&t))
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("delete from read_grants where job_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({"readToken":t,"token":t})))
}
async fn source(s: &S, a: &Actor, id: &str, token: Option<&str>) -> Result<(String, String)> {
    let j = readable(&s.db, a, id, token).await?;
    let key = sqlx::query_scalar("select object_key from blobs where id=$1")
        .bind(j.input_blob_id)
        .fetch_one(&s.db)
        .await?;
    Ok((key, j.original_name))
}
async fn artifact(
    s: &S,
    a: &Actor,
    id: &str,
    f: &str,
    token: Option<&str>,
) -> Result<(String, String)> {
    readable(&s.db, a, id, token).await?;
    Ok(
        sqlx::query_as("select object_key,download_name from artifacts where id=$1 and job_id=$2")
            .bind(f)
            .bind(id)
            .fetch_one(&s.db)
            .await?,
    )
}
async fn source_link(
    State(s): State<S>,
    a: Actor,
    Path(id): Path<String>,
    h: HeaderMap,
) -> Result<Data> {
    let (k, _) = source(&s, &a, &id, header_token(&h)).await?;
    s.link(&k, format!("/api/v2/jobs/{id}/input/file")).await
}
async fn source_file(State(s): State<S>, a: Actor, Path(id): Path<String>) -> Result<Response> {
    let (k, n) = source(&s, &a, &id, None).await?;
    s.download(&k, &n).await
}
async fn file_link(
    State(s): State<S>,
    a: Actor,
    Path((id, f)): Path<(String, String)>,
    h: HeaderMap,
) -> Result<Data> {
    let (k, _) = artifact(&s, &a, &id, &f, header_token(&h)).await?;
    s.link(&k, format!("/api/v2/jobs/{id}/artifacts/{f}/file"))
        .await
}
async fn file(
    State(s): State<S>,
    a: Actor,
    Path((id, f)): Path<(String, String)>,
) -> Result<Response> {
    let (k, n) = artifact(&s, &a, &id, &f, None).await?;
    s.download(&k, &n).await
}
pub(super) fn routes() -> Router<S> {
    Router::new()
        .route(
            "/profiles",
            get(|_: Actor, State(s): State<S>| async move { Json(s.catalog.list()) }),
        )
        .route(
            "/profiles/{id}/packer-profile",
            get(
                |_: Actor, State(s): State<S>, Path(id): Path<String>, Query(q): Query<Filter>| async move {
                    let mut p = s.catalog.get(&id)?;
                    if let Some(k) = q.slicer.filter(|v| !v.is_empty()) {
                        catalog::select(&mut p, &k)?;
                    }
                    Ok::<_, Error>(Json(p))
                },
            ),
        )
        .route("/access", post(grant))
        .route("/jobs", post(create).get(list))
        .route("/jobs/{id}", get(get_job).delete(remove))
        .route("/jobs/{id}/cancel", post(cancel))
        .route("/jobs/{id}/share", post(share))
        .route("/jobs/{id}/input/download", post(source_link))
        .route("/jobs/{id}/input/file", get(source_file))
        .route("/jobs/{id}/artifacts/{f}/download", post(file_link))
        .route("/jobs/{id}/artifacts/{f}/file", get(file))
}
