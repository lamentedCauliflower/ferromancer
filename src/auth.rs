//! Login through Gitea, which is the OAuth2 provider (authorization code with PKCE, done here, not in the browser).
//! Only Gitea admins (the Operator) get a session: a random id in an HttpOnly cookie, kept in Postgres.
//! Admin status is asked of Gitea again every hour; state-changing requests must come from this Ferro's own origin.
use crate::provision::{random_secret, Gitea};
use axum::{
    extract::{Query, Request, State},
    http::{header, HeaderMap, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::sync::Arc;

const COOKIE: &str = "ferro_session";
const LIFETIME: &str = "7 days";
/// A sign-in in progress (the pending row, like its cookie) lives this long; at most MAX_PENDING exist at once, so
/// anonymous `/auth/login` calls cannot grow the table without bound (they get 503 until old ones expire).
const PENDING: &str = "10 minutes";
const MAX_PENDING: i64 = 1000;
/// How long a session goes without asking Gitea whether its user is still an admin.
const RECHECK: &str = "1 hour";
type Failure = (StatusCode, String);

#[derive(Clone)]
pub struct Auth {
    pool: PgPool,
    http: reqwest::Client,
    /// Where browsers reach this Ferro, no trailing slash; Gitea is at `{url}/gitea`.
    url: String,
    /// Where this backend reaches Gitea.
    gitea: String,
    /// `{"client_id", "client_secret"}`, written by bootstrap. Read per login, so the order of the two units does not matter.
    app_file: String,
    /// The Operator's credentials, for asking whether a login is still an admin.
    operator: Arc<Gitea>,
}

#[derive(Deserialize)]
struct App {
    client_id: String,
    client_secret: String,
}

/// The signed-in Gitea login, put on every request that passes `require`.
#[derive(Clone)]
pub struct Login(pub String);

/// Where browsers reach this Ferro, no trailing slash.
pub fn ferro_url() -> String {
    std::env::var("FERRO_URL").unwrap_or_else(|_| "http://localhost:8080".into()).trim_end_matches('/').into()
}

impl Auth {
    pub fn from_env(pool: PgPool, operator: Gitea) -> Auth {
        let var = |k: &str, default: &str| std::env::var(k).unwrap_or_else(|_| default.into());
        Auth {
            pool,
            http: reqwest::Client::new(),
            url: ferro_url(),
            gitea: var("FERRO_GITEA", "http://127.0.0.1:3000"),
            app_file: var("FERRO_OAUTH_FILE", "/state/ferromancer-oauth/app.json"),
            operator: Arc::new(operator),
        }
    }

    fn app(&self) -> Result<App, Failure> {
        let read = || -> Result<App, Box<dyn std::error::Error>> { Ok(serde_json::from_slice(&std::fs::read(&self.app_file)?)?) };
        read().map_err(|e| (StatusCode::SERVICE_UNAVAILABLE, format!("the Gitea OAuth2 application is not registered yet: {e}")))
    }

    fn redirect_uri(&self) -> String {
        format!("{}/auth/callback", self.url)
    }

    /// Asked of Gitea as the Operator, so no per-user token has to be kept: an OAuth2 refresh token would be one more
    /// secret per session in Postgres, and Gitea rotates it on every use.
    async fn is_admin(&self, login: &str) -> Result<bool, Failure> {
        let res = self.operator.as_operator(Method::GET, &format!("/users/{login}")).send().await.map_err(ise)?;
        if res.status() == StatusCode::NOT_FOUND {
            return Ok(false); // deleted
        }
        let user: Value = res.error_for_status().map_err(ise)?.json().await.map_err(ise)?;
        Ok(user["is_admin"] == true)
    }

    fn cookie(&self, value: &str, max_age: u32) -> (header::HeaderName, String) {
        let secure = if self.url.starts_with("https://") { "; Secure" } else { "" };
        (header::SET_COOKIE, format!("{COOKIE}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"))
    }
}

pub fn router(auth: Auth) -> Router {
    Router::new().route("/auth/login", get(login)).route("/auth/callback", get(callback)).route("/auth/logout", post(logout)).with_state(auth)
}

fn ise(e: impl std::fmt::Display) -> Failure {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
}

fn session_id(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::COOKIE)?.to_str().ok()?.split(';').find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

#[derive(Deserialize)]
struct Start {
    /// Where to go once signed in: a path of this site (`local_path`).
    next: Option<String>,
    /// Set by the redirect to the configured address, so a proxy that rewrites Host cannot make it loop.
    moved: Option<String>,
}

/// A path of this site, never `//host` or `/\host`, which a browser takes for another site.
fn local_path(p: &str) -> Option<&str> {
    (p.starts_with('/') && !p.starts_with("//") && !p.starts_with("/\\")).then_some(p)
}

/// Whether the request came to the host (and port) browsers are configured to reach this Ferro at. A missing Host counts as the same.
fn same_host(headers: &HeaderMap, url: &str) -> bool {
    let bare = |h: &str| h.strip_suffix(":80").or_else(|| h.strip_suffix(":443")).unwrap_or(h).to_ascii_lowercase();
    let want = url.split_once("://").map_or(url, |(_, r)| r).split('/').next().unwrap_or_default();
    headers.get(header::HOST).and_then(|h| h.to_str().ok()).is_none_or(|h| bare(h) == bare(want))
}

async fn login(State(a): State<Auth>, headers: HeaderMap, Query(q): Query<Start>) -> Result<Response, Failure> {
    let next = q.next.as_deref().and_then(local_path);
    // Gitea returns to the configured address only: a sign-in started at another one (`127.0.0.1` for `localhost`) would set its cookie where the callback
    // never sees it. So it starts over there, once.
    if q.moved.is_none() && !same_host(&headers, &a.url) {
        let to = reqwest::Url::parse_with_params(&format!("{}/auth/login", a.url), next.map(|n| ("next", n)).into_iter().chain([("moved", "1")])).map_err(ise)?;
        return Ok(Redirect::to(to.as_str()).into_response());
    }
    let (id, verifier) = (random_secret().map_err(ise)?, random_secret().map_err(ise)?);
    let app = a.app()?;
    sqlx::query(&format!("delete from sessions where created_at < now() - interval '{LIFETIME}' or (login is null and created_at < now() - interval '{PENDING}')"))
        .execute(&a.pool)
        .await
        .map_err(ise)?;
    let made = sqlx::query("insert into sessions (id, verifier, next) select $1, $2, $4 where (select count(*) from sessions where login is null) < $3")
        .bind(&id)
        .bind(&verifier)
        .bind(MAX_PENDING)
        .bind(next)
        .execute(&a.pool)
        .await
        .map_err(ise)?;
    if made.rows_affected() == 0 {
        return Err((StatusCode::SERVICE_UNAVAILABLE, "too many sign-ins in progress, try again in a few minutes".into()));
    }
    // The state is the pending session's id, and only the browser that holds it as a cookie can finish the sign-in.
    let to = reqwest::Url::parse_with_params(
        &format!("{}/gitea/login/oauth/authorize", a.url),
        [
            ("response_type", "code"),
            ("client_id", &app.client_id),
            ("redirect_uri", &a.redirect_uri()),
            ("state", &id),
            ("code_challenge", &challenge(&verifier)),
            ("code_challenge_method", "S256"),
        ],
    )
    .map_err(ise)?;
    Ok(([a.cookie(&id, 600)], Redirect::to(to.as_str())).into_response())
}

#[derive(Deserialize)]
struct Callback {
    code: String,
    state: String,
}

async fn callback(State(a): State<Auth>, headers: HeaderMap, Query(q): Query<Callback>) -> Result<Response, Failure> {
    let bad = |m: &str| (StatusCode::BAD_REQUEST, m.to_string());
    if session_id(&headers) != Some(&q.state) {
        return Err(bad(&format!("this sign-in was not started by this browser: start again at {}/", a.url)));
    }
    // One try per sign-in: the row goes whatever happens next.
    let pending: Option<(Option<String>, Option<String>)> =
        sqlx::query_as(&format!("delete from sessions where id = $1 and login is null and created_at > now() - interval '{PENDING}' returning verifier, next"))
            .bind(&q.state)
            .fetch_optional(&a.pool)
            .await
            .map_err(ise)?;
    let (verifier, next) = pending.and_then(|(v, n)| Some((v?, n))).ok_or_else(|| bad("unknown, expired or used sign-in"))?;
    let app = a.app()?;
    let token: Value = a
        .http
        .post(format!("{}/login/oauth/access_token", a.gitea))
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", &app.client_id),
            ("client_secret", &app.client_secret),
            ("redirect_uri", &a.redirect_uri()),
            ("code", &q.code),
            ("code_verifier", &verifier),
        ])
        .send()
        .await
        .map_err(ise)?
        .error_for_status()
        .map_err(ise)?
        .json()
        .await
        .map_err(ise)?;
    // Asked of Gitea with the user's own token. The token is not kept: it has done its job.
    let user: Value = a
        .http
        .get(format!("{}/api/v1/user", a.gitea))
        .bearer_auth(token["access_token"].as_str().ok_or_else(|| ise("Gitea returned no access token"))?)
        .send()
        .await
        .map_err(ise)?
        .error_for_status()
        .map_err(ise)?
        .json()
        .await
        .map_err(ise)?;
    if user["is_admin"] != true {
        return Err((StatusCode::FORBIDDEN, "only Gitea admins may sign in".into()));
    }
    let id = random_secret().map_err(ise)?; // a fresh id: the one in the URL is not the session's
    sqlx::query("insert into sessions (id, login) values ($1, $2)").bind(&id).bind(user["login"].as_str().ok_or_else(|| ise("Gitea returned no login"))?).execute(&a.pool).await.map_err(ise)?;
    Ok(([a.cookie(&id, 7 * 86400)], Redirect::to(next.as_deref().and_then(local_path).unwrap_or("/"))).into_response())
}

