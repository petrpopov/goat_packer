mod catalog;
mod config;
mod engine;
mod error;
mod local;
mod public;
mod request;
use axum::{
    body::Body,
    extract::Request,
    http::header,
    middleware::{Next, from_fn},
    response::{IntoResponse, Response},
};
use config::Config;
use error::{Error, Result};
use std::{net::SocketAddr, path::Path, sync::Arc};
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;
fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn attachment(body: Body, name: &str) -> Response {
    let disposition = format!(
        "attachment; filename*=UTF-8''{}",
        percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC)
    );
    (
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (header::CONTENT_DISPOSITION, disposition.as_str()),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}
async fn file_response(path: &Path, name: &str) -> Result<Response> {
    if !tokio::fs::symlink_metadata(path)
        .await
        .map_err(|_| Error::missing())?
        .is_file()
    {
        return Err(Error::missing());
    }
    let f = tokio::fs::File::open(path).await?;
    Ok(attachment(
        Body::from_stream(tokio_util::io::ReaderStream::new(f)),
        name,
    ))
}
async fn same_origin(req: Request, next: Next) -> Result<Response> {
    if !matches!(
        *req.method(),
        axum::http::Method::GET | axum::http::Method::HEAD
    ) && req
        .headers()
        .get("sec-fetch-site")
        .is_some_and(|h| h == "cross-site")
    {
        return Err(Error::denied());
    }
    let mut response = next.run(req).await;
    response
        .headers_mut()
        .insert("x-content-type-options", "nosniff".parse().unwrap());
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    Ok(response)
}
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "goat_server=info".into()),
        )
        .init();
    // Build-time only: include the additional browser-only profiles without a database.
    if std::env::args().nth(1).as_deref() == Some("export-web-catalog") {
        let catalog = catalog::Catalog::for_browser(Path::new("profiles"))?;
        serde_json::to_writer(std::io::stdout(), &catalog.web_bundle())?;
        return Ok(());
    }
    let cfg = Arc::new(Config::load()?);
    let catalog = Arc::new(catalog::Catalog::load(&cfg.profiles)?);
    let app = if cfg.public {
        public::router(cfg.clone(), catalog).await?
    } else {
        local::router(cfg.clone(), catalog)
    };
    let listener = tokio::net::TcpListener::bind(cfg.bind).await?;
    tracing::info!(address=%listener.local_addr()?,"listening");
    axum::serve(
        listener,
        app.layer(from_fn(same_origin))
            .layer(tower_http::trace::TraceLayer::new_for_http())
            .into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    Ok(())
}
async fn shutdown() {
    #[cfg(unix)]
    {
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
        tokio::select! {_=term.recv()=>(),_=tokio::signal::ctrl_c()=>()}
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
#[cfg(test)]
mod tests;
