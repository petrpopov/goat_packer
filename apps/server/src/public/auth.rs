use super::*;
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use axum::{
    extract::{ConnectInfo, FromRequestParts, Request},
    http::{HeaderMap, header, request::Parts},
    middleware::Next,
    response::IntoResponse,
    routing::post,
};
use rand::RngCore;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::net::{IpAddr, SocketAddr};
pub(super) fn token() -> String {
    let mut b = [0; 32];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}
pub(super) fn hash(s: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(s))
}
fn cookie<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    h.get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .filter_map(|p| p.trim().split_once('='))
        .find_map(|(k, v)| (k == name).then_some(v))
}
fn session_cookie(s: &S, value: &str, age: u32) -> String {
    format!(
        "GP_SESSION={value}; Path=/; Max-Age={age}; HttpOnly; SameSite=Strict{}",
        if s.cfg.secure { "; Secure" } else { "" }
    )
}
#[derive(sqlx::FromRow, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Actor {
    pub id: String,
    pub kind: String,
    pub login: Option<String>,
    pub role: String,
    pub blocked: bool,
    #[sqlx(rename = "storage_quota")]
    pub storage_quota_bytes: i64,
    #[serde(skip)]
    pub reset_required: bool,
}
impl Actor {
    pub fn admin(&self) -> Result<()> {
        if self.role != "ADMIN" {
            return Err(Error::denied());
        }
        Ok(())
    }
}
async fn actor(s: &S, h: &HeaderMap) -> Result<Option<Actor>> {
    let Some(t) = cookie(h, "GP_SESSION").filter(|t| t.len() <= 128) else {
        return Ok(None);
    };
    let digest = hash(t);
    let a: Option<Actor> = sqlx::query_as(
        "select p.* from principals p join auth_sessions s
         on s.owner_id=p.id where s.token_hash=$1 and not s.revoked
         and s.expires_at>now()",
    )
    .bind(&digest)
    .fetch_optional(&s.db)
    .await?;
    if let Some(a) = &a {
        if a.blocked || a.reset_required {
            return Err(Error::denied());
        }
        sqlx::query("update principals set last_seen_at=now() where id=$1 and last_seen_at<now()-interval '5 minutes'").bind(&a.id).execute(&s.db).await?;
    }
    Ok(a)
}
impl FromRequestParts<S> for Actor {
    type Rejection = Error;
    async fn from_request_parts(parts: &mut Parts, s: &S) -> Result<Self> {
        actor(s, &parts.headers).await?.ok_or_else(Error::auth)
    }
}
async fn rate(s: &S, key: &str, max: i32, seconds: i32) -> Result<()> {
    let used:i32=sqlx::query_scalar("insert into request_limits(key,window_start,used) values($1,now(),1)
         on conflict(key) do update set used=case when request_limits.window_start+make_interval(secs=>$2)<now()
         then 1 else request_limits.used+1 end,window_start=case when
         request_limits.window_start+make_interval(secs=>$2)<now() then now() else request_limits.window_start
         end returning used").bind(key).bind(seconds as f64).fetch_one(&s.db).await?;
    if used > max {
        return Err(Error::quota("Слишком много запросов"));
    }
    Ok(())
}
pub(super) async fn guard(State(s): State<S>, req: Request, next: Next) -> Result<Response> {
    if req.method() != Method::GET && req.method() != Method::HEAD {
        let h = req.headers();
        let x = cookie(h, "XSRF-TOKEN").unwrap_or("");
        if x.len() != 64 || h.get("X-XSRF-TOKEN").and_then(|v| v.to_str().ok()) != Some(x) {
            return Err(Error(
                axum::http::StatusCode::FORBIDDEN,
                "CSRF",
                "Обновите страницу".into(),
            ));
        }
        if s.cfg.limits {
            let path = req.uri().path();
            let rule = if path.contains("/auth/") {
                Some(("auth", 30, 600))
            } else if path.ends_with("/challenges") || path.ends_with("/uploads") {
                Some(("uploads", 40, 3600))
            } else {
                None
            };
            if let Some((group, max, interval)) = rule {
                let peer = req
                    .extensions()
                    .get::<ConnectInfo<SocketAddr>>()
                    .map(|p| p.0.ip());
                let ip = if s.cfg.trust_proxy {
                    h.get("x-real-ip")
                        .and_then(|v| v.to_str().ok()?.parse::<IpAddr>().ok())
                        .or(peer)
                } else {
                    peer
                };
                rate(&s, &format!("{group}:{ip:?}"), max, interval).await?;
            }
        }
    }
    // Do not renew a cookie after an endpoint has issued or revoked a session.
    let session = cookie(req.headers(), "GP_SESSION")
        .filter(|v| {
            v.len() <= 128
                && v.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.=".contains(&c))
        })
        .map(str::to_owned);
    let mut res = next.run(req).await;
    if !res.headers().contains_key(header::SET_COOKIE) {
        if let Some(t) = session {
            let renewed = sqlx::query(
                "update auth_sessions set expires_at=now()+interval '7 days'
         where token_hash=$1 and not revoked and expires_at>now()
         and expires_at<now()+interval '6 days'",
            )
            .bind(hash(&t))
            .execute(&s.db)
            .await?;
            if renewed.rows_affected() == 1 {
                res.headers_mut().append(
                    header::SET_COOKIE,
                    session_cookie(&s, &t, 604800)
                        .parse()
                        .map_err(Error::internal)?,
                );
            }
        }
    }
    Ok(res)
}
fn csrf_cookie(s: &S, t: &str) -> String {
    format!(
        "XSRF-TOKEN={t}; Path=/; SameSite=Strict{}",
        if s.cfg.secure { "; Secure" } else { "" }
    )
}
async fn csrf(State(s): State<S>, h: HeaderMap) -> Response {
    let t = cookie(&h, "XSRF-TOKEN")
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .map(str::to_owned)
        .unwrap_or_else(token);
    (
        [(header::SET_COOKIE, csrf_cookie(&s, &t))],
        Json(json!({"token":t})),
    )
        .into_response()
}
async fn sign(s: &S, mut tx: Tx<'_>, id: &str, old: Option<&str>) -> Result<Response> {
    if let Some(c) = old {
        sqlx::query("delete from auth_sessions where token_hash=$1")
            .bind(hash(c))
            .execute(&mut *tx)
            .await?;
    }
    let t = token();
    sqlx::query("insert into auth_sessions(token_hash,owner_id,expires_at) values($1,$2,now()+interval '7 days')").bind(hash(&t)).bind(id).execute(&mut *tx).await?;
    let a: Actor = sqlx::query_as(
        "select * from principals where id=$1 and not blocked and not reset_required",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((
        [(header::SET_COOKIE, session_cookie(s, &t, 604800))],
        Json(a),
    )
        .into_response())
}
async fn guest(State(s): State<S>, h: HeaderMap) -> Result<Response> {
    if let Some(a) = actor(&s, &h).await? {
        return Ok(Json(a).into_response());
    }
    let mut tx = s.locked().await?;
    cap(&mut tx).await?;
    let id = crate::id();
    sqlx::query("insert into principals(id,kind,created_at,last_seen_at,storage_quota) values($1,'GUEST',now(),now(),$2)").bind(&id).bind(150_i64<<20).execute(&mut *tx).await?;
    sign(&s, tx, &id, None).await
}
async fn cap(tx: &mut Tx<'_>) -> Result<()> {
    if sqlx::query_scalar::<_, i64>("select count(*) from principals")
        .fetch_one(&mut **tx)
        .await?
        >= 10000
    {
        return Err(Error::quota("Лимит пользователей"));
    }
    Ok(())
}
#[derive(Deserialize)]
struct Credentials {
    login: String,
    password: String,
}
fn normalize(login: &str) -> Result<String> {
    let l = login.trim().to_ascii_lowercase();
    if !(3..=120).contains(&l.len())
        || !l.as_bytes()[0].is_ascii_alphanumeric()
        || !l
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.@+-".contains(&c))
    {
        return Err(Error::bad("Недопустимое имя"));
    }
    Ok(l)
}
async fn password(s: &S, p: String) -> Result<String> {
    if p.chars().count() < 12 || p.len() > 72 {
        return Err(Error::bad("Пароль: минимум 12 символов, максимум 72 байта"));
    }
    let _permit = s.hash_slots.acquire().await.map_err(Error::internal)?;
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(p.as_bytes(), &SaltString::generate(&mut OsRng))
            .map(|h| h.to_string())
    })
    .await
    .map_err(Error::internal)?
    .map_err(Error::internal)
}
async fn register(
    State(s): State<S>,
    h: HeaderMap,
    Json(f): Json<Credentials>,
) -> Result<Response> {
    let l = normalize(&f.login)?;
    let prev = actor(&s, &h).await?;
    if prev.as_ref().is_some_and(|a| a.kind != "GUEST") {
        return Err(Error::conflict("Вы уже вошли"));
    }
    let pw = password(&s, f.password).await?;
    let mut tx = s.locked().await?;
    if sqlx::query_scalar::<_, bool>("select exists(select 1 from principals where login=$1)")
        .bind(&l)
        .fetch_one(&mut *tx)
        .await?
    {
        return Err(Error::conflict("Имя занято"));
    }
    let id = if let Some(a) = prev {
        let updated = sqlx::query(
            "update principals set kind='USER',login=$2,password_hash=$3,storage_quota=$4
         where id=$1 and kind='GUEST' and not blocked",
        )
        .bind(&a.id)
        .bind(&l)
        .bind(&pw)
        .bind(1_i64 << 30)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(Error::denied());
        }
        for q in [
            "update queue_jobs set expires_at=null where owner_id=$1",
            "update uploads set expires_at=null where owner_id=$1 and state='READY'",
            "delete from auth_sessions where owner_id=$1",
        ] {
            sqlx::query(q).bind(&a.id).execute(&mut *tx).await?;
        }
        a.id
    } else {
        cap(&mut tx).await?;
        let id = crate::id();
        sqlx::query("insert into principals(id,kind,login,password_hash,storage_quota,created_at,last_seen_at)
         values($1,'USER',$2,$3,$4,now(),now())").bind(&id).bind(&l).bind(&pw).bind(1_i64<<30).execute(&mut *tx).await?;
        id
    };
    sign(&s, tx, &id, cookie(&h, "GP_SESSION")).await
}
async fn login(State(s): State<S>, h: HeaderMap, Json(f): Json<Credentials>) -> Result<Response> {
    let l = normalize(&f.login)?;
    if f.password.len() > 128 {
        return Err(Error::auth());
    }
    let row: Option<(String, String)> = sqlx::query_as(
        "select id,password_hash from principals where login=$1
         and kind='USER' and not blocked and not reset_required",
    )
    .bind(&l)
    .fetch_optional(&s.db)
    .await?;
    let (id, pw) = row.ok_or_else(Error::auth)?;
    let _slot = s.hash_slots.acquire().await.map_err(Error::internal)?;
    let good = tokio::task::spawn_blocking(move || {
        if pw.starts_with("$2") {
            bcrypt::verify(f.password, &pw).unwrap_or(false)
        } else {
            PasswordHash::new(&pw).is_ok_and(|hash| {
                Argon2::default()
                    .verify_password(f.password.as_bytes(), &hash)
                    .is_ok()
            })
        }
    })
    .await
    .map_err(Error::internal)?;
    if !good {
        return Err(Error::auth());
    }
    let tx = s.locked().await?;
    sign(&s, tx, &id, cookie(&h, "GP_SESSION")).await
}
async fn logout(State(s): State<S>, h: HeaderMap) -> Result<Response> {
    if let Some(t) = cookie(&h, "GP_SESSION") {
        sqlx::query("delete from auth_sessions where token_hash=$1")
            .bind(hash(t))
            .execute(&s.db)
            .await?;
    }
    Ok((
        [(header::SET_COOKIE, session_cookie(&s, "", 0))],
        Json(json!({})),
    )
        .into_response())
}
#[derive(Deserialize)]
struct Reset {
    token: String,
    password: String,
}
async fn reset(State(s): State<S>, Json(v): Json<Reset>) -> Result<Data> {
    let pw = password(&s, v.password).await?;
    let mut tx = s.locked().await?;
    let id: String = sqlx::query_scalar(
        "update password_resets set used_at=now() where token_hash=$1
         and used_at is null and expires_at>now() returning owner_id",
    )
    .bind(hash(v.token))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Error::denied)?;
    sqlx::query("update principals set password_hash=$2, reset_required=false where id=$1")
        .bind(&id)
        .bind(pw)
        .execute(&mut *tx)
        .await?;
    sqlx::query("delete from auth_sessions where owner_id=$1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    admin::audit(
        &mut tx,
        None,
        Some(&id),
        "PASSWORD_RESET_COMPLETED",
        "Sessions revoked",
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({})))
}
pub(super) async fn bootstrap(s: &S) -> anyhow::Result<()> {
    let login = var("ADMIN_LOGIN", "");
    if login.is_empty() {
        return Ok(());
    }
    let l = normalize(&login)?;
    let mut tx = s.locked().await?;
    if sqlx::query_scalar::<_, bool>("select exists(select 1 from principals where role='ADMIN')")
        .fetch_one(&mut *tx)
        .await?
    {
        return Ok(());
    }
    let pw = password(s, std::env::var("ADMIN_PASSWORD")?).await?;
    sqlx::query("insert into principals(id,kind,login,password_hash,role,created_at,last_seen_at,storage_quota)
         values($1,'USER',$2,$3,'ADMIN',now(),now(),$4)").bind(crate::id()).bind(l).bind(pw).bind(1_i64<<30).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
pub(super) fn routes() -> Router<S> {
    Router::new()
        .route("/auth/csrf", get(csrf))
        .route("/auth/me", get(|a: Actor| async { Json(a) }))
        .route("/auth/guest", post(guest))
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/reset", post(reset))
}
