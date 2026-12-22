use anyhow::{Context, Result, ensure};
use std::{env, net::SocketAddr, path::PathBuf, time::Duration};
pub fn var(k: &str, d: &str) -> String {
    env::var(k).unwrap_or_else(|_| d.to_owned())
}
pub fn value<T: std::str::FromStr>(k: &str, d: T) -> Result<T> {
    match env::var(k) {
        Ok(s) => s.parse().map_err(|_| anyhow::anyhow!("invalid {k}")),
        Err(env::VarError::NotPresent) => Ok(d),
        Err(e) => Err(e.into()),
    }
}
pub struct Config {
    pub bind: SocketAddr,
    pub profiles: PathBuf,
    pub root: PathBuf,
    pub public: bool,
    pub role: String,
    pub threads: usize,
    pub parallel: usize,
    pub timeout: Duration,
    pub max_upload: i64,
    pub upload_budget: i64,
    pub max_queue: i64,
    pub storage_limit: i64,
    pub secure: bool,
    pub limits: bool,
    pub cache: bool,
    pub trust_proxy: bool,
    pub memory: i64,
    pub worker_id: String,
    pub global_seconds: i64,
    pub production: bool,
}
impl Config {
    pub fn load() -> Result<Self> {
        let mode = var("GOAT_MODE", "local");
        ensure!(
            matches!(mode.as_str(), "local" | "server"),
            "invalid GOAT_MODE"
        );
        let public = mode == "server";
        let role = var("GOAT_ROLE", "all");
        ensure!(
            matches!(role.as_str(), "api" | "worker" | "all") && (public || role == "all"),
            "invalid GOAT_ROLE"
        );
        let bind: SocketAddr = var("GOAT_BIND", "127.0.0.1:19190").parse()?;
        ensure!(
            public || bind.ip().is_loopback(),
            "local API must bind to loopback"
        );
        let root = PathBuf::from(var("GOAT_JOBS_ROOT", "var/jobs"));
        std::fs::create_dir_all(&root).context("create scratch directory")?;
        let root = root.canonicalize()?;
        let threads = value("WORKER_CPUS", 2.0_f64)?;
        let parallel = value("MAX_PARALLEL", 1usize)?;
        let timeout = value("JOB_TIMEOUT_SECONDS", 1800u64)?;
        let max_queue = value("MAX_QUEUE", 20_i64)?;
        let max_upload = value("MAX_UPLOAD_BYTES", (if public { 50 } else { 200 }) << 20)?;
        ensure!(
            (1.0..=128.).contains(&threads)
                && (1..=64).contains(&parallel)
                && (1..=86400).contains(&timeout)
                && max_queue > 0
                && (1..=200 << 20).contains(&max_upload),
            "invalid job limits"
        );
        let budget_mib = value("UPLOAD_MEMORY_MIB", 256_i64)?;
        ensure!(
            (1..=1048576).contains(&budget_mib),
            "invalid UPLOAD_MEMORY_MIB"
        );
        let upload_budget = budget_mib << 20;
        ensure!(
            !public || upload_budget >= crate::public::upload_cost(max_upload),
            "UPLOAD_MEMORY_MIB must fit one maximum-size upload"
        );
        let production = value("PRODUCTION_MODE", false)?;
        ensure!(
            !production || public,
            "production requires GOAT_MODE=server"
        );
        Ok(Self {
            public,
            role,
            root,
            bind,
            profiles: var("GOAT_PROFILES_DIR", "profiles").into(),
            threads: threads.floor() as usize,
            parallel,
            timeout: Duration::from_secs(timeout),
            max_upload,
            upload_budget,
            max_queue,
            storage_limit: value("STORAGE_LIMIT_BYTES", 10_i64 << 30)?,
            secure: value("COOKIE_SECURE", production)?,
            limits: value("ADMISSION_LIMITS", true)?,
            cache: value("PROBE_CACHE_ENABLED", true)?,
            trust_proxy: value("TRUST_GATEWAY_IP", false)?,
            worker_id: var("WORKER_ID", "local-worker"),
            memory: value("WORKER_MEMORY_MIB", 1536_i64)? << 20,
            global_seconds: value("GLOBAL_COMPUTE_SECONDS", 72000)?,
            production,
        })
    }
}
