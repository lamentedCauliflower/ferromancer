//! Converges Gitea to the Agents declared in Nix: the four Role teams (which is what enforces each
//! Role, ADR 0002), then one restricted Bot account per Agent in its Role's team, with a token
//! kept in our database. An Agent the config dropped is disabled, its tokens revoked. Safe to run
//! on every pass: it reads before it writes.
use reqwest::{Client, Method, RequestBuilder, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    operator: String,
    pub org: String,
    agents: BTreeMap<String, Agent>,
    /// The Agent whose Resolutions settle conflicts at the front of Merge Queues (`services.ferromancer.merger`, nix/guest.nix): null while the Ferro has no reviewer.
    #[serde(default)]
    merger: Option<String>,
    /// Size of the Workspace pool, which is the global cap on concurrent Runs.
    pub max_concurrent_runs: usize,
    /// Seconds a Chat Run waits for the next message before it ends.
    pub chat_idle_seconds: u64,
    /// Days a finished Run's session file is kept (ticket 36).
    pub run_retention_days: u32,
    /// What a Run executes: Pi in RPC mode (the fake Pi in tests).
    pub pi_command: Vec<String>,
    /// JSON file (nix/guest.nix): provider to the model ids it knows, or null for a provider with an endpoint of its own.
    models_file: String,
    /// The Config Mirror's files (nix/guest.nix): path to text.
    mirror: BTreeMap<String, String>,
    /// Where Gitea's API is; `FERRO_GITEA_API` unless set (a test's own Gitea).
    #[serde(default)]
    gitea_api: Option<String>,
    /// The Operator's token file; `FERRO_GITEA_TOKEN_FILE` unless set (a test's own Gitea).
    #[serde(default)]
    gitea_token_file: Option<String>,
    /// The root helper's command, which takes `start`, `stop`, `stop-all` and `check-key`: `sudo -n ferro-run` unless set (the tests' own script).
    #[serde(default = "root_helper_default")]
    root_helper: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub role: String,
    pub description: String,
    /// Display-only: another Agent's name.
    pub reports_to: Option<String>,
    /// Display-only job name, such as "Lead planner".
    pub title: Option<String>,
    /// `<provider>/<model id>`.
    pub model: String,
    /// USD per UTC day; none when null.
    pub daily_cost_cap: Option<f64>,
    /// Seconds a Run may last; ferro-run enforces it (RuntimeMaxSec), the supervisor reads it to tell a timeout from a crash.
    pub run_timeout: u64,
    /// Most Runs of this Agent at once, Task and Chat Runs together; none (null) when only the global cap applies.
    pub max_concurrent_runs: Option<usize>,
    #[serde(default)]
    pub chat: Chat,
}

#[derive(Deserialize, Default)]
pub struct Chat {
    pub enable: bool,
}

impl Config {
    pub fn agents(&self) -> &BTreeMap<String, Agent> {
        &self.agents
    }

    pub fn has_agent(&self, name: &str) -> bool {
        self.agents.contains_key(name)
    }

    pub fn merger(&self) -> Option<&str> {
        self.merger.as_deref()
    }

    pub fn is_chatable(&self, name: &str) -> bool {
        self.agents.get(name).is_some_and(|a| a.chat.enable)
    }

    pub fn has_reviewer(&self, name: &str) -> bool {
        self.agents.get(name).is_some_and(|a| a.role == "reviewer")
    }

    pub fn run_timeout(&self, name: &str) -> std::time::Duration {
        std::time::Duration::from_secs(self.agents.get(name).map_or(u64::MAX, |a| a.run_timeout))
    }

    pub fn concurrency_cap(&self, name: &str) -> Option<usize> {
        self.agents.get(name)?.max_concurrent_runs
    }

    pub fn daily_cost_cap(&self, name: &str) -> Option<f64> {
        self.agents.get(name)?.daily_cost_cap
    }

    pub fn load() -> Result<Config> {
        Config::from_value(serde_json::from_slice(&std::fs::read(std::env::var("FERRO_CONFIG")?)?)?)
    }

    /// What `load` and the tests (`src/testgitea.rs`) both build: an empty `rootHelper` is an error, not a panic on its first element.
    pub fn from_value(v: Value) -> Result<Config> {
        let cfg: Config = serde_json::from_value(v)?;
        if cfg.root_helper.is_empty() {
            return Err("rootHelper must not be empty".into());
        }
        Ok(cfg)
    }

