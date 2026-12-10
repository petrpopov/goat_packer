use super::*;
use auth::Actor;
use axum::{
    extract::{Path, Query},
    routing::post,
};
pub(super) async fn audit(
    tx: &mut Tx<'_>,
    actor: Option<&str>,
    target: Option<&str>,
    action: &str,
    reason: &str,
) -> Result<()> {
    sqlx::query("insert into audit_events(id,actor_id,target_id,action,details,created_at) values($1,$2,$3,$4,$5,now())").bind(crate::id()).bind(actor).bind(target).bind(action).bind(reason).execute(&mut **tx).await?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    reason: String,
    blocked: Option<bool>,
    max_parallel: Option<i32>,
    paused: Option<bool>,
}
impl Change {
    fn why(&self) -> Result<&str> {
        let v = self.reason.trim();
        if !(3..=500).contains(&v.chars().count()) {
            return Err(Error::bad("Укажите причину (3–500 символов)"));
        }
        Ok(v)
    }
}
async fn compute(_: Actor, State(s): State<S>, Query(q): Query<Filter>) -> Result<Data> {
    let precision = if q.precision.is_empty() {
        "precise"
    } else {
        &q.precision
    };
    if !matches!(precision, "precise" | "fast") {
        return Err(Error::bad("Некорректная точность"));
    }
    s.catalog.get(&q.profile_id)?;
    let load = wait::Load::read(&s, "PACK", &q.profile_id, Some(precision)).await?;
    let b: Option<(Option<f64>, Option<i32>)> = sqlx::query_as(
        "select benchmark_seconds,benchmark_threads from worker_nodes
         where last_seen_at>now()-interval '45 seconds' order by id limit 1",
    )
    .fetch_optional(&s.db)
    .await?;
    let (seconds, threads) = b.unwrap_or_default();
    Ok(Json(
        json!({"threadsPerJob":threads.unwrap_or(s.cfg.threads as i32),"benchmarkSeconds":seconds,"medianJobSeconds":load.median,"samples":load.samples,"queue":{"waiting":load.waiting,"running":load.running,"slots":load.slots},"estimatedWaitSeconds":load.seconds(load.waiting),"paused":load.paused}),
    ))
}
async fn system(State(s): State<S>, a: Actor) -> Result<Data> {
    a.admin()?;
    let (n, p): (i32, bool) =
        sqlx::query_as("select max_parallel,paused from platform_config where id=1")
            .fetch_one(&s.db)
            .await?;
    let workers:Vec<Value>=sqlx::query_scalar("select
         jsonb_build_object('id',id,'bootId',boot_id,'cpuLimit',cpu_limit,'memoryLimitBytes',memory_limit_bytes,'capacity',capacity,'activeCount',active_count,'lastSeenAt',last_seen_at,'mode',mode,'hostId',host_id,'benchmarkSeconds',benchmark_seconds,'benchmarkThreads',benchmark_threads)
         from worker_nodes where last_seen_at>now()-interval '45 seconds' order by id").fetch_all(&s.db).await?;
    let (running, queued, lost): (i64, i64, i64) = sqlx::query_as(
        "select count(*) filter(where status in('RUNNING','FINALIZING')),count(*) filter(where
         status='QUEUED'),count(*) filter(where status in ('LOST','RETRY_WAIT'))
         from queue_jobs",
    )
    .fetch_one(&s.db)
    .await?;
    let used: i64 = sqlx::query_scalar(maintenance::PHYSICAL)
        .fetch_one(&s.db)
        .await?;
    Ok(Json(
        json!({"configuredParallelism":n,"effectiveParallelism":(n as i64).min(workers.iter().filter_map(|w|w["capacity"].as_i64()).sum()),"reportedActiveJobs":workers.iter().filter_map(|w|w["activeCount"].as_i64()).sum::<i64>(),"paused":p,"activeJobs":running,"queuedJobs":queued,"lostJobs":lost,"workers":workers,"storageUsedBytes":used,"storageLimitBytes":s.cfg.storage_limit,"apiAvailableProcessors":std::thread::available_parallelism().map(|n|n.get()).unwrap_or(1),"apiHeapMaxBytes":0}),
    ))
}
async fn settings(State(s): State<S>, a: Actor, Json(c): Json<Change>) -> Result<Data> {
    a.admin()?;
    let n = c
        .max_parallel
        .filter(|n| (0..=64).contains(n))
        .ok_or_else(|| Error::bad("Некорректный лимит"))?;
    let mut tx = s.locked().await?;
    sqlx::query("update platform_config set max_parallel=$1,paused=$2 where id=1")
        .bind(n)
        .bind(c.paused.unwrap_or(false))
        .execute(&mut *tx)
        .await?;
    audit(&mut tx, Some(&a.id), None, "SYSTEM_SETTINGS", c.why()?).await?;
    tx.commit().await?;
    system(State(s), a).await
}
async fn users(State(s): State<S>, a: Actor, Query(q): Query<Filter>) -> Result<Data> {
    a.admin()?;
    let mut tx = s.db.begin().await?;
    let k = match q.kind.as_str() {
        "USER" | "GUEST" => q.kind.as_str(),
        _ => "",
    };
    let search = format!("%{}%", q.query);
    let n:i64=sqlx::query_scalar("select count(*) from principals where ($1='' or kind=$1) and (id ilike $2 or login ilike $2)").bind(k).bind(&search).fetch_one(&mut *tx).await?;
    let mut v:Vec<Value>=sqlx::query_scalar("select
         jsonb_build_object('id',id,'kind',kind,'login',login,'role',role,'blocked',blocked,'storageQuotaBytes',storage_quota,'createdAt',created_at,'lastSeenAt',last_seen_at,'blockReason',block_reason,'resetRequired',reset_required)
         from principals where ($1='' or kind=$1) and (id ilike $2 or login ilike $2) order by created_at desc
         limit 30 offset $3").bind(k).bind(search).bind(q.offset(30)?).fetch_all(&mut *tx).await?;
    for a in &mut v {
        a["storageUsedBytes"] = maintenance::owner_used(&mut tx, a["id"].as_str().unwrap())
            .await?
            .into()
    }
    Ok(Json(json!({"items":v,"total":n,"page":q.page})))
}
async fn modify(s: S, a: Actor, id: String, c: Change, reset: bool) -> Result<Data> {
    a.admin()?;
    if id == a.id {
        return Err(Error::denied());
    }
    let mut tx = s.locked().await?;
    let target: Actor = sqlx::query_as("select * from principals where id=$1 for update")
        .bind(&id)
        .fetch_one(&mut *tx)
        .await?;
    if target.role == "ADMIN" {
        return Err(Error::denied());
    }
    let answer = if reset {
        if target.kind != "USER" {
            return Err(Error::bad("Нужен аккаунт"));
        }
        let t = auth::token();
        sqlx::query("delete from password_resets where owner_id=$1")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into password_resets(token_hash,owner_id,expires_at) values($1,$2,now()+interval '30 minutes')").bind(auth::hash(&t)).bind(&id).execute(&mut *tx).await?;
        sqlx::query("update principals set reset_required=true where id=$1")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        json!({"token":t,"expiresInSeconds":1800})
    } else {
        let block = c.blocked.unwrap_or(true);
        sqlx::query("update principals set blocked=$2,block_reason=$3 where id=$1")
            .bind(&id)
            .bind(block)
            .bind(if block { Some(c.why()?) } else { None })
            .execute(&mut *tx)
            .await?;
        if block {
            for j in sqlx::query_scalar::<_,String>("select id from queue_jobs where owner_id=$1 and status in('QUEUED','LOST','RETRY_WAIT')").bind(&id).fetch_all(&mut *tx).await?{maintenance::finish(&mut tx,&j,"CANCELLED",None,None).await?}
            sqlx::query("update queue_jobs set cancel_requested=true where owner_id=$1 and status in('RUNNING','FINALIZING')").bind(&id).execute(&mut *tx).await?;
        }
        json!({})
    };
    sqlx::query("delete from auth_sessions where owner_id=$1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    audit(
        &mut tx,
        Some(&a.id),
        Some(&id),
        if reset {
            "RESET_PASSWORD"
        } else if c.blocked.unwrap_or(true) {
            "BLOCK"
        } else {
            "UNBLOCK"
        },
        c.why()?,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(answer))
}
pub(super) fn routes() -> Router<S> {
    Router::new().route("/compute",get(compute)).route("/admin/system",get(system).post(settings)).route("/admin/users",get(users)).route("/admin/users/{id}/block",post(|State(s):State<S>,a:Actor,Path(id):Path<String>,Json(c):Json<Change>|modify(s,a,id,c,false))).route("/admin/users/{id}/password-reset",post(|State(s):State<S>,a:Actor,Path(id):Path<String>,Json(c):Json<Change>|modify(s,a,id,c,true))).route("/admin/audit",get(|State(s):State<S>,a:Actor|async move{a.admin()?;let v:Vec<Value>=sqlx::query_scalar("select
         jsonb_build_object('id',id,'actorId',actor_id,'targetId',target_id,'action',action,'details',details,'createdAt',created_at)
         from audit_events order by created_at desc limit 100").fetch_all(&s.db).await?;Ok::<_,Error>(Json(v))}))
}
