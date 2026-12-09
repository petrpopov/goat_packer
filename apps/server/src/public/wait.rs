//! Queue and browser estimates use the same sample: the last successful jobs on this profile.
use super::*;
#[derive(sqlx::FromRow)]
pub(super) struct Load {
    pub waiting: i64,
    pub running: i64,
    pub slots: i64,
    pub paused: bool,
    pub samples: i64,
    pub median: Option<f64>,
}
impl Load {
    pub async fn read(s: &S, kind: &str, profile: &str, precision: Option<&str>) -> Result<Self> {
        Ok(sqlx::query_as(r#"
 SELECT c.paused, CASE WHEN c.paused THEN 0 ELSE least(c.max_parallel,(SELECT coalesce(sum(capacity),0) FROM worker_nodes WHERE last_seen_at>now()-interval '45 seconds')) END AS slots,
 (SELECT count(*) FROM queue_jobs WHERE status IN ('QUEUED','LOST','RETRY_WAIT')) AS waiting,
 (SELECT count(*) FROM queue_jobs WHERE status IN ('RUNNING','FINALIZING')) AS running,
 stats.* FROM platform_config c CROSS JOIN (SELECT count(*) AS samples,
 CASE WHEN count(*) >= 5 THEN percentile_cont(0.5) WITHIN GROUP (ORDER BY duration) END AS median FROM
 (SELECT extract(epoch FROM(finished_at-started_at))::float8 duration FROM queue_jobs WHERE status='SUCCEEDED' AND kind=$1 AND profile_id=$2 AND started_at IS NOT NULL AND ($3::text IS NULL OR coalesce(params_json::jsonb->>'precision','precise')=$3) ORDER BY finished_at DESC LIMIT 30) recent) stats WHERE c.id=1"#).bind(kind).bind(profile).bind(precision).fetch_one(&s.db).await?)
    }
    pub fn seconds(&self, ahead: i64) -> Option<i64> {
        (self.slots > 0)
            .then(|| {
                self.median
                    .map(|m| ((ahead + self.running) as f64 / self.slots as f64 * m) as i64)
            })
            .flatten()
    }
}