    /// The root helper's command with `args` after it: `sudo -n ferro-run` in production (nix/guest.nix), a test's own script beside `src/testgitea.rs`.
    fn root_helper_command(&self, args: &[&str]) -> std::process::Command {
        let mut c = std::process::Command::new(&self.root_helper[0]);
        c.args(&self.root_helper[1..]).args(args);
        c
    }

    pub fn root_helper(&self, args: &[&str]) -> tokio::process::Command {
        self.root_helper_command(args).into()
    }

    /// The same, where there is no runtime to await in (`Drop for Ferro`, which stops the Runs a test leaves behind).
    #[cfg(test)]
    pub fn root_helper_blocking(&self, args: &[&str]) -> std::process::Command {
        self.root_helper_command(args)
    }
}

fn root_helper_default() -> Vec<String> {
    vec!["sudo".into(), "-n".into(), "ferro-run".into()]
}

pub struct Gitea {
    pub http: Client,
    pub base: String,
    /// The Operator's Gitea user (admin): Ferromancer acts as it, and an Escalation assigns to it.
    pub operator: String,
    /// Bootstrap's access token for the Operator (ticket 65), read on every request: bootstrap may replace it while we run.
    token_file: String,
}

impl Gitea {
    /// Basic auth with the token as the password: Gitea's tokens API (Agents' tokens) refuses the `token` header. Not the Operator's
    /// password, so two-factor auth cannot get in the way. A missing file sends an empty token, which Gitea answers with a 401.
    pub fn as_operator(&self, method: Method, path: &str) -> RequestBuilder {
        self.http.request(method, format!("{}{path}", self.base)).basic_auth(&self.operator, Some(self.token()))
    }

    /// The Operator's token as it is now (empty when the file is missing).
    pub fn token(&self) -> String {
        std::fs::read_to_string(&self.token_file).unwrap_or_default().trim_end().to_string()
    }
}

pub fn gitea(cfg: &Config) -> Result<Gitea> {
    let env = |k: &str, default: &str| std::env::var(k).ok().unwrap_or_else(|| default.into());
    Ok(Gitea {
        // Every Gitea call gives up after 60 s: one hung call would otherwise stop the sweep loop, and every `/pass` caller with it (ticket 131).
        // The longest call there is, the Config Mirror's one `contents` commit, measured at 0.27 s in the harness (ticket 131's notes), and a whole
        // interval fits in it many times over. ponytail: one timeout for every call, rather than one per request.
        http: Client::builder().timeout(std::time::Duration::from_secs(60)).build()?,
        base: cfg.gitea_api.clone().unwrap_or_else(|| env("FERRO_GITEA_API", "http://127.0.0.1:3000/api/v1")),
        operator: cfg.operator.clone(),
        token_file: cfg.gitea_token_file.clone().unwrap_or_else(|| env("FERRO_GITEA_TOKEN_FILE", "/state/ferromancer-oauth/admin-token")),
    })
}

/// The branch protection rules of an org repo. The Config Mirror has one on every branch that only the Operator may push to. Any other repo has the
/// standard one on `main` and one on every other branch (`**`) that keeps the reviewers off every pull request branch (ticket 92): a reviewer holds
/// `repo.code: write`, which it needed to merge (Gitea's merge is the doer's push to the base branch) before the Merge Queue (ADR 0005), so no unit
/// permission stops its pushes, but a push whitelist does. It names the Operator and the Roles that write code, and no one may force-push (a Rework merges the base and never rebases, ticket 137; the `false` is sent so that
/// a repo protected before it converges, as `differs` reads only what is sent). A merge into a branch other than `main` is
/// unchanged (the rule has no merge whitelist or required approvals), and no branch can be deleted, except the head branch of a merged pull request by
/// the merge itself (`protect_repo` makes that the repo's default; the Gitea package is patched to let that cleanup past the rule).
/// Gitea takes the first matching rule by `priority`, and a new rule gets the highest so far, so both are set: a `main` rule deleted and recreated
/// would otherwise rank after `**` and lose its merge whitelist. A glob rule is not sent a `branch_name`: Gitea answers it empty, which reads as drift.
fn rules(cfg: &Config, repo: &str) -> Vec<Value> {
    if repo == mirror_repo(cfg) {
        return vec![json!({ "rule_name": "**", "enable_push": true, "enable_push_whitelist": true,
            "push_whitelist_usernames": [cfg.operator], "push_whitelist_teams": [], "enable_merge_whitelist": false })];
    }
    // In the order Gitea answers a rule's teams (by name), so `differs` finds nothing to write.
    let writers = [team_name("implementer"), team_name("owner")];
    vec![main_rule(&cfg.operator), json!({ "rule_name": "**", "priority": 2, "enable_push": true, "enable_push_whitelist": true,
        "push_whitelist_usernames": [cfg.operator], "push_whitelist_teams": writers, "enable_force_push": false, "enable_merge_whitelist": false })]
}

