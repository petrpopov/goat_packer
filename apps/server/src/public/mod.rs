//! Axum API and native worker share the legacy V9 data model. The same binary can serve
//! both roles or just one. In production the HTTP service has no access to the slicer sandbox.
mod admin;
mod auth;
mod cache;
mod jobs;
mod maintenance;
mod uploads;
pub(crate) use uploads::upload_cost;
mod wait;
mod worker;
use crate::{
    catalog::Catalog,
    config::{Config, var},
    error::{Error, Result},
};
use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, State},
    http::Method,
    response::Response,
    routing::get,
};
use object_store::{
    ObjectStore,
    aws::{AmazonS3, AmazonS3Builder},
    local::LocalFileSystem,
    path::Path as Key,
    signer::Signer,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{
    PgPool, Postgres, Transaction,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{str::FromStr, sync::Arc, time::Duration};
type S = Arc<Platform>;
type Tx<'a> = Transaction<'a, Postgres>;
type Data = Json<Value>;
struct Platform {
    cfg: Arc<Config>,
    catalog: Arc<Catalog>,
    db: PgPool,
    store: Arc<dyn ObjectStore>,
    signer: Option<AmazonS3>,
    hash_slots: tokio::sync::Semaphore,
}
impl Platform {
    async fn locked(&self) -> Result<Tx<'static>> {
        let mut tx = self.db.begin().await?;
        sqlx::query("select id from platform_config where id=1 for update")
            .fetch_one(&mut *tx)
            .await?;
        Ok(tx)
    }
    async fn admit(&self, tx: &mut Tx<'_>) -> Result<()> {
        if sqlx::query_scalar::<_, bool>("select maintenance from operational_state where id=1")
            .fetch_one(&mut **tx)
            .await?
        {
            return Err(Error(
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "MAINTENANCE",
                "Сервис на обслуживании".into(),
            ));
        }
        Ok(())
    }
    async fn link(&self, key: &str, path: String) -> Result<Data> {
        let url = if let Some(s) = &self.signer {
            s.signed_url(Method::GET, &Key::from(key), Duration::from_secs(300))
                .await
                .map_err(Error::internal)?
                .to_string()
        } else {
            path
        };
        Ok(Json(json!({"url":url,"expiresInSeconds":300})))
    }
    async fn download(&self, key: &str, name: &str) -> Result<Response> {
        let result = self
            .store
            .get(&Key::from(key))
            .await
            .map_err(Error::internal)?;
        Ok(crate::attachment(
            Body::from_stream(result.into_stream()),
            name,
        ))
    }
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Filter {
    page: u32,
    debug: bool,
    kind: String,
    query: String,
    slicer: Option<String>,
    profile_id: String,
    precision: String,
}
impl Filter {
    fn offset(&self, size: i64) -> Result<i64> {
        if self.page > 10000 {
            return Err(Error::bad("Некорректная страница"));
        }
        Ok(self.page as i64 * size)
    }
}
async fn health(State(s): State<S>) -> Result<Data> {
    let live: i64 = sqlx::query_scalar(
        "select count(*) from worker_nodes where last_seen_at>now()-interval '45 seconds'",
    )
    .fetch_one(&s.db)
    .await?;
    Ok(Json(json!({"status":"UP","liveWorkers":live})))
}
pub async fn router(cfg: Arc<Config>, catalog: Arc<Catalog>) -> anyhow::Result<Router> {
    let url = std::env::var("DATABASE_URL")?;
    let mut opts = PgConnectOptions::from_str(url.trim_start_matches("jdbc:"))?;
    if let Ok(u) = std::env::var("DATABASE_USER") {
        opts = opts.username(&u)
    }
    if let Ok(p) = std::env::var("DATABASE_PASSWORD") {
        opts = opts.password(&p)
    }
    let db = PgPoolOptions::new()
        .max_connections(12)
        .connect_with(opts)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    sqlx::query("insert into platform_config(id,max_parallel) values(1,$1) on conflict do nothing")
        .bind(cfg.parallel as i32)
        .execute(&db)
        .await?;
    let (store, signer): (Arc<dyn ObjectStore>, _) =
        match var("STORAGE_MODE", if cfg.production { "s3" } else { "file" })
            .to_lowercase()
            .as_str()
        {
            "file" => {
                anyhow::ensure!(!cfg.production, "production requires S3 storage");
                let root = var("LOCAL_STORAGE_ROOT", "var/objects");
                std::fs::create_dir_all(&root)?;
                (Arc::new(LocalFileSystem::new_with_prefix(root)?), None)
            }
            "s3" => {
                let base = AmazonS3Builder::new()
                    .with_region("us-east-1")
                    .with_bucket_name(var("S3_BUCKET", "goat"))
                    .with_access_key_id(std::env::var("S3_ACCESS_KEY")?)
                    .with_secret_access_key(std::env::var("S3_SECRET_KEY")?)
                    .with_allow_http(true);
                let endpoint = std::env::var("S3_ENDPOINT")?;
                (
                    Arc::new(base.clone().with_endpoint(&endpoint).build()?),
                    Some(
                        base.with_endpoint(var("S3_PUBLIC_ENDPOINT", &endpoint))
                            .build()?,
                    ),
                )
            }
            other => anyhow::bail!("unknown STORAGE_MODE: {other}"),
        };
    let s = Arc::new(Platform {
        cfg: cfg.clone(),
        catalog,
        db,
        store,
        signer,
        hash_slots: tokio::sync::Semaphore::new(4),
    });
    if cfg.role != "api" {
        worker::start(s.clone());
    }
    if cfg.role != "worker" {
        auth::bootstrap(&s).await?;
        maintenance::start(s.clone());
    }
    let api = if cfg.role == "worker" {
        Router::new()
    } else {
        Router::new()
            .merge(auth::routes())
            .merge(uploads::routes())
            .merge(jobs::routes())
            .merge(admin::routes())
            .layer(axum::middleware::from_fn_with_state(s.clone(), auth::guard))
    };
    Ok(Router::new()
        .nest("/api/v2", api.route("/health", get(health)))
        .layer(DefaultBodyLimit::max(64 << 10))
        .with_state(s))
}
