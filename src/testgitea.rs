//! A real Gitea for the tests that run the backend's own code without a VM (ticket 122, and the logic checks that move here): the guest's patched
//! package (nix/gitea.nix), on a free loopback port, with its own database on the test's throwaway Postgres (`testdb::TempPg`), and the guest's
//! settings that change what the API does. `initdb`, `postgres` and `gitea` come from PATH (devenv's `packages` and the `cargo-test` check's
//! inputs). Stopped and removed when the `TempGitea` drops, like `TempPg`.
//!
//! `Ferro` is the fixture: Gitea, the database, the Config and the Supervisor, which is everything `main` runs with. `Ferro::pass` runs the main
//! loop's own full pass once, so a test drives provisioning, protection and the sweep instead of waiting for a timer. Each Run plays the fake Pi
//! (`src/bin/fake-pi.rs`) through the tests' root helper, `tests/fake-ferro-run.sh`, as the current user in a directory of its own.
use crate::{provision::{self, Config}, supervisor::Supervisor};
use reqwest::Method;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::{io::Write, path::PathBuf, process::{Child, Command, Stdio}};

/// Gitea's ROOT_URL in the harness: the guest's (http://localhost/gitea), which a Run cannot reach directly, so that the API's clone URLs go through git's
/// `insteadOf` as they do in the VM (nix/guest.nix, `programs.git.config.url`; tests/fake-ferro-run.sh sets the same one).
const ROOT_URL: &str = "http://localhost/gitea/";

/// A throwaway Gitea, and everything the backend needs to reach it.
pub struct TempGitea {
    child: Child,
    dir: PathBuf,
    /// `http://127.0.0.1:<port>`: where Gitea answers on the loopback, which is where the backend and (through `insteadOf`) a Run's git go.
    pub root: String,
    /// `http://127.0.0.1:<port>/api/v1`: what `Config::gitea_api` gives the backend.
    pub api: String,
    /// The Operator's access token, as `ferromancer-bootstrap` leaves it for the backend (`Config::gitea_token_file`).
    pub token_file: PathBuf,
    pub org: String,
}

impl Drop for TempGitea {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The app.ini's secrets: fixed for every test Gitea, as `nix/boot-test.nix`'s `testJwtKey` is for the VM checks, rather than three
/// `gitea generate secret` spawns in every test. A throwaway Gitea on a loopback port needs no more (the `INTERNAL_TOKEN` is one
/// `gitea generate secret` made, so that it is a well formed one).
const SECRET_KEY: &str = "ferromancer-test-secret-key-0123456789abcdef";
const INTERNAL_TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJuYmYiOjE3OTUzOTQ0MzN9.4dJVJAV-sX6S96z5rGR9TzE7yCZ6Od_JaJnQhdbKIUsSyjxRuksTUyvhDRxijWZoaqaqBkETnjmA2LygNuyApp5XmuNtsqReJHcHhKInLnN";
const JWT_SECRET: &str = "ferromancer-test-jwt-secret-0123456789abcdef";

impl TempGitea {
    /// Starts Gitea with `org` made, and the Operator `op` an admin whose token is in `token_file`. Its database `gitea` must already exist on
    /// `pg`, which `Ferro::start` makes on the same server as the backend's.
    pub async fn start(pg: &crate::testdb::TempPg, org: &str) -> TempGitea {
        let dir = crate::testdb::temp_dir("ferro-gitea");
        let (work, custom, home) = (dir.join("work"), dir.join("custom"), dir.join("home"));
        for d in [&work, &custom.join("conf"), &home] {
            std::fs::create_dir_all(d).unwrap();
        }
        let conf = custom.join("conf/app.ini");
        // Gitea's own environment, for `gitea web` and for the CLI alike: its work dir, the custom dir the app.ini is in, and a HOME of its own.
        let env = |c: &mut Command| {
            c.env("HOME", &home).env("GITEA_WORK_DIR", &work).env("GITEA_CUSTOM", &custom);
        };
        // The shell of a repo's hooks (./gitea.nix patches the shebang to name it outright): an absolute path, as the guest names its own.
        let bash = String::from_utf8(Command::new("sh").args(["-c", "command -v bash"]).output().expect("sh not on PATH").stdout).expect("utf8");
        // The name on every page of this Gitea, so that `wait_up` can tell it from another test's, which may answer on the port this one wanted.
        let app = format!("Ferromancer test {}", dir.file_name().unwrap().to_str().unwrap());
        // A free loopback port, from the kernel: Gitea binds it a moment later, so two tests starting at once can be handed the same one. The one that
        // cannot bind exits, and the other answers on it in its place (its name is not this one's): either way, try another port.
        let mut tries = 0;
        let (port, child) = loop {
            tries += 1;
            assert!(tries <= 8, "gitea could not start on a port of its own, 8 times");
            let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            let root = format!("http://127.0.0.1:{port}");
            // The guest's services.gitea.settings, where they change what the API does (nix/guest.nix); the rest is a bare, locked install. Its
            // ROOT_URL is the guest's too, and a Run cannot reach it either: Gitea hands out clone URLs under it, and git's `insteadOf` sends those
            // to the loopback (tests/fake-ferro-run.sh, as nix/guest.nix's programs.git.config.url does in the VM). `PUBLIC_URL_DETECTION = never` is the
            // guest's too: without it Gitea builds absolute URLs from the request's Host header, and a Run would never see the ROOT_URL.
            let ini = format!(
                "APP_NAME = {app}\nWORK_PATH = {work}\n\
                 [server]\nHTTP_ADDR = 127.0.0.1\nHTTP_PORT = {port}\nROOT_URL = {ROOT_URL}\nDISABLE_SSH = true\nOFFLINE_MODE = true\n\
                 PUBLIC_URL_DETECTION = never\n[security]\nINSTALL_LOCK = true\nSECRET_KEY = {}\nINTERNAL_TOKEN = {}\n\
                 [oauth2]\nJWT_SECRET = {}\n\
                 [database]\nDB_TYPE = postgres\nHOST = {socket}\nNAME = gitea\nUSER = postgres\nSSL_MODE = disable\n\
                 [indexer]\nISSUE_INDEXER_TYPE = db\n\
                 [service]\nREQUIRE_SIGNIN_VIEW = true\n\
                 [admin]\nDISABLE_REGULAR_ORG_CREATION = true\n\
                 [repository]\nALLOW_FORK_WITHOUT_MAXIMUM_LIMIT = false\nSCRIPT_TYPE = {}\n\
                 [git.config]\nreceive.hideRefs = refs/for/\n\
                 [log]\nMODE = file\nLEVEL = warn\nROOT_PATH = {work}/log\n",
                SECRET_KEY,
                INTERNAL_TOKEN,
                JWT_SECRET,
                bash.trim(),
                socket = pg.dir().display(),
                work = work.display(),
                ROOT_URL = ROOT_URL,
            );
            std::fs::write(&conf, ini).unwrap();
            let log = std::fs::File::create(work.join("stdout.log")).unwrap();
            let mut web = Command::new("gitea");
            web.args(["web", "-c", conf.to_str().unwrap()])
                .stdin(Stdio::null()).stdout(Stdio::from(log.try_clone().unwrap())).stderr(Stdio::from(log));
            env(&mut web);
            let mut child = web.spawn().expect("gitea not on PATH");
            match wait_up(&mut child, &root, &app, &work.join("stdout.log")).await {
                Ok(()) => break (port, child),
                Err(why) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    eprintln!("gitea did not start on port {port}, trying another: {why}");
                }
            }
        };
        // Made before the CLI runs, so that a failing assert below leaves no `gitea web` behind (its Drop stops it).
        let root = format!("http://127.0.0.1:{port}");
        let token_file = dir.join("admin-token");
        let gitea = TempGitea { child, dir, root: root.clone(), api: format!("{root}/api/v1"), token_file, org: org.into() };
        let out = gitea.cli(&["admin", "user", "create", "--admin", "--must-change-password=false", "--username", "op", "--password", "hunter2hunter2", "--email", "op@example.com"]);
        assert!(out.status.success(), "gitea admin user create: {} {}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let out = gitea.cli(&["admin", "user", "generate-access-token", "--raw", "--username", "op", "--token-name", "ferromancer", "--scopes", "all"]);
        assert!(out.status.success(), "gitea admin user generate-access-token: {}", String::from_utf8_lossy(&out.stderr));
        let token = String::from_utf8(out.stdout).expect("utf8 token").trim().to_string();
        let mut file = std::fs::File::create(&gitea.token_file).unwrap();
        writeln!(file, "{token}").unwrap();
        let made = reqwest::Client::new().post(format!("{}/orgs", gitea.api)).basic_auth("op", Some(&token)).json(&json!({ "username": org })).send().await.unwrap();
        assert!(made.status().is_success(), "creating the org {}: {} {}", gitea.org, made.status(), made.text().await.unwrap_or_default());
        gitea
    }