/// The Operator alone is on the merge whitelist: no Agent merges, Ferromancer merges each Merge Queue's front as the Operator (ADR 0005), without
/// `force_merge`, so Gitea still asks for a reviewer's approval. The admin override is allowed, so the Operator merges by hand without anyone's
/// approval; no Agent is an admin (ticket 68). The empty team list is sent, so a repo protected while reviewers merged converges.
fn main_rule(operator: &str) -> Value {
    let reviewers = team_name("reviewer");
    json!({ "branch_name": "main", "rule_name": "main", "priority": 1, "enable_push": false, "enable_push_whitelist": false,
        "push_whitelist_usernames": [], "push_whitelist_teams": [],
        "enable_merge_whitelist": true, "merge_whitelist_usernames": [operator], "merge_whitelist_teams": [],
        "required_approvals": 1, "block_on_official_review_requests": true, "enable_approvals_whitelist": true, "approvals_whitelist_username": [], "approvals_whitelist_teams": [reviewers],
        "block_admin_merge_override": false, "protected_file_patterns": "", "unprotected_file_patterns": "" })
}

/// Makes every org repo standard (ADR 0002). Agents act only through their Role team, so any direct collaborator
/// access is stripped (Gitea makes a repo's creator an admin, who could edit or delete its protection). Every `main`
/// rule is then reset (or recreated) to: no direct push, one approval from the reviewer team and no reviewer still
/// requested (so reviewers in series all review), only the Operator merges (Ferromancer's Merge Queue merges as the Operator), no file patterns that bypass it. The Config Mirror gets its own rule, and the other repos a second one on every other branch (`rules`). A repo that fails is logged and skipped; only the org listing failing fails the sweep.
/// Every repo and org webhook is deleted too (ticket 97, `strip_hooks`).
/// ponytail: lists every repo each sweep; fine for a LAN-sized Ferro. A repo-created webhook (ticket 31) protects a new repo at once; this pass stays the truth.
pub async fn protect(cfg: &Config) -> Result<()> {
    let g = gitea(cfg)?;
    strip_hooks(&g, &format!("/orgs/{}/hooks", cfg.org)).await?;
    for page in 1.. {
        let repos: Vec<Value> = g.as_operator(Method::GET, &format!("/orgs/{}/repos?limit=50&page={page}", cfg.org)).send().await?.error_for_status()?.json().await?;
        if repos.is_empty() {
            return Ok(());
        }
        for r in repos {
            let name = r["full_name"].as_str().ok_or("repo without full_name")?;
            // One repo failing (deleted mid-sweep, archived, a 5xx) must not leave the others unprotected.
            if let Err(e) = protect_repo(&g, cfg, name).await {
                eprintln!("protecting {name} failed, skipping it this sweep: {e}");
            }
        }
    }
    unreachable!()
}

/// One repo, as `protect` does each: for a repo-created delivery (ticket 31).
pub async fn protect_one(cfg: &Config, name: &str) -> Result<()> {
    protect_repo(&gitea(cfg)?, cfg, name).await
}

