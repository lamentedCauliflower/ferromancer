//! Login through Gitea, which is the OAuth2 provider (authorization code with PKCE, done here, not in the browser).
//! Only Gitea admins (the Operator) get a session: a random id in an HttpOnly cookie, kept in Postgres.
use crate::provision::random_secret;
use axum::{
    extract::{Query, Request, State},
    http::{header, HeaderMap, StatusCode},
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

const COOKIE: &str = "ferro_session";
const LIFETIME: &str = "7 days";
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
    pub fn from_env(pool: PgPool) -> Auth {
        let var = |k: &str, default: &str| std::env::var(k).unwrap_or_else(|_| default.into());
        Auth {
            pool,
            http: reqwest::Client::new(),
            url: ferro_url(),
            gitea: var("FERRO_GITEA", "http://127.0.0.1:3000"),
            app_file: var("FERRO_OAUTH_FILE", "/state/ferromancer-oauth/app.json"),
        }
    }

    fn app(&self) -> Result<App, Failure> {
        let read = || -> Result<App, Box<dyn std::error::Error>> { Ok(serde_json::from_slice(&std::fs::read(&self.app_file)?)?) };
        read().map_err(|e| (StatusCode::SERVICE_UNAVAILABLE, format!("the Gitea OAuth2 application is not registered yet: {e}")))
    }

    fn redirect_uri(&self) -> String {
        format!("{}/auth/callback", self.url)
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

async fn login(State(a): State<Auth>) -> Result<Response, Failure> {
    let (id, verifier) = (random_secret().map_err(ise)?, random_secret().map_err(ise)?);
    let app = a.app()?;
    sqlx::query(&format!("delete from sessions where created_at < now() - interval '{LIFETIME}'")).execute(&a.pool).await.map_err(ise)?;
    sqlx::query("insert into sessions (id, verifier) values ($1, $2)").bind(&id).bind(&verifier).execute(&a.pool).await.map_err(ise)?;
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
        return Err(bad("this sign-in was not started by this browser"));
    }
    // One try per sign-in: the row goes whatever happens next.
    let verifier: Option<Option<String>> =
        sqlx::query_scalar("delete from sessions where id = $1 and login is null returning verifier").bind(&q.state).fetch_optional(&a.pool).await.map_err(ise)?;
    let verifier = verifier.flatten().ok_or_else(|| bad("unknown or used sign-in"))?;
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
    // ponytail: admin status is checked at sign-in only; a demoted Operator keeps the session until it expires or they sign out.
    Ok(([a.cookie(&id, 7 * 86400)], Redirect::to("/")).into_response())
}

async fn logout(State(a): State<Auth>, headers: HeaderMap) -> Result<Response, Failure> {
    if let Some(id) = session_id(&headers) {
        sqlx::query("delete from sessions where id = $1").bind(id).execute(&a.pool).await.map_err(ise)?;
    }
    Ok(([a.cookie("", 0)], StatusCode::NO_CONTENT).into_response())
}

/// Everything behind this layer needs a session: the API gets 401, any other path goes to the login.
pub async fn require(State(a): State<Auth>, mut req: Request, next: Next) -> Response {
    let found = match session_id(req.headers()) {
        None => Ok(None),
        Some(id) => {
            sqlx::query_scalar::<_, String>(&format!("select login from sessions where id = $1 and login is not null and created_at > now() - interval '{LIFETIME}'"))
                .bind(id)
                .fetch_optional(&a.pool)
                .await
        }
    };
    match found {
        Ok(Some(login)) => {
            req.extensions_mut().insert(Login(login));
            next.run(req).await
        }
        Ok(None) if req.uri().path() == "/api" || req.uri().path().starts_with("/api/") => StatusCode::UNAUTHORIZED.into_response(),
        Ok(None) => Redirect::to("/auth/login").into_response(),
        Err(e) => ise(e).into_response(),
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
    fn finds_the_session_cookie_among_others() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, "a=1; ferro_session=abc; b=2".parse().unwrap());
        assert_eq!(session_id(&h), Some("abc"));
        h.insert(header::COOKIE, "xferro_session=abc".parse().unwrap());
        assert_eq!(session_id(&h), None);
    }
}
