use super::auth::Actor;
use super::*;
use crate::catalog;
use axum::{
    body::to_bytes,
    extract::{Path, Request},
};
use chrono::{DateTime, Utc};
#[derive(sqlx::FromRow)]
pub(super) struct Upload {
    #[sqlx(default)]
    queue_position: Option<i64>,
    pub id: String,
    pub original_name: String,
    pub expected_bytes: i64,
    pub state: String,
    pub profile_id: Option<String>,
    pub printer_model: Option<String>,
    pub project_bed_json: Option<String>,
    pub blob_id: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
}
impl Upload {
    pub fn info(&self) -> Value {
        json!({"kind":if catalog::stl(&self.original_name){"stl"}else{"3mf"},"profileId":self.profile_id,"printerModel":self.printer_model,"projectBed":self.project_bed_json.as_ref().and_then(|s|serde_json::from_str::<Value>(s).ok())})
    }
    fn dto(&self) -> Value {
        let mut v = self.info();
        v.as_object_mut().unwrap().extend(json!({"fileId":self.id,"originalName":self.original_name,"sizeBytes":self.expected_bytes,"state":self.state,"expiresAt":self.expires_at}).as_object().unwrap().clone());
        if let Some(position) = self.queue_position {
            v["queuePosition"] = json!(position);
        }
        v
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Intent {
    name: String,
    size_bytes: i64,
}
// Allow for the incoming body plus a copy during assembly and per-upload
// overhead (archive inspection, request buffers). This is an admission estimate.
pub(crate) fn upload_cost(bytes: i64) -> i64 {
    2 * bytes + (16 << 20)
}

#[derive(sqlx::FromRow)]
struct Ticket {
    id: String,
    owner_id: String,
    expected_bytes: i64,
    state: String,
}

// Simulate granting the oldest eligible tickets first. An owner with a transfer
// in flight cannot block other owners. An older large file cannot be starved
// by small files that happen to poll faster.
fn eligible(queue: &[Ticket], target: &str, mut budget: i64, mut room: i64) -> bool {
    let mut busy = std::collections::HashSet::new();
    for row in queue.iter().filter(|row| row.state != "WAITING") {
        busy.insert(&row.owner_id);
        budget -= upload_cost(row.expected_bytes);
        room -= 1;
    }
    for row in queue.iter().filter(|row| row.state == "WAITING") {
        if !busy.insert(&row.owner_id) {
            continue;
        }
        let cost = upload_cost(row.expected_bytes);
        if cost > budget || room <= 0 {
            return false;
        }
        if row.id == target {
            return true;
        }
        budget -= cost;
        room -= 1;
    }
    false
}

// Both admission paths hold the platform row lock only for this short
// transaction. Waiting browsers retain the file locally, not in an HTTP body.
async fn admit_upload(s: &S, tx: &mut Tx<'_>, mut file: Upload) -> Result<Data> {
    if file.state != "WAITING" {
        return Ok(Json(file.dto()));
    }
    let queue: Vec<Ticket> = sqlx::query_as(
        "select id,owner_id,expected_bytes,state from uploads
         where state in ('WAITING','UPLOADING','RECEIVING') and expires_at>now()
         order by created_at,id",
    )
    .fetch_all(&mut **tx)
    .await?;
    let jobs: i64 = sqlx::query_scalar(
        "select count(*) from queue_jobs where status in ('QUEUED','LOST','RETRY_WAIT','RUNNING','FINALIZING')",
    ).fetch_one(&mut **tx).await?;
    let position = queue
        .iter()
        .filter(|r| r.state == "WAITING")
        .position(|r| r.id == file.id)
        .ok_or_else(Error::missing)?
        + 1;
    let granted = eligible(
        &queue,
        &file.id,
        s.cfg.upload_budget,
        s.cfg.max_queue - jobs,
    );
    file = sqlx::query_as(
        "update uploads set state=$2, expires_at=now()+interval '2 minutes'
         where id=$1 and state='WAITING' returning *",
    )
    .bind(&file.id)
    .bind(if granted { "UPLOADING" } else { "WAITING" })
    .fetch_one(&mut **tx)
    .await?;
    let mut result = file.dto();
    if !granted {
        result["queuePosition"] = json!(position);
    }
    Ok(Json(result))
}

async fn reserve(State(s): State<S>, a: Actor, Json(v): Json<Intent>) -> Result<Data> {
    let name = catalog::filename(&v.name)?;
    if !(1..=s.cfg.max_upload).contains(&v.size_bytes) {
        return Err(Error::big());
    }
    let mut tx = s.locked().await?;
    s.admit(&mut tx).await?;
    maintenance::space(&s, &mut tx, &a, v.size_bytes).await?;
    let file: Upload = sqlx::query_as(
        "insert into uploads(id,owner_id,original_name,expected_bytes,state,created_at,expires_at)
         values($1,$2,$3,$4,'WAITING',clock_timestamp(),now()+interval '2 minutes')
         returning *",
    )
    .bind(crate::id())
    .bind(&a.id)
    .bind(name)
    .bind(v.size_bytes)
    .fetch_one(&mut *tx)
    .await?;
    let result = admit_upload(&s, &mut tx, file).await?;
    tx.commit().await?;
    Ok(result)
}

async fn claim(State(s): State<S>, a: Actor, Path(id): Path<String>) -> Result<Data> {
    let mut tx = s.locked().await?;
    s.admit(&mut tx).await?;
    let file: Upload = sqlx::query_as(
        "select * from uploads where id=$1 and owner_id=$2 and expires_at>now()
         and state in ('WAITING','UPLOADING')",
    )
    .bind(id)
    .bind(&a.id)
    .fetch_one(&mut *tx)
    .await?;
    let result = admit_upload(&s, &mut tx, file).await?;
    tx.commit().await?;
    Ok(result)
}

async fn content(
    State(s): State<S>,
    a: Actor,
    Path(id): Path<String>,
    req: Request,
) -> Result<Data> {
    let len = req
        .headers()
        .get("content-length")
        .and_then(|h| h.to_str().ok()?.parse::<i64>().ok())
        .ok_or_else(|| Error::bad("Нужен Content-Length"))?;
    if !(1..=s.cfg.max_upload).contains(&len) {
        return Err(Error::big());
    }
    let key = format!("inputs/{id}");
    let mut tx = s.locked().await?;
    let f: Upload = sqlx::query_as(
        "update uploads set state='RECEIVING',expires_at=now()+interval '6 minutes' where id=$1
         and owner_id=$2 and state='UPLOADING' and expires_at>now()
         and expected_bytes=$3 returning *",
    )
    .bind(&id)
    .bind(&a.id)
    .bind(len)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| Error::bad("Загрузка неактивна или размер не совпадает"))?;
    maintenance::stage(&mut tx, &key, len).await?;
    tx.commit().await?;
    let received = receive(&s, &id, &key, len, f.original_name, req).await;
    if received.is_err() {
        sqlx::query("delete from uploads where id=$1 and state='RECEIVING'")
            .bind(id)
            .execute(&s.db)
            .await?;
    }
    received
}

/// No database connection is held while a browser sends bytes or S3 stores them. The
/// staged key is collectible even if the request disconnects or another upload wins dedup.
async fn receive(s: &S, id: &str, key: &str, len: i64, name: String, req: Request) -> Result<Data> {
    let body = tokio::time::timeout(
        Duration::from_secs(300),
        to_bytes(req.into_body(), len as usize),
    )
    .await
    .map_err(|_| Error::bad("Истёк срок загрузки"))?
    .map_err(|_| Error::big())?;
    if body.len() != len as usize {
        return Err(Error::bad("Неполная загрузка"));
    }
    let catalog = s.catalog.clone();
    let (body, info, digest) = tokio::task::spawn_blocking(move || {
        let info = catalog::inspect(&catalog, &name, &body)?;
        let digest = auth::hash(&body);
        Ok::<_, Error>((body, info, digest))
    })
    .await
    .map_err(Error::internal)??;
    s.store
        .put(&Key::from(key), body.into())
        .await
        .map_err(Error::internal)?;

    let mut tx = s.locked().await?;
    let existing: Option<String> =
        sqlx::query_scalar("select id from blobs where sha256=$1 and size_bytes=$2")
            .bind(&digest)
            .bind(len)
            .fetch_optional(&mut *tx)
            .await?;
    let blob = if let Some(id) = existing {
        id
    } else {
        let id = crate::id();
        sqlx::query("insert into blobs(id,sha256,size_bytes,object_key,created_at) values($1,$2,$3,$4,now())")
            .bind(&id).bind(digest).bind(len).bind(key).execute(&mut *tx).await?;
        maintenance::unstage(&mut tx, key).await?;
        id
    };
    let row: Upload = sqlx::query_as("update uploads u set state='READY',blob_id=$2,printer_model=$3,profile_id=$4,project_bed_json=$5,
        expires_at=null
        from principals p where u.id=$1 and p.id=u.owner_id and not p.blocked and u.state='RECEIVING' and u.expires_at>now() returning u.*")
        .bind(id).bind(blob).bind(info["printerModel"].as_str()).bind(info["profileId"].as_str())
        .bind(info.get("projectBed").filter(|v| !v.is_null()).map(Value::to_string)).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(row.dto()))
}
async fn list(State(s): State<S>, a: Actor) -> Result<Data> {
    let rows: Vec<Upload> = sqlx::query_as(
        "with waiting as (
            select id, row_number() over (order by created_at,id) as queue_position
            from uploads where state='WAITING' and expires_at>now()
         )
         select u.*, w.queue_position from uploads u left join waiting w using(id)
         where u.owner_id=$1 and (u.expires_at is null or u.expires_at>now())
         order by (u.state='WAITING') desc, u.created_at desc limit 100",
    )
    .bind(a.id)
    .fetch_all(&s.db)
    .await?;
    Ok(Json(json!(
        rows.iter().map(Upload::dto).collect::<Vec<_>>()
    )))
}
async fn remove(State(s): State<S>, a: Actor, Path(id): Path<String>) -> Result<Data> {
    let mut tx = s.locked().await?;
    let n = sqlx::query("delete from uploads where id=$1 and owner_id=$2 and state!='RECEIVING'")
        .bind(id)
        .bind(a.id)
        .execute(&mut *tx)
        .await?;
    if n.rows_affected() == 0 {
        return Err(Error::missing());
    }
    tx.commit().await?;
    Ok(Json(json!({})))
}
// Unlike DELETE, never remove a completed file if the list was stale.
async fn cancel_wait(State(s): State<S>, a: Actor, Path(id): Path<String>) -> Result<Data> {
    let mut tx = s.locked().await?;
    let result = sqlx::query(
        "delete from uploads where id=$1 and owner_id=$2 and state in ('WAITING','UPLOADING')",
    )
    .bind(id)
    .bind(a.id)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() == 0 {
        return Err(Error::missing());
    }
    tx.commit().await?;
    Ok(Json(json!({})))
}