async fn protect_repo(g: &Gitea, cfg: &Config, name: &str) -> Result<()> {
    // Two protects of one repo at once (a start's mirror, a repo-created delivery and the sweep's pass) both read no rule and both
    // create it, and Gitea answers the loser 403 "already exist" (ticket 107): the start's mirror then wrote nothing until its retry.
    // ponytail: one lock for every repo; protection is a handful of requests per sweep.
    static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _held = ONE_AT_A_TIME.lock().await;
    let repo = format!("/repos/{name}");
    for agent in cfg.agents.keys() {
        g.as_operator(Method::DELETE, &format!("{repo}/collaborators/{agent}")).send().await?.error_for_status()?;
    }
    // After the stripping above, so the creator cannot add one again.
    strip_hooks(g, &format!("{repo}/hooks")).await?;
    // A merged pull request takes its head branch with it (ticket 101): a merge that does not say otherwise asks Gitea to delete it
    // (`default_delete_branch_after_merge`), and the package patch lets that post-merge cleanup past the `**` rule, which forbids
    // deleting any protected branch. `gt pr merge` reads this setting and sends it, so a reviewer's merge needs no flag. A repo with pull
    // requests off is left as it is: the Config Mirror and a deliberately pull-request-less repo would get the unit back with this setting.
    let current: Value = g.as_operator(Method::GET, &repo).send().await?.error_for_status()?.json().await?;
    let want = json!({ "default_delete_branch_after_merge": true });
    if current["has_pull_requests"] == true && differs(&current, &want) {
        g.as_operator(Method::PATCH, &repo).json(&want).send().await?.error_for_status()?;
    }
    let path = format!("{repo}/branch_protections");
    for rule in rules(cfg, name) {
        let path_rule = format!("{path}/{}", rule["rule_name"].as_str().unwrap_or("main"));
        let current = g.as_operator(Method::GET, &path_rule).send().await?;
        let current = if current.status() == StatusCode::NOT_FOUND { None } else { Some(current.error_for_status()?.json().await?) };
        converge(g, &path, &path_rule, current, &rule).await?;
    }
    // Tag rules are found by pattern, and patched by id.
    let path = format!("{repo}/tag_protections");
    let tags: Vec<Value> = g.as_operator(Method::GET, &path).send().await?.error_for_status()?.json().await?;
    let current = tags.into_iter().find(|t| t["name_pattern"] == "*");
    let path_rule = format!("{path}/{}", current.as_ref().map_or(0, |t| t["id"].as_i64().unwrap_or(0)));
    converge(g, &path, &path_rule, current, &tag_rule(&cfg.operator)).await
}

/// Deletes every webhook at `path` (a repo's or the org's; the system hook is neither). Gitea records no creator, so none can be
/// told Operator-made from Agent-made, and an Agent's hook on a loopback service is a standing request from Gitea into the guest (ticket 97).
async fn strip_hooks(g: &Gitea, path: &str) -> Result<()> {
    loop {
        let hooks: Vec<Value> = g.as_operator(Method::GET, &format!("{path}?limit=50")).send().await?.error_for_status()?.json().await?;
        if hooks.is_empty() {
            return Ok(());
        }
        for h in hooks {
            g.as_operator(Method::DELETE, &format!("{path}/{}", h["id"])).send().await?.error_for_status()?;
        }
    }
}

/// Only the Operator may push or delete a tag, so an Agent cannot fake a release. Gitea has no admin bypass for tags: the Operator is named.
fn tag_rule(operator: &str) -> Value {
    json!({ "name_pattern": "*", "whitelist_usernames": [operator], "whitelist_teams": [] })
}

/// Creates `rule` at `create` when there is no `current` one, and patches it at `patch` only when it differs.
async fn converge(g: &Gitea, create: &str, patch: &str, current: Option<Value>, rule: &Value) -> Result<()> {
    let (method, url) = match current {
        None => (Method::POST, create),
        Some(c) if differs(&c, rule) => (Method::PATCH, patch),
        Some(_) => return Ok(()),
    };
    g.as_operator(method, url).json(rule).send().await?.error_for_status()?;
    Ok(())
}

/// Whether Gitea's `current` JSON lacks any of the `wanted` settings. Writing a branch protection rule makes Gitea mark every
/// open pull request on that branch as "checking" until it re-checks them, and a merge in that window is refused with 405
/// "Please try again later" (`CheckPullMergeable`). So a rule or team is only written when it drifted.
fn differs(current: &Value, wanted: &Value) -> bool {
    wanted.as_object().into_iter().flatten().any(|(k, v)| &current[k] != v)
}

