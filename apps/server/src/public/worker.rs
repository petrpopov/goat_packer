//! Only the native pipeline runs on Rayon. Tokio owns the lease, storage and cancellation.
use super::*;
use crate::{
    engine::{self, Live, Task},
    request::JobRequest,
};
use jobs::Job;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Semaphore;
async fn claim(s: &S, boot: &str) -> Result<Option<Job>> {
    let mut tx = s.locked().await?;
    let id:Option<String>=sqlx::query_scalar("select j.id from queue_jobs j join principals p on p.id=j.owner_id,platform_config c,operational_state
         o where j.status in('QUEUED','LOST','RETRY_WAIT')
         and j.available_at<=now() and not exists(select 1
         from queue_jobs active where active.owner_id=j.owner_id
         and active.status in('RUNNING','FINALIZING')) and not p.blocked
         and not j.cancel_requested and not c.paused and not o.maintenance
         and (select count(*) from queue_jobs where status in('RUNNING','FINALIZING'))<c.max_parallel order by
         j.created_at,j.id limit 1 for update of j").fetch_optional(&mut *tx).await?;
    let Some(id) = id else { return Ok(None) };
    let j:Job=sqlx::query_as("update queue_jobs set
         status='RUNNING',phase='probe',started_at=now(),worker_id=$2,fence=fence+1,attempt_count=attempt_count+1,progress=0,stage_json=null,layout_json=null,lease_until=now()+interval
         '45 seconds',deadline_at=now()+make_interval(secs=>$3)
         where id=$1 returning *").bind(&id).bind(&s.cfg.worker_id).bind(s.cfg.timeout.as_secs_f64()).fetch_one(&mut *tx).await?;
    sqlx::query(
        "insert into job_attempts(id,job_id,fence,worker_id,boot_id,started_at,status)
         values($1,$2,$3,$4,$5,now(),'RUNNING')",
    )
    .bind(crate::id())
    .bind(id)
    .bind(j.fence)
    .bind(&s.cfg.worker_id)
    .bind(boot)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(j))
}
async fn heartbeat(s: &S, j: &Job, live: &Live) -> Result<bool> {
    let v = live.status();
    let valid:Option<bool>=sqlx::query_scalar("update queue_jobs set lease_until=now()+interval
         '45 seconds',phase=coalesce(nullif($3,''),phase),progress=greatest(progress,$4),stage_json=$5,layout_json=$6,message=$7
         where id=$1 and fence=$2 and status='RUNNING' and lease_until>now()
         returning not cancel_requested and deadline_at>now()").bind(&j.id).bind(j.fence).bind(v["phase"].as_str().unwrap_or("")).bind(v["progressPercent"].as_i64().unwrap_or(0)as i32).bind(v["stage"].to_string()).bind(v["layout"].to_string()).bind(v["phaseMessage"].as_str().map(|x|x.chars().take(990).collect::<String>())).fetch_optional(&s.db).await?;
    Ok(valid == Some(true))
}
struct Published {
    name: &'static str,
    download: String,
    key: String,
    bytes: i64,
    debug: bool,
}
async fn compute(
    s: S,
    j: &Job,
    live: Live,
    stop: Arc<AtomicBool>,
) -> anyhow::Result<(Value, Vec<Published>)> {
    let dir = tempfile::Builder::new()
        .prefix("job-")
        .tempdir_in(&s.cfg.root)?;
    let (key, digest): (String, String) =
        sqlx::query_as("select object_key,sha256 from blobs where id=$1")
            .bind(&j.input_blob_id)
            .fetch_one(&s.db)
            .await?;
    use futures_util::TryStreamExt;
    use tokio::io::AsyncWriteExt;
    let mut src = s.store.get(&Key::from(key)).await?.into_stream();
    let mut file = tokio::fs::File::create(engine::input(dir.path(), &j.original_name)).await?;
    while let Some(chunk) = src.try_next().await? {
        file.write_all(&chunk).await?
    }
    file.flush().await?;
    drop(file);
    let mut r: JobRequest = serde_json::from_str(&j.params_json)?;
    r.kind = serde_json::from_value(j.kind.clone().into())?;
    let k = r.kind;
    let cache = if k == crate::request::Kind::Pack && s.cfg.cache {
        let cache = tempfile::Builder::new()
            .prefix("cache-")
            .tempdir_in(&s.cfg.root)?;
        let path = engine::input(dir.path(), &j.original_name);
        let g = if crate::catalog::stl(&j.original_name) {
            digest
        } else {
            tokio::task::spawn_blocking(move || cache::group(&path))
                .await?
                .unwrap_or(digest)
        };
        if let Err(e) = cache::restore(&s, &j.owner_id, &g, cache.path()).await {
            tracing::warn!(%e,"cache miss")
        }
        Some((g, cache))
    } else {
        None
    };
    let task = Task {
        sandboxed: s.cfg.production,
        request: r,
        profile: serde_json::from_str(&j.profile_json)?,
        original: j.original_name.clone(),
        dir: dir.path().to_owned(),
        cache: cache.as_ref().map(|(_, d)| d.path().to_owned()),
    };
    let threads = s.cfg.threads;
    let timeout = s.cfg.timeout;
    let cancel = stop.clone();
    let result =
        tokio::task::spawn_blocking(move || task.run(&live, cancel, threads, timeout)).await??;
    if let Some((g, d)) = cache {
        if let Err(e) = cache::harvest(&s, &j.owner_id, &g, d.path()).await {
            tracing::warn!(%e,"cache harvest skipped")
        }
    }
    let mut files = vec![];
    let mut total = 0;
    for &(name, rel, debug) in engine::artifacts(k) {
        anyhow::ensure!(!stop.load(Ordering::Relaxed), "Задача остановлена");
        let path = dir.path().join(rel);
        let meta = match tokio::fs::symlink_metadata(&path).await {
            Err(e) if debug && e.kind() == std::io::ErrorKind::NotFound => continue,
            r => r?,
        };
        anyhow::ensure!(
            meta.is_file() && path.canonicalize()?.starts_with(dir.path()),
            "Недопустимый артефакт"
        );
        let n = i64::try_from(meta.len())?;
        total += n;
        anyhow::ensure!(
            total <= j.reserved_bytes,
            "Результат превышает резерв хранилища"
        );
        let key = format!("artifacts/{}/{}/{}", j.id, j.fence, name);
        let mut tx = s.locked().await?;
        maintenance::stage(&mut tx, &key, n).await?;
        tx.commit().await?;
        s.store
            .put(
                &Key::from(key.as_str()),
                tokio::fs::read(path).await?.into(),
            )
            .await?;
        files.push(Published {
            name,
            download: engine::download_name(&j.original_name, name),
            key,
            bytes: n,
            debug,
        })
    }
    Ok((result, files))
}
async fn run(s: S, j: Job) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let live = Live::default();
    let future = compute(s.clone(), &j, live.clone(), stop.clone());
    tokio::pin!(future);
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    let result = loop {
        tokio::select! {r=&mut future=>break r,_=tick.tick()=>if !heartbeat(&s,&j,&live).await.unwrap_or(false){stop.store(true,Ordering::Relaxed);}}
    };
    let mut tx = s.locked().await?;
    let valid: Option<(bool, bool)> = sqlx::query_as(
        "select cancel_requested,deadline_at<=now() from queue_jobs
         where id=$1 and fence=$2 and status='RUNNING' and lease_until>now() for update",
    )
    .bind(&j.id)
    .bind(j.fence)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((cancel, late)) = valid else {
        return Ok(());
    };
    if cancel || late {
        maintenance::finish(
            &mut tx,
            &j.id,
            if cancel { "CANCELLED" } else { "FAILED" },
            Some(if cancel {
                "Остановлено"
            } else {
                "Время истекло"
            }),
            None,
        )
        .await?
    } else {
        match result {
            Err(e) => {
                tracing::warn!(id=%j.id,%e,"job failed");
                maintenance::finish(&mut tx, &j.id, "FAILED", Some(&e.to_string()), None).await?
            }
            Ok((v, files)) => {
                for f in files {
                    sqlx::query("insert into artifacts(id,job_id,name,download_name,object_key,size_bytes,debug,created_at)
         values($1,$2,$3,$4,$5,$6,$7,now())").bind(crate::id()).bind(&j.id).bind(f.name).bind(f.download).bind(&f.key).bind(f.bytes).bind(f.debug).execute(&mut *tx).await?;
                    maintenance::unstage(&mut tx, &f.key).await?
                }
                let st = live.status();
                sqlx::query("update queue_jobs set stage_json=$2,layout_json=$3 where id=$1")
                    .bind(&j.id)
                    .bind(st["stage"].to_string())
                    .bind(st["layout"].to_string())
                    .execute(&mut *tx)
                    .await?;
                maintenance::finish(&mut tx, &j.id, "SUCCEEDED", None, Some(&v)).await?
            }
        }
    }
    tx.commit().await?;
    Ok(())
}
pub(super) fn start(s: S) {
    tokio::spawn(async move {
        let boot = crate::id();
        let slots = Arc::new(Semaphore::new(s.cfg.parallel));
        let n = s.cfg.threads;
        let b = tokio::task::spawn_blocking(move || {
            rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .build()
                .map(|p| p.install(goat_jobs::pack::benchmark::run))
        })
        .await
        .ok()
        .and_then(std::result::Result::ok);
        loop {
            let active = (s.cfg.parallel - slots.available_permits()) as i32;
            let node=sqlx::query("insert into
         worker_nodes(id,boot_id,cpu_limit,memory_limit_bytes,capacity,active_count,last_seen_at,mode,benchmark_seconds,benchmark_threads)
         values($1,$2,$3,$4,$5,$6,now(),'native',$7,$8) on conflict(id) do update
         set
         boot_id=excluded.boot_id,last_seen_at=now(),active_count=excluded.active_count,capacity=excluded.capacity,cpu_limit=excluded.cpu_limit,memory_limit_bytes=excluded.memory_limit_bytes,benchmark_seconds=excluded.benchmark_seconds,benchmark_threads=excluded.benchmark_threads").bind(&s.cfg.worker_id).bind(&boot).bind(n as f64).bind(s.cfg.memory).bind(s.cfg.parallel as i32).bind(active).bind(b.as_ref().and_then(|v|v["seconds"].as_f64())).bind(n as i32).execute(&s.db).await;
            if let Err(e) = node {
                tracing::error!(%e,"heartbeat")
            } else if let Ok(permit) = slots.clone().try_acquire_owned() {
                match claim(&s, &boot).await {
                    Ok(Some(j)) => {
                        let s = s.clone();
                        tokio::spawn(async move {
                            let _permit = permit;
                            if let Err(e) = run(s, j).await {
                                tracing::error!(%e,"job attempt")
                            }
                        });
                    }
                    Err(e) => tracing::error!(%e,"claim"),
                    _ => (),
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
}