async fn get_upload(State(s): State<S>, a: Actor, Path(id): Path<String>) -> Result<Data> {
    let row: Upload = sqlx::query_as(
        "select * from uploads where owner_id=$1 and id=$2 and (expires_at is null or expires_at>now())",
    ).bind(a.id).bind(id).fetch_one(&s.db).await?;
    Ok(Json(row.dto()))
}

pub(super) fn routes() -> Router<S> {
    Router::new()
        .route("/uploads", get(list).post(reserve))
        .route("/uploads/{id}/cancel", axum::routing::post(cancel_wait))
        .route("/uploads/{id}/claim", axum::routing::post(claim))
        .route("/uploads/{id}/content", axum::routing::put(content))
        .route("/uploads/{id}", get(get_upload).delete(remove))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ticket(name: &str, owner: &str, size: i64, state: &str) -> Ticket {
        Ticket {
            id: name.into(),
            owner_id: owner.into(),
            expected_bytes: size << 20,
            state: state.into(),
        }
    }

    #[test]
    fn small_uploads_share_space_and_large_ones_wait_in_order() {
        let q = [
            ticket("1", "a", 50, "RECEIVING"),
            ticket("2", "b", 50, "UPLOADING"),
            ticket("3", "c", 1, "WAITING"),
            ticket("4", "d", 50, "WAITING"),
            ticket("5", "e", 1, "WAITING"),
        ];
        assert!(eligible(&q, "3", 256 << 20, 20));
        assert!(!eligible(&q, "4", 256 << 20, 20));
        assert!(!eligible(&q, "5", 256 << 20, 20));
        assert!(eligible(&q[1..], "4", 256 << 20, 20));
        assert!(!eligible(&q, "3", 256 << 20, 2));
    }

    #[test]
    fn one_owner_cannot_monopolize_uploads() {
        let q = [
            ticket("1", "a", 10, "UPLOADING"),
            ticket("2", "a", 10, "WAITING"),
            ticket("3", "b", 10, "WAITING"),
        ];
        assert!(!eligible(&q, "2", 256 << 20, 20));
        assert!(eligible(&q, "3", 256 << 20, 20));
        assert!(eligible(&q[1..], "2", 256 << 20, 20));
    }
}