/// `retry_only` skips the healthy Agents: after the first full pass, only an unhealthy one needs another go.
pub async fn run(cfg: &Config, pool: &PgPool, retry_only: bool) -> Result<()> {
    let unhealthy: Vec<String> = sqlx::query_scalar("select agent from agents_state where not healthy").fetch_all(pool).await?;
    let gitea = gitea(cfg)?;
    let teams = ensure_teams(&gitea, &cfg.org).await?;
    if !retry_only {
        // A stored row whose Agent the config no longer declares: an earlier start left it.
        let names: Vec<String> = cfg.agents.keys().cloned().collect();
        let removed: Vec<String> = sqlx::query_scalar("select agent from agent_tokens where agent <> all($1)").bind(&names).fetch_all(pool).await?;
        deprovision(&gitea, pool, &teams, &removed).await?;
    }
    // One Agent failing must not stop the others: record why, and the next sweep retries it.
    for (name, agent) in cfg.agents.iter().filter(|(n, _)| !retry_only || unhealthy.contains(n)) {
        let failure = provision(&gitea, pool, &teams, name, agent).await.err().map(|e| e.to_string())
            .or(runtime_check(cfg, name, agent).await.err().map(|e| e.to_string()));
        if let Some(reason) = &failure {
            eprintln!("Agent {name} is unhealthy: {reason}");
        }
        sqlx::query("insert into agents_state (agent, healthy, reason) values ($1, $2, $3) on conflict (agent) do update set healthy = excluded.healthy, reason = excluded.reason")
            .bind(name).bind(failure.is_none()).bind(failure).execute(pool).await?;
    }
    // The Config Mirror is regenerated on every pass (after the Agents exist, which its protection names), and its failure is logged rather
    // than returned: a mirror that cannot converge (an interrupted commit left it half-done, ticket 127) must not hold the sweep that comes
    // next, so the next pass tries again.
    if let Err(e) = mirror(&gitea, cfg).await {
        eprintln!("regenerating the Config Mirror failed, retrying at the next pass: {e}");
    }
    Ok(())
}

/// Deprovisions the Agents the config no longer declares: the account keeps its history (issues, comments and commits stay attributed to
/// it) but may no longer log in, and its tokens go in Gitea and here. A removed Agent has no live Run, Claim or Chat Run to end: a config
/// change restarts the backend, and `recover` stops and releases those before this runs.
/// One removed Agent failing must not leave the others half-done: log it, keep its row, and retry at the next start.
async fn deprovision(g: &Gitea, pool: &PgPool, teams: &[(&str, i64)], removed: &[String]) -> Result<()> {
    for name in removed {
        if let Err(e) = deprovision_one(g, pool, teams, name).await {
            eprintln!("deprovisioning {name} failed, retrying at the next start: {e}");
        }
    }
    Ok(())
}

async fn deprovision_one(g: &Gitea, pool: &PgPool, teams: &[(&str, i64)], name: &str) -> Result<()> {
    let user = g.as_operator(Method::GET, &format!("/users/{name}")).send().await?;
    let status = user.status();
    if status.is_success() {
        // A same-named account Ferromancer never made is none of its business: the Operator's user keeps working, only our stale row goes.
        if ours(&user.json().await?, name) {
            in_teams(g, teams, name, None).await?;
            revoke_tokens(g, name).await?;
            g.as_operator(Method::PATCH, &format!("/admin/users/{name}"))
                .json(&json!({ "prohibit_login": true })).send().await?.error_for_status()?;
        } else {
            eprintln!("leaving the account {name} alone: it is not one Ferromancer made");
        }
    } else if status != StatusCode::NOT_FOUND {
        return Err(format!("reading user {name} failed: {status}").into());
    }
    sqlx::query("delete from agent_tokens where agent = $1").bind(name).execute(pool).await?;
    sqlx::query("delete from agents_state where agent = $1").bind(name).execute(pool).await?;
    Ok(())
}

fn mirror_repo(cfg: &Config) -> String {
    format!("{}/config", cfg.org)
}

