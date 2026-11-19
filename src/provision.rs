//! Converges Gitea to the Agents declared in Nix: one restricted Bot account each, with a token
//! kept in our database. Safe to run on every start: it reads before it writes.
use reqwest::{Client, Method, RequestBuilder, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Deserialize)]
pub struct Config {
    operator: String,
    agents: BTreeMap<String, Agent>,
}

#[derive(Deserialize)]
struct Agent {
    role: String,
}

impl Config {
    pub fn load() -> Result<Config> {
        Ok(serde_json::from_slice(&std::fs::read(std::env::var("FERRO_CONFIG")?)?)?)
    }
}

struct Gitea {
    http: Client,
    base: String,
    operator: String,
    password: String,
}

impl Gitea {
    fn as_operator(&self, method: Method, path: &str) -> RequestBuilder {
        self.http.request(method, format!("{}{path}", self.base)).basic_auth(&self.operator, Some(&self.password))
    }
}

pub async fn run(cfg: &Config, pool: &PgPool) -> Result<()> {
    let creds = std::env::var("CREDENTIALS_DIRECTORY")?;
    let gitea = Gitea {
        http: Client::new(),
        base: std::env::var("FERRO_GITEA_API").unwrap_or_else(|_| "http://127.0.0.1:3000/api/v1".into()),
        operator: cfg.operator.clone(),
        password: std::fs::read_to_string(format!("{creds}/operator-password"))?.trim_end().to_string(),
    };
    for (name, agent) in &cfg.agents {
        provision(&gitea, pool, name, agent).await?;
    }
    Ok(())
}

async fn provision(g: &Gitea, pool: &PgPool, name: &str, agent: &Agent) -> Result<()> {
    // Reuse the stored token while Gitea still accepts it.
    let stored: Option<String> =
        sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(name).fetch_optional(pool).await?;
    let token_ok = match stored {
        Some(t) => g.http.get(format!("{}/user", g.base)).header("Authorization", format!("token {t}")).send().await?.status() == StatusCode::OK,
        None => false,
    };

    if g.as_operator(Method::GET, &format!("/users/{name}")).send().await?.status() == StatusCode::NOT_FOUND {
        // The password is never used or kept: Gitea needs one, and tokens are minted below.
        g.as_operator(Method::POST, "/admin/users")
            .json(&json!({ "username": name, "email": format!("{name}@bots.invalid"), "password": random_secret()?, "must_change_password": false }))
            .send().await?.error_for_status()?;
    }

    // Converge on every start. Owners keep the default repo quota (-1); everyone else gets none.
    let mut patch = json!({ "login_name": name, "source_id": 0, "restricted": true,
        "max_repo_creation": if agent.role == "owner" { -1 } else { 0 } });
    let bot_pw = random_secret()?;
    if !token_ok {
        patch["password"] = Value::String(bot_pw.clone());
        patch["must_change_password"] = Value::Bool(false);
    }
    g.as_operator(Method::PATCH, &format!("/admin/users/{name}")).json(&patch).send().await?.error_for_status()?;
    if token_ok {
        return Ok(());
    }

    // Token calls need the Bot's own credentials. Drop a stale token of ours first: names are unique.
    let tokens = format!("{}/users/{name}/tokens", g.base);
    g.http.delete(format!("{tokens}/ferromancer")).basic_auth(name, Some(&bot_pw)).send().await?;
    let made: Value = g.http.post(&tokens).basic_auth(name, Some(&bot_pw))
        .json(&json!({ "name": "ferromancer", "scopes": ["all"] }))
        .send().await?.error_for_status()?.json().await?;
    let token = made["sha1"].as_str().ok_or("Gitea returned no token")?;
    sqlx::query("insert into agent_tokens (agent, token) values ($1, $2) on conflict (agent) do update set token = excluded.token")
        .bind(name).bind(token).execute(pool).await?;
    Ok(())
}

fn random_secret() -> Result<String> {
    use std::io::Read;
    let mut b = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}