    /// Gitea's CLI with `args`, in this Gitea's own app.ini, work dir, custom dir and HOME: `start`'s Operator and its first token, and
    /// `op_token`'s scoped ones (ticket 135).
    fn cli(&self, args: &[&str]) -> std::process::Output {
        let mut c = Command::new("gitea");
        c.arg("-c").arg(self.dir.join("custom/conf/app.ini")).args(args);
        for (k, v) in [("HOME", "home"), ("GITEA_WORK_DIR", "work"), ("GITEA_CUSTOM", "custom")] {
            c.env(k, self.dir.join(v));
        }
        c.output().expect("gitea not on PATH")
    }
}

/// Polls `$check` (an async block, whose `Ok` ends the wait) every `$every` milliseconds until it answers `Ok`, and gives up after `$secs`
/// with what it said last: every wait in the harness is this, and the last `Err` (the count it saw, the processes still there) is what a failed
/// wait prints. A macro and not a function, because the waits' async blocks borrow the harness, which an `FnMut`'s returned future cannot hold.
/// Each attempt is bounded by what is left of `$secs`: a check that blocks, a pass stuck on Gitea, must not outlive the wait it is in (ticket 133).
macro_rules! until {
    ($secs:expr, $every:expr, $check:expr) => {{
        let secs = $secs;
        let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        loop {
            let left = end.saturating_duration_since(std::time::Instant::now());
            let why = match tokio::time::timeout(left, $check).await {
                Ok(Ok(answer)) => break answer,
                Ok(Err(why)) => why,
                Err(_) => format!("it was still running {secs} s later"),
            };
            assert!(std::time::Instant::now() < end, "{why}, after {secs} s");
            tokio::time::sleep(std::time::Duration::from_millis($every)).await;
        }
    }};
}

/// Waits until the Gitea on `root` is this one: `/api/healthz` (up, its migrations done) and a landing page that names `app`. A Gitea that could not
/// bind its port exits, but one that took it first answers in its own name, so neither is this one up. `Err` says what went wrong, and what it logged.
/// ponytail: 60 s, ten times the start this measured (about 1.5 s); nothing in it is worth a longer wait, a hang wants the log.
async fn wait_up(child: &mut Child, root: &str, app: &str, log: &std::path::Path) -> std::result::Result<(), String> {
    let http = reqwest::Client::new();
    for _ in 0..600 {
        if let Some(status) = child.try_wait().expect("waiting for gitea") {
            return Err(format!("gitea exited on its own: {status}\n{}", tail(log)));
        }
        if http.get(format!("{root}/api/healthz")).send().await.is_ok_and(|r| r.status().is_success()) {
            // Up; and the sign-in page names it (ponytail: that page, because every other page of the API wants the Operator token this one has not
            // made yet). Another test's Gitea, on the port that was free a moment ago, answers in its own name: this one never got that port.
            let page = match http.get(root).send().await {
                Ok(page) if page.status().is_success() => page.text().await.unwrap_or_default(),
                _ => String::new(),
            };
            // The whole name, as Gitea quotes it into the page's `<meta og:title content=...>`: one test's Gitea must not match another's name that
            // starts with its own (`ferro-gitea-1-4` in `ferro-gitea-1-43`), which is how a Gitea that took the port first is told from this one.
            return if page.contains(&format!("{app}\"")) { Ok(()) } else { Err(format!("another Gitea answers on {root}\n{}", tail(log))) };
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    Err(format!("no /api/healthz answering as {app} after 60 s\n{}", tail(log)))
}

/// The last lines Gitea logged, for a start that did not work.
fn tail(log: &std::path::Path) -> String {
    std::fs::read_to_string(log).unwrap_or_default().lines().rev().take(30).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")
}

/// The fake Pi's binary: `cargo test` builds it beside the tests' own (with `tests/pi_rpc.rs`).
fn fake_pi() -> String {
    let exe = std::env::current_exe().unwrap();
    let bin = exe.parent().unwrap().parent().unwrap().join("fake-pi");
    assert!(bin.is_file(), "cargo test builds fake-pi beside the test binary ({}); `cargo test --lib` does not", bin.display());
    bin.display().to_string()
}

/// A file of the checked-out repo: the fake Pi's Task Run steps and the skills they work by.
fn repo_file(rel: &str) -> String {
    format!("{}/{}", env!("CARGO_MANIFEST_DIR"), rel)
}

/// Gitea, its database, the Config and the Supervisor: what `main` runs with, for a test to drive.
pub struct Ferro {
    pub cfg: std::sync::Arc<Config>,
    pub db: PgPool,
    pub supervisor: std::sync::Arc<Supervisor>,
    pub gitea: TempGitea,
    /// The test's own directory: the Runs' session files (`runs/`), the fake helper's (`run-<id>`), and the fake Pi's `hold` file.
    pub dir: PathBuf,
    provisioned: bool,
    interrupted: Vec<(i64, String, String, i64)>,
    /// Last, so it outlives the backend: the server is stopped once nothing uses it.
    _pg: crate::testdb::TempPg,
}

impl Drop for Ferro {
    /// The Runs still live (a test that failed, or panicked, with one held): the helper's `stop-all`, which is what `recover` does at a start. Then the
    /// session files, the fake helper's directories and the fake Pi's `hold` go with the test.
    fn drop(&mut self) {
        let _ = self.cfg.root_helper_blocking(&["stop-all"]).stdin(std::process::Stdio::null()).status();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Ferro {
    /// A Ferro whose Agents are `agents` (the JSON of `Config::agents`) and whose fake Pi plays `script` (as `FAKE_PI_SCRIPT` does: an array of
    /// actions per Run). A Run of the shared Task Run steps is `[[{"bash": "sh <nix/boot-test/task-run.sh> ..."}]]`; `$HOME/../hold` holds it.
    pub async fn start(agents: Value, script: Value) -> Ferro {
        Ferro::start_mirror(agents, script, json!({})).await
    }

    /// A Ferro whose Config Mirror has `mirror` (path to text), as `nix/guest.nix` gives it.
    pub async fn start_mirror(agents: Value, script: Value, mirror: Value) -> Ferro {
        Ferro::start_with(agents, script, mirror, None).await
    }

    /// A Ferro whose Merger is `dev` (`services.ferromancer.merger`): a conflicted front is its Resolution, not an Escalation.
    pub async fn start_merged(agents: Value, script: Value) -> Ferro {
        Ferro::start_with(agents, script, json!({}), Some("dev")).await
    }

    async fn start_with(agents: Value, script: Value, mirror: Value, merger: Option<&str>) -> Ferro {
        let (db, pg) = crate::testdb::migrated().await;
        // Gitea's own database on the same throwaway server: one for the backend, one for Gitea, as the guest has them.
        sqlx::query("create database gitea").execute(&db).await.expect("create the gitea database");
        let gitea = TempGitea::start(&pg, "ferro").await;
        let dir = crate::testdb::temp_dir("ferro-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("script.json"), script.to_string()).unwrap();
        std::fs::write(dir.join("models.json"), r#"{"anthropic":["m"],"other":["m"]}"#).unwrap();
        let cfg = json!({
            "operator": "op",
            "org": gitea.org,
            "agents": agents,
            "merger": merger,
            "maxConcurrentRuns": 2,
            "chatIdleSeconds": 30,
            "runRetentionDays": 30,
            // The fake Pi, with its script in the environment (nix/guest.nix puts it in the command the same way).
            "piCommand": ["env", format!("FAKE_PI_SCRIPT={}", dir.join("script.json").display()), fake_pi()],
            "modelsFile": dir.join("models.json").display().to_string(),
            "mirror": mirror,
            "giteaApi": gitea.api,
            "giteaTokenFile": gitea.token_file,
            // Production's `sudo -n ferro-run`; the tests' script runs a Run's command as this user, with no sudo and no systemd. `bash`: `set -m`
            // makes a process group only where job control works, which `sh` (dash) does not do without a tty.
            "rootHelper": ["bash", repo_file("tests/fake-ferro-run.sh"), dir.display().to_string(), gitea.root.clone(), ROOT_URL.to_string()],
        });
        let cfg = std::sync::Arc::new(Config::from_value(cfg).expect("the test's config"));
        let supervisor = Supervisor::new(cfg.clone(), db.clone(), dir.join("runs"), dir.join("conversations"), dir.join("memory")).unwrap();
        // As `main` does before anything starts a Run, and once: nothing is interrupted, and a stale Claim would be released.
        let interrupted = supervisor.recover().await.unwrap();
        let mut ferro = Ferro { cfg, db, supervisor, gitea, dir, provisioned: false, interrupted, _pg: pg };
        // The first pass: the Role teams, the Agents and their tokens, the Config Mirror, then a sweep that finds nothing. `up()` in the VM checks.
        ferro.pass().await;
        ferro
    }

    /// The main loop's full pass once (`main::full_pass`): provisioning, the interrupted Runs' comments, protection, the sweep. Returns the repos the
    /// sweep could not read. Real time, as `main` runs it.
    pub async fn pass(&mut self) -> Vec<String> {
        self.pass_at(0).await
    }

    /// The same pass with the sweep's clock `skew` seconds ahead, as if that time had gone by: a test that only needs a review to start passes `SETTLE`,
    /// so the sweep finds the request's quiet over without waiting for it (ticket 130). Everything else is real time.
    pub async fn pass_at(&mut self, skew: i64) -> Vec<String> {
        crate::full_pass(&self.cfg, &self.db, &self.supervisor, &mut self.provisioned, &mut self.interrupted, skew).await.expect("the full pass")
    }

    /// A restart's first pass: every Agent provisioned again, and the Config Mirror regenerated, as a new process does.
    pub async fn restart(&mut self) {
        self.provisioned = false;
        self.pass().await;
    }

    /// A Gitea API call as the Operator, the way a test sets Gitea's state up; returns the body.
    pub async fn api(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let (status, text) = send(operator(&self.cfg, method, path), path, body).await;
        assert!(status.is_success(), "{path}: {status} {text}");
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    /// One number out of the database, for the tests' assertions.
    pub async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap_or_else(|e| panic!("{sql}: {e}"))
    }

    /// Gitea's own database, which the backend's pool cannot see (the same throwaway server, another database).
    pub async fn gitea_db(&self) -> PgPool {
        let options = sqlx::postgres::PgConnectOptions::new().socket(self._pg.dir()).username("postgres").database("gitea");
        PgPool::connect_with(options).await.unwrap()
    }

    /// Polls `sql` (one number) every 20 ms until it is `want`; panics with both after `secs`.
    pub async fn wait(&self, sql: &str, want: i64, secs: u64) -> i64 {
        wait_on(&self.db, sql, want, secs).await
    }
}

/// A Gitea call as the Operator, through the backend's own client (`provision::gitea`).
fn operator(cfg: &Config, method: Method, path: &str) -> reqwest::RequestBuilder {
    provision::gitea(cfg).unwrap().as_operator(method, path)
}

/// `call` sent with `body` (as a JSON body when there is one): its status and its text, whether or not it succeeded. The one place the
/// tests build a request with an optional body.
async fn send(call: reqwest::RequestBuilder, path: &str, body: Option<Value>) -> (reqwest::StatusCode, String) {
    let sent = match &body {
        Some(body) => call.json(body).send().await,
        None => call.send().await,
    };
    let response = sent.unwrap_or_else(|e| panic!("{path}: {e}"));
    (response.status(), response.text().await.unwrap_or_default())
}

/// Gitea's internal API, on its own loopback listener with the `INTERNAL_TOKEN` header: the manager's view (its running processes), which its public API
/// does not have.
async fn internal(ferro: &Ferro, path: &str) -> String {
    let call = reqwest::Client::new().get(format!("{}{path}", ferro.gitea.root)).header("X-Gitea-Internal-Auth", format!("Bearer {INTERNAL_TOKEN}"));
    let (status, body) = send(call, path, None).await;
    assert!(status.is_success(), "{path}: {status}");
    body
}

/// Polls `sql` (one number) on `pool` (the backend's, or Gitea's own) every 20 ms until it is `want`; panics with both after `secs`.
async fn wait_on(pool: &PgPool, sql: &str, want: i64, secs: u64) -> i64 {
    until!(secs, 20, async {
        let got: i64 = sqlx::query_scalar(sql).fetch_one(pool).await.unwrap_or_else(|e| panic!("{sql}: {e}"));
        if got == want { Ok(got) } else { Err(format!("{sql} was {got}, wanted {want}")) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::ferro_url;

    /// The `sweep` check's first scenario (ticket 123), against a real Gitea with no VM: an assigned issue an open issue blocks starts no Run over three
    /// passes; once the blocker is closed one Run starts, holds its Claim, succeeds and releases it, and two more passes start no second one. The Run
    /// clones the repo (no token in the URL), pushes `fake-work` as the Agent, and leaves the two comments Ferromancer's "Run started" and its own,
    /// nothing else.
    #[tokio::test]
    async fn a_blocked_issue_starts_nothing_then_one_run_that_holds_its_claim() {
        let started = std::time::Instant::now();
        // The Agent the Run is for; a fake Pi's models are made up, so the models file knows `anthropic/m`.
        let mut ferro = Ferro::start(dev(), task_script()).await;
        repo(&ferro, "r2").await;
        issue(&ferro, "r2", "blocker").await;
        issue(&ferro, "r2", "build it").await;
        ferro.api(Method::POST, "/repos/ferro/r2/issues/2/dependencies", Some(json!({ "owner": "ferro", "repo": "r2", "index": 1 }))).await;
        assign(&ferro, "r2", 2, &["dev"]).await;

        let runs = "select count(*) from runs where repo = 'ferro/r2' and issue = 2";
        for _ in 0..3 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(runs).await, 0, "an open blocker starts nothing");
        ferro.api(Method::PATCH, "/repos/ferro/r2/issues/1", Some(json!({ "state": "closed" }))).await;
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        ferro.pass().await;
        ferro.wait(&format!("{runs} and state = 'running'"), 1, 20).await;
        assert_eq!(ferro.count("select count(*) from claims where repo = 'ferro/r2' and issue = 2").await, 1, "the Claim is held while it runs");
        for _ in 0..2 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(runs).await, 1, "no second Run while the Claim is held");
        std::fs::remove_file(ferro.dir.join("hold")).unwrap();
        ferro.wait(&format!("{runs} and state = 'succeeded'"), 1, 30).await;
        ferro.wait("select count(*) from claims", 0, 10).await;
        for _ in 0..2 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(runs).await, 1, "the issue is closed: no second Run");

        let id: i64 = sqlx::query_scalar("select id from runs where repo = 'ferro/r2'").fetch_one(&ferro.db).await.unwrap();
        let said = tool_out(&ferro, id).join("\n");
        assert!(said.contains(&format!("remote={}/ferro/r2.git", ferro.gitea.root)), "cloned, and no token in the URL: {said}");
        assert!(said.contains("branch=main"), "{said}");
        // ...as the Agent: the branch's commit is the fake Pi's git identity (`dev`, from `SEED`), not Ferromancer's or the test's.
        let branch = ferro.api(Method::GET, "/repos/ferro/r2/branches/fake-work", None).await;
        for who in ["author", "committer"] {
            assert_eq!(branch["commit"][who]["name"], "dev", "pushed as the Agent: {branch}");
        }
        let token: String = sqlx::query_scalar("select token from agent_tokens where agent = 'dev'").fetch_one(&ferro.db).await.unwrap();
        assert!(!session_file(&ferro, id).contains(&token), "the Agent's token is not in the session file");

        let comments = ferro.api(Method::GET, "/repos/ferro/r2/issues/2/comments", None).await;
        let by_dev: Vec<&str> = comments.as_array().unwrap().iter().filter(|c| c["user"]["login"] == "dev").filter_map(|c| c["body"].as_str()).collect();
        let link = format!("Run started: [run {id}]({}/runs/{id})", ferro_url());
        assert!(link.contains("](http"), "absolute: Gitea resolves a relative link inside the repo page: {link}");
        assert!(by_dev.first().is_some_and(|c| c.contains(&link)), "{by_dev:?}");
        assert!(by_dev.iter().any(|c| c.contains("fake pi was here")), "{by_dev:?}");
        assert_eq!(by_dev.len(), 2, "it commented itself (ticket 29): no comment of Ferromancer's: {by_dev:?}");
        eprintln!("the sweep scenario took {:?}", started.elapsed());
    }

    /// The state an interrupted `contents` commit leaves (ticket 127: reproduced on this harness, see the ticket's notes): the push had put
    /// the commit on the branch, but the post-receive hook that syncs Gitea's own record of the repo was killed with it. So Gitea still reads
    /// the repo as empty: the branch's tree lists the file, `raw` answers 404 (an empty repo's), and `mirror`'s `error_for_status` on that read
    /// failed every provisioning. A later pass must converge from it, and the repo's protection must still hold.
    #[tokio::test]
    async fn a_half_committed_config_mirror_is_repaired() {
        let text = "the Config Mirror, regenerated from Nix\n";
        let mut ferro = Ferro::start_mirror(json!({}), json!([]), json!({ "AGENTS.md": text })).await;
        let gitea = ferro.gitea_db().await;
        let repo = "(select id from repository where name = 'config')";
        // Gitea's own push update for the mirror's commit is queued behind the commit (`services/repository/push.go`), so its writes land after the
        // commit returned, in no order the database shows: the branch row and `is_empty` can be in place while more is still to come, and a tamper in
        // between is undone by the later write (ticket 133). Wait for the whole handler to be over.
        pushes_handled(&ferro).await;
        sqlx::query(&format!("delete from branch where repo_id = {repo}")).execute(&gitea).await.unwrap();
        sqlx::query(&format!("update repository set is_empty = true where id = {repo}")).execute(&gitea).await.unwrap();
        // The tree lists the file; the raw read 404s; Gitea still says the repo is empty, right up to the pass that reads it.
        ferro.api(Method::GET, "/repos/ferro/config/git/trees/main?recursive=true", None).await;
        let empty = ferro.api(Method::GET, "/repos/ferro/config", None).await;
        assert_eq!(empty["empty"], true);
        assert_eq!(raw(&ferro, Method::GET, "/repos/ferro/config/raw/AGENTS.md?ref=main", None).await.0, 404, "an empty repo's raw read");
        let left: i64 = sqlx::query_scalar(&format!("select count(*) from branch where repo_id = {repo}")).fetch_one(&gitea).await.unwrap();
        assert_eq!(left, 0, "no branch row of Gitea's own is left to repair it");

        // Before ticket 127's fix the provisioning failed here, forever: every pass read the mirror as empty and returned an error. Now a later pass
        // converges, because the push repairs Gitea's record as it commits.
        ferro.pass().await;
        let (status, served) = raw(&ferro, Method::GET, "/repos/ferro/config/raw/AGENTS.md?ref=main", None).await;
        assert_eq!(status, 200, "the mirror converges");
        assert_eq!(served, text);
        let empty = ferro.api(Method::GET, "/repos/ferro/config", None).await;
        assert_eq!(empty["empty"], false, "Gitea's record of the repo is repaired");
        // The protection still holds: the `**` rule, the Operator alone pushing.
        let rules = ferro.api(Method::GET, "/repos/ferro/config/branch_protections", None).await;
        let all = rules.as_array().unwrap();
        assert_eq!(all.len(), 1, "{rules}");
        assert_eq!(all[0]["rule_name"], "**");
        assert_eq!(all[0]["enable_push_whitelist"], true);
        assert_eq!(all[0]["push_whitelist_usernames"], json!(["op"]));
    }

    /// A Config Mirror that keeps failing (here an archived `config` repo, which Gitea refuses a commit to) must not hold the sweep: the main
    /// loop's full pass goes on and an assigned issue still gets its Run, and the mirror is tried again at a later pass (ticket 127).
    #[tokio::test]
    async fn a_failing_config_mirror_never_stops_the_sweep() {
        let mut ferro = Ferro::start_mirror(dev(), task_script(), json!({ "AGENTS.md": "regenerated from Nix\n" })).await;
        // Tampered behind Ferromancer's back, and then closed to commits: every mirror pass has a file to write and is refused.
        let sha = ferro.api(Method::GET, "/repos/ferro/config/contents/AGENTS.md?ref=main", None).await["sha"].clone();
        ferro.api(Method::DELETE, "/repos/ferro/config/contents/AGENTS.md", Some(json!({ "branch": "main", "message": "gone", "sha": sha }))).await;
        ferro.api(Method::PATCH, "/repos/ferro/config", Some(json!({ "archived": true }))).await;
        repo(&ferro, "r2").await;
        issue_assigned(&ferro, "r2", "build it", &["dev"]).await;
        std::fs::write(ferro.dir.join("hold"), "").unwrap();

        let runs = "select count(*) from runs where repo = 'ferro/r2' and issue = 1";
        ferro.restart().await; // a restart, as an Operator's `systemctl restart`: must be logged, not returned, so the sweep below is reached
        ferro.wait(&format!("{runs} and state = 'running'"), 1, 20).await;
        assert_eq!(raw(&ferro, Method::GET, "/repos/ferro/config/raw/AGENTS.md?ref=main", None).await.0, 404, "the mirror is still broken: it failed, it was not skipped");
        // Opened to commits again, the next pass's mirror recreates the file: the failure was retried at a later pass, not just logged once.
        ferro.api(Method::PATCH, "/repos/ferro/config", Some(json!({ "archived": false }))).await;
        ferro.pass().await;
        assert_eq!(raw(&ferro, Method::GET, "/repos/ferro/config/raw/AGENTS.md?ref=main", None).await.0, 200, "a later pass retried the mirror");
        assert_eq!(ferro.count(runs).await, 1, "and the Run got no second one");
        std::fs::remove_file(ferro.dir.join("hold")).unwrap();
        ferro.wait(&format!("{runs} and state = 'succeeded'"), 1, 30).await;
    }

    /// The port race (ticket 126): eight Ferros start at once, each on a Gitea of its own, and each sees only its own Gitea's repos. A Gitea that
    /// lost the bind for its port exits, and one that answers there instead carries another name, so `wait_up` starts it again on another port.
    #[tokio::test(flavor = "multi_thread")]
    async fn eight_ferros_start_at_once_on_a_gitea_each() {
        let mut starting = Vec::new();
        for _ in 0..8 {
            starting.push(tokio::spawn(Ferro::start(json!({}), json!([]))));
        }
        let (mut ferros, mut roots) = (Vec::new(), std::collections::HashSet::new());
        for s in starting {
            let f = s.await.expect("a Ferro started");
            roots.insert(f.gitea.root.clone());
            ferros.push(f);
        }
        assert_eq!(roots.len(), 8, "a port of its own for each");
        for (i, f) in ferros.iter().enumerate() {
            repo(f, &format!("r{i}")).await;
        }
        for (i, f) in ferros.iter().enumerate() {
            let repos = f.api(Method::GET, "/orgs/ferro/repos", None).await;
            let mut names: Vec<&str> = repos.as_array().unwrap().iter().filter_map(|r| r["name"].as_str()).filter(|n| *n != "config").collect();
            names.sort();
            assert_eq!(names, [format!("r{i}")], "only its own Gitea's repo of its own: {repos}");
        }
    }

    /// `Supervisor::cancel` and the helper's `stop`, which no test ran before (ticket 126): a held Run ends `cancelled`, and the processes it
    /// started (the fake Pi, the hold's shell, the helper itself) are gone with it, and so is the helper's `pid-<id>` (a `stop` must not signal
    /// whatever has that process group now). The Run's own process group is checked too: the hold's shell's command line holds `$HOME/../hold`,
    /// not the test's directory, so only the group it was given names it.
    #[tokio::test]
    async fn a_cancelled_run_ends_cancelled_and_leaves_no_processes() {
        let mut ferro = Ferro::start(dev(), held_script()).await;
        let id = held(&mut ferro).await;
        let pid_file = ferro.dir.join(format!("pid-{id}"));
        let pgid = std::fs::read_to_string(&pid_file).expect("the helper wrote the Run's process group down");
        assert!(in_group(&pgid).contains("../hold"), "the hold's shell is in the Run's group, and its command line does not name the directory: {}", in_group(&pgid));
        assert!(ferro.supervisor.cancel(id), "the Run's driver took the cancel");
        ferro.wait("select count(*) from runs where repo = 'ferro/r2' and state = 'cancelled'", 1, 30).await;
        assert!(!pid_file.exists(), "the helper removed its pid file when the Run exited");
        assert_gone("nothing of the Run's process group is left behind", || in_group(&pgid)).await;
        assert_gone("nothing of the Run is left behind", || running(&ferro.dir)).await;
    }

    /// What a failing or panicking test leaves (ticket 126): `Drop for Ferro` runs the helper's `stop-all`, so the Run it held leaves nothing behind
    /// (its fake Pi, the hold's shell, the helper itself) rather than holding a Workspace of the next test.
    #[tokio::test]
    async fn a_held_run_is_stopped_when_the_ferro_drops() {
        let mut ferro = Ferro::start(dev(), held_script()).await;
        let id = held(&mut ferro).await;
        let pgid = std::fs::read_to_string(ferro.dir.join(format!("pid-{id}"))).unwrap();
        let dir = ferro.dir.clone();
        drop(ferro);
        assert!(!dir.exists(), "the test's directory went with the Ferro");
        assert_gone("the held Run's process group went with the Ferro", || in_group(&pgid)).await;
    }

    /// A test that *panics* with a Run held (ticket 126), as one does when an assertion fails: the unwind still runs `Drop for Ferro`, so the helper's
    /// `stop-all` stops the Run and nothing of it is left. The panic is in a task of this test's own (the message it prints is the point), so this test
    /// can go on looking afterwards.
    #[tokio::test]
    async fn a_panicking_test_leaves_nothing_of_its_held_run() {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let failing = tokio::spawn(async move {
            let mut ferro = Ferro::start(dev(), held_script()).await;
            let id = held(&mut ferro).await;
            let pgid = std::fs::read_to_string(ferro.dir.join(format!("pid-{id}"))).unwrap();
            tx.send((ferro.dir.clone(), pgid)).unwrap();
            panic!("a test failing with Run {id} held");
        });
        let (dir, pgid) = rx.await.expect("the failing test got as far as its held Run");
        assert!(failing.await.expect_err("the task panicked").is_panic());
        assert!(!dir.exists(), "the test's directory went with the panic");
        assert_gone("the held Run's process group went with the panic", || in_group(&pgid)).await;
        assert_gone("nothing of the Run is left behind", || running(&dir)).await;
    }

    /// The `sweep` check's second scenario (ticket 123): with both Workspaces held by Runs the loop still protects and provisions, and the sweep takes no
    /// Claim for an item it cannot start; a repo created meanwhile is protected and stripped of its creator's admin; once a Workspace is free, a later
    /// pass starts that item's Run. One Agent is unhealthy from the start, as the VM's `unhealthy_ghoul()` made one (its email is no longer ours), so the
    /// "still protects **and provisions**" half is real: provisioning retries that Agent on every pass, with the pool full.
    #[tokio::test]
    async fn a_full_pool_protects_and_provisions_but_starts_no_run() {
        let mut ferro = Ferro::start(agents(), held_script()).await;
        // One Agent unhealthy from the start, as the VM's `unhealthy_ghoul()` made one: with the pool full, the passes below each see provisioning retry it.
        unhealthy_ghoul(&mut ferro).await;
        // Two held Runs fill the pool, as `/run/hold` and `start(dev) & start(rev)` do in a VM.
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        for agent in ["dev", "rev"] {
            ferro.supervisor.start(agent, "go", None).await.expect("a held Run");
        }
        ferro.wait("select count(*) from runs where state = 'running'", 2, 20).await;
        assert!(ferro.supervisor.pool_full(), "both Workspaces in use");

        // r3's issue is Runnable, and nothing may start it or Claim it.
        repo(&ferro, "r3").await;
        issue_assigned(&ferro, "r3", "waits", &["dev"]).await;
        for _ in 0..2 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count("select count(*) from claims").await, 0, "no Run, no Claim");
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/r3'").await, 0, "a Runnable item waits for a Workspace");

        // ...and provisioning ran too: every pass retries the ghoul with every Workspace in use, so a reason written here is not the one a pass records.
        for _ in 0..2 {
            sqlx::query("update agents_state set reason = 'not retried' where agent = 'ghoul'").execute(&ferro.db).await.unwrap();
            ferro.pass().await;
            assert_eq!(ferro.count("select count(*) from agents_state where agent = 'ghoul' and not healthy and reason <> 'not retried'").await, 1, "provisioning retried the ghoul");
        }

        // A repo created now is still protected, and its creator's admin stripped, with every Workspace in use.
        repo(&ferro, "r4").await;
        ferro.api(Method::PUT, "/repos/ferro/r4/collaborators/boss", Some(json!({ "permission": "admin" }))).await;
        ferro.pass().await;
        let rule = ferro.api(Method::GET, "/repos/ferro/r4/branch_protections/main", None).await;
        assert_eq!(rule["required_approvals"], 1, "protected: {rule}");
        assert_eq!(raw(&ferro, Method::GET, "/repos/ferro/r4/collaborators/boss", None).await.0, reqwest::StatusCode::NOT_FOUND, "the creator's admin is stripped");
        assert!(ferro.supervisor.pool_full(), "the pool was full throughout");
        assert_eq!(ferro.count("select count(*) from claims").await, 0);

        // A Workspace freed: a later pass starts it.
        std::fs::remove_file(ferro.dir.join("hold")).unwrap();
        ferro.pass().await;
        ferro.wait("select count(*) from runs where repo = 'ferro/r3'", 1, 20).await;
        ferro.api(Method::PATCH, "/repos/ferro/r3/issues/1", Some(json!({ "state": "closed" }))).await;
        ferro.wait("select count(*) from runs where ended_at is null", 0, 20).await;
        ferro.wait("select count(*) from claims", 0, 10).await;
    }

    /// The Operator merges into `main` without anyone's approval (the admin override, `force_merge`), and no Agent can: an implementer is not on the merge
    /// whitelist, and a reviewer still needs an approval, override or not (no Agent is ever an admin, ticket 68).
    #[tokio::test]
    async fn the_operator_merges_into_main_without_approval_and_no_agent_can() {
        let mut ferro = Ferro::start(agents(), held_script()).await;
        repo(&ferro, "om").await;
        ferro.pass().await;
        let number = pull_request(&ferro, "om", "feat", "main", "unreviewed", "").await;
        let path = format!("/repos/ferro/om/pulls/{number}/merge");
        let force = json!({ "Do": "merge", "force_merge": true });
        for agent in ["dev", "rev"] {
            let token: String = sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(agent).fetch_one(&ferro.db).await.unwrap();
            let call = reqwest::Client::new().post(format!("{}{path}", ferro.gitea.api)).header("Authorization", format!("token {token}"));
            let (status, body) = send(call, &path, Some(force.clone())).await;
            assert!(!status.is_success(), "{agent} merged an unapproved pull request: {status} {body}");
        }
        let (status, body) = raw(&ferro, Method::POST, &path, Some(json!({ "Do": "merge" }))).await;
        assert!(!status.is_success(), "without the override the approval is still required, for the Operator too: {status} {body}");
        until!(10, 100, async {
            let (status, body) = raw(&ferro, Method::POST, &path, Some(force.clone())).await;
            assert!(status.is_success() || body.contains("Please try again later"), "the Operator's override: {status} {body}");
            if status.is_success() { Ok(()) } else { Err("not mergeable yet".to_string()) }
        });
        merged(&ferro, "om", number).await;
    }

    /// The `sweep` check's third and fourth scenarios (ticket 123): a draft pull request that closes an issue parks it, even assigned and commented on;
    /// closed without merging, the issue is Runnable again. And a pull request that closes an issue need not target the default branch (a stacked one):
    /// Gitea closes the issue when it merges into whatever its base is, which is why `closing_pulls` counts every closing pull request.
    #[tokio::test]
    async fn a_closing_pull_request_parks_an_issue_until_it_closes() {
        let mut ferro = Ferro::start(agents(), task_script()).await;
        repo(&ferro, "park").await;
        issue(&ferro, "park", "parked").await;
        let pr = pull_request(&ferro, "park", "feat", "main", "WIP: park", "Closes #1").await;
        assert_eq!(ferro.api(Method::GET, &format!("/repos/ferro/park/pulls/{pr}"), None).await["draft"], true, "a WIP: title is a draft");
        assign(&ferro, "park", 1, &["dev"]).await;
        ferro.api(Method::POST, "/repos/ferro/park/issues/1/comments", Some(json!({ "body": "any news?" }))).await;
        let parked = "select count(*) from runs where repo = 'ferro/park'";
        for _ in 0..3 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(parked).await, 0, "the issue is parked, so no Run starts");
        close_pull(&ferro, "park", pr).await;
        ferro.pass().await;
        ferro.wait(&format!("{parked} and issue = 1 and trigger = 'issue'"), 1, 20).await;
        close_issue(&ferro, "park", 1).await; // or it would start again
        ferro.wait("select count(*) from runs where ended_at is null", 0, 20).await;
        ferro.wait("select count(*) from claims", 0, 10).await;

        // Stacked: base2 off main, feat off base2, and the pull request targets base2. Merging it closes the issue (`closing_pulls` counts it: the base
        // branch does not matter; were that ever to change, the issue would stay open and unrunnable behind its merged pull request).
        repo(&ferro, "stack").await;
        issue(&ferro, "stack", "stacked").await;
        ferro.api(Method::POST, "/repos/ferro/stack/branches", Some(json!({ "new_branch_name": "base2", "old_branch_name": "main" }))).await;
        let stacked = pull_request(&ferro, "stack", "feat", "base2", "stacked", "Closes #1").await;
        merge(&ferro, "stack", stacked).await;
        let item = ferro.api(Method::GET, "/repos/ferro/stack/issues/1", None).await;
        assert_eq!(item["state"], "closed", "the merge closed the issue: {item}");
    }

    /// The `sweep` check's fifth scenario (ticket 123): one repo that cannot be read never stops the sweep. With issues and pull requests both disabled Gitea
    /// answers 404 to `bad`'s issue listing every time, so the sweep skips the whole repo and says so, and still starts a Run in `ok` and protects `late`,
    /// created after it. A repo with only pull requests disabled (`nopr`) is no such failure: its pull request listing is not even asked for, and its issue gets
    /// its Run. The VM check froze the backend for this setup (`paused()`), so that no sweep read `bad` before it was disabled; a test that calls the pass
    /// itself needs no freeze, and the flake ticket 112 saw (a sweep in flight across the freeze) is gone with it. The skipped list is asserted on
    /// every pass the scenario makes, as the VM's journal check covered every sweep, including those with `nopr`'s Run live.
    #[tokio::test]
    async fn an_unreadable_repo_is_skipped_and_the_sweep_goes_on() {
        let mut ferro = Ferro::start(agents(), task_script()).await;
        repo(&ferro, "bad").await;
        issue_assigned(&ferro, "bad", "unreadable", &["dev"]).await;
        ferro.api(Method::PATCH, "/repos/ferro/bad", Some(json!({ "has_issues": false, "has_pull_requests": false }))).await;
        repo(&ferro, "nopr").await;
        ferro.api(Method::PATCH, "/repos/ferro/nopr", Some(json!({ "has_pull_requests": false }))).await;
        issue_assigned(&ferro, "nopr", "no pulls here", &["dev"]).await;
        repo(&ferro, "ok").await;
        issue_assigned(&ferro, "ok", "readable", &["dev"]).await;
        repo(&ferro, "late").await;
        // Gitea's own preconditions, as the VM check saw them: neither disabled unit answers.
        assert_eq!(raw(&ferro, Method::GET, "/repos/ferro/bad/issues", None).await.0, reqwest::StatusCode::NOT_FOUND, "`bad`'s issue listing");
        assert_eq!(raw(&ferro, Method::GET, "/repos/ferro/nopr/pulls", None).await.0, reqwest::StatusCode::NOT_FOUND, "`nopr`'s pull request listing");

        // Held, so the Runs stay live while the passes go by, as `/run/hold` kept them in the VM check.
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        passes_skipping(&mut ferro, &["ferro/bad"], 2).await;
        ferro.wait("select count(*) from runs where repo = 'ferro/ok' and state = 'running'", 1, 20).await;
        ferro.wait("select count(*) from runs where repo = 'ferro/nopr' and issue = 1 and trigger = 'issue' and state = 'running'", 1, 20).await;
        // And still, with `nopr`'s Run live: the skipped list is the same on every pass.
        passes_skipping(&mut ferro, &["ferro/bad"], 2).await;
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/nopr' and state = 'running'").await, 1, "`nopr`'s Run was live through those passes");
        let rule = ferro.api(Method::GET, "/repos/ferro/late/branch_protections/main", None).await;
        assert_eq!(rule["required_approvals"], 1, "`late`, created after `bad`, is protected all the same: {rule}");
        std::fs::remove_file(ferro.dir.join("hold")).unwrap();
        close_issue(&ferro, "ok", 1).await; // or it would start again
        close_issue(&ferro, "nopr", 1).await;
        ferro.wait("select count(*) from runs where ended_at is null", 0, 20).await;
        ferro.wait("select count(*) from claims", 0, 10).await;
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/bad'").await, 0, "its assigned issue is unreachable");
    }

    /// The `sweep` check's sixth and seventh scenarios (ticket 123). The no-progress rule: a fake Pi that only comments on its issue leaves it Runnable, and the
    /// Agent is not started on it again however many passes go by, since its own comments are no change by someone else. The Operator's comment is, and starts
    /// exactly one more Run; so does an edit by someone else that adds no event (ticket 85): of the issue body, or of the Operator's own earlier comment, while the
    /// Agent editing its own comment after its Run does not. And every Run leaves a comment (ticket 29): a Pi that commented gets none of Ferromancer's, and one that
    /// said nothing gets exactly one, as the Agent, so that it is no change by someone else either.
    #[tokio::test]
    async fn the_no_progress_rule_the_edits_that_add_no_event_and_the_comment_of_every_run() {
        let mut ferro = Ferro::start(agents(), task_script()).await;
        repo(&ferro, "quiet").await;
        issue_assigned(&ferro, "quiet", "talks only", &["dev"]).await;
        let quiet = "select count(*) from runs where repo = 'ferro/quiet' and issue = 1";
        ferro.pass().await;
        ferro.wait(&format!("{quiet} and state = 'succeeded'"), 1, 30).await;
        ferro.wait("select count(*) from claims", 0, 10).await;
        for _ in 0..3 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(quiet).await, 1, "the issue is open, assigned and unchanged by anyone but dev");
        let marks: Vec<String> = sqlx::query_scalar("select agent || issue from progress_marks where repo = 'ferro/quiet'").fetch_all(&ferro.db).await.unwrap();
        assert_eq!(marks, ["dev1"], "exactly one mark row for the repo, and it is dev's on issue 1");

        // The Operator comments: a change by someone else, and exactly one more Run.
        ferro.api(Method::POST, "/repos/ferro/quiet/issues/1/comments", Some(json!({ "body": "try again" }))).await;
        ferro.pass().await;
        ferro.wait(&format!("{quiet} and state = 'succeeded'"), 2, 30).await;
        ferro.wait("select count(*) from claims", 0, 10).await;
        for _ in 0..3 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(quiet).await, 2, "dev commented again, and that is not a change by someone else");

        let comments = ferro.api(Method::GET, "/repos/ferro/quiet/issues/1/comments", None).await;
        let theirs = comments.as_array().unwrap().iter().find(|c| c["user"]["login"] == "op").expect("the Operator's comment")["id"].as_i64().unwrap();
        let mine = comments.as_array().unwrap().iter().find(|c| c["body"].as_str().is_some_and(|b| b.starts_with("looked at it"))).expect("dev's comment")["id"].as_i64().unwrap();
        // dev edits its own comment, which is no change by someone else: an edit whose stamp is past the mark's, so that it is the authorship that
        // is tested, and not the whole-second stamps.
        past_the_mark(&ferro).await;
        as_agent(&ferro, "dev", Method::PATCH, &format!("/repos/ferro/quiet/issues/comments/{mine}"), Some(json!({ "body": "looked at it: edited" }))).await;
        for _ in 0..3 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(quiet).await, 2, "dev edited its own comment: no change by someone else");

        // The Operator edits their own earlier comment: an edit that adds no event, and one more Run.
        past_the_mark(&ferro).await;
        ferro.api(Method::PATCH, &format!("/repos/ferro/quiet/issues/comments/{theirs}"), Some(json!({ "body": "try once more" }))).await;
        ferro.pass().await;
        ferro.wait(&format!("{quiet} and state = 'succeeded'"), 3, 30).await;
        ferro.wait("select count(*) from claims", 0, 10).await;
        for _ in 0..3 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(quiet).await, 3);

        // The Operator edits the issue's body: no event either, and one more Run.
        past_the_mark(&ferro).await;
        ferro.api(Method::PATCH, "/repos/ferro/quiet/issues/1", Some(json!({ "body": "talk less, then" }))).await;
        ferro.pass().await;
        ferro.wait(&format!("{quiet} and state = 'succeeded'"), 4, 30).await;
        ferro.wait("select count(*) from claims", 0, 10).await;
        for _ in 0..3 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(quiet).await, 4, "exactly one more Run each time");
        close_issue(&ferro, "quiet", 1).await;

        // Every Run leaves a comment (ticket 29). `quiet`'s Pi commented, so it got none of Ferromancer's: the Run started and its own, per Run.
        let said: Vec<String> = said_by(&ferro, "quiet", 1, "dev").await.iter().map(|b| b.split(':').next().unwrap().to_string()).collect();
        assert_eq!(said, (0..4).flat_map(|_| ["Run started".to_string(), "looked at it".to_string()]).collect::<Vec<_>>());

        // `silent`'s Pi (the shared steps' generic tail) comments on another repo's issue, not its own, so it says nothing here and gets exactly one comment, as
        // the Agent: one Run however many passes go by.
        repo(&ferro, "silent").await;
        issue_assigned(&ferro, "silent", "says nothing", &["dev"]).await;
        ferro.pass().await;
        ferro.wait("select count(*) from runs where repo = 'ferro/silent' and state = 'succeeded'", 1, 30).await;
        ferro.wait("select count(*) from claims", 0, 10).await; // released after the comment
        for _ in 0..3 {
            ferro.pass().await;
        }
        let id: i64 = sqlx::query_scalar("select id from runs where repo = 'ferro/silent'").fetch_one(&ferro.db).await.unwrap();
        let ui = ferro_url();
        assert_eq!(said_by(&ferro, "silent", 1, "dev").await, [
            format!("Run started: [run {id}]({ui}/runs/{id}) (issue for says nothing)"),
            format!("Run {id} ended (succeeded: settled) without a comment. [run {id}]({ui}/runs/{id})"),
        ]);
        assert!(said_by(&ferro, "silent", 1, "op").await.is_empty(), "not as the Operator");
        close_issue(&ferro, "silent", 1).await;
    }