/// Regenerates the Config Mirror, the org's `config` repository, from `cfg.mirror`, as the Operator, on every pass: it reads the branch's
/// tree and each file's text, and makes one commit with what differs, none when nothing does. So a hand edit to the mirror (an Operator's,
/// or a stray commit) is reverted within one interval. Read-only to Agents: the Operator alone may push (the rule `protect` keeps), and pull
/// requests are off.
async fn mirror(g: &Gitea, cfg: &Config) -> Result<()> {
    let (repo, branch) = (mirror_repo(cfg), "main");
    if g.as_operator(Method::GET, &format!("/repos/{repo}")).send().await?.status() == StatusCode::NOT_FOUND {
        g.as_operator(Method::POST, &format!("/orgs/{}/repos", cfg.org))
            .json(&json!({ "name": "config", "private": true, "default_branch": branch, "description": "Read-only: Agent configuration, regenerated from Nix on every pass" }))
            .send().await?.error_for_status()?;
    }
    let want = json!({ "has_pull_requests": false, "has_issues": true });
    if differs(&g.as_operator(Method::GET, &format!("/repos/{repo}")).send().await?.error_for_status()?.json().await?, &want) {
        g.as_operator(Method::PATCH, &format!("/repos/{repo}")).json(&want).send().await?.error_for_status()?;
    }
    // Before any Agent could push to a repo that exists only just.
    protect_repo(g, cfg, &repo).await?;
    // path to blob sha, from the tree (an empty repo has no branch yet: nothing there).
    let tree = g.as_operator(Method::GET, &format!("/repos/{repo}/git/trees/{branch}?recursive=true&per_page=1000")).send().await?;
    let have: BTreeMap<String, String> = if tree.status().is_success() {
        let t: Value = tree.json().await?;
        t["tree"].as_array().into_iter().flatten().filter(|e| e["type"] == "blob")
            .filter_map(|e| Some((e["path"].as_str()?.to_string(), e["sha"].as_str()?.to_string()))).collect()
    } else {
        BTreeMap::new()
    };
    let mut files = vec![];
    for (path, text) in &cfg.mirror {
        let op = match have.get(path) {
            None => "create",
            Some(_) => {
                // A read Gitea refuses is a write to do, not an error: an interrupted commit (ticket 127) leaves the branch holding the
                // files while Gitea still reads the repo as empty, so `raw` answers 404; the commit this makes repairs that record too.
                let raw = g.as_operator(Method::GET, &format!("/repos/{repo}/raw/{path}?ref={branch}")).send().await?;
                if raw.status().is_success() && raw.text().await? == *text {
                    continue;
                }
                "update"
            }
        };
        files.push(json!({ "operation": op, "path": path, "content": B64.encode(text), "sha": have.get(path) }));
    }
    for (path, sha) in have.iter().filter(|(p, _)| !cfg.mirror.contains_key(*p)) {
        files.push(json!({ "operation": "delete", "path": path, "sha": sha }));
    }
    if !files.is_empty() {
        g.as_operator(Method::POST, &format!("/repos/{repo}/contents")).json(&json!({ "branch": branch, "message": "Regenerate the Config Mirror from Nix", "files": files }))
            .send().await?.error_for_status()?;
    }
    Ok(())
}

/// Whether the provider lists the model (`None`: an endpoint of its own, whose model the bundle declares; absent: not a provider Pi knows).
fn knows(models: &BTreeMap<String, Option<Vec<String>>>, provider: &str, model: &str) -> bool {
    models.get(provider).is_some_and(|ids| ids.as_ref().is_none_or(|ids| ids.iter().any(|i| i == model)))
}

/// Why an Agent's Runs could not work, without calling the provider: its model is not one the provider has, or its key
/// file is missing or empty. Only root reads the key share, so `ferro-run` looks.
async fn runtime_check(cfg: &Config, name: &str, agent: &Agent) -> Result<()> {
    let (provider, model) = agent.model.split_once('/').ok_or("model is not <provider>/<id>")?;
    if !knows(&serde_json::from_slice(&std::fs::read(&cfg.models_file)?)?, provider, model) {
        return Err(format!("model {model} is unknown to provider {provider}").into());
    }
    if !cfg.root_helper(&["check-key", name]).status().await?.success() {
        return Err(format!("the API key file of provider {provider} is missing or empty").into());
    }
    Ok(())
}

const ROLES: [&str; 4] = ["owner", "planner", "implementer", "reviewer"];

// Not "owners": Gitea's built-in Owners team is the org's admins and names are unique case-insensitively.
fn team_name(role: &str) -> String {
    format!("role-{role}")
}

/// Fixed per-Role unit permissions over every repo; only owners may create repos in the org.
fn team_body(role: &str) -> Value {
    let (pulls, code) = if role == "planner" { ("none", "read") } else { ("write", "write") };
    json!({ "name": team_name(role), "description": format!("Agents with the {role} Role"), "includes_all_repositories": true,
        "can_create_org_repo": role == "owner",
        "units_map": { "repo.issues": "write", "repo.pulls": pulls, "repo.code": code } })
}

