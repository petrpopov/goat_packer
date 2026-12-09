use super::auth::Actor;
use super::*;
use crate::catalog;
use axum::{
    body::to_bytes,
    extract::{Path, Request},
    routing::post,
};
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
#[derive(sqlx::FromRow)]
pub(super) struct Upload {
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
        v
    }
}
async fn challenge(State(s): State<S>, a: Actor) -> Result<Data> {
    let id = crate::id();
    let salt = auth::token();
    let difficulty = if s.cfg.proof { 16i32 } else { 1 };
    let expires:DateTime<Utc>=sqlx::query_scalar("insert into bot_challenges(id,owner_id,salt,difficulty,expires_at) values($1,$2,$3,$4,now()+interval
         '2 minutes') returning expires_at").bind(&id).bind(a.id).bind(&salt).bind(difficulty).fetch_one(&s.db).await?;
    Ok(Json(
        json!({"id":id,"salt":salt,"difficulty":difficulty,"expiresAt":expires}),
    ))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Intent {
    name: String,
    size_bytes: i64,
    challenge_id: Option<String>,
    nonce: Option<String>,
}
async fn reserve(State(s): State<S>, a: Actor, Json(v): Json<Intent>) -> Result<Data> {
    let name = catalog::filename(&v.name)?;
    if !(1..=s.cfg.max_upload).contains(&v.size_bytes) {
        return Err(Error::big());
    }
    let mut tx = s.locked().await?;
    s.admit(&mut tx).await?;
    if s.cfg.proof {
        let id = v.challenge_id.ok_or_else(Error::denied)?;
        let n = v
            .nonce
            .filter(|n| n.len() <= 64)
            .ok_or_else(Error::denied)?;
        let (salt, diff): (String, i32) = sqlx::query_as(
            "update bot_challenges set used=true where id=$1 and owner_id=$2
         and not used and expires_at>now() returning salt,difficulty",
        )
        .bind(&id)
        .bind(&a.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(Error::denied)?;
        let bits = u32::from_be_bytes(
            Sha256::digest(format!("{id}:{salt}:{n}"))[..4]
                .try_into()
                .unwrap(),
        )
        .leading_zeros();
        if bits < diff as u32 {
            return Err(Error::bad("Проверка загрузки не пройдена"));
        }
    }
    let (total, own): (i64, i64) = sqlx::query_as(
        "select count(*),count(*) filter(where owner_id=$1)
         from uploads where state in ('UPLOADING','RECEIVING')
         and expires_at>now()",
    )
    .bind(&a.id)
    .fetch_one(&mut *tx)
    .await?;
    if total >= 2 || own > 0 {
        return Err(Error::quota("Все места загрузки заняты"));
    }
    maintenance::space(&s, &mut tx, &a, v.size_bytes).await?;
    let f: Upload = sqlx::query_as(
        "insert into uploads(id,owner_id,original_name,expected_bytes,state,created_at,expires_at)
         values($1,$2,$3,$4,'UPLOADING',now(),now()+interval '5 minutes')
         returning *",
    )
    .bind(crate::id())
    .bind(&a.id)
    .bind(name)
    .bind(v.size_bytes)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(f.dto()))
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
        "update uploads set state='RECEIVING' where id=$1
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
        expires_at=case when p.kind='GUEST' then now()+interval '1 day' end
        from principals p where u.id=$1 and p.id=u.owner_id and not p.blocked and u.state='RECEIVING' and u.expires_at>now() returning u.*")
        .bind(id).bind(blob).bind(info["printerModel"].as_str()).bind(info["profileId"].as_str())
        .bind(info.get("projectBed").filter(|v| !v.is_null()).map(Value::to_string)).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(row.dto()))
}
async fn list(State(s): State<S>, a: Actor) -> Result<Data> {
    let rows:Vec<Upload>=sqlx::query_as("select * from uploads where owner_id=$1 and (expires_at is null or expires_at>now()) order by
         created_at desc limit 100").bind(a.id).fetch_all(&s.db).await?;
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
pub(super) fn routes() -> Router<S> {
    Router::new().route("/challenges",post(challenge)).route("/uploads",get(list).post(reserve)).route("/uploads/{id}/content",axum::routing::put(content)).route("/uploads/{id}",get(|State(s):State<S>,a:Actor,Path(id):Path<String>|async move{let row:Upload=sqlx::query_as("select * from uploads where owner_id=$1 and id=$2 and (expires_at is null or expires_at>now())").bind(a.id).bind(id).fetch_one(&s.db).await?;Ok::<_,Error>(Json(row.dto()))}).delete(remove))
}