    /// An Agent out of usage: Pi settles cleanly on the provider's error once its retries are spent. The Run is `interrupted`, the Agent paused for as long as
    /// the provider asked, and the item keeps no mark, so it starts again once the pause is over rather than being spent on nothing. Any other provider error
    /// fails the Run with its message.
    #[tokio::test]
    async fn an_agent_out_of_usage_is_paused_until_it_resets_and_its_item_runs_again() {
        let limit = r#"Server requested 3600s retry delay (max: 60s). 429 {"type":"error","error":{"type":"rate_limit_error","message":"rate limited"}}"#;
        let mut ferro = Ferro::start(agents(), json!([[{ "error": limit }]])).await;
        repo(&ferro, "dry").await;
        issue_assigned(&ferro, "dry", "no usage left", &["dev"]).await;
        let runs = "select count(*) from runs where repo = 'ferro/dry'";
        ferro.pass().await;
        ferro.wait(&format!("{runs} and state = 'interrupted' and exit_reason like 'out of usage, paused until % UTC: Server requested 3600s%'"), 1, 30).await;
        ferro.wait("select count(*) from claims", 0, 10).await;
        assert_eq!(ferro.count("select count(*) from agents_state where agent = 'dev' and paused_until between now() + interval '59 minutes' and now() + interval '61 minutes'").await, 1);
        assert_eq!(ferro.count("select count(*) from progress_marks where repo = 'ferro/dry'").await, 0, "no mark: the item is owed a Run");
        for _ in 0..3 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(runs).await, 1, "paused: nothing starts");

        // The usage resets: the same item runs again, untouched by anyone.
        sqlx::query("update agents_state set paused_until = now() - interval '1 second' where agent = 'dev'").execute(&ferro.db).await.unwrap();
        ferro.pass().await;
        ferro.wait(&format!("{runs} and state = 'interrupted'"), 2, 30).await;
        close_issue(&ferro, "dry", 1).await;