async fn logout(State(a): State<Auth>, headers: HeaderMap) -> Result<Response, Failure> {
    if let Some(id) = session_id(&headers) {
        sqlx::query("delete from sessions where id = $1").bind(id).execute(&a.pool).await.map_err(ise)?;
    }
    Ok(([a.cookie("", 0)], StatusCode::NO_CONTENT).into_response())
}

/// The login of a live session, if its user is still an admin: Gitea is asked again when the last check is over an hour old.
async fn lookup(a: &Auth, id: &str) -> Result<Option<String>, Failure> {
    let row: Option<(String, bool)> = sqlx::query_as(&format!(
        "select login, checked_at < now() - interval '{RECHECK}' from sessions where id = $1 and login is not null and created_at > now() - interval '{LIFETIME}'"
    ))
    .bind(id)
    .fetch_optional(&a.pool)
    .await
    .map_err(ise)?;
    let Some((login, stale)) = row else { return Ok(None) };
    if stale {
        // Fails closed: with Gitea unreachable the request errors, and the session survives for the next try.
        if !a.is_admin(&login).await? {
            sqlx::query("delete from sessions where id = $1").bind(id).execute(&a.pool).await.map_err(ise)?;
            return Ok(None);
        }
        sqlx::query("update sessions set checked_at = now() where id = $1").bind(id).execute(&a.pool).await.map_err(ise)?;
    }
    Ok(Some(login))
}