/// Least scopes the Role's token needs. Owners also need `write:organization`: Gitea checks it on POST /orgs/{org}/repos.
fn scopes(role: &str) -> Vec<&'static str> {
    let mut s = match role {
        "planner" => vec!["write:issue", "read:repository", "read:user"],
        _ => vec!["write:repository", "write:issue", "read:user"],
    };
    if role == "owner" {
        s.push("write:organization");
    }
    s.sort();
    s
}

/// Creates the four Role teams, or corrects one that drifted; returns their ids by Role.
async fn ensure_teams(g: &Gitea, org: &str) -> Result<Vec<(&'static str, i64)>> {
    let existing: Vec<Value> = g.as_operator(Method::GET, &format!("/orgs/{org}/teams?limit=50")).send().await?.error_for_status()?.json().await?;
    let mut ids = vec![];
    for role in ROLES {
        let body = team_body(role);
        let id = match existing.iter().find(|t| t["name"] == body["name"]) {
            Some(t) => {
                let id = t["id"].as_i64().ok_or("Gitea returned no team id")?;
                if differs(t, &body) {
                    g.as_operator(Method::PATCH, &format!("/teams/{id}")).json(&body).send().await?.error_for_status()?;
                }
                id
            }
            None => g.as_operator(Method::POST, &format!("/orgs/{org}/teams")).json(&body).send().await?.error_for_status()?
                .json::<Value>().await?["id"].as_i64().ok_or("Gitea returned no team id")?,
        };
        ids.push((role, id));
    }
    Ok(ids)
}