        let mut ferro = Ferro::start(agents(), json!([[{ "error": "400 prompt is too long" }]])).await;
        repo(&ferro, "bad").await;
        issue_assigned(&ferro, "bad", "too long", &["dev"]).await;
        ferro.pass().await;
        ferro.wait("select count(*) from runs where repo = 'ferro/bad' and state = 'failed' and exit_reason = 'provider error: 400 prompt is too long'", 1, 30).await;
        assert_eq!(ferro.count("select count(*) from agents_state where agent = 'dev' and paused_until > now()").await, 0, "not paused");
    }

    /// The `sweep` check's eighth scenario (ticket 123): an issue and a pull request each assigned to two Agents start no Run. Ferromancer reassigns each to the
    /// Operator alone and comments exactly once, however many passes go by; when the Operator then assigns the issue to one Agent, it is Runnable as usual.
    /// The Escalation's comment comes first, and then three more passes go by: a repeat would be a second one.
    #[tokio::test]
    async fn multiple_assignees_are_escalated_once_and_never_run() {
        let mut ferro = Ferro::start(agents(), task_script()).await;
        repo(&ferro, "multi").await;
        issue(&ferro, "multi", "too many").await;
        assign(&ferro, "multi", 1, &["dev", "boss"]).await;
        let pr = pull_request(&ferro, "multi", "feat", "main", "too many too", "").await;
        assign(&ferro, "multi", pr, &["dev", "boss"]).await;
        for n in [1, pr] {
            passes_until_listed(&mut ferro, 0, &format!("/repos/ferro/multi/issues/{n}/comments"), "multiple assignees not allowed", 3, 20).await;
        }
        for n in [1, pr] {
            let item = ferro.api(Method::GET, &format!("/repos/ferro/multi/issues/{n}"), None).await;
            let logins: Vec<&str> = item["assignees"].as_array().unwrap().iter().filter_map(|a| a["login"].as_str()).collect();
            assert_eq!(logins, ["op"], "reassigned to the Operator alone: {item}");
            let comments = ferro.api(Method::GET, &format!("/repos/ferro/multi/issues/{n}/comments"), None).await;
            let all = comments.as_array().unwrap();
            assert_eq!(all.len(), 1, "one comment, not one a sweep: {comments}");
            assert_eq!(all[0]["user"]["login"], "op", "as the Operator: {comments}");
            assert!(all[0]["body"].as_str().unwrap_or_default().contains("multiple assignees not allowed"), "{comments}");
        }
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/multi'").await, 0);

        // Closed to the Operator's single assignment, the issue is Runnable as usual.
        close_pull(&ferro, "multi", pr).await;
        assign(&ferro, "multi", 1, &["dev"]).await;
        ferro.pass().await;
        let runs = "select count(*) from runs where repo = 'ferro/multi' and issue = 1 and trigger = 'issue'";
        ferro.wait(runs, 1, 20).await;
        close_issue(&ferro, "multi", 1).await; // or it would start again
        ferro.wait("select count(*) from runs where ended_at is null", 0, 20).await;
        ferro.wait("select count(*) from claims", 0, 10).await;
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/multi'").await, 1);
    }

    /// The `review` check's first scenario (ticket 124): the review trigger. Two passes go by with no reviewer requested and start nothing; then the
    /// reviewer's Run starts on the pull request, in a Workspace checked out at its head, comments on the pull request and approves; its own merge is refused
    /// (the reviewer team is off the merge whitelist, ADR 0005), and the next sweep merges as the Operator, which closes the issue and takes the head branch with it. The branch is named to hurt: a leading `-` (an option to `git fetch`, one that runs a command and would
    /// leave `pwned`), and `%` and `$`, which systemd expands in a unit file's command line (that `systemd-run` leaves its arguments alone is the VM's own
    /// assertion, `nix/boot-test/runs.py`). Only the pull request's number reaches the seed, as `refs/pull/2/head`.
    #[tokio::test]
    async fn the_review_trigger_starts_a_review_at_the_pull_requests_head_and_the_sweep_merges_it() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "r5").await;
        issue(&ferro, "r5", "ship it").await;
        let br = "--upload-pack=touch${IFS}pwned-%h-%H-${HOME}-$$";
        let (number, head) = opened(&ferro, "r5", "dev", br, "main", "ship", "Closes #1", &[]).await;
        assert_eq!(number, 2);
        let reviews = "select count(*) from runs where repo = 'ferro/r5' and issue = 2 and trigger = 'review'";
        for _ in 0..2 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count(reviews).await, 0, "no reviewer is requested yet");
        request_review(&ferro, "r5", 2, &["rev"]).await;
        passes_until(&mut ferro, SETTLE, &format!("{reviews} and state = 'succeeded'"), 1, 60).await;
        ferro.wait("select count(*) from claims", 0, 20).await;
        passes_until_merged(&mut ferro, SETTLE, "r5", 2).await;
        let branches = ferro.api(Method::GET, "/repos/ferro/r5/branches?limit=50", None).await;
        let names: Vec<&str> = branches.as_array().unwrap().iter().filter_map(|b| b["name"].as_str()).collect();
        assert_eq!(names, ["main"], "the merged head branch went with the merge (ticket 101)");
        let closed = ferro.api(Method::GET, "/repos/ferro/r5/issues/1", None).await;
        assert_eq!(closed["state"], "closed", "closed by the merge");
        let id = run_id(&ferro, "r5").await;
        let said_session = session_file(&ferro, id);
        assert!(said_session.contains("started by the review trigger on pull request ferro/r5#2: ship"), "the item and the trigger: {said_session}");
        assert!(said_session.contains("/ferro/r5/pulls/2"), "and the link: {said_session}");
        let out = step(&ferro, id);
        let tail: Vec<String> = out.lines().skip(1).map(String::from).collect();
        assert_eq!(tail, ["branch=HEAD".to_string(), format!("head={head}"), "file=from-the-pr".into(), "pwned=no".into(), "approved".into(), "merge=405 User not allowed to merge PR".into()], "{out}");
        // The name never reached `git fetch`: had it, the option would have left its file in the Run's clone.
        let clone = ferro.dir.join(format!("run-{id}")).join("r5");
        let pwned: Vec<String> = std::fs::read_dir(&clone).unwrap().filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().to_string())).filter(|n| n.starts_with("pwned")).collect();
        assert!(pwned.is_empty(), "the branch name reached a command line: {pwned:?}");
        let link = format!("Run started: [run {id}]({}/runs/{id}) (review for ship)", ferro_url());
        assert!(said_by(&ferro, "r5", 2, "rev").await.iter().any(|c| c.contains(&link)), "on the pull request");
        for _ in 0..2 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/r5'").await, 1, "closed: no second Run");
        eprintln!("the review trigger took {:?}", started.elapsed());
    }

    /// The `review` check's second scenario (ticket 124): reviewers run in series, in request order. rev2 is asked first and approves (the merge waits: rev is
    /// still to review), then rev's Run starts and approves; that approval completes the requirement and the sweep merges. Neither's Run is told to merge.
    /// Its passes keep the real clock: series in request order is the quiet rule doing its work (ticket 130).
    #[tokio::test]
    async fn reviewers_run_in_series_in_request_order() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "r6").await;
        issue(&ferro, "r6", "in series").await;
        opened(&ferro, "r6", "dev", "feat", "main", "serial", "Closes #1", &[]).await;
        // Asked in one call, so Gitea adds them one at a time: the events the sweep's quiet wait reads, in request order.
        request_review(&ferro, "r6", 2, &["rev2", "rev"]).await;
        let timeline = ferro.api(Method::GET, "/repos/ferro/r6/issues/2/timeline", None).await;
        let order: Vec<&str> = timeline.as_array().unwrap().iter().filter(|c| c["type"] == "review_request").filter_map(|c| c["assignee"]["login"].as_str()).collect();
        assert_eq!(order, ["rev2", "rev"]);
        let succeeded = "select count(*) from runs where repo = 'ferro/r6' and issue = 2 and state = 'succeeded'";
        passes_until(&mut ferro, 0, succeeded, 2, 120).await;
        ferro.wait("select count(*) from claims", 0, 20).await;
        assert_eq!(series(&ferro, "r6", 2).await, ["rev2:review", "rev:review"]);
        assert_eq!(ferro.count("select count(*) from runs a, runs b where a.repo = 'ferro/r6' and a.agent = 'rev2' and b.repo = 'ferro/r6' and b.agent = 'rev' and b.started_at >= a.ended_at").await, 1, "rev started after rev2 was done");
        passes_until_merged(&mut ferro, 0, "r6", 2).await;
        for who in ["rev2", "rev"] {
            let id: i64 = sqlx::query_scalar(&format!("select id from runs where repo = 'ferro/r6' and agent = '{who}'")).fetch_one(&ferro.db).await.unwrap();
            let text = session_file(&ferro, id);
            assert!(!text.contains("merge the pull request") && !text.contains("reviewer(s) follow you"), "{who} is not told to merge, or who does: {text}");
            assert!(step(&ferro, id).lines().any(|l| l.starts_with("merge=4")), "{who}'s own merge is refused");
        }
        eprintln!("reviewers in series took {:?}", started.elapsed());
    }

    /// The `review` check's third scenario (ticket 124): the Rework trigger. The reviewer requests changes on a pull request assigned to its implementer; the
    /// reviewer is no longer pending, so only the implementer's Rework Run starts (seeded at the head, told the branch), pushes the fix to the branch and asks
    /// the reviewer again; then the review Run approves and the sweep merges. Nothing starts twice.
    #[tokio::test]
    async fn the_authors_rework_asks_the_reviewer_again_and_the_next_review_merges() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "rw").await;
        issue(&ferro, "rw", "unassigned, so the pull request is number 2").await;
        let (number, head) = opened(&ferro, "rw", "dev", "feat", "main", "rework me", "", &["dev"]).await;
        assert_eq!(number, 2);
        request_review(&ferro, "rw", 2, &["rev"]).await;
        let succeeded = "select count(*) from runs where repo = 'ferro/rw' and issue = 2 and state = 'succeeded'";
        passes_until(&mut ferro, SETTLE, succeeded, 3, 180).await;
        ferro.wait("select count(*) from claims", 0, 20).await;
        assert_eq!(series(&ferro, "rw", 2).await, ["rev:review", "dev:rework", "rev:review"]);
        passes_until_merged(&mut ferro, SETTLE, "rw", 2).await;
        for _ in 0..2 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/rw'").await, 3, "closed: nothing else starts");
        let id: i64 = sqlx::query_scalar("select id from runs where repo = 'ferro/rw' and trigger = 'rework'").fetch_one(&ferro.db).await.unwrap();
        let text = session_file(&ferro, id);
        assert!(text.contains("started by the rework trigger on pull request ferro/rw#2: rework me"), "{text}");
        assert!(text.contains("git push origin HEAD:'feat'"), "told the branch to push to: {text}");
        assert!(text.contains("Finish by 20") && text.contains(" (UTC, `date -u`)"), "told when to finish: {text}");
        let out = step(&ferro, id);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.get(1), Some(&"branch=HEAD"), "detached at the pull request's head, not on a branch of its own: {out}");
        // The implement skill's re-request found who asked for changes, and rev is pending again.
        for want in ["rev", "again=rev", "reworked"] {
            assert!(lines.contains(&want), "{want} in {out}");
        }
        let pull = ferro.api(Method::GET, "/repos/ferro/rw/pulls/2", None).await;
        assert_ne!(pull["head"]["sha"].as_str(), Some(head.as_str()), "the fix is in the pull request: {pull}");
        eprintln!("the Rework trigger took {:?}", started.elapsed());
    }

    /// The `review` check's fourth scenario (ticket 124): two reviewers in series through a Rework, by the review and implement skills' own commands
    /// (ticket 50). The ticket names rev2 then rev. rev2 asks for changes, so the implementer's Rework asks again with rev2 first and rev, still pending,
    /// withdrawn and asked after it. rev2 reviews again, tries to push a fix of its own (refused: a reviewer reads code only, ticket 92), and approves
    /// (nothing merges: rev is still to review), then rev asks for changes, the Rework asks rev alone, and rev, the last, approves and the sweep merges.
    /// Its passes keep the real clock too: a Rework re-requests two reviewers in the one call whose requests Gitea adds one at a time, so only the quiet rule
    /// keeps a sweep from finding rev2 alone mid-call and letting it merge early (ticket 130).
    #[tokio::test]
    async fn two_reviewers_meet_again_through_a_rework_by_the_skills_own_commands() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "rw2").await;
        // The ticket names both reviewers, in order: what the review and implement skills read to know who follows, and who asked for changes.
        ferro.api(Method::POST, "/repos/ferro/rw2/issues", Some(json!({ "title": "two reviewers", "body": "## What to build\n\nA file.\n\n## Reviewers\n\n1. rev2\n2. rev\n" }))).await;
        opened(&ferro, "rw2", "dev", "feat", "main", "two in series", "Closes #1", &["dev"]).await;
        request_review(&ferro, "rw2", 2, &["rev2", "rev"]).await;
        let succeeded = "select count(*) from runs where repo = 'ferro/rw2' and issue = 2 and state = 'succeeded'";
        passes_until(&mut ferro, 0, succeeded, 6, 300).await;
        ferro.wait("select count(*) from claims", 0, 20).await;
        assert_eq!(series(&ferro, "rw2", 2).await, ["rev2:review", "dev:rework", "rev2:review", "rev:review", "dev:rework", "rev:review"]);
        passes_until_merged(&mut ferro, 0, "rw2", 2).await;
        let ticket = ferro.api(Method::GET, "/repos/ferro/rw2/issues/1", None).await;
        assert_eq!(ticket["state"], "closed", "the ticket, closed by the merge");
        for _ in 0..2 {
            ferro.pass().await;
        }
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/rw2'").await, 6, "nothing more starts");
        let reviews = ferro.api(Method::GET, "/repos/ferro/rw2/pulls/2/reviews", None).await;
        let got: Vec<(String, String)> = reviews.as_array().unwrap().iter().filter(|r| matches!(r["state"].as_str(), Some("APPROVED" | "REQUEST_CHANGES")))
            .map(|r| (r["user"]["login"].as_str().unwrap().to_string(), r["state"].as_str().unwrap().to_string())).collect();
        let want = [("rev2", "REQUEST_CHANGES"), ("rev2", "APPROVED"), ("rev", "REQUEST_CHANGES"), ("rev", "APPROVED")];
        assert_eq!(got, want.map(|(a, b)| (a.to_string(), b.to_string())), "{reviews}");
        // rev2's first review: the ticket found, the skill's request-changes, nobody else yet.
        assert_contains(&lines(&ferro, "rw2", 2, "rev2", "review", 0).await, &["ticket #1", "requested-changes"]);
        // The first Rework asked again in the ticket's order: rev2, who asked for changes, and rev, withdrawn and asked after it.
        assert_contains(&lines(&ferro, "rw2", 2, "dev", "rework", 0).await, &["again=rev2", "pending=rev", "reworked"]);
        // rev2's second review: its push to the pull request's branch is refused, it approves, and the merge it should not have tried is left to rev.
        assert_contains(&lines(&ferro, "rw2", 2, "rev2", "review", 1).await, &["push-refused", "approved"]);
        assert_contains(&lines(&ferro, "rw2", 2, "rev", "review", 0).await, &["requested-changes"]);
        assert_contains(&lines(&ferro, "rw2", 2, "dev", "rework", 1).await, &["again=rev", "pending=", "reworked"]);
        assert_contains(&lines(&ferro, "rw2", 2, "rev", "review", 1).await, &["approved"]);
        for f in ["fix1.txt", "fix2.txt"] {
            assert_eq!(raw(&ferro, Method::GET, &format!("/repos/ferro/rw2/contents/{f}?ref=main"), None).await.0, reqwest::StatusCode::OK, "the authors' {f} is on main");
        }
        assert_eq!(raw(&ferro, Method::GET, "/repos/ferro/rw2/contents/tidy.txt?ref=main", None).await.0, reqwest::StatusCode::NOT_FOUND, "rev2's refused fix is not");
        eprintln!("two reviewers through a Rework took {:?}", started.elapsed());
    }

    /// Merge Queue (ADR 0005, merge-queue ticket 01): two approved pull requests of one repository merge in the order they were approved, not the order they
    /// were opened, and one per sweep: the second is not tried until the first has merged. No Run starts (no review is requested), the sweep alone merges.
    #[tokio::test]
    async fn the_merge_queue_merges_a_repositorys_approvals_one_at_a_time_in_approval_order() {
        let mut ferro = Ferro::start(reviewing_agents(), held_script()).await;
        repo(&ferro, "mq").await;
        ferro.pass().await;
        let (first, second) = (pull_request(&ferro, "mq", "one", "main", "opened first", "").await, pull_request(&ferro, "mq", "two", "main", "opened second", "").await);
        approve(&ferro, "mq", second).await;
        // Review times are whole seconds, and a tie goes to the lower number: a second apart, so the order is the approvals' alone.
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        approve(&ferro, "mq", first).await;
        passes_until_merged(&mut ferro, 0, "mq", second).await;
        let pull = ferro.api(Method::GET, &format!("/repos/ferro/mq/pulls/{first}"), None).await;
        assert_eq!(pull["merged"], false, "approved later, so it waited for the one ahead of it: {pull}");
        passes_until_merged(&mut ferro, 0, "mq", first).await;
    }

    /// A push after the approval takes the pull request out of the queue (the approval was given on the commit before it), so it is not merged however many
    /// sweeps go by, and no one is Escalated; it merges once it is approved again at its new head.
    #[tokio::test]
    async fn a_push_after_approval_keeps_a_pull_request_out_of_the_merge_queue_until_it_is_approved_again() {
        let mut ferro = Ferro::start(reviewing_agents(), held_script()).await;
        repo(&ferro, "mp").await;
        ferro.pass().await;
        let number = pull_request(&ferro, "mp", "feat", "main", "pushed after", "").await;
        approve(&ferro, "mp", number).await;
        // `eQ==` is `y`.
        ferro.api(Method::POST, "/repos/ferro/mp/contents/more.txt", Some(json!({ "content": "eQ==", "message": "more", "branch": "feat" }))).await;
        head_recorded(&ferro, "mp", number, "feat").await;
        for _ in 0..4 {
            ferro.pass().await;
        }
        let pull = ferro.api(Method::GET, &format!("/repos/ferro/mp/pulls/{number}"), None).await;
        assert_eq!(pull["merged"], false, "the approval is of the head before the push: {pull}");
        assert_eq!(pull["assignees"], json!([]), "waiting is not an Escalation: {pull}");
        approve(&ferro, "mp", number).await;
        passes_until_merged(&mut ferro, 0, "mp", number).await;
    }

    /// Merge-queue 06: Ferromancer checks the ticket's `## Reviewers` before it merges (ticket 50's check, restored). The ticket names `rev` then `rev2`, and the pull
    /// request (`Closes #1`) requested only `rev`, which approves: no request is open to wait for, so it is Escalated naming `rev2`, once, and never merged.
    #[tokio::test]
    async fn a_pull_request_whose_ticket_names_a_reviewer_who_never_approved_is_escalated_naming_them() {
        let mut ferro = Ferro::start(reviewing_agents(), held_script()).await;
        repo(&ferro, "tk").await;
        ferro.pass().await;
        ferro.api(Method::POST, "/repos/ferro/tk/issues", Some(json!({ "title": "two reviewers", "body": "## What to build\n\nA file.\n\n## Reviewers\n\n1. rev\n2. rev2\n" }))).await;
        let number = pull_request(&ferro, "tk", "feat", "main", "asked too few", "Closes #1").await;
        request_review(&ferro, "tk", number, &["rev"]).await;
        approve(&ferro, "tk", number).await;
        passes_until_listed(&mut ferro, 0, &format!("/repos/ferro/tk/issues/{number}/comments"), "Escalation:", 3, 60).await;
        let (assignees, said) = escalation(&ferro, "tk", number).await;
        assert_eq!(assignees, ["op"], "Escalated to the Operator alone");
        let said = said.unwrap();
        assert!(said.contains("names rev2 who has not approved") && !said.contains("rev,"), "it names the one missing reviewer, not the one that approved: {said}");
        let comments = ferro.api(Method::GET, &format!("/repos/ferro/tk/issues/{number}/comments"), None).await;
        assert_eq!(comments.as_array().unwrap().iter().filter(|c| c["body"].as_str().is_some_and(|b| b.starts_with("Escalation:"))).count(), 1, "once, not once a sweep: {comments}");
        assert_eq!(ferro.api(Method::GET, &format!("/repos/ferro/tk/pulls/{number}"), None).await["merged"], false, "not merged");
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/tk'").await, 0, "no Run: nothing was pending");
    }

    /// Merge-queue 06: the same ticket and a pull request that requested both reviewers is under review until both have approved, and merges once they have.
    #[tokio::test]
    async fn a_pull_request_whose_ticket_reviewers_have_all_approved_merges() {
        let mut ferro = Ferro::start(reviewing_agents(), held_script()).await;
        repo(&ferro, "tm").await;
        ferro.pass().await;
        ferro.api(Method::POST, "/repos/ferro/tm/issues", Some(json!({ "title": "two reviewers", "body": "## Reviewers\n\n1. rev\n2. rev2\n" }))).await;
        let number = pull_request(&ferro, "tm", "feat", "main", "asked both", "Closes #1").await;
        request_review(&ferro, "tm", number, &["rev", "rev2"]).await;
        approve(&ferro, "tm", number).await;
        for _ in 0..3 {
            ferro.pass().await;
        }
        let pull = ferro.api(Method::GET, &format!("/repos/ferro/tm/pulls/{number}"), None).await;
        assert_eq!((pull["merged"].clone(), pull["assignees"].clone()), (json!(false), json!([])), "rev2's request is open: under review, left alone: {pull}");
        approve_too(&ferro, "tm", number).await;
        passes_until_merged(&mut ferro, 0, "tm", number).await;
        assert_eq!(escalation(&ferro, "tm", number).await.1, None, "never Escalated");
    }

    /// With no Merger, a conflicted front is Escalated (assigned to the Operator, with a comment that says why), so it leaves the queue and the next pull request merges, and
    /// not before. The three are approved in order: #1 merges and changes `pr.txt`, #2 changes it too and so conflicts, #3 has a file of its own.
    #[tokio::test]
    async fn a_conflicted_front_is_escalated_and_the_next_pull_request_then_merges() {
        let mut ferro = Ferro::start(reviewing_agents(), held_script()).await;
        repo(&ferro, "mc").await;
        ferro.pass().await;
        opened(&ferro, "mc", "dev", "feat", "main", "changes pr.txt", "", &[]).await;
        ferro.api(Method::POST, "/repos/ferro/mc/branches", Some(json!({ "new_branch_name": "other", "old_branch_name": "main" }))).await;
        // `ZnJvbS10aGUtb3RoZXIK` is `from-the-other`, and the first pull request's own `pr.txt` says `from-the-pr`.
        ferro.api(Method::POST, "/repos/ferro/mc/contents/pr.txt", Some(json!({ "content": "ZnJvbS10aGUtb3RoZXIK", "message": "other", "branch": "other" }))).await;
        let conflicting = as_agent(&ferro, "dev", Method::POST, "/repos/ferro/mc/pulls", Some(json!({ "head": "other", "base": "main", "title": "conflicts", "assignees": ["dev"] }))).await["number"].as_i64().unwrap();
        let third = pull_request(&ferro, "mc", "third", "main", "a file of its own", "").await;
        assert_eq!((conflicting, third), (2, 3));
        for n in 1..=3 {
            approve(&ferro, "mc", n).await;
        }
        passes_until_merged(&mut ferro, 0, "mc", 1).await;
        passes_until_merged(&mut ferro, 0, "mc", 3).await;
        let pull = ferro.api(Method::GET, "/repos/ferro/mc/pulls/2", None).await;
        assert_eq!(pull["merged"], false, "{pull}");
        let assignees: Vec<&str> = pull["assignees"].as_array().unwrap().iter().filter_map(|a| a["login"].as_str()).collect();
        assert_eq!(assignees, ["op"], "Escalated to the Operator alone: {pull}");
        let comments = ferro.api(Method::GET, "/repos/ferro/mc/issues/2/comments", None).await;
        let said = comments.as_array().unwrap().iter().filter_map(|c| c["body"].as_str()).find(|b| b.starts_with("Escalation:")).unwrap_or_else(|| panic!("no Escalation comment: {comments}"));
        assert!(said.contains("conflicts with its base `main`"), "{said}");
        let escalated_at = comments.as_array().unwrap().iter().find(|c| c["body"].as_str().is_some_and(|b| b.starts_with("Escalation:"))).unwrap()["created_at"].as_str().unwrap().to_string();
        let third_merged_at = ferro.api(Method::GET, "/repos/ferro/mc/pulls/3", None).await["merged_at"].as_str().unwrap().to_string();
        assert!(escalated_at <= third_merged_at, "the next merged only after the front was Escalated: {escalated_at} vs {third_merged_at}");
    }

    /// Three pull requests of `repo`, approved in order: #1 changes `pr.txt` (and with `extra` adds `extra.txt`, which a Resolution then has no business editing), #2 on
    /// branch `other` changes `pr.txt` too and so conflicts once #1 has merged, #3 has a file of its own.
    async fn conflicting_queue(ferro: &Ferro, repo: &str, extra: bool) {
        opened(ferro, repo, "dev", "feat", "main", "changes pr.txt", "", &[]).await;
        if extra {
            ferro.api(Method::POST, &format!("/repos/ferro/{repo}/contents/extra.txt"), Some(json!({ "content": "eA==", "message": "extra", "branch": "feat" }))).await;
        }
        ferro.api(Method::POST, &format!("/repos/ferro/{repo}/branches"), Some(json!({ "new_branch_name": "other", "old_branch_name": "main" }))).await;
        // `ZnJvbS10aGUtb3RoZXIK` is `from-the-other`, and the first pull request's own `pr.txt` says `from-the-pr`.
        ferro.api(Method::POST, &format!("/repos/ferro/{repo}/contents/pr.txt"), Some(json!({ "content": "ZnJvbS10aGUtb3RoZXIK", "message": "other", "branch": "other" }))).await;
        let conflicting = as_agent(ferro, "dev", Method::POST, &format!("/repos/ferro/{repo}/pulls"), Some(json!({ "head": "other", "base": "main", "title": "conflicts", "assignees": ["dev"] }))).await["number"].as_i64().unwrap();
        let third = pull_request(ferro, repo, "third", "main", "a file of its own", "").await;
        assert_eq!((conflicting, third), (2, 3));
        for n in 1..=3 {
            approve(ferro, repo, n).await;
        }
    }

    /// The pull request's assignees and its Escalation comment, if it has one.
    async fn escalation(ferro: &Ferro, repo: &str, number: i64) -> (Vec<String>, Option<String>) {
        let pull = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/pulls/{number}"), None).await;
        let assignees = pull["assignees"].as_array().unwrap().iter().filter_map(|a| a["login"].as_str().map(String::from)).collect();
        let comments = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/issues/{number}/comments"), None).await;
        let said = comments.as_array().unwrap().iter().filter_map(|c| c["body"].as_str()).find(|b| b.starts_with("Escalation:")).map(String::from);
        (assignees, said)
    }

    /// Merge-queue 04: the Merger's Resolution of a conflicted front, by the `resolve` skill's own commands (the fake Pi runs its blocks as they stand). #1 merges and #2
    /// conflicts with it, so #2's Resolution starts as a Task Run of `dev` with the trigger `resolve`: it is told the pull request, the base, the approved head, the
    /// plain push and the deadline. A Run cancelled while it is live starts again. While it is live, #3, which merges cleanly, waits however many sweeps go by (its push moves
    /// the head off the approval, and the pull request stays at the front). When it ends, Ferromancer merges #2 at once (its commit passed the check), and #3 after it.
    #[tokio::test]
    async fn a_conflicted_front_is_resolved_by_the_merger_and_merged_while_the_queue_waits() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start_merged(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "rz").await;
        conflicting_queue(&ferro, "rz", false).await;
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        let live = "select count(*) from runs where repo = 'ferro/rz' and issue = 2 and trigger = 'resolve' and state = 'running'";
        passes_until(&mut ferro, 0, live, 1, 60).await;
        merged(&ferro, "rz", 1).await;
        let approved = ferro.api(Method::GET, "/repos/ferro/rz/pulls/2", None).await["head"]["sha"].as_str().unwrap().to_string();
        let id = run_id_of(&ferro, "rz", "resolve", 0).await;
        // The session file is written as the Pi's stream arrives, so the prompt is there a moment after the Run is `running`.
        let prompt = until!(20, 50, async {
            let text = std::fs::read_to_string(ferro.dir.join(format!("runs/{id}.jsonl"))).unwrap_or_default();
            if text.contains("Finish by ") { Ok(text) } else { Err(format!("no prompt in the session file yet: {text}")) }
        });
        for want in ["the resolve trigger on pull request ferro/rz#2: conflicts", "Merger", "conflicts with its base `main`", &approved, "`git push origin HEAD:'other'`", "Finish by "] {
            assert!(prompt.contains(want), "the prompt names {want:?}: {prompt}");
        }
        assert_eq!(ferro.count("select count(*) from claims where repo = 'ferro/rz' and issue = 2").await, 1, "it holds a Claim");
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/rz' and issue = 2 and agent = 'dev' and trigger = 'resolve'").await, 1);
        // A cancelled Resolution starts again, as any Run does.
        assert!(ferro.supervisor.cancel(id));
        ferro.wait("select count(*) from runs where repo = 'ferro/rz' and issue = 2 and trigger = 'resolve' and state = 'cancelled'", 1, 30).await;
        passes_until(&mut ferro, 0, "select count(*) from runs where repo = 'ferro/rz' and issue = 2 and trigger = 'resolve'", 2, 60).await;
        passes_until(&mut ferro, 0, live, 1, 60).await;
        for _ in 0..4 {
            ferro.pass().await;
        }
        let third = ferro.api(Method::GET, "/repos/ferro/rz/pulls/3", None).await;
        assert_eq!(third["merged"], false, "nothing else in the repository merges while a Resolution is live: {third}");
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/rz' and issue = 2 and trigger = 'resolve'").await, 2, "one live Resolution at a time");
        std::fs::remove_file(ferro.dir.join("hold")).unwrap();
        passes_until_merged(&mut ferro, 0, "rz", 2).await;
        assert_contains(&lines(&ferro, "rz", 2, "dev", "resolve", 1).await, &["merging", "resolved-it"]);
        let pull = ferro.api(Method::GET, "/repos/ferro/rz/pulls/2", None).await;
        assert_eq!(pull["head"]["sha"].as_str().map(|h| h != approved), Some(true), "the merged head is the Merger's commit");
        let parents = ferro.api(Method::GET, &format!("/repos/ferro/rz/git/commits/{}", pull["head"]["sha"].as_str().unwrap()), None).await["parents"].as_array().map(Vec::len);
        assert_eq!(parents, Some(2), "one merge commit (its branch is gone with the merge)");
        assert_eq!(escalation(&ferro, "rz", 2).await, (vec!["dev".to_string()], None), "no Escalation");
        let comments = said_by(&ferro, "rz", 2, "dev").await;
        assert!(comments.iter().any(|c| c.contains("<each conflicted file")), "the skill's own comment: {comments:?}");
        passes_until_merged(&mut ferro, 0, "rz", 3).await;
        let (second_at, third_at) = (pull["merged_at"].as_str().unwrap().to_string(), ferro.api(Method::GET, "/repos/ferro/rz/pulls/3", None).await["merged_at"].as_str().unwrap().to_string());
        assert!(second_at <= third_at, "the third merged after the second: {second_at} vs {third_at}");
        assert_eq!(ferro.count("select count(*) from claims").await, 0);
        eprintln!("a Resolution took {:?}", started.elapsed());
    }

    /// Merge-queue 05: a Resolution that also edits a file the base changed and that merged cleanly is not merged: the pull request is handed back to its author. Every
    /// approval is dismissed with a message that quotes the check's reason, the Merger's commit stays on the branch (nothing force-pushes), the next pull request merges, and
    /// the author's Rework (by the `implement` skill's own blocks) asks the approver again, so that the commit goes through review before the pull request merges.
    #[tokio::test]
    async fn a_resolution_that_edits_a_cleanly_merged_file_is_handed_back_with_the_checks_reason() {
        let mut ferro = Ferro::start_merged(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "rx").await;
        conflicting_queue(&ferro, "rx", true).await;
        passes_until_merged(&mut ferro, 0, "rx", 3).await;
        assert!(standing_approvals(&ferro, "rx", 2).await.is_empty(), "every approval is dismissed");
        let said = hand_backs(&ferro, "rx", 2).await;
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("Hand-back: the Merger's commit is not one Ferromancer merges without review") && said[0].contains("`extra.txt` did not conflict, but the new head changes its content from git's own merge."), "{said:?}");
        assert!(!said[0].contains("`pr.txt`"), "the conflicted file is the Merger's to resolve: {said:?}");
        let (assignees, escalation) = escalation(&ferro, "rx", 2).await;
        assert_eq!((assignees, escalation), (vec!["dev".to_string()], None), "handed back to its author, not Escalated");
        let pull = ferro.api(Method::GET, "/repos/ferro/rx/pulls/2", None).await;
        assert_eq!(pull["merged"], false, "{pull}");
        let parents = ferro.api(Method::GET, "/repos/ferro/rx/git/commits/other", None).await["parents"].as_array().map(Vec::len);
        assert_eq!(parents, Some(2), "the Merger's commit stays on the branch");
        // The Rework builds on it, and the approver reviews the pull request again; only then does it merge.
        passes_until_merged(&mut ferro, SETTLE, "rx", 2).await;
        assert_eq!(series(&ferro, "rx", 2).await, ["dev:resolve", "dev:rework", "rev:review"]);
        let rework = lines(&ferro, "rx", 2, "dev", "rework", 0).await;
        assert_contains(&rework, &["reworked"]);
        assert_eq!(requested_in(&rework), ["rev"]);
        assert_eq!(ferro.count("select count(*) from claims").await, 0);
    }

    /// Pull request `number` of `repo`'s approvals that stand (not dismissed), as logins.
    async fn standing_approvals(ferro: &Ferro, repo: &str, number: i64) -> Vec<String> {
        let reviews = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/pulls/{number}/reviews"), None).await;
        reviews.as_array().unwrap().iter().filter(|r| r["state"] == "APPROVED" && r["dismissed"] != true).filter_map(|r| Some(r["user"]["login"].as_str()?.to_string())).collect()
    }

    /// The reviewers the pull request lists as requested after the Rework's request block ran (its last line, Gitea's order within a second), sorted: the order they are
    /// started in is the Runs' (`series`).
    fn requested_in(rework: &[String]) -> Vec<&str> {
        let mut listed: Vec<&str> = rework.iter().find_map(|l| l.strip_prefix("reviewers=")).map_or(vec![], |l| l.split(',').collect());
        listed.sort();
        listed
    }

    /// The messages of the Operator's Hand-back dismissals on the pull request (one per approval), oldest first.
    async fn hand_backs(ferro: &Ferro, repo: &str, number: i64) -> Vec<String> {
        let timeline = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/issues/{number}/timeline?limit=200"), None).await;
        timeline.as_array().unwrap().iter().filter(|c| c["type"] == "dismiss_review" && c["user"]["login"] == "op").filter_map(|c| Some(c["body"].as_str()?.to_string())).collect()
    }

    /// Merge-queue 04: a Resolution that ends `failed` is Escalated with a comment that names the failure, and the next pull request merges.
    #[tokio::test]
    async fn a_failed_resolution_is_escalated_and_the_next_pull_request_merges() {
        let mut ferro = Ferro::start_merged(reviewing_agents(), json!([[{ "error": "400 prompt is too long" }]])).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "rf").await;
        conflicting_queue(&ferro, "rf", false).await;
        passes_until_merged(&mut ferro, 0, "rf", 3).await;
        let (assignees, said) = escalation(&ferro, "rf", 2).await;
        assert_eq!(assignees, ["op"]);
        let said = said.expect("an Escalation comment");
        assert!(said.contains("its Resolution ended failed (provider error: 400 prompt is too long)."), "{said}");
        assert_eq!(ferro.api(Method::GET, "/repos/ferro/rf/pulls/2", None).await["merged"], false);
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/rf' and issue = 2 and trigger = 'resolve' and state = 'failed'").await, 1, "one Resolution, not one a sweep");
    }

    /// A Resolution of `repo`'s #2 (the `conflicting_queue`) whose Run has pushed the Merger's commit and then waits, so that a test ends it as it likes before Ferromancer
    /// acts on it (the fake Pi's script is the shared steps, then the hold). Returns the Run's id and the head it started from.
    async fn pushed_resolution(ferro: &mut Ferro, repo: &str) -> (i64, String) {
        unhealthy_ghoul(ferro).await;
        self::repo(ferro, repo).await;
        conflicting_queue(ferro, repo, false).await;
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        passes_until(ferro, 0, &format!("select count(*) from runs where repo = 'ferro/{repo}' and issue = 2 and trigger = 'resolve' and state = 'running'"), 1, 60).await;
        merged(ferro, repo, 1).await;
        // The commit the approval was given on, not the pull request's head: the Merger may have pushed already.
        let approved = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/pulls/2/reviews"), None).await[0]["commit_id"].as_str().unwrap().to_string();
        until!(60, 50, async {
            let branch = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/branches/other"), None).await["commit"]["id"].clone();
            if branch != json!(approved) { Ok(()) } else { Err("the Merger has not pushed yet".to_string()) }
        });
        head_recorded(ferro, repo, 2, "other").await;
        // The push is over for the Run too once its skill's comment is there: a Run stopped inside its `git push` leaves Gitea's hooks unfinished, and the pull request unrecorded.
        until!(60, 50, async {
            if said_by(ferro, repo, 2, "dev").await.iter().any(|c| c.contains("<each conflicted file")) { Ok(()) } else { Err("the Merger has not commented yet".to_string()) }
        });
        (run_id_of(ferro, repo, "resolve", 0).await, approved)
    }

    /// Merge-queue 07: from here the sweep alone settles #2 (its Run is over, its Claim gone, its head is the Merger's merge commit and its approval is of the head
    /// before): it merges as `resolved` would have, in a pass of its own, and #3, which merges cleanly, only after it.
    async fn settled_by_the_sweep(ferro: &mut Ferro, repo: &str, approved: &str) {
        passes_until_merged(ferro, 0, repo, 2).await;
        let pull = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/pulls/2"), None).await;
        assert_eq!(pull["head"]["sha"].as_str().map(|h| h != approved), Some(true), "the merged head is the Merger's commit");
        let parents = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/git/commits/{}", pull["head"]["sha"].as_str().unwrap()), None).await["parents"].as_array().map(Vec::len);
        assert_eq!(parents, Some(2), "one merge commit");
        assert_eq!(escalation(ferro, repo, 2).await, (vec!["dev".to_string()], None), "no Escalation");
        passes_until_merged(ferro, 0, repo, 3).await;
        let third = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/pulls/3"), None).await["merged_at"].as_str().unwrap().to_string();
        assert!(pull["merged_at"].as_str().unwrap() <= third.as_str(), "the third merged after the second: {} vs {third}", pull["merged_at"]);
        assert_eq!(ferro.count(&format!("select count(*) from runs where repo = 'ferro/{repo}' and issue = 2 and trigger = 'resolve'")).await, 1, "no second Resolution");
        assert_eq!(ferro.count("select count(*) from claims").await, 0);
    }

    /// Merge-queue 07: the backend restarts after the Merger pushed and before Ferromancer acted on it. What `Supervisor::recover` leaves is the Run `interrupted` and no Claim
    /// (the test writes that itself: stopping the Run's process would end its task in this process, which then records a failure, as a restart would not), with the
    /// Merger's commit on the branch. The sweep settles #2 from Gitea and the `runs` table alone: it merges, and #3 only after it.
    #[tokio::test]
    async fn a_restart_after_the_mergers_push_leaves_a_resolution_the_sweep_settles_before_the_next_merges() {
        let mut ferro = Ferro::start_merged(reviewing_agents(), pushing_script()).await;
        let (_, approved) = pushed_resolution(&mut ferro, "rz").await;
        sqlx::query("update runs set state = 'interrupted', ended_at = now(), exit_reason = 'interrupted: Ferromancer stopped while it ran' where state in ('starting', 'running')").execute(&ferro.db).await.unwrap();
        sqlx::query("delete from claims").execute(&ferro.db).await.unwrap();
        ferro.restart().await;
        settled_by_the_sweep(&mut ferro, "rz", &approved).await;
    }

    /// Merge-queue 07: the Operator cancels the Resolution after its push (as a Merger out of usage would end it `interrupted`): `resolved` returns at once, so the sweep settles it the same way.
    #[tokio::test]
    async fn a_resolution_cancelled_after_its_push_is_settled_by_the_sweep_the_same_way() {
        let mut ferro = Ferro::start_merged(reviewing_agents(), pushing_script()).await;
        let (id, approved) = pushed_resolution(&mut ferro, "rz").await;
        assert!(ferro.supervisor.cancel(id));
        ferro.wait("select count(*) from runs where repo = 'ferro/rz' and issue = 2 and trigger = 'resolve' and state = 'cancelled'", 1, 30).await;
        settled_by_the_sweep(&mut ferro, "rz", &approved).await;
    }

    /// Merge-queue 07: an author's push after approval is not a Resolution, even when it has the same shape. A Resolution is cancelled before it pushes anything, and then
    /// the author (`dev`, who is also the Merger) merges the base into the approved head, resolves `pr.txt` and pushes: a merge commit whose first parent is the approved head.
    /// Its latest Run is that cancelled `resolve` Run, but the commit was made after the Run ended, so the pull request stays out of the queue however many sweeps go by (the next one
    /// merges, nothing is Escalated, no second Resolution starts) until it is approved again.
    #[tokio::test]
    async fn an_authors_own_merge_of_the_base_after_approval_stays_out_of_the_merge_queue_until_it_is_approved_again() {
        let mut ferro = Ferro::start_merged(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "rz").await;
        conflicting_queue(&ferro, "rz", false).await;
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        passes_until(&mut ferro, 0, "select count(*) from runs where repo = 'ferro/rz' and issue = 2 and trigger = 'resolve' and state = 'running'", 1, 60).await;
        merged(&ferro, "rz", 1).await;
        let approved = ferro.api(Method::GET, "/repos/ferro/rz/pulls/2", None).await["head"]["sha"].as_str().unwrap().to_string();
        assert!(ferro.supervisor.cancel(run_id_of(&ferro, "rz", "resolve", 0).await));
        ferro.wait("select count(*) from runs where repo = 'ferro/rz' and issue = 2 and trigger = 'resolve' and state = 'cancelled'", 1, 30).await;
        // Commit times are whole seconds: the author's commit is after the one the Run ended in.
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        let token: String = sqlx::query_scalar("select token from agent_tokens where agent = 'dev'").fetch_one(&ferro.db).await.unwrap();
        let url = ferro.gitea.root.replacen("http://", &format!("http://dev:{token}@"), 1) + "/ferro/rz.git";
        let dir = ferro.dir.join("rz-author");
        let git = |args: &[&str]| std::process::Command::new("git").args(["-c", "user.name=dev", "-c", "user.email=dev@bots.invalid"]).args(args).current_dir(&dir)
            .env("GIT_TERMINAL_PROMPT", "0").env("GIT_EDITOR", "true").output().expect("git not on PATH");
        let out = std::process::Command::new("git").args(["clone", "-q", &url, dir.to_str().unwrap()]).output().expect("git not on PATH");
        assert!(out.status.success(), "git clone: {}", String::from_utf8_lossy(&out.stderr));
        assert!(git(&["checkout", "-q", "-b", "work", &approved]).status.success());
        assert!(!git(&["merge", "-q", "--no-ff", "origin/main"]).status.success(), "the merge conflicts on pr.txt");
        std::fs::write(dir.join("pr.txt"), "mine\n").unwrap();
        for args in [&["add", "pr.txt"][..], &["commit", "-qm", "merge main"], &["push", "-q", "origin", "HEAD:other"]] {
            let out = git(args);
            assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        }
        head_recorded(&ferro, "rz", 2, "other").await;
        passes_until_merged(&mut ferro, 0, "rz", 3).await;
        for _ in 0..4 {
            ferro.pass().await;
        }
        let pull = ferro.api(Method::GET, "/repos/ferro/rz/pulls/2", None).await;
        assert_eq!(pull["merged"], false, "the author's merge is not reviewed: {pull}");
        assert_eq!(escalation(&ferro, "rz", 2).await, (vec!["dev".to_string()], None), "waiting is not an Escalation");
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/rz' and issue = 2 and trigger = 'resolve'").await, 1, "no Resolution for a pull request outside the queue");
        approve(&ferro, "rz", 2).await;
        passes_until_merged(&mut ferro, 0, "rz", 2).await;
    }

    /// Rev2 approves pull request `number` of `repo`, after rev did.
    async fn approve_too(ferro: &Ferro, repo: &str, number: i64) {
        as_agent(ferro, "rev2", Method::POST, &format!("/repos/ferro/{repo}/pulls/{number}/reviews"), Some(json!({ "event": "APPROVED" }))).await;
    }

    /// Merge-queue 05: the Merger cannot resolve #2, so its Resolution (the fake Pi runs the `resolve` skill's own merge and Hand-back blocks) comments and pushes nothing.
    /// Ferromancer dismisses every approval with a message that links that comment, #2 leaves the queue (it is still its author's, not Escalated: the next pull request
    /// merges), and the author's Rework starts, told it is for a Hand-back, and reads the dismissal. By the `implement` skill's own blocks it merges the base and asks
    /// for review again from the earlier approvers in the order they approved, who then review in that order, and the pull request merges.
    #[tokio::test]
    async fn the_merger_hands_back_a_pull_request_and_its_author_reworks_it_and_asks_for_review_again() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start_merged(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "hb").await;
        conflicting_queue(&ferro, "hb", false).await;
        approve_too(&ferro, "hb", 2).await;
        let approved = ferro.api(Method::GET, "/repos/ferro/hb/pulls/2", None).await["head"]["sha"].as_str().unwrap().to_string();
        passes_until_merged(&mut ferro, 0, "hb", 3).await;
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/hb' and issue = 2 and trigger = 'resolve' and state = 'succeeded'").await, 1);
        assert!(standing_approvals(&ferro, "hb", 2).await.is_empty(), "every approval is dismissed");
        let pull = ferro.api(Method::GET, "/repos/ferro/hb/pulls/2", None).await;
        assert_eq!((pull["merged"].clone(), pull["head"]["sha"].as_str()), (json!(false), Some(approved.as_str())), "nothing merged or pushed: {pull}");
        assert_eq!(escalation(&ferro, "hb", 2).await, (vec!["dev".to_string()], None), "handed back to its author, not Escalated");
        let comments = ferro.api(Method::GET, "/repos/ferro/hb/issues/2/comments", None).await;
        let merger = comments.as_array().unwrap().iter().find(|c| c["user"]["login"] == "dev" && c["body"].as_str().unwrap_or_default().contains("<the decision the author must make")).expect("the Merger's comment");
        let said = hand_backs(&ferro, "hb", 2).await;
        assert_eq!(said.len(), 2, "one dismissal per approval: {said:?}");
        for message in &said {
            assert!(message.starts_with("Hand-back: the Merger pushed no commit") && message.contains(merger["html_url"].as_str().unwrap()), "it links the Merger's last comment: {message}");
        }
        // The Rework, then the reviewers in order.
        passes_until_merged(&mut ferro, SETTLE, "hb", 2).await;
        assert_eq!(series(&ferro, "hb", 2).await, ["dev:resolve", "dev:rework", "rev:review", "rev2:review"], "the approvers review again in the order they approved");
        let id = run_id_of(&ferro, "hb", "rework", 0).await;
        assert!(session_file(&ferro, id).contains("The Merger handed this pull request back"), "the Rework prompt says why");
        let rework = lines(&ferro, "hb", 2, "dev", "rework", 0).await;
        assert_contains(&rework, &["merging", "reworked"]);
        assert_eq!(requested_in(&rework), ["rev", "rev2"], "the skill's request block asks both");
        assert!(rework.iter().any(|l| l.starts_with("dismissal=Hand-back: the Merger pushed no commit")), "it read the dismissal: {rework:?}");
        assert_eq!(ferro.count("select count(*) from claims").await, 0);
        eprintln!("a Hand-back and its Rework took {:?}", started.elapsed());
    }

    /// Merge-queue 05: a Hand-back counts toward the Rework cap like a request for changes. The Merger always hands back and the Rework changes only the head, so each round
    /// is a Resolution, a Rework and a review; the fourth Hand-back is Escalated, once, and no fourth Rework starts.
    #[tokio::test]
    async fn hand_backs_count_toward_the_rework_cap_and_the_one_after_it_is_escalated() {
        let mut ferro = Ferro::start_merged(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "hc").await;
        conflicting_queue(&ferro, "hc", false).await;
        passes_until_listed(&mut ferro, SETTLE, "/repos/ferro/hc/issues/2/comments", "Rework cap reached (3 cycles)", 3, 300).await;
        ferro.wait("select count(*) from claims", 0, 20).await;
        let mut want: Vec<String> = (0..3).flat_map(|_| ["dev:resolve", "dev:rework", "rev:review"].map(String::from)).collect();
        want.push("dev:resolve".into());
        assert_eq!(series(&ferro, "hc", 2).await, want, "three rounds, then the Hand-back the cap Escalates");
        assert_eq!(hand_backs(&ferro, "hc", 2).await.len(), 4);
        let (assignees, _) = escalation(&ferro, "hc", 2).await;
        assert_eq!(assignees, ["op"], "Escalated to the Operator alone");
        let comments = ferro.api(Method::GET, "/repos/ferro/hc/issues/2/comments", None).await;
        let capped = comments.as_array().unwrap().iter().filter(|c| c["body"].as_str().unwrap_or_default().contains("Rework cap reached (3 cycles)")).count();
        assert_eq!(capped, 1, "one comment, not one a sweep: {comments}");
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/hc' and issue = 2 and trigger = 'rework'").await, 3);
        assert_eq!(ferro.api(Method::GET, "/repos/ferro/hc/pulls/3", None).await["merged"], true, "the next pull request merged when #2 first left the queue");
        close_pull(&ferro, "hc", 2).await;
    }

    /// Merge-queue 05: the Hand-back is read from Gitea (the Operator's dismissal in the timeline) and the Rework count from the `runs` table, so a restart between the
    /// Hand-back and its Rework loses nothing: the first pass of the new process starts the Rework. This pull request has a ticket (to Gitea a pull request is an issue
    /// too, so #1, which merges first, stands in for it) naming the reviewers in an order that is not the approvers': the Rework asks for them.
    #[tokio::test]
    async fn a_restart_between_a_hand_back_and_its_rework_still_starts_the_rework() {
        let mut ferro = Ferro::start_merged(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "hr").await;
        conflicting_queue(&ferro, "hr", false).await;
        ferro.api(Method::PATCH, "/repos/ferro/hr/pulls/1", Some(json!({ "body": "## Reviewers\n\n1. rev2\n2. rev\n" }))).await;
        ferro.api(Method::PATCH, "/repos/ferro/hr/pulls/2", Some(json!({ "body": "Closes #1\n\nthe change" }))).await;
        // Both the ticket's reviewers approved #2 (merge-queue 06), so it reaches the front and conflicts, rather than being Escalated for the one that never reviewed.
        approve_too(&ferro, "hr", 2).await;
        // Passes until the Resolution has started, and no more: the Hand-back is made as it ends, with no pass in between to start the Rework.
        until!(120, 100, async {
            ferro.pass().await;
            if ferro.count("select count(*) from runs where repo = 'ferro/hr' and issue = 2 and trigger = 'resolve'").await == 1 { Ok(()) } else { Err("no Resolution yet".to_string()) }
        });
        until!(60, 100, async {
            if hand_backs(&ferro, "hr", 2).await.is_empty() { Err("not handed back yet".to_string()) } else { Ok(()) }
        });
        ferro.wait("select count(*) from claims where issue = 2", 0, 20).await;
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/hr' and issue = 2 and trigger = 'rework'").await, 0, "no Rework yet");
        ferro.restart().await;
        passes_until(&mut ferro, 0, "select count(*) from runs where repo = 'ferro/hr' and issue = 2 and trigger = 'rework' and state = 'succeeded'", 1, 120).await;
        let rework = lines(&ferro, "hr", 2, "dev", "rework", 0).await;
        assert_contains(&rework, &["merging", "reworked"]);
        assert_eq!(requested_in(&rework), ["rev", "rev2"], "the ticket names rev2, which never approved");
        passes_until_merged(&mut ferro, SETTLE, "hr", 2).await;
        assert_eq!(series(&ferro, "hr", 2).await, ["dev:resolve", "dev:rework", "rev2:review", "rev:review"], "the ticket's reviewers, in its order");
    }

    /// A repo protected while reviewers could merge (their team on `main`'s merge whitelist) converges on the next pass: the Operator alone merges.
    #[tokio::test]
    async fn a_repo_protected_while_reviewers_merged_converges_to_the_operator_alone() {
        let mut ferro = Ferro::start(reviewing_agents(), held_script()).await;
        repo(&ferro, "wl").await;
        ferro.pass().await;
        ferro.api(Method::PATCH, "/repos/ferro/wl/branch_protections/main", Some(json!({ "merge_whitelist_teams": ["role-reviewer"] }))).await;
        ferro.pass().await;
        let rule = ferro.api(Method::GET, "/repos/ferro/wl/branch_protections/main", None).await;
        assert_eq!((&rule["merge_whitelist_usernames"], &rule["merge_whitelist_teams"]), (&json!(["op"]), &json!([])), "{rule}");
    }

    /// Reviewer `rev` approves pull request `number` of `repo`.
    async fn approve(ferro: &Ferro, repo: &str, number: i64) {
        as_agent(ferro, "rev", Method::POST, &format!("/repos/ferro/{repo}/pulls/{number}/reviews"), Some(json!({ "event": "APPROVED" }))).await;
    }

    /// Ticket 137: two pull requests change `pr.txt`, one merges into their base (`trunk`, not `main`, so the Rework cannot assume it), and the other, handed back by the
    /// Merger (merge-queue 05: a Rework merges the base after a Hand-back only), is reworked by the implement skill's merge block (the fake Pi runs it as it stands):
    /// it merges the base, resolves the conflict and pushes with the plain push the prompt gives, and the pull request is mergeable again. The same branch rebased is refused, plain and forced (the `**` rule has no force-push allowance, ticket 137).
    #[tokio::test]
    async fn a_rework_merges_the_base_into_a_conflicting_branch_and_a_rebase_is_refused() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start_merged(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "mg").await;
        ferro.api(Method::POST, "/repos/ferro/mg/branches", Some(json!({ "new_branch_name": "trunk", "old_branch_name": "main" }))).await;
        ferro.api(Method::POST, "/repos/ferro/mg/branches", Some(json!({ "new_branch_name": "other", "old_branch_name": "trunk" }))).await;
        // `ZnJvbS10aGUtb3RoZXIK` is `from-the-other`, and the pull request's own `pr.txt` says `from-the-pr`.
        ferro.api(Method::POST, "/repos/ferro/mg/contents/pr.txt", Some(json!({ "content": "ZnJvbS10aGUtb3RoZXIK", "message": "other", "branch": "other" }))).await;
        as_agent(&ferro, "dev", Method::POST, "/repos/ferro/mg/pulls", Some(json!({ "head": "other", "base": "trunk", "title": "other" }))).await;
        let (number, head) = opened(&ferro, "mg", "dev", "feat", "trunk", "conflicts", "", &["dev"]).await;
        assert_eq!(number, 2);
        merge(&ferro, "mg", 1).await;
        async fn mergeable(ferro: &Ferro) -> Option<bool> {
            ferro.api(Method::GET, "/repos/ferro/mg/pulls/2", None).await["mergeable"].as_bool()
        }
        until!(30, 200, async { if mergeable(&ferro).await == Some(false) { Ok(()) } else { Err("not yet conflicted".to_string()) } });
        approve(&ferro, "mg", 2).await; // the Merger finds it conflicted at the front and hands it back
        let rework = "select count(*) from runs where repo = 'ferro/mg' and issue = 2 and trigger = 'rework' and state = 'succeeded'";
        passes_until(&mut ferro, 0, rework, 1, 120).await;
        assert_contains(&lines(&ferro, "mg", 2, "dev", "rework", 0).await, &["merging", "reworked"]);
        until!(30, 200, async { if mergeable(&ferro).await == Some(true) { Ok(()) } else { Err("still conflicted".to_string()) } });
        head_recorded(&ferro, "mg", 2, "feat").await;
        let merged_head = ferro.api(Method::GET, "/repos/ferro/mg/branches/feat", None).await["commit"]["id"].clone();
        assert_ne!(merged_head, json!(head), "the merge is a commit on the branch");
        let parents = ferro.api(Method::GET, "/repos/ferro/mg/git/commits/feat", None).await["parents"].as_array().map(Vec::len);
        assert_eq!(parents, Some(2), "a merge commit, with the reviewed commit under it");
        // The rebase of the reviewed head onto the base, as a Rework would have made it without the skill: refused plain, and refused forced.
        let token: String = sqlx::query_scalar("select token from agent_tokens where agent = 'dev'").fetch_one(&ferro.db).await.unwrap();
        let url = ferro.gitea.root.replacen("http://", &format!("http://dev:{token}@"), 1) + "/ferro/mg.git";
        let dir = ferro.dir.join("mg-rebase");
        let git = |args: &[&str]| std::process::Command::new("git").args(["-c", "user.name=dev", "-c", "user.email=dev@bots.invalid"]).args(args).current_dir(&dir)
            .env("GIT_TERMINAL_PROMPT", "0").env("GIT_EDITOR", "true").output().expect("git not on PATH");
        let ok = |args: &[&str]| { let out = git(args); assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr)); };
        let out = std::process::Command::new("git").args(["clone", "-q", &url, dir.to_str().unwrap()]).output().expect("git not on PATH");
        assert!(out.status.success(), "git clone: {}", String::from_utf8_lossy(&out.stderr));
        ok(&["checkout", "-q", "-b", "redo", &head]);
        assert!(!git(&["rebase", "origin/trunk"]).status.success(), "the rebase conflicts on pr.txt");
        std::fs::write(dir.join("pr.txt"), "rebased\n").unwrap();
        ok(&["add", "pr.txt"]);
        ok(&["rebase", "--continue"]);
        // A repo protected while the rule allowed a force-push is converged by the next pass.
        ferro.api(Method::PATCH, "/repos/ferro/mg/branch_protections/**", Some(json!({ "enable_force_push": true }))).await;
        ferro.pass().await;
        let plain = git(&["push", "-q", "origin", "HEAD:feat"]);
        assert!(!plain.status.success(), "a rebase pushed plain is refused: {}", String::from_utf8_lossy(&plain.stderr));
        let forced = git(&["push", "-q", "--force", "origin", "HEAD:feat"]);
        assert!(!forced.status.success(), "and forced, since the rule allows no force-push: {}", String::from_utf8_lossy(&forced.stderr));
        let after = ferro.api(Method::GET, "/repos/ferro/mg/branches/feat", None).await["commit"]["id"].clone();
        assert_eq!(after, merged_head, "the branch is as the Rework left it");
        eprintln!("a Rework merging the base took {:?}", started.elapsed());
    }

    /// Ticket 03: the check fetches the three commits from Gitea as the Operator and accepts a Resolution made by `git merge` on a pull request's head, in a scratch
    /// directory that is gone afterwards, whether the check ran or failed (an id that is not in the repository), and one that is not a commit id never reaches git.
    #[tokio::test]
    async fn a_resolution_is_checked_from_gitea_and_the_scratch_repository_is_removed() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, "rs").await;
        ferro.api(Method::POST, "/repos/ferro/rs/branches", Some(json!({ "new_branch_name": "trunk", "old_branch_name": "main" }))).await;
        let (_, approved) = opened(&ferro, "rs", "dev", "feat", "trunk", "conflicts", "", &["dev"]).await;
        // `ZnJvbS10aGUtYmFzZQo=` is `from-the-base`: `pr.txt` is added on both sides.
        ferro.api(Method::POST, "/repos/ferro/rs/contents/pr.txt", Some(json!({ "content": "ZnJvbS10aGUtYmFzZQo=", "message": "base", "branch": "trunk" }))).await;
        let base = ferro.api(Method::GET, "/repos/ferro/rs/branches/trunk", None).await["commit"]["id"].as_str().unwrap().to_string();
        let token: String = sqlx::query_scalar("select token from agent_tokens where agent = 'dev'").fetch_one(&ferro.db).await.unwrap();
        let url = ferro.gitea.root.replacen("http://", &format!("http://dev:{token}@"), 1) + "/ferro/rs.git";
        let dir = ferro.dir.join("rs-resolution");
        let cloned = std::process::Command::new("git").args(["clone", "-q", &url, dir.to_str().unwrap()]).output().expect("git not on PATH");
        assert!(cloned.status.success(), "git clone: {}", String::from_utf8_lossy(&cloned.stderr));
        let git = |args: &[&str]| {
            let mut c = std::process::Command::new("git");
            c.args(["-c", "user.name=dev", "-c", "user.email=dev@bots.invalid"]).args(args).current_dir(&dir).env("GIT_TERMINAL_PROMPT", "0");
            String::from_utf8_lossy(&c.output().expect("git not on PATH").stdout).trim().to_string()
        };
        git(&["checkout", "-q", "-b", "work", &approved]);
        git(&["merge", "-q", "--no-commit", "--no-ff", "origin/trunk"]);
        std::fs::write(dir.join("pr.txt"), "from-the-pr\nfrom-the-base\n").unwrap();
        git(&["add", "pr.txt"]);
        git(&["commit", "-qm", "resolution"]);
        git(&["push", "-q", "origin", "HEAD:feat"]);
        let new = git(&["rev-parse", "HEAD"]);
        assert_eq!(git(&["rev-list", "--parents", "-n1", &new]), format!("{new} {approved} {base}"), "a merge of the base into the approved head");
        let gitea = provision::gitea(&ferro.cfg).unwrap();
        let scratch = ferro.dir.join("scratch");
        let said = crate::resolution::check_in(&scratch, &gitea, "ferro/rs", &approved, &base, &new).await.unwrap();
        assert_eq!(said, crate::resolution::Check::Accepted);
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0, "the scratch repository is removed after a check");
        let missing = crate::resolution::check_in(&scratch, &gitea, "ferro/rs", &approved, &base, &"0".repeat(40)).await;
        assert!(missing.is_err(), "an id Gitea does not have is a check that could not run: {missing:?}");
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0, "and it is removed after an error");
        let option = crate::resolution::check_in(&scratch, &gitea, "ferro/rs", "--upload-pack=x", &base, &new).await;
        assert!(option.is_err(), "{option:?}");
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0, "git never ran for it");
        eprintln!("a Resolution check took {:?}", started.elapsed());
    }

    /// The `rework-cap` check (ticket 124), for an implementer's pull request.
    #[tokio::test]
    async fn the_rework_cap_for_an_implementers_pull_request() {
        let started = std::time::Instant::now();
        the_rework_cap("cap", "dev").await;
        eprintln!("the Rework cap for an implementer took {:?}", started.elapsed());
    }

    /// The `rework-cap` check (ticket 124), for an owner's pull request (a docs pull request, in the VM's words): the same rules, whichever Role opened it.
    #[tokio::test]
    async fn the_rework_cap_for_an_owners_pull_request() {
        let started = std::time::Instant::now();
        the_rework_cap("capo", "boss").await;
        eprintln!("the Rework cap for an owner took {:?}", started.elapsed());
    }

    /// The Rework cap, for `repo`'s pull request by `who`: a reviewer that always requests changes and a Rework that only pushes an empty commit go three rounds.
    /// The fourth request-changes starts no Run: Ferromancer assigns the pull request to the Operator alone, with one comment, however many passes go by. When
    /// the Operator hands it to its author again, a Rework Run starts as usual (a fresh count of cycles). The three rounds end first, and then three more
    /// passes go by after the cap's comment: a repeat would be a second comment or a fourth Rework.
    async fn the_rework_cap(name: &str, who: &str) {
        let mut ferro = Ferro::start(reviewing_agents(), task_script()).await;
        unhealthy_ghoul(&mut ferro).await;
        repo(&ferro, name).await;
        issue(&ferro, name, "unassigned, so the pull request is number 2").await;
        opened(&ferro, name, who, "feat", "main", "never good enough", "", &[who]).await;
        request_review(&ferro, name, 2, &["rev"]).await;
        let succeeded = format!("select count(*) from runs where repo = 'ferro/{name}' and issue = 2 and state = 'succeeded'");
        cap_passes(&mut ferro, name, &succeeded, 7, 300).await;
        passes_until_listed(&mut ferro, SETTLE, &format!("/repos/ferro/{name}/issues/2/comments"), "Rework cap reached (3 cycles)", 3, 60).await;
        ferro.wait("select count(*) from claims", 0, 20).await;
        let mut want: Vec<String> = (0..3).flat_map(|_| ["rev:review".to_string(), format!("{who}:rework")]).collect();
        want.push("rev:review".into());
        assert_eq!(series(&ferro, name, 2).await, want, "three rounds, then the review the cap holds");
        let item = ferro.api(Method::GET, &format!("/repos/ferro/{name}/issues/2"), None).await;
        let assignees: Vec<&str> = item["assignees"].as_array().unwrap().iter().filter_map(|a| a["login"].as_str()).collect();
        assert_eq!(assignees, ["op"], "{item}");
        let comments = ferro.api(Method::GET, &format!("/repos/ferro/{name}/issues/2/comments"), None).await;
        let capped: Vec<&str> = comments.as_array().unwrap().iter().filter(|c| c["body"].as_str().unwrap_or_default().contains("Rework cap reached (3 cycles)"))
            .filter_map(|c| c["user"]["login"].as_str()).collect();
        assert_eq!(capped, ["op"], "one comment, not one a sweep: {comments}");
        assert_eq!(ferro.count(&format!("select count(*) from runs where repo = 'ferro/{name}'")).await, 7);
        // Handed back to its author by the Operator: a Rework Run starts as usual.
        assign(&ferro, name, 2, &[who]).await;
        let reworks = format!("select count(*) from runs where repo = 'ferro/{name}' and issue = 2 and trigger = 'rework'");
        cap_passes(&mut ferro, name, &reworks, 4, 120).await;
        close_pull(&ferro, name, 2).await; // or the rounds would go on
        ferro.wait("select count(*) from runs where ended_at is null", 0, 60).await;
        ferro.wait("select count(*) from claims", 0, 20).await;
        assert_eq!(ferro.count(&reworks).await, 4);
    }

    /// The `caps` check's first two scenarios (ticket 33), on the harness: the global cap is the pool's, and the sweep starts the oldest Runnable items until it
    /// is full; an Agent's own cap holds its later items back with a Workspace free, and does not hold another Agent's back. The peak is read back from the `runs`
    /// table's own intervals, which record when each Run started and ended: a peak above the cap there would be a real breach. Every sleep for "about a sweep" is
    /// one call of the pass instead.
    #[tokio::test]
    async fn the_global_and_an_agents_own_concurrency_cap_hold() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start(solo_agents(), held_script()).await;
        // Global cap: five Runnable items, two Workspaces. Held Runs fill the pool; for several passes no third starts and the first two are the two oldest.
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        queue(&ferro, "queue1", &["dev"; 5]).await;
        ferro.pass().await;
        ferro.wait(LIVE, 2, 20).await;
        for _ in 0..4 {
            ferro.pass().await;
            assert_eq!(ferro.count(LIVE).await, 2, "{}", order(&ferro, "queue1").await);
        }
        assert_eq!(order(&ferro, "queue1").await, "dev1,dev2");
        assert_eq!(ferro.count("select count(*) from claims").await, 2, "none for the three that wait");
        std::fs::remove_file(ferro.dir.join("hold")).unwrap();
        passes_until(&mut ferro, 0, "select count(*) from runs where repo = 'ferro/queue1' and ended_at is not null", 5, 60).await;
        assert_eq!(order(&ferro, "queue1").await, "dev1,dev2,dev3,dev4,dev5", "oldest first, however the Runs overlapped");
        assert_eq!(peak(&ferro, None).await, 2, "the cap was reached, never passed");
        ferro.wait("select count(*) from claims", 0, 20).await;
        for n in 1..=5 {
            close_issue(&ferro, "queue1", n).await;
        }

        // An Agent's own cap: solo (cap 1) has two Runnable items and a free Workspace, and runs one at a time. Another Agent's item is not held back behind
        // them, though it is the newest: it takes the free Workspace at once, ahead of solo's second item, which is older but capped.
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        queue(&ferro, "queue2", &["solo", "solo"]).await;
        ferro.pass().await;
        ferro.wait(LIVE, 1, 20).await;
        for _ in 0..3 {
            ferro.pass().await;
            assert_eq!(ferro.count(LIVE).await, 1, "a Workspace is free, and the second item still waits");
            assert_eq!(order(&ferro, "queue2").await, "solo1");
        }
        issue_assigned(&ferro, "queue2", "item 3", &["dev"]).await;
        ferro.pass().await;
        ferro.wait(LIVE, 2, 20).await;
        assert_eq!(order(&ferro, "queue2").await, "solo1,dev3");
        for _ in 0..2 {
            ferro.pass().await;
            assert_eq!(order(&ferro, "queue2").await, "solo1,dev3", "solo's second item waits for its first, and the pool is full besides");
        }
        std::fs::remove_file(ferro.dir.join("hold")).unwrap();
        passes_until(&mut ferro, 0, "select count(*) from runs where repo = 'ferro/queue2' and ended_at is not null", 3, 60).await;
        assert_eq!(order(&ferro, "queue2").await, "solo1,dev3,solo2");
        assert_eq!(peak(&ferro, Some("solo")).await, 1, "solo's cap");
        assert_eq!(peak(&ferro, None).await, 2, "the pool's");
        ferro.wait("select count(*) from claims", 0, 20).await;
        eprintln!("the caps took {:?}", started.elapsed());
    }

    /// The `caps` check's third section (ticket 98), on the harness: an idle Chat Run holds its Agent's own cap. `solo` (cap 1, chatable) answers a message and
    /// sits idle; an issue assigned to it is Runnable, and the evaluator drops it for solo's cap with nothing to show for it. The sweep ends solo's idle Chat Run
    /// early, as it would for a full pool, and the Task Run takes the Workspace long before the 30 s idle timeout. A message to another of solo's Conversations,
    /// while it is at that cap, is refused for the cap alone (a Workspace is free, so not the pool), which the UI shows as it reads the response body: the test
    /// calls the `conversations` router in-process, as the UI's own request reaches it, with no listener.
    #[tokio::test]
    async fn an_idle_chat_run_yields_its_agents_cap_to_a_task_run() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start(solo_agents(), held_script()).await;
        // Holds the Task Run's Pi, so that it stays the live Run once the Chat Run's Workspace goes back.
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        let cid = conversation(&ferro, "solo").await;
        let (status, body) = chat(&ferro, Method::POST, &format!("/api/conversations/{cid}/messages"), Some(json!({ "text": "$ echo idle" }))).await;
        assert_eq!(status, 202, "{body}");
        let run: i64 = serde_json::from_str::<Value>(&body).unwrap()["run"].as_i64().expect("the Chat Run's id");
        assert_eq!(ferro.count(LIVE).await, 1, "the Chat Run is the live one");
        let other = conversation(&ferro, "solo").await;
        let (status, body) = chat(&ferro, Method::POST, &format!("/api/conversations/{other}/messages"), Some(json!({ "text": "hello" }))).await;
        assert_eq!((status, body.as_str()), (429, "solo is at its limit of 1 Runs"), "refused for the cap alone: a Workspace is free");
        // Pi has answered the message and waits for the next: idle, so a sweep may end it.
        settled(&ferro, run, 1).await;
        queue(&ferro, "queue3", &["solo"]).await;
        passes_until(&mut ferro, 0, &format!("select count(*) from runs where id = {run} and state = 'succeeded'"), 1, 60).await;
        assert_eq!(ferro.count(&format!("select count(*) from runs where id = {run} and ended_at - started_at < interval '30 seconds'")).await, 1, "given up for the waiting item, well before its idle timeout");
        assert_eq!(ferro.count(&format!("select count(*) from runs where id = {run} and state = 'succeeded' and exit_reason = 'settled'")).await, 1);
        passes_until(&mut ferro, 0, "select count(*) from runs where repo = 'ferro/queue3'", 1, 60).await;
        assert_eq!(order(&ferro, "queue3").await, "solo1");
        std::fs::remove_file(ferro.dir.join("hold")).unwrap();
        ferro.wait("select count(*) from runs where repo = 'ferro/queue3' and ended_at is not null", 1, 30).await;
        assert_eq!(peak(&ferro, Some("solo")).await, 1, "the chat and the task never held the cap together");
        close_issue(&ferro, "queue3", 1).await;
        ferro.wait("select count(*) from claims", 0, 20).await;
        eprintln!("the idle Chat Run's cap took {:?}", started.elapsed());
    }

    /// The `flow` check on the harness (ticket 125): the whole delivery flow with four Agents, one per Role (boss owner, plan planner, dev implementer, rev reviewer),
    /// each Run playing `nix/boot-test/flow-pi.py`, the to-spec, to-tickets, implement and review skills' own commands. The Operator files an idea assigned to the
    /// owner; from there the Agents drive it through Gitea alone: idea #1 -> PRD #2 (plan) -> ticket #3, ticket #4 blocked by it, the PRD blocked by both (plan,
    /// assigning dev last) -> pull #5 closes #3 (dev), rev approves and the sweep merges -> #4 unblocked -> pull #6 closes #4 (dev), rev approves, merged -> the PRD Runnable again (plan
    /// closes it). Seven Runs, and nothing twice.
    #[tokio::test]
    async fn the_whole_delivery_flow_runs_through_gitea() {
        let started = std::time::Instant::now();
        let mut ferro = Ferro::start(flow_agents(), flow_script()).await;
        let agents: Vec<String> = sqlx::query_scalar("select agent from agents_state order by agent").fetch_all(&ferro.db).await.unwrap();
        assert_eq!(agents, ["boss", "dev", "plan", "rev"], "one Agent per Role, provisioned");
        // An owner creates the repo (only owners may create repos in the org), and the next pass protects it.
        as_agent(&ferro, "boss", Method::POST, "/orgs/ferro/repos", Some(json!({ "name": "app", "auto_init": true, "default_branch": "main" }))).await;
        ferro.pass().await;
        let rule = ferro.api(Method::GET, "/repos/ferro/app/branch_protections/main", None).await;
        assert_eq!(rule["required_approvals"], 1, "protected: {rule}");
        // The idea, as the Operator filed it, assigned to the owner.
        ferro.api(Method::POST, "/repos/ferro/app/issues", Some(json!({ "title": "idea", "assignees": ["boss"] }))).await;
        // A Run row says succeeded before its progress mark is recorded and its Claim released, so wait for both.
        passes_until(&mut ferro, SETTLE, "select count(*) from runs where state = 'succeeded'", 7, 600).await;
        ferro.wait("select count(*) from claims", 0, 60).await;
        for _ in 0..3 {
            ferro.pass().await; // three sweeps go by: a duplicate Run would have started by now
        }
        assert_eq!(ferro.count("select count(*) from runs").await, 7);
        assert_eq!(ferro.count("select count(*) from claims").await, 0);
        let runs: Vec<String> = sqlx::query_scalar("select agent || ':' || trigger || ':' || issue from runs order by started_at, id").fetch_all(&ferro.db).await.unwrap();
        assert_eq!(runs, ["boss:issue:1", "plan:issue:2", "dev:issue:3", "rev:review:5", "dev:issue:4", "rev:review:6", "plan:issue:2"]);

        // Everything landed in Gitea.
        for n in 1..=4 {
            let item = ferro.api(Method::GET, &format!("/repos/ferro/app/issues/{n}"), None).await;
            assert_eq!(item["state"], "closed", "issue {n}: {item}");
        }
        let pull5 = ferro.api(Method::GET, "/repos/ferro/app/pulls/5", None).await;
        let pull6 = ferro.api(Method::GET, "/repos/ferro/app/pulls/6", None).await;
        for pull in [&pull5, &pull6] {
            assert_eq!(pull["merged"], true, "{pull}");
        }
        // The Runs against Gitea's own times, in SQL: the database's clock is not the question, the rows' start is.
        let at = |v: &Value, key: &str| format!("'{}'::timestamptz", v[key].as_str().unwrap_or_default());
        let ticket3 = ferro.api(Method::GET, "/repos/ferro/app/issues/3", None).await;
        let ticket4 = ferro.api(Method::GET, "/repos/ferro/app/issues/4", None).await;
        // The second ticket's Run started only after the first pull request merged, the planner's second PRD Run only after both tickets closed.
        assert_eq!(ferro.count(&format!("select count(*) from runs where agent = 'dev' and issue = 4 and started_at > {}", at(&pull5, "merged_at"))).await, 1, "the second ticket's Run started only after the first pull request merged");
        assert_eq!(ferro.count(&format!("select count(*) from runs where agent = 'plan' and issue = 2 and started_at > greatest({}, {})", at(&ticket3, "closed_at"), at(&ticket4, "closed_at"))).await, 1, "the planner's second PRD Run started only after both tickets closed");
        // The first PRD Run came before the tickets existed, so the PRD was blocked only afterwards, and then waited: ticket 3 was created while that Run
        // was live (its start taken to the whole second, which is all Gitea's stamps have).
        assert_eq!(ferro.count(&format!("select count(*) from runs where agent = 'plan' and issue = 2 and date_trunc('second', started_at) <= {0} and ended_at >= {0}", at(&ticket3, "created_at"))).await, 1, "ticket #3 was created while the first PRD Run was live");
        // What the Agents did, as the fake Pi printed it (each Run's one bash step, its first tool result).
        assert_eq!(said_by_run(&ferro, "plan", 2).await, "planned=#3,#4");
        assert_eq!(said_by_run(&ferro, "dev", 3).await, "ticket=#3 pull=#5");
        assert_eq!(said_by_run(&ferro, "dev", 4).await, "ticket=#4 pull=#6");
        assert_eq!(said_by_run(&ferro, "boss", 1).await, "prd=#2", "to-spec's own commands: a repository created, then the PRD filed assigned to the planner alone");
        assert_eq!(said_by_run(&ferro, "rev", 5).await, "pull=#5 approved");
        assert_eq!(said_by_run(&ferro, "rev", 6).await, "pull=#6 approved");
        eprintln!("the delivery flow took {:?}", started.elapsed());
    }

    /// Tickets 114, 131 and 135: the main loop's turns, driven here one at a time and with no timer (`crate::Loop`), which is what a VM check
    /// cannot show and `/pass` only reaches through the whole process. A wake-up before provisioning has gone through sweeps nothing, since the Runs
    /// an earlier backend left are still interrupted and uncommented; the turn after a requested pass runs no second sweep, which before ticket 131 it
    /// did, as a wake-up of its own.
    #[tokio::test]
    async fn the_loop_sweeps_on_a_wake_up_only_once_provisioned_and_never_on_the_way_round() {
        let ferro = Ferro::start(agents(), task_script()).await;
        repo(&ferro, "turn").await;
        issue_assigned(&ferro, "turn", "after the first pass", &["dev"]).await;
        let runs = "select count(*) from runs where repo = 'ferro/turn' and issue = 1";
        // A loop that has not run a pass yet (a backend just started): its wake-up is the delivery a webhook makes at any moment, so provisioning
        // has to come first. The issue is startable, so a sweep here would start its Run.
        let mut l = crate::Loop::new(ferro.cfg.clone(), ferro.db.clone(), ferro.supervisor.clone(), std::time::Duration::from_secs(600), vec![]);
        l.woken().await;
        assert_eq!(ferro.count(runs).await, 0, "a wake-up before the first pass swept, and started a Run whose item's comments had not gone out");
        assert!(l.turn().await.is_some_and(|outcome| outcome.is_ok()), "the first turn is a pass, and it goes through");
        ferro.wait(&format!("{runs} and state = 'succeeded'"), 1, 30).await;

        // A requested pass (the ctl socket's `/pass`), and then the loop's next turn: nothing is due, so it runs no pass, and no sweep either. An
        // item that becomes startable after the request would have started a moment early had the turn swept, which is what the old top-of-loop
        // sweep did after every pass.
        assert!(l.pass().await.is_ok(), "a requested pass, which answers what failed");
        issue_assigned(&ferro, "turn", "after the requested pass", &["dev"]).await;
        assert!(l.turn().await.is_none(), "a turn with nothing due runs no pass");
        assert_eq!(ferro.count("select count(*) from runs where repo = 'ferro/turn' and issue = 2").await, 0, "the turn after a requested pass swept, and started this issue early");
        // The control: a wake-up after a pass does sweep, and starts it.
        l.woken().await;
        ferro.wait("select count(*) from runs where repo = 'ferro/turn' and issue = 2 and state = 'succeeded'", 1, 30).await;

        // A pass that fails says what failed, which is what `/pass` answers with a 500 (ticket 131): with the Operator's token gone, provisioning cannot run.
        let token = std::fs::read_to_string(&ferro.gitea.token_file).unwrap();
        std::fs::remove_file(&ferro.gitea.token_file).unwrap();
        let failed = l.pass().await.expect_err("a pass whose provisioning failed is not `Ok`");
        assert!(failed.why.contains("provisioning failed, retrying:"), "{}", failed.why);
        std::fs::write(&ferro.gitea.token_file, token).unwrap();

        // A wake-up sweeps after a pass whose protection failed (ticket 134): the gate is `provisioned`, which provisioning sets, not whether the pass
        // went through (`passed` before). A fresh loop, so this is its first pass: on the old gate, which such a pass never sets, the wake-up below
        // would have swept nothing (ticket 135). The Operator's token keeps every scope provisioning's first pass and the sweep need (its admin writes
        // included) but the organization write one: the org's one hook cannot be deleted, the first thing protection does.
        ferro.api(Method::POST, "/orgs/ferro/hooks", Some(json!({ "type": "gitea", "active": false, "config": { "url": "http://example.com/hook", "content_type": "json" } }))).await;
        let full = std::fs::read_to_string(&ferro.gitea.token_file).unwrap();
        std::fs::write(&ferro.gitea.token_file, op_token(&ferro, "no-organisation-write", "read:admin,write:admin,read:issue,write:issue,read:organization,read:repository,write:repository,read:user")).unwrap();
        let mut fresh = crate::Loop::new(ferro.cfg.clone(), ferro.db.clone(), ferro.supervisor.clone(), std::time::Duration::from_secs(600), vec![]);
        let failed = fresh.pass().await.expect_err("a pass whose protection failed is not `Ok`");
        assert!(!failed.provisioning && failed.why.contains("protecting repositories failed"), "{}", failed.why);
        std::fs::write(&ferro.gitea.token_file, full).unwrap();
        issue_assigned(&ferro, "turn", "after the failed protection", &["dev"]).await;
        fresh.woken().await;
        ferro.wait("select count(*) from runs where repo = 'ferro/turn' and issue = 3 and state = 'succeeded'", 1, 30).await;
    }

    /// The Agent the scenarios that need one implementer use: `dev` alone, which is enough for one assigned issue.
    fn dev() -> Value {
        json!({ "dev": { "role": "implementer", "description": "builds", "model": "anthropic/m", "runTimeout": 60 } })
    }

    /// The Agents the sweep's scenarios use: `dev` for the items, `rev` for the pool's other held Run, and `boss` for a collaborator that protection strips.
    fn agents() -> Value {
        json!({
            "dev": { "role": "implementer", "description": "builds", "model": "anthropic/m", "runTimeout": 60 },
            "rev": { "role": "reviewer", "description": "reviews", "model": "anthropic/m", "runTimeout": 60 },
            "boss": { "role": "owner", "description": "owns", "model": "anthropic/m", "runTimeout": 60 },
            // Healthy until a scenario makes it unhealthy, as the VM configs' `ghoul` was (`unhealthy_ghoul()` in the deleted sweep.py).
            "ghoul": { "role": "implementer", "description": "is made unhealthy", "model": "anthropic/m", "runTimeout": 60 },
        })
    }

    /// The Agents the review and Rework scenarios need: the implementer that opens the pull request, the owner that opens its own, and the two reviewers,
    /// `rev2` asked before `rev`. `ghoul` is the unhealthy one every review check had from the start (`unhealthy_ghoul()` in the deleted review.py and
    /// rework-cap.py): provisioning retries it on every pass, beside the flow.
    fn reviewing_agents() -> Value {
        json!({
            "boss": { "role": "owner", "description": "owns", "model": "anthropic/m", "runTimeout": 60 },
            "dev": { "role": "implementer", "description": "builds", "model": "anthropic/m", "runTimeout": 60 },
            "rev": { "role": "reviewer", "description": "reviews", "model": "other/m", "runTimeout": 60 },
            "rev2": { "role": "reviewer", "description": "reviews before rev", "model": "other/m", "runTimeout": 60 },
            "ghoul": { "role": "implementer", "description": "is made unhealthy", "model": "anthropic/m", "runTimeout": 60 },
        })
    }

    /// The Agents the caps scenarios use: `dev` for the pool's items, and `solo`, which may have one Run at a time and is chatable (ticket 98).
    fn solo_agents() -> Value {
        json!({
            "dev": { "role": "implementer", "description": "builds", "model": "anthropic/m", "runTimeout": 60 },
            "solo": { "role": "implementer", "description": "may have one Run at a time", "model": "anthropic/m", "runTimeout": 60, "maxConcurrentRuns": 1, "chat": { "enable": true } },
        })
    }

    /// The Agents the delivery flow needs, one per Role: the owner that files the PRD, the planner, the implementer, and the reviewer.
    fn flow_agents() -> Value {
        json!({
            "boss": { "role": "owner", "description": "owns", "model": "anthropic/m", "runTimeout": 120 },
            "plan": { "role": "planner", "description": "plans", "model": "anthropic/m", "runTimeout": 120 },
            "dev": { "role": "implementer", "description": "builds", "model": "anthropic/m", "runTimeout": 120 },
            "rev": { "role": "reviewer", "description": "reviews", "model": "other/m", "runTimeout": 120 },
        })
    }

    /// The delivery flow's fake Pi script (ticket 125; `nix/boot-test.nix`'s `flowScript` before it): every Run plays `flow-pi.py`, which does what its Agent
    /// (git's user.name) would at this point, with the four skills whose command blocks it runs. Python, git, curl and `gt` are on the tests' path (devenv's
    /// `packages` and the `cargo-test` check's inputs), as the VM checks had them.
    fn flow_script() -> Value {
        let files = ["nix/boot-test/flow-pi.py", "nix/skills/to-spec/SKILL.md", "nix/skills/to-tickets/SKILL.md", "nix/skills/implement/SKILL.md", "nix/skills/review/SKILL.md"];
        json!([[{ "bash": format!("python3 {}", files.iter().map(|f| repo_file(f)).collect::<Vec<_>>().join(" ")) }]])
    }

    /// A pass run `REQUESTS_SETTLE` seconds late: past a review request's quiet period (`runnable::REQUESTS_SETTLE`), so that a review starts without the
    /// test waiting out the production value (ticket 130). The tests that assert the rule itself pass 0 instead.
    const SETTLE: i64 = crate::runnable::REQUESTS_SETTLE;

    /// The fake Pi waits while the test's `hold` file exists, as the VM checks wait on `/run/hold`: this is how a Run is held live while passes go by.
    /// `$HOME/../hold` is the test's own hold, beside the Run's home (tests/fake-ferro-run.sh makes that).
    const HOLD: &str = "while [ -e $HOME/../hold ]; do sleep 0.05; done";

    /// One Run's script: the hold, then the shared Task Run steps (`nix/boot-test/task-run.sh`, the VM checks' too).
    fn task_script() -> Value {
        json!([[{ "bash": HOLD }, { "bash": format!("sh {}", task_steps()) }]])
    }

    /// The shared Task Run steps' script and the skills they work by, as the arguments of `sh`.
    fn task_steps() -> String {
        format!("{} {} {} {}", repo_file("nix/boot-test/task-run.sh"), repo_file("nix/skills/review/SKILL.md"), repo_file("nix/skills/implement/SKILL.md"), repo_file("nix/skills/resolve/SKILL.md"))
    }

    /// A Run's script that does the shared Task Run steps, then waits for the test to end it.
    fn pushing_script() -> Value {
        json!([[{ "bash": format!("sh {}", task_steps()) }, { "bash": HOLD }]])
    }

    /// A Run's script that only waits, for the Runs that must be live while passes go by.
    fn held_script() -> Value {
        json!([[{ "bash": HOLD }]])
    }

    /// A repo `ferro/<name>` of the org, initialised on `main`.
    async fn repo(ferro: &Ferro, name: &str) {
        ferro.api(Method::POST, "/orgs/ferro/repos", Some(json!({ "name": name, "auto_init": true, "default_branch": "main" }))).await;
    }

    /// Issue `title` in `repo`, as the Operator; its number.
    async fn issue(ferro: &Ferro, repo: &str, title: &str) -> i64 {
        ferro.api(Method::POST, &format!("/repos/ferro/{repo}/issues"), Some(json!({ "title": title }))).await["number"].as_i64().expect("an issue number")
    }

    /// Issue `title` in `repo`, assigned to `agents` (an issue needs one Agent to be Runnable, which matters when it is made).
    async fn issue_assigned(ferro: &Ferro, repo: &str, title: &str, agents: &[&str]) {
        let number = issue(ferro, repo, title).await;
        assign(ferro, repo, number, agents).await;
    }

    /// Assigns issue or pull request `number` of `repo` to `agents`, as the Operator (an item has one space of numbers for both).
    async fn assign(ferro: &Ferro, repo: &str, number: i64, agents: &[&str]) {
        ferro.api(Method::PATCH, &format!("/repos/ferro/{repo}/issues/{number}"), Some(json!({ "assignees": agents }))).await;
    }

    async fn close_issue(ferro: &Ferro, repo: &str, number: i64) {
        ferro.api(Method::PATCH, &format!("/repos/ferro/{repo}/issues/{number}"), Some(json!({ "state": "closed" }))).await;
    }

    async fn close_pull(ferro: &Ferro, repo: &str, number: i64) {
        ferro.api(Method::PATCH, &format!("/repos/ferro/{repo}/pulls/{number}"), Some(json!({ "state": "closed" }))).await;
    }

    /// Gitea has finished with every push to the Config Mirror (tickets 133, 134, 135): its push update is a queued handler (`services/repository/push.go`) that
    /// runs after the commit returned, and writes the branch rows, `is_empty`, the repo's size and, last, the repo's updated time, in no order the database
    /// shows. Nothing in the database shows which of those is last, and a handler queued but not yet started is in no process list, so the wait ends on the
    /// queues themselves, and the list alone is not enough (ticket 135).
    ///
    /// The list must be seen to name the handler too, which takes a push of its own: a handler that came and went between two looks would otherwise read the
    /// same as a list worded differently, and pass silently. So the mirror's row is held while a file is pushed through Gitea's contents API (the Operator is
    /// the one pusher the mirror's `**` rule allows): the handler its push queues waits on that lock, in the list, until it goes back. No other handler may be
    /// running when the lock is taken, or the list would name that earlier push's instead (ticket 135). And the probe goes on a branch of its own, since the
    /// mirror reads only `main`: the mirror leaves it alone, and it cannot be what clears `is_empty` (ticket 135).
    async fn pushes_handled(ferro: &Ferro) {
        let gitea = ferro.gitea_db().await;
        let repo = "(select id from repository where name = 'config')";
        until!(60, 20, async {
            if push_handler_running(ferro).await { Err("a `PushUpdates: ferro/config` the probe did not make is still running".to_string()) } else { Ok(()) }
        });
        let mut held = gitea.begin().await.unwrap();
        sqlx::query(&format!("select 1 from repository where id = {repo} for update")).execute(&mut *held).await.unwrap();
        // `probe` is a new branch off `main` (`new_branch`): the file lands on it, and `main` is untouched.
        ferro.api(Method::POST, "/repos/ferro/config/contents/probe.txt", Some(json!({ "content": "eA==", "message": "probe", "branch": "main", "new_branch": "probe" }))).await;
        until!(60, 20, async {
            if push_handler_running(ferro).await { Ok(()) } else { Err("Gitea's process list has not named `PushUpdates: ferro/config`: its wording may have changed".to_string()) }
        });
        held.rollback().await.unwrap();
        flush_queues(ferro).await;
        assert!(!push_handler_running(ferro).await, "Gitea flushed its queues but still lists a `PushUpdates: ferro/config`");
    }

    /// Waits for every queue of `ferro`'s Gitea to drain: Gitea's internal API answers once every item queued before the call has run, and a queue that does
    /// not drain in the minute it is given answers 408, which fails the test.
    async fn flush_queues(ferro: &Ferro) {
        let call = reqwest::Client::builder().timeout(std::time::Duration::from_secs(90)).build().unwrap()
            .post(format!("{}/api/internal/manager/flush-queues", ferro.gitea.root))
            .header("X-Gitea-Internal-Auth", format!("Bearer {INTERNAL_TOKEN}"))
            // `Timeout` is a Go `time.Duration`: nanoseconds, so 60 s.
            .json(&json!({ "Timeout": 60_000_000_000i64, "NonBlocking": false }));
        let (status, body) = send(call, "flush-queues", None).await;
        assert!(status.is_success(), "Gitea did not finish its queues: {status} {body}");
    }

    /// Whether Gitea lists a running `PushUpdates` handler for the mirror. Its manager's internal API answers JSON (`Processes`, each with a `Description`):
    /// a list that cannot be read that way fails the test, rather than reading as no handler running (tickets 133, 134).
    async fn push_handler_running(ferro: &Ferro) -> bool {
        let list = internal(ferro, "/api/internal/manager/processes?flat=true&json=true").await;
        let list: Value = serde_json::from_str(&list).unwrap_or_else(|e| panic!("Gitea's process list did not read as JSON ({e}):\n{list}"));
        let processes = list["Processes"].as_array().unwrap_or_else(|| panic!("Gitea's process list has no `Processes`:\n{list}"));
        processes.iter().any(|p| p["Description"].as_str().unwrap_or_else(|| panic!("a Gitea process with no Description:\n{p}")).starts_with("PushUpdates: ferro/config"))
    }

    /// A pull request of `repo` from `head` into `base`, opened as the Agent `dev` (with its own token, as a Run would), with one file on `head` so that there
    /// is something to merge. `body`'s `Closes #n` is what parks an issue. Its number.
    async fn pull_request(ferro: &Ferro, repo: &str, head: &str, base: &str, title: &str, body: &str) -> i64 {
        ferro.api(Method::POST, &format!("/repos/ferro/{repo}/branches"), Some(json!({ "new_branch_name": head, "old_branch_name": base }))).await;
        // The contents API takes base64: `eA==` is `x`.
        ferro.api(Method::POST, &format!("/repos/ferro/{repo}/contents/{head}.txt"), Some(json!({ "content": "eA==", "message": head, "branch": head }))).await;
        let pr = as_agent(ferro, "dev", Method::POST, &format!("/repos/ferro/{repo}/pulls"), Some(json!({ "head": head, "base": base, "title": title, "body": body }))).await;
        pr["number"].as_i64().expect("a pull request number")
    }

    /// Merges pull request `number` of `repo` as the Operator, retrying while Gitea is still working out that it can be merged (ticket 71's 405).
    async fn merge(ferro: &Ferro, repo: &str, number: i64) {
        until!(10, 100, async {
            let path = format!("/repos/ferro/{repo}/pulls/{number}/merge");
            let (status, body) = raw(ferro, Method::POST, &path, Some(json!({ "Do": "merge" }))).await;
            assert!(status.is_success() || body.contains("Please try again later"), "merging {repo}#{number}: {status} {body}");
            if status.is_success() { Ok(()) } else { Err(format!("merging {repo}#{number}: not mergeable")) }
        });
    }

    /// A pull request of `repo` from `head` (made off `base`) into `base`, opened by `who` with its own token and assigned to `assignees`, with `pr.txt` on the
    /// head (what the fake Pi's reviewer reads). Its number and head commit. The branch name is the pull request author's string, so the scenarios may name it
    /// to hurt: nothing but the pull request's number reaches a Run.
    async fn opened(ferro: &Ferro, repo: &str, who: &str, head: &str, base: &str, title: &str, body: &str, assignees: &[&str]) -> (i64, String) {
        let sha = branch_with_pr_txt(ferro, repo, who, head, base).await;
        let pr = as_agent(ferro, who, Method::POST, &format!("/repos/ferro/{repo}/pulls"), Some(json!({ "head": head, "base": base, "title": title, "body": body, "assignees": assignees }))).await;
        (pr["number"].as_i64().expect("a pull request number"), sha)
    }

    /// A branch `head` of `repo`, off `base`, with `pr.txt` (`from-the-pr`) committed on it, pushed as `who` by git with its own token, as a Run pushes. Not
    /// Gitea's contents API: that refuses a branch name beginning with `-`, which the ticket's branch to hurt does. The branch's commit.
    async fn branch_with_pr_txt(ferro: &Ferro, repo: &str, who: &str, head: &str, base: &str) -> String {
        let token: String = sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(who).fetch_one(&ferro.db).await.unwrap();
        let url = ferro.gitea.root.replacen("http://", &format!("http://{who}:{token}@"), 1) + &format!("/ferro/{repo}.git");
        let dir = ferro.dir.join(format!("pr-{repo}"));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new("git").args(["clone", "-q", &url, dir.to_str().unwrap()]).output().expect("git not on PATH");
        assert!(out.status.success(), "git clone: {}", String::from_utf8_lossy(&out.stderr));
        let in_dir = |args: &[&str]| {
            let out = std::process::Command::new("git").args(args).current_dir(&dir).env("GIT_TERMINAL_PROMPT", "0").output().expect("git not on PATH");
            assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        in_dir(&["checkout", "-q", "-b", "ticket", &format!("origin/{base}")]);
        std::fs::write(dir.join("pr.txt"), "from-the-pr\n").unwrap();
        let id = [format!("user.name={who}"), format!("user.email={who}@bots.invalid")];
        in_dir(&["-c", &id[0], "-c", &id[1], "add", "pr.txt"]);
        in_dir(&["-c", &id[0], "-c", &id[1], "commit", "-qm", "the pull request"]);
        in_dir(&["push", "-q", "origin", &format!("HEAD:refs/heads/{head}")]);
        in_dir(&["rev-parse", "HEAD"])
    }

    /// Asks `reviewers` for their review of pull request `number` in one call, in that order: Gitea adds them one at a time, and the sweep waits until the
    /// requests have been quiet (ticket 96).
    async fn request_review(ferro: &Ferro, repo: &str, number: i64, reviewers: &[&str]) {
        ferro.api(Method::POST, &format!("/repos/ferro/{repo}/pulls/{number}/requested_reviewers"), Some(json!({ "reviewers": reviewers }))).await;
    }

    /// The passes go by until Ferromancer's Merge Queue has merged pull request `number` of `repo`.
    async fn passes_until_merged(ferro: &mut Ferro, skew: i64, repo: &str, number: i64) {
        until!(60, 200, async {
            ferro.pass_at(skew).await;
            let pull = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/pulls/{number}"), None).await;
            if pull["merged"] == true { Ok(()) } else { Err(format!("{repo}#{number} is not merged: {pull}")) }
        });
    }

    /// The pull request `number` of `repo` is merged and closed.
    async fn merged(ferro: &Ferro, repo: &str, number: i64) {
        let pull = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/pulls/{number}"), None).await;
        assert_eq!((pull["merged"].as_bool(), pull["state"].as_str()), (Some(true), Some("closed")), "{pull}");
    }

    /// The passes go by, as the VM's every-2-s sweep, until `sql` (one number) counts at least `want`; panics with what it counted after `secs`.
    /// The runs are driven in the background, so the wait is here, between passes, and not in them. Each pass runs `skew` seconds late (`pass_at`):
    /// `SETTLE` where a review is to start, 0 where the real clock is the assertion (the quiet rule).
    async fn passes_until(ferro: &mut Ferro, skew: i64, sql: &str, want: i64, secs: u64) {
        until!(secs, 200, async {
            ferro.pass_at(skew).await;
            let got = ferro.count(sql).await;
            if got >= want { Ok(()) } else { Err(format!("{sql} was {got}, wanted {want}")) }
        });
    }

    /// `passes_until` for the Rework cap, whose passes must not start a review Gitea will read as before the Rework it answers (ticket 133): the pull
    /// request's head is Gitea's record of the branch's (`head_recorded`), and the whole second the newest Rework started in is behind (`runnable::rework_due`
    /// compares whole seconds, so a review stamped in the Rework's own second never makes the next Rework due). The production clock's 5 s settle made
    /// both impossible; a pass waits for them, and for nothing when they already hold.
    async fn cap_passes(ferro: &mut Ferro, name: &str, sql: &str, want: i64, secs: u64) {
        until!(secs, 200, async {
            head_recorded(ferro, name, 2, "feat").await;
            ferro.wait(&format!("select count(*) from runs where repo = 'ferro/{name}' and trigger = 'rework' and started_at > now() - interval '1 second'"), 0, 60).await;
            ferro.pass_at(SETTLE).await;
            let got = ferro.count(sql).await;
            if got >= want { Ok(()) } else { Err(format!("{sql} was {got}, wanted {want}")) }
        });
    }

    /// Gitea has finished with the push to `repo`'s pull request `number`'s head: the pull request's `head.sha` is `branch`'s commit. A push updates the branch
    /// at once and the pull request through its own queued task (`modules/repository/branch.go`'s sync, `services/repository/push.go`), so a review
    /// submitted in between is read against the head before it.
    async fn head_recorded(ferro: &Ferro, repo: &str, number: i64, branch: &str) {
        until!(60, 20, async {
            let pull = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/pulls/{number}"), None).await;
            let branch_json = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/branches/{branch}"), None).await;
            if pull["head"]["sha"].is_string() && pull["head"]["sha"] == branch_json["commit"]["id"] {
                Ok(())
            } else {
                Err(format!("Gitea has not recorded the push to {repo}'s {number}: the pull request is at {}, the branch at {}", pull["head"]["sha"], branch_json["commit"]["id"]))
            }
        });
    }

    /// `n` passes, each asserted to have skipped exactly `want` repos: the VM's journal check covered every sweep of its scenario, so this one's do too.
    async fn passes_skipping(ferro: &mut Ferro, want: &[&str], n: usize) {
        for _ in 0..n {
            let skipped = ferro.pass().await;
            assert_eq!(skipped, want, "one unreadable repo, skipped and said so; `nopr` is no failure");
        }
    }

    /// The passes go by until `path` (a Gitea listing) holds an entry whose body has `needle` in it, then `more` more: the sweep's comment is a Gitea
    /// write and not a row, so this cannot be `passes_until`. What the VM's `wait_until_succeeds` and its `sleep(N sweeps)` were, after which a repeat
    /// would be a second entry. The `more` passes come after the wait, not inside it, so none of them starts past `secs` (ticket 133).
    async fn passes_until_listed(ferro: &mut Ferro, skew: i64, path: &str, needle: &str, more: usize, secs: u64) {
        until!(secs, 200, async {
            ferro.pass_at(skew).await;
            let listed = ferro.api(Method::GET, path, None).await;
            if listed.as_array().is_some_and(|a| a.iter().any(|e| e["body"].as_str().is_some_and(|b| b.contains(needle)))) { Ok(()) } else { Err(format!("no `{needle}` on {path}: {listed}")) }
        });
        for _ in 0..more {
            ferro.pass_at(skew).await;
        }
    }

    /// The Runs of `repo`'s pull request `issue` that ended `succeeded`, oldest first, as `agent:trigger`: the series a scenario expects.
    async fn series(ferro: &Ferro, repo: &str, issue: i64) -> Vec<String> {
        sqlx::query_scalar(&format!("select agent || ':' || trigger from runs where repo = 'ferro/{repo}' and issue = {issue} and state = 'succeeded' order by started_at"))
            .fetch_all(&ferro.db).await.unwrap()
    }

    /// The id of the one Run of `repo`, once it is over.
    async fn run_id(ferro: &Ferro, repo: &str) -> i64 {
        sqlx::query_scalar(&format!("select id from runs where repo = 'ferro/{repo}'")).fetch_one(&ferro.db).await.unwrap()
    }

    /// The `nth` Run of `repo` with `trigger`, oldest first.
    async fn run_id_of(ferro: &Ferro, repo: &str, trigger: &str, nth: i64) -> i64 {
        sqlx::query_scalar(&format!("select id from runs where repo = 'ferro/{repo}' and trigger = '{trigger}' order by started_at limit 1 offset {nth}")).fetch_one(&ferro.db).await.unwrap()
    }

    /// Run `id`'s session file, as the VM checks `cat /state/ferromancer/runs/<id>.jsonl`: its prompt, and what its Pi did.
    fn session_file(ferro: &Ferro, id: i64) -> String {
        std::fs::read_to_string(ferro.dir.join(format!("runs/{id}.jsonl"))).unwrap()
    }

    /// The output of Run `id`'s Task Run step (the shared `nix/boot-test/task-run.sh`): its bash step's text, in which empty ones (the hold) do not count.
    fn step(ferro: &Ferro, id: i64) -> String {
        tool_out(ferro, id).into_iter().find(|o| !o.trim().is_empty()).expect("the Task Run step said something")
    }

    /// The lines `repo`'s issue `issue` Run (`agent`, `trigger`, the `nth` from 0) printed as its Task Run step, for `assert_contains`.
    async fn lines(ferro: &Ferro, repo: &str, issue: i64, agent: &str, trigger: &str, nth: i64) -> Vec<String> {
        let id: i64 = sqlx::query_scalar(&format!("select id from runs where agent = '{agent}' and trigger = '{trigger}' and repo = 'ferro/{repo}' and issue = {issue} order by started_at limit 1 offset {nth}"))
            .fetch_one(&ferro.db).await.unwrap();
        step(ferro, id).lines().map(String::from).collect()
    }

    /// Each `want` is one of the lines, so a skill's own command printed it.
    fn assert_contains(have: &[String], want: &[&str]) {
        for w in want {
            assert!(have.iter().any(|l| l == w), "{w} in {have:?}");
        }
    }

    /// The text each `bash` step of Run `id`'s fake Pi printed, in order (its session file's `tool_execution_end` records).
    fn tool_out(ferro: &Ferro, id: i64) -> Vec<String> {
        whole_lines(&session_file(ferro, id)).into_iter()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|e| e["type"] == "tool_execution_end")
            .filter_map(|e| Some(e["result"]["content"][0]["text"].as_str()?.to_string()))
            .collect()
    }

    /// A Gitea call as the Operator that may fail (404 for what is gone, 405 while a pull request is re-checked): its status and body.
    async fn raw(ferro: &Ferro, method: Method, path: &str, body: Option<Value>) -> (reqwest::StatusCode, String) {
        send(operator(&ferro.cfg, method, path), path, body).await
    }

    /// A Gitea call as `agent`, by the token Ferromancer stored for it, as its Run's Pi would make it; the body.
    async fn as_agent(ferro: &Ferro, agent: &str, method: Method, path: &str, body: Option<Value>) -> Value {
        let token: String = sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(agent).fetch_one(&ferro.db).await.unwrap();
        let call = reqwest::Client::new().request(method, format!("{}{path}", ferro.gitea.api)).header("Authorization", format!("token {token}"));
        let (status, text) = send(call, path, body).await;
        assert!(status.is_success(), "{path}: {status} {text}");
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    /// What `who` commented on `repo`'s issue `number`, oldest first, as the Operator (its own comments included when `who` is the Operator).
    async fn said_by(ferro: &Ferro, repo: &str, number: i64, who: &str) -> Vec<String> {
        let comments = ferro.api(Method::GET, &format!("/repos/ferro/{repo}/issues/{number}/comments"), None).await;
        comments.as_array().unwrap().iter().filter(|c| c["user"]["login"] == who).filter_map(|c| Some(c["body"].as_str()?.to_string())).collect()
    }

    /// A token of the Operator's with only `scopes`, minted by Gitea's CLI as the harness's own is (`TempGitea::cli`): what a pass run with it may do
    /// is decided by the scopes alone (tickets 134, 135).
    fn op_token(ferro: &Ferro, name: &str, scopes: &str) -> String {
        let out = ferro.gitea.cli(&["admin", "user", "generate-access-token", "--raw", "--username", "op", "--token-name", name, "--scopes", scopes]);
        assert!(out.status.success(), "gitea generate-access-token: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).expect("utf8 token").trim().to_string()
    }

    /// An Agent unhealthy from the start, as `unhealthy_ghoul()` made one in the VM checks: its Gitea email is no longer ours and its token row goes,
    /// then a restart (the VM's `systemctl restart`) so that the pass provisions every Agent again, a healthy one not being looked at by a later pass.
    /// Every pass from here retries it, beside the flow the test plays.
    async fn unhealthy_ghoul(ferro: &mut Ferro) {
        ferro.api(Method::PATCH, "/admin/users/ghoul", Some(json!({ "email": "ghoul@example.com" }))).await;
        sqlx::query("delete from agent_tokens where agent = 'ghoul'").execute(&ferro.db).await.unwrap();
        ferro.restart().await;
        assert_eq!(ferro.count("select count(*) from agents_state where agent = 'ghoul' and not healthy").await, 1, "the ghoul is unhealthy from here on");
    }

    /// Gitea stamps whole seconds, so an edit made in the second the newest progress mark was stamped in sorts with that stamp and wakes nothing
    /// (`runnable::changed_by_others`): wait for the mark's stamp to be a second behind, rather than sleep blindly.
    /// ponytail: it reads the quiet scenario's mark; another item's edit test wants its own condition.
    async fn past_the_mark(ferro: &Ferro) {
        let sql = "select count(*) from progress_marks where repo = 'ferro/quiet' and issue = 1 and edited <> '' and edited::timestamptz + interval '1 second' <= now()";
        ferro.wait(sql, 1, 5).await;
    }

    /// The Runs of `agent` on issue or pull request `number` of the flow's repo, the first one's Task Run step as it printed it: the bash step's text, trimmed.
    async fn said_by_run(ferro: &Ferro, agent: &str, number: i64) -> String {
        let id: i64 = sqlx::query_scalar(&format!("select id from runs where agent = '{agent}' and issue = {number} order by started_at limit 1")).fetch_one(&ferro.db).await.unwrap();
        tool_out(ferro, id).first().map(|o| o.trim().to_string()).unwrap_or_default()
    }

    /// The Runs live now (their rows have no end yet): what a cap is read back from.
    const LIVE: &str = "select count(*) from runs where ended_at is null";

    /// The most Runs alive at the moment one of them started, from the rows' own intervals (`agent`: only that Agent's, all of them when `None`): a peak
    /// above the cap would be a real breach.
    async fn peak(ferro: &Ferro, agent: Option<&str>) -> i64 {
        let agent = agent.unwrap_or("%");
        ferro.count(&format!(
            "select max(n) from (select (select count(*) from runs s where s.agent like '{agent}' and s.started_at <= r.started_at and (s.ended_at is null or s.ended_at > r.started_at)) n from runs r where r.agent like '{agent}') t"
        )).await
    }

    /// The Runs of `repo` as `agent||issue`, oldest first: the order they started in.
    async fn order(ferro: &Ferro, repo: &str) -> String {
        sqlx::query_scalar::<_, Option<String>>(&format!("select string_agg(agent || issue, ',' order by id) from runs where repo = 'ferro/{repo}'"))
            .fetch_one(&ferro.db).await.unwrap().unwrap_or_default()
    }

    /// A repo with one issue per entry (created in order), all assigned at once, so that one pass sees them all Runnable.
    async fn queue(ferro: &Ferro, name: &str, agents: &[&str]) {
        repo(ferro, name).await;
        for (n, agent) in agents.iter().enumerate() {
            let number = issue(ferro, name, &format!("item {}", n + 1)).await;
            assign(ferro, name, number, &[agent]).await;
        }
    }

    /// The Operator's own chat requests, through the `conversations` router in-process (`tower::ServiceExt::oneshot`, no TCP listener): what the UI's requests
    /// reach, CSRF layer and all in `main` but not here. The status and the body as the UI would read it.
    async fn chat(ferro: &Ferro, method: Method, path: &str, body: Option<Value>) -> (u16, String) {
        use tower::ServiceExt;
        let router = crate::conversations::router(ferro.db.clone(), ferro.cfg.clone(), ferro.supervisor.clone(), ferro.gitea.root.clone(), ferro.dir.join("conversations"));
        let mut request = axum::http::Request::builder().method(method.as_str()).uri(path);
        if body.is_some() {
            request = request.header("content-type", "application/json");
        }
        let body = body.map_or_else(axum::body::Body::empty, |b| axum::body::Body::from(b.to_string()));
        let response = router.oneshot(request.body(body).unwrap()).await.expect("the router answers");
        let status = response.status().as_u16();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// A new Conversation for `agent`, as the UI makes one; its id.
    async fn conversation(ferro: &Ferro, agent: &str) -> i64 {
        let (status, body) = chat(ferro, Method::POST, "/api/conversations", Some(json!({ "agent": agent }))).await;
        assert_eq!(status, 201, "{body}");
        serde_json::from_str::<Value>(&body).unwrap()["id"].as_i64().expect("a Conversation id")
    }

    /// Waits until the Chat Run `id`'s fake Pi has settled `want` messages: it says `agent_settled` in the Run's own session file once it waits for the next.
    async fn settled(ferro: &Ferro, id: i64, want: usize) {
        let file = ferro.dir.join(format!("runs/{id}.jsonl"));
        until!(30, 50, async {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let got = whole_lines(&text).iter().filter(|l| l.contains("agent_settled")).count();
            if got >= want { Ok(()) } else { Err(format!("the Chat Run {id} never settled {want} message(s): {text}")) }
        });
    }

    /// `ferro`'s `ferro/r2` issue 1 assigned to `dev`, the test's `hold` file, and one full pass: its Run id, once the fake Pi holds it.
    async fn held(ferro: &mut Ferro) -> i64 {
        repo(ferro, "r2").await;
        issue_assigned(ferro, "r2", "build it", &["dev"]).await;
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        ferro.pass().await;
        ferro.wait("select count(*) from runs where repo = 'ferro/r2' and state = 'running'", 1, 20).await;
        let id: i64 = sqlx::query_scalar("select id from runs where repo = 'ferro/r2'").fetch_one(&ferro.db).await.unwrap();
        // The supervisor writes `running` once its pipe to the helper is open, which can come before the helper's own `echo $! >`: read the pid file
        // in the wait, not after it (ticket 133).
        let pid_file = ferro.dir.join(format!("pid-{id}"));
        let pgid = until!(20, 20, async {
            match std::fs::read_to_string(&pid_file) {
                Ok(pid) if !pid.trim().is_empty() => Ok(pid),
                _ => Err(format!("the helper has not written the Run's process group down yet: {}", pid_file.display())),
            }
        });
        // The hold's own shell, not the seed script's `FAKE_PI_SCRIPT=<the test's dir>`: a seed that is still cloning matches the directory too, and the
        // caller's assertion is about the group (ticket 126).
        until!(10, 100, async {
            let out = in_group(&pgid);
            if out.contains("../hold") { Ok(()) } else { Err(format!("the hold's shell runs in the Run's process group: {out}")) }
        });
        id
    }
}

/// The whole lines of a file the backend is still appending to: a last line whose newline is not there yet is not a line yet, so nothing in it is
/// counted or parsed (prelude.py's `run_events`, and chat-questions.py's `events` for the SSE stream a `curl -m` can cut).
fn whole_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    lines.pop(); // the partial line, or the empty one a final newline leaves
    lines
}

/// The processes whose command line names the test's directory, which is a Run's own: `pgrep -f`, as the ticket says to look.
fn running(dir: &std::path::Path) -> String {
    pgrep(&["-af", dir.to_str().unwrap()])
}

/// The processes still in a Run's process group (the `pid-<id>` the helper writes): the hold's shell's command line holds `$HOME/../hold`, not the
/// test's directory, so only its group names it.
fn in_group(pgid: &str) -> String {
    pgrep(&["-ag", pgid.trim()])
}

fn pgrep(args: &[&str]) -> String {
    let out = Command::new("pgrep").args(args).output().expect("pgrep not on PATH");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Nothing of `look` is left, waited for (killing a process group takes a moment): panics with what still is, if anything.
async fn assert_gone(what: &str, look: impl Fn() -> String) {
    until!(5, 100, async {
        match look() {
            left if left.is_empty() => Ok(()),
            left => Err(format!("{what}: {left}")),
        }
    })
}