/// Everything behind this layer needs a session: the API gets 401, any other path goes to the login.
pub async fn require(State(a): State<Auth>, mut req: Request, next: Next) -> Response {
    let found = match session_id(req.headers()) {
        None => Ok(None),
        Some(id) => lookup(&a, id).await,
    };
    match found {
        Ok(Some(login)) => {
            req.extensions_mut().insert(Login(login));
            next.run(req).await
        }
        Ok(None) if req.uri().path() == "/api" || req.uri().path().starts_with("/api/") => StatusCode::UNAUTHORIZED.into_response(),
        Ok(None) => {
            // Back to the page asked for, once signed in.
            let here = req.uri().path_and_query().map_or("/", |p| p.as_str());
            let q = reqwest::Url::parse_with_params("http://x/", [("next", here)]).ok().and_then(|u| u.query().map(String::from)).unwrap_or_default();
            Redirect::to(&format!("/auth/login?{q}")).into_response()
        }
        Err(e) => e.into_response(),
    }
}

/// Anything but GET or HEAD must say it comes from this Ferro's own origin: SameSite=Lax alone is not a defence.
fn same_origin(method: &Method, headers: &HeaderMap, url: &str) -> bool {
    if matches!(*method, Method::GET | Method::HEAD) {
        return true;
    }
    match headers.get(header::ORIGIN) {
        Some(origin) => origin.as_bytes() == url.as_bytes(),
        None => headers.get("sec-fetch-site").is_some_and(|s| s == "same-origin"),
    }
}