async fn provision(g: &Gitea, pool: &PgPool, teams: &[(&str, i64)], name: &str, agent: &Agent) -> Result<()> {
    // Only an account we made is ours to change: its `<name>@bots.invalid` email is the marker (an Operator can see every
    // email), and it ends up a Bot. A non-Bot account carrying the marker is converted below; any other clash is refused.
    // ponytail: anyone who can set an email can claim a name; there is no sturdier marker once the Bot conversion is done.
    let existing = g.as_operator(Method::GET, &format!("/users/{name}")).send().await?;
    let missing = existing.status() == StatusCode::NOT_FOUND;
    if !missing && !ours(&existing.error_for_status()?.json::<Value>().await?, name) {
        return Err("username taken by a non-Agent account".into());
    }

    // Reuse the stored token while Gitea still accepts it and it carries exactly its Role's scopes.
    let stored: Option<String> =
        sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(name).fetch_optional(pool).await?;
    let works = match stored {
        Some(t) => g.http.get(format!("{}/user", g.base)).header("Authorization", format!("token {t}")).send().await?.status() == StatusCode::OK,
        None => false,
    };
    let token_ok = works && {
        let list: Vec<Value> = g.as_operator(Method::GET, &format!("/users/{name}/tokens")).send().await?.error_for_status()?.json().await?;
        list.iter().any(|t| t["name"] == "ferromancer" && {
            let mut have: Vec<&str> = t["scopes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            have.sort();
            have == scopes(&agent.role)
        })
    };

    if missing {
        // Gitea cannot create a Bot directly and wants a password here; the account turns into a Bot just below, and a
        // Bot cannot sign in by password. The password is never kept, and tokens are minted by the admin.
        g.as_operator(Method::POST, "/admin/users")
            .json(&json!({ "username": name, "email": format!("{name}@bots.invalid"), "password": random_secret()?, "must_change_password": false }))
            .send().await?.error_for_status()?;
    }

    // Converge on every start. An Agent is a Bot (Gitea refuses a password or login name on one, so neither is sent), and re-adding a removed
    // Agent (ticket 67) lifts the login prohibition it was left with. No Agent gets a personal repo quota (owners create in the org) or may create orgs.
    g.as_operator(Method::PATCH, &format!("/admin/users/{name}"))
        .json(&json!({ "type": "Bot", "restricted": true, "prohibit_login": false, "max_repo_creation": 0, "allow_create_organization": false }))
        .send().await?.error_for_status()?;
    // In exactly one Role team: join its own, leave the others (a changed Role moves the Agent).
    in_teams(g, teams, name, Some(&agent.role)).await?;
    if token_ok {
        return Ok(());
    }

    revoke_tokens(g, name).await?;
    let made: Value = g.as_operator(Method::POST, &format!("/users/{name}/tokens"))
        .json(&json!({ "name": "ferromancer", "scopes": scopes(&agent.role) }))
        .send().await?.error_for_status()?.json().await?;
    let token = made["sha1"].as_str().ok_or("Gitea returned no token")?;
    sqlx::query("insert into agent_tokens (agent, token) values ($1, $2) on conflict (agent) do update set token = excluded.token")
        .bind(name).bind(token).execute(pool).await?;
    Ok(())
}

/// Whether a Gitea account is one Ferromancer made: its `<name>@bots.invalid` email is the marker (an Operator can see every email).
fn ours(user: &Value, name: &str) -> bool {
    user["email"].as_str().is_some_and(|e| e.eq_ignore_ascii_case(&format!("{name}@bots.invalid")))
}

/// Puts an Agent in its Role's team and out of the others; `role` none takes it out of every team (a removed Agent).
async fn in_teams(g: &Gitea, teams: &[(&str, i64)], name: &str, role: Option<&str>) -> Result<()> {
    for (team, id) in teams {
        let url = format!("/teams/{id}/members/{name}");
        let is_member = g.as_operator(Method::GET, &url).send().await?.status() == StatusCode::OK;
        let should = role == Some(*team);
        if is_member != should {
            g.as_operator(if should { Method::PUT } else { Method::DELETE }, &url).send().await?.error_for_status()?;
        }
    }
    Ok(())
}

/// Deletes every token the account holds, ours included (names are unique), so a stale one stops working.
async fn revoke_tokens(g: &Gitea, name: &str) -> Result<()> {
    loop {
        let held: Vec<Value> = g.as_operator(Method::GET, &format!("/users/{name}/tokens?limit=50")).send().await?.error_for_status()?.json().await?;
        if held.is_empty() {
            return Ok(());
        }
        for t in held {
            g.as_operator(Method::DELETE, &format!("/users/{name}/tokens/{}", t["id"])).send().await?.error_for_status()?;
        }
    }
}

pub fn random_secret() -> Result<String> {
    use std::io::Read;
    let mut b = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_known_to_its_provider_or_its_own_endpoint() {
        let models = BTreeMap::from([("anthropic".to_string(), Some(vec!["m".to_string()])), ("local".to_string(), None)]);
        assert!(knows(&models, "anthropic", "m") && knows(&models, "local", "anything"));
        assert!(!knows(&models, "anthropic", "nope") && !knows(&models, "ghost", "m"));
    }

    #[test]
    fn an_empty_root_helper_is_an_error() {
        let cfg = |helper: Value| json!({
            "operator": "op", "org": "o", "agents": {}, "maxConcurrentRuns": 2, "chatIdleSeconds": 30, "runRetentionDays": 30,
            "piCommand": ["pi"], "modelsFile": "/m", "mirror": {}, "rootHelper": helper,
        });
        assert!(Config::from_value(cfg(json!([]))).is_err(), "an error, not a panic on the first element");
        assert!(Config::from_value(cfg(json!(["sudo", "-n", "ferro-run"]))).is_ok());
    }

    #[test]
    fn differs_only_on_a_wanted_setting() {
        let wanted = json!({ "required_approvals": 1, "merge_whitelist_teams": ["role-reviewer"] });
        assert!(!differs(&json!({ "required_approvals": 1, "merge_whitelist_teams": ["role-reviewer"], "priority": 3 }), &wanted));
        assert!(differs(&json!({ "required_approvals": 2, "merge_whitelist_teams": ["role-reviewer"] }), &wanted));
        assert!(differs(&json!({ "required_approvals": 1, "merge_whitelist_teams": [] }), &wanted));
        assert!(differs(&json!({}), &wanted));
    }

    #[test]
    fn a_tag_rule_differs_unless_only_the_operator_is_allowed() {
        let rule = tag_rule("op");
        let had = |users: Value, teams: Value, pattern: &str| json!({ "id": 3, "name_pattern": pattern, "whitelist_usernames": users, "whitelist_teams": teams, "updated_at": "x" });
        assert!(!differs(&had(json!(["op"]), json!([]), "*"), &rule));
        assert!(differs(&had(json!(["op", "dev"]), json!([]), "*"), &rule));
        assert!(differs(&had(json!([]), json!([]), "*"), &rule));
        assert!(differs(&had(json!(["op"]), json!(["role-owner"]), "*"), &rule));
        assert_eq!(rule["name_pattern"], "*");
    }
}
