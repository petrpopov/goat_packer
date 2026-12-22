//! Quota reservations and reference-aware cleanup. Every publisher and collector takes
//! platform_config's row lock; staging BEFORE an object write makes crash leftovers visible.
use super::*;
use auth::Actor;
pub(super) const PHYSICAL: &str =
    "select (coalesce((select sum(size_bytes) from blobs),0)+coalesce((select sum(size_bytes)
         from artifacts a where not exists(select 1 from blobs b
         where b.object_key=a.object_key)),0)+coalesce((select sum(size_bytes)
         from object_gc),0)+coalesce((select sum(size_bytes)
         from probe_cache_entries),0)+coalesce((select sum(reserved_bytes)
         from queue_jobs),0)+coalesce((select sum(expected_bytes)
         from uploads where state in ('WAITING','UPLOADING','RECEIVING')),0))::bigint";
pub(super) async fn owner_used(tx: &mut Tx<'_>, id: &str) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "select (coalesce((select sum(expected_bytes) from uploads
         where owner_id=$1),0)+coalesce((select sum(reserved_bytes)
         from queue_jobs where owner_id=$1),0)+coalesce((select sum(a.size_bytes)
         from artifacts a join queue_jobs j on j.id=a.job_id
         where j.owner_id=$1),0)+coalesce((select sum(b.size_bytes)
         from blobs b where exists(select 1 from queue_jobs j
         where j.input_blob_id=b.id and j.owner_id=$1) and not exists(select 1
         from uploads u where u.blob_id=b.id and u.owner_id=$1)),0))::bigint",
    )
    .bind(id)
    .fetch_one(&mut **tx)
    .await?)
}
pub(super) async fn space(s: &S, tx: &mut Tx<'_>, a: &Actor, n: i64) -> Result<()> {
    if s.cfg.limits && owner_used(tx, &a.id).await? + n > a.storage_quota_bytes
        || sqlx::query_scalar::<_, i64>(PHYSICAL)
            .fetch_one(&mut **tx)
            .await?
            + n
            > s.cfg.storage_limit
    {
        return Err(Error::quota("Недостаточно места в хранилище"));
    }
    Ok(())
}
pub(super) async fn stage(tx: &mut Tx<'_>, key: &str, size: i64) -> Result<()> {
    sqlx::query("insert into object_gc(object_key,size_bytes,not_before) values($1,$2,now()+interval '1 hour')
         on conflict do nothing").bind(key).bind(size).execute(&mut **tx).await?;
    Ok(())
}
pub(super) async fn unstage(tx: &mut Tx<'_>, key: &str) -> Result<()> {
    sqlx::query("delete from object_gc where object_key=$1")
        .bind(key)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub(super) async fn delete_job(tx: &mut Tx<'_>, id: &str) -> Result<()> {
    sqlx::query("insert into object_gc(object_key,size_bytes,not_before) select a.object_key,a.size_bytes,now()
         from artifacts a where job_id=$1 and not exists(select 1
         from blobs b where b.object_key=a.object_key) on conflict do nothing").bind(id).execute(&mut **tx).await?;
    sqlx::query("delete from queue_jobs where id=$1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub(super) async fn finish(
    tx: &mut Tx<'_>,
    id: &str,
    status: &str,
    error: Option<&str>,
    result: Option<&Value>,
) -> Result<()> {
    let e = error.map(|s| s.chars().take(1900).collect::<String>());
    sqlx::query("update compute_budgets b set
         reserved_seconds=greatest(0,b.reserved_seconds-j.compute_reserved_seconds),used_seconds=b.used_seconds+least(j.compute_reserved_seconds,coalesce(extract(epoch
         from(now()-j.started_at))::bigint,0)) from queue_jobs j
         where j.id=$1 and b.day=j.budget_day and b.owner_id in(j.owner_id,'GLOBAL','__global__')").bind(id).execute(&mut **tx).await?;
    sqlx::query("update job_attempts set finished_at=now(),status=$2,message=$3 where job_id=$1 and finished_at is null").bind(id).bind(status).bind(&e).execute(&mut **tx).await?;
    sqlx::query("update queue_jobs j set status=$2,progress=case when $2='SUCCEEDED' then 100 else j.progress
         end,phase=case when $2='SUCCEEDED' then 'done' else j.phase
         end,error=$3,result_json=$4,finished_at=now(),expires_at=case when p.kind='GUEST' then now()+interval
         '24 hours' end,lease_until=null,reserved_bytes=0,compute_reserved_seconds=0
         from principals p where j.owner_id=p.id and j.id=$1").bind(id).bind(status).bind(&e).bind(result.map(Value::to_string)).execute(&mut **tx).await?;
    Ok(())
}
async fn clean(s: &S) -> Result<()> {
    let mut tx = s.locked().await?;
    let expired: Vec<(String, i32, bool)> = sqlx::query_as(
        "select id,attempt_count,cancel_requested from queue_jobs
         where status in('RUNNING','FINALIZING') and lease_until<now() for update",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (id, attempt, cancel) in expired {
        if cancel || attempt >= 2 {
            let terminal = if cancel { "CANCELLED" } else { "FAILED" };
            finish(
                &mut tx,
                &id,
                terminal,
                Some("Исполнитель потерял связь"),
                None,
            )
            .await?;
        } else {
            sqlx::query("update job_attempts set finished_at=now(),status='LOST' where job_id=$1 and finished_at is null")
                .bind(&id).execute(&mut *tx).await?;
            sqlx::query("update queue_jobs set status='RETRY_WAIT',worker_id=null,lease_until=null,available_at=now()+interval
         '3 seconds' where id=$1")
                .bind(id).execute(&mut *tx).await?;
        }
    }
    for id in sqlx::query_scalar::<_, String>(
        "select id from queue_jobs where expires_at<now() limit 100",
    )
    .fetch_all(&mut *tx)
    .await?
    {
        delete_job(&mut tx, &id).await?
    }
    for q in [
        "with removed as (delete from artifacts a using queue_jobs j
         where a.job_id=j.id and a.debug and j.finished_at<now()-interval '7 days'
         returning a.object_key,a.size_bytes) insert into object_gc(object_key,size_bytes,not_before) select
         object_key,size_bytes,now() from removed on conflict do nothing",
        "with removed as (delete from probe_cache_entries
         where last_used_at<now()-interval '30 days' returning object_key,size_bytes) insert into
         object_gc(object_key,size_bytes,not_before) select object_key,size_bytes,now()
         from removed on conflict do nothing",
        "delete from uploads where expires_at<now()",
        "delete from auth_sessions where expires_at<now() or revoked",
        "delete from password_resets where expires_at<now() or used_at is not null",
        "delete from bot_challenges where expires_at<now()",
        "delete from read_grants where expires_at<now()",
        "delete from request_limits where window_start<now()-interval '2 days'",
        "delete from compute_budgets where day<current_date-7 and reserved_seconds=0",
        "delete from worker_nodes where last_seen_at<now()-interval '7 days'",
        "delete from principals p where kind='GUEST' and last_seen_at<now()-interval '8 days'
         and not exists(select 1 from uploads where owner_id=p.id)
         and not exists(select 1 from queue_jobs where owner_id=p.id)
         and not exists(select 1 from auth_sessions where owner_id=p.id)
         and not exists(select 1 from read_grants where owner_id=p.id)
         and not exists(select 1 from bot_challenges where owner_id=p.id)",
        "with orphan as (delete from blobs b where not exists(select 1
         from uploads u where u.blob_id=b.id) and not exists(select 1
         from queue_jobs j where j.input_blob_id=b.id) returning object_key,size_bytes) insert into
         object_gc(object_key,size_bytes,not_before) select object_key,size_bytes,now()
         from orphan b where not exists(select 1 from artifacts a
         where a.object_key=b.object_key) on conflict do nothing",
    ] {
        sqlx::query(q).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    let keys: Vec<String> = sqlx::query_scalar(
        "select object_key from object_gc where not_before<=now() order by not_before limit 100",
    )
    .fetch_all(&s.db)
    .await?;
    for k in keys {
        let mut tx = s.locked().await?;
        let claim = sqlx::query(
            "update object_gc g set deleting=true where object_key=$1
         and not_before<=now() and not exists(select 1 from blobs b
         where b.object_key=g.object_key) and not exists(select 1
         from artifacts a where a.object_key=g.object_key)
         and not exists(select 1 from probe_cache_entries c
         where c.object_key=g.object_key)",
        )
        .bind(&k)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        if claim.rows_affected() == 1 {
            match s.store.delete(&Key::from(k.as_str())).await {
                Ok(()) | Err(object_store::Error::NotFound { .. }) => {
                    sqlx::query("delete from object_gc where object_key=$1 and deleting")
                        .bind(k)
                        .execute(&s.db)
                        .await?;
                }
                Err(e) => tracing::warn!(%e,"object cleanup deferred"),
            }
        }
    }
    Ok(())
}
pub(super) fn start(s: S) {
    tokio::spawn(async move {
        loop {
            if let Err(e) = clean(&s).await {
                tracing::error!(%e,"maintenance")
            };
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    });
}