/// Layered over the whole app, so `/auth/logout` is covered too.
pub async fn csrf(State(url): State<String>, req: Request, next: Next) -> Response {
    if same_origin(req.method(), req.headers(), &url) {
        next.run(req).await
    } else {
        (StatusCode::FORBIDDEN, "cross-origin request refused").into_response()
    }
}

/// Who is signed in; the UI asks this first.
pub async fn me(Extension(Login(login)): Extension<Login>) -> Json<Value> {
    Json(json!({ "login": login }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_rfc7636() {
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn only_same_origin_may_change_state() {
        let url = "https://ferro.example";
        fn h(pairs: &[(&'static str, &str)]) -> HeaderMap {
            pairs.iter().map(|(k, v)| (header::HeaderName::from_static(k), v.parse().unwrap())).collect()
        }
        assert!(same_origin(&Method::GET, &h(&[("origin", "https://evil.example")]), url)); // reads are not guarded
        assert!(same_origin(&Method::HEAD, &h(&[]), url));
        assert!(same_origin(&Method::POST, &h(&[("origin", url)]), url));
        assert!(!same_origin(&Method::POST, &h(&[("origin", "https://evil.example")]), url));
        assert!(!same_origin(&Method::POST, &h(&[("origin", "https://ferro.example.evil.test")]), url));
        assert!(!same_origin(&Method::POST, &h(&[("origin", "null")]), url));
        assert!(!same_origin(&Method::DELETE, &h(&[]), url)); // neither header
        assert!(same_origin(&Method::POST, &h(&[("sec-fetch-site", "same-origin")]), url));
        assert!(!same_origin(&Method::POST, &h(&[("sec-fetch-site", "cross-site")]), url));
        // Origin wins over Sec-Fetch-Site when both are present.
        assert!(!same_origin(&Method::POST, &h(&[("origin", "https://evil.example"), ("sec-fetch-site", "same-origin")]), url));
    }

    #[test]
    fn returns_only_to_a_path_of_this_site_and_starts_at_its_address() {
        assert_eq!(local_path("/chat/1?x=1"), Some("/chat/1?x=1"));
        for p in ["//evil.example/", "/\\evil.example", "https://evil.example/", "chat/1", ""] {
            assert_eq!(local_path(p), None, "{p}");
        }
        let host = |h: &str| [(header::HOST, h.parse().unwrap())].into_iter().collect::<HeaderMap>();
        assert!(same_host(&host("localhost:8080"), "http://localhost:8080"));
        assert!(same_host(&host("Ferro.Lan"), "http://ferro.lan"));
        assert!(same_host(&host("ferro.lan:443"), "https://ferro.lan/"));
        assert!(!same_host(&host("127.0.0.1:8080"), "http://localhost:8080"));
        assert!(same_host(&HeaderMap::new(), "http://localhost:8080"));
    }

    #[test]
    fn finds_the_session_cookie_among_others() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, "a=1; ferro_session=abc; b=2".parse().unwrap());
        assert_eq!(session_id(&h), Some("abc"));
        h.insert(header::COOKIE, "xferro_session=abc".parse().unwrap());
        assert_eq!(session_id(&h), None);
    }
}
