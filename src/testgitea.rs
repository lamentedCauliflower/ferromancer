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

/// A throwaway Gitea, and everything the backend needs to reach it.
pub struct TempGitea {
    child: Child,
    dir: PathBuf,
    /// `http://127.0.0.1:<port>`: where Gitea answers, as its ROOT_URL says, which is what a Run clones from.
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

/// `gitea generate secret <kind>`: the whole app.ini's worth, as the service's own preStart makes them.
fn secret(kind: &str) -> String {
    let out = Command::new("gitea").args(["generate", "secret", kind]).output().expect("gitea not on PATH");
    assert!(out.status.success(), "gitea generate secret {kind}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).expect("utf8 secret").trim().to_string()
}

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
            // The guest's services.gitea.settings, where they change what the API does (nix/guest.nix); the rest is a bare, locked install.
            let ini = format!(
                "APP_NAME = {app}\nWORK_PATH = {work}\n\
                 [server]\nHTTP_ADDR = 127.0.0.1\nHTTP_PORT = {port}\nROOT_URL = {root}/\nDISABLE_SSH = true\nOFFLINE_MODE = true\n\
                 [security]\nINSTALL_LOCK = true\nSECRET_KEY = {}\nINTERNAL_TOKEN = {}\n\
                 [oauth2]\nJWT_SECRET = {}\n\
                 [database]\nDB_TYPE = postgres\nHOST = {socket}\nNAME = gitea\nUSER = postgres\nSSL_MODE = disable\n\
                 [indexer]\nISSUE_INDEXER_TYPE = db\n\
                 [service]\nREQUIRE_SIGNIN_VIEW = true\n\
                 [admin]\nDISABLE_REGULAR_ORG_CREATION = true\n\
                 [repository]\nALLOW_FORK_WITHOUT_MAXIMUM_LIMIT = false\nSCRIPT_TYPE = {}\n\
                 [git.config]\nreceive.hideRefs = refs/for/\n\
                 [log]\nMODE = file\nLEVEL = warn\nROOT_PATH = {work}/log\n",
                secret("SECRET_KEY"),
                secret("INTERNAL_TOKEN"),
                secret("JWT_SECRET"),
                bash.trim(),
                socket = pg.dir().display(),
                work = work.display(),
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
        let gitea_cli = |args: &[&str]| {
            let mut c = Command::new("gitea");
            c.arg("-c").arg(conf.to_str().unwrap()).args(args);
            env(&mut c);
            c.output().expect("gitea not on PATH")
        };
        let out = gitea_cli(&["admin", "user", "create", "--admin", "--must-change-password=false", "--username", "op", "--password", "hunter2hunter2", "--email", "op@example.com"]);
        assert!(out.status.success(), "gitea admin user create: {} {}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let out = gitea_cli(&["admin", "user", "generate-access-token", "--raw", "--username", "op", "--token-name", "ferromancer", "--scopes", "all"]);
        assert!(out.status.success(), "gitea admin user generate-access-token: {}", String::from_utf8_lossy(&out.stderr));
        let token = String::from_utf8(out.stdout).expect("utf8 token").trim().to_string();
        let mut file = std::fs::File::create(&gitea.token_file).unwrap();
        writeln!(file, "{token}").unwrap();
        let made = reqwest::Client::new().post(format!("{}/orgs", gitea.api)).basic_auth("op", Some(&token)).json(&json!({ "username": org })).send().await.unwrap();
        assert!(made.status().is_success(), "creating the org {}: {} {}", gitea.org, made.status(), made.text().await.unwrap_or_default());
        gitea
    }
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
            return if page.contains(app) { Ok(()) } else { Err(format!("another Gitea answers on {root}\n{}", tail(log))) };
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
            "rootHelper": ["bash", repo_file("tests/fake-ferro-run.sh"), dir.display().to_string()],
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

    /// The main loop's full pass once (`main::full_pass`): provisioning, the interrupted Runs' comments, protection, the sweep.
    pub async fn pass(&mut self) {
        crate::full_pass(&self.cfg, &self.db, &self.supervisor, &mut self.provisioned, &mut self.interrupted).await.expect("the full pass");
    }

    /// A restart's first pass: every Agent provisioned again, and the Config Mirror regenerated, as a new process does.
    pub async fn restart(&mut self) {
        self.provisioned = false;
        self.pass().await;
    }

    /// A Gitea API call as the Operator, the way a test sets Gitea's state up; returns the body.
    pub async fn api(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let g = provision::gitea(&self.cfg).unwrap();
        let mut call = g.as_operator(method, path);
        if let Some(body) = &body {
            call = call.json(body);
        }
        let response = call.send().await.unwrap_or_else(|e| panic!("{path}: {e}"));
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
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
        let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        loop {
            let got = self.count(sql).await;
            if got == want {
                return got;
            }
            assert!(std::time::Instant::now() < end, "{sql} was {got}, wanted {want}, after {secs} s");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::ferro_url;

    /// The `sweep` check's first scenario (nix/boot-test/sweep.py, lines 7–31) against a real Gitea, with no VM: an assigned issue an open issue
    /// blocks starts no Run over three passes; once the blocker is closed one Run starts, holds its Claim, succeeds and releases it, and two more
    /// passes start no second one. The Run clones the repo (no token in the URL), pushes `fake-work` as the Agent, and leaves the two comments
    /// Ferromancer's "Run started" and its own, nothing else.
    #[tokio::test]
    async fn a_blocked_issue_starts_nothing_then_one_run_that_holds_its_claim() {
        let started = std::time::Instant::now();
        let task_run = format!("sh {} {} {}", repo_file("nix/boot-test/task-run.sh"), repo_file("nix/skills/code-review/SKILL.md"), repo_file("nix/skills/implement/SKILL.md"));
        // `$HOME/../hold` is the test's own hold, beside the Run's home (tests/fake-ferro-run.sh makes that): the VM checks' /run/hold, per test.
        let script = json!([[{ "bash": "while [ -e $HOME/../hold ]; do sleep 0.05; done" }, { "bash": task_run }]]);
        // The Agent the Run is for; a fake Pi's models are made up, so the models file knows `anthropic/m`.
        let mut ferro = Ferro::start(json!({ "dev": { "role": "implementer", "description": "builds", "model": "anthropic/m", "runTimeout": 60 } }), script).await;
        ferro.api(Method::POST, "/orgs/ferro/repos", Some(json!({ "name": "r2", "auto_init": true, "default_branch": "main" }))).await;
        ferro.api(Method::POST, "/repos/ferro/r2/issues", Some(json!({ "title": "blocker" }))).await;
        ferro.api(Method::POST, "/repos/ferro/r2/issues", Some(json!({ "title": "build it" }))).await;
        ferro.api(Method::POST, "/repos/ferro/r2/issues/2/dependencies", Some(json!({ "owner": "ferro", "repo": "r2", "index": 1 }))).await;
        ferro.api(Method::PATCH, "/repos/ferro/r2/issues/2", Some(json!({ "assignees": ["dev"] }))).await;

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
        let session = std::fs::read_to_string(ferro.dir.join(format!("runs/{id}.jsonl"))).unwrap();
        let out: Vec<String> = session.lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|e| e["type"] == "tool_execution_end")
            .filter_map(|e| Some(e["result"]["content"][0]["text"].as_str()?.to_string()))
            .collect();
        let said = out.join("\n");
        assert!(said.contains(&format!("remote={}/ferro/r2.git", ferro.gitea.root)), "cloned, and no token in the URL: {said}");
        assert!(said.contains("branch=main"), "{said}");
        ferro.api(Method::GET, "/repos/ferro/r2/branches/fake-work", None).await; // pushed as the Agent
        // ...as the Agent: the branch's commit is the fake Pi's git identity (`dev`, from `SEED`), not Ferromancer's or the test's.
        let branch = ferro.api(Method::GET, "/repos/ferro/r2/branches/fake-work", None).await;
        for who in ["author", "committer"] {
            assert_eq!(branch["commit"][who]["name"], "dev", "pushed as the Agent: {branch}");
        }
        let token: String = sqlx::query_scalar("select token from agent_tokens where agent = 'dev'").fetch_one(&ferro.db).await.unwrap();
        assert!(!session.contains(&token), "the Agent's token is not in the session file");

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
        // Gitea records the mirror's push as a push update, which lands a moment after the commit that returned, and a loaded machine stretches that
        // moment: wait for the branch it makes, or it lands after the tampering below and repairs the half-committed state this test makes.
        for _ in 0..100 {
            let settled: i64 = sqlx::query_scalar(&format!("select count(*) from branch b join repository r on r.id = b.repo_id where b.repo_id = {repo} and not r.is_empty")).fetch_one(&gitea).await.unwrap();
            if settled > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        sqlx::query(&format!("delete from branch where repo_id = {repo}")).execute(&gitea).await.unwrap();
        sqlx::query(&format!("update repository set is_empty = true where id = {repo}")).execute(&gitea).await.unwrap();
        // The tree lists the file; the raw read 404s; Gitea still says the repo is empty.
        ferro.api(Method::GET, "/repos/ferro/config/git/trees/main?recursive=true", None).await;
        let empty = ferro.api(Method::GET, "/repos/ferro/config", None).await;
        assert_eq!(empty["empty"], true);
        let raw = provision::gitea(&ferro.cfg).unwrap().as_operator(Method::GET, "/repos/ferro/config/raw/AGENTS.md?ref=main").send().await.unwrap();
        assert_eq!(raw.status(), 404, "an empty repo's raw read");

        // On today's code the provisioning fails here, forever. A later pass converges: the push repairs Gitea's record as it commits.
        ferro.pass().await;
        let served = provision::gitea(&ferro.cfg).unwrap().as_operator(Method::GET, "/repos/ferro/config/raw/AGENTS.md?ref=main").send().await.unwrap();
        assert_eq!(served.status(), 200, "the mirror converges");
        assert_eq!(served.text().await.unwrap(), text);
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
        let task_run = format!("sh {} {} {}", repo_file("nix/boot-test/task-run.sh"), repo_file("nix/skills/code-review/SKILL.md"), repo_file("nix/skills/implement/SKILL.md"));
        let script = json!([[{ "bash": "while [ -e $HOME/../hold ]; do sleep 0.05; done" }, { "bash": task_run }]]);
        let mut ferro = Ferro::start_mirror(json!({ "dev": { "role": "implementer", "description": "builds", "model": "anthropic/m", "runTimeout": 60 } }), script, json!({ "AGENTS.md": "regenerated from Nix\n" })).await;
        // Tampered behind Ferromancer's back, and then closed to commits: every mirror pass has a file to write and is refused.
        let sha = ferro.api(Method::GET, "/repos/ferro/config/contents/AGENTS.md?ref=main", None).await["sha"].clone();
        ferro.api(Method::DELETE, "/repos/ferro/config/contents/AGENTS.md", Some(json!({ "branch": "main", "message": "gone", "sha": sha }))).await;
        ferro.api(Method::PATCH, "/repos/ferro/config", Some(json!({ "archived": true }))).await;
        ferro.api(Method::POST, "/orgs/ferro/repos", Some(json!({ "name": "r2", "auto_init": true, "default_branch": "main" }))).await;
        ferro.api(Method::POST, "/repos/ferro/r2/issues", Some(json!({ "title": "build it" }))).await;
        ferro.api(Method::PATCH, "/repos/ferro/r2/issues/1", Some(json!({ "assignees": ["dev"] }))).await;
        std::fs::write(ferro.dir.join("hold"), "").unwrap();

        let runs = "select count(*) from runs where repo = 'ferro/r2' and issue = 1";
        ferro.restart().await; // a restart, as an Operator's `systemctl restart`: must be logged, not returned, so the sweep below is reached
        ferro.wait(&format!("{runs} and state = 'running'"), 1, 20).await;
        let gone = provision::gitea(&ferro.cfg).unwrap().as_operator(Method::GET, "/repos/ferro/config/raw/AGENTS.md?ref=main").send().await.unwrap();
        assert_eq!(gone.status(), 404, "the mirror is still broken: it failed, it was not skipped");
        // Opened to commits again, the next pass's mirror recreates the file: the failure was retried at a later pass, not just logged once.
        ferro.api(Method::PATCH, "/repos/ferro/config", Some(json!({ "archived": false }))).await;
        ferro.pass().await;
        let served = provision::gitea(&ferro.cfg).unwrap().as_operator(Method::GET, "/repos/ferro/config/raw/AGENTS.md?ref=main").send().await.unwrap();
        assert_eq!(served.status(), 200, "a later pass retried the mirror");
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
            f.api(Method::POST, "/orgs/ferro/repos", Some(json!({ "name": format!("r{i}"), "auto_init": true, "default_branch": "main" }))).await;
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
    /// whatever has that process group now).
    #[tokio::test]
    async fn a_cancelled_run_ends_cancelled_and_leaves_no_processes() {
        let mut ferro = Ferro::start(dev(), json!([[{ "bash": "while [ -e $HOME/../hold ]; do sleep 0.05; done" }]])).await;
        let id = held(&mut ferro).await;
        let pid_file = ferro.dir.join(format!("pid-{id}"));
        assert!(ferro.supervisor.cancel(id), "the Run's driver took the cancel");
        ferro.wait("select count(*) from runs where repo = 'ferro/r2' and state = 'cancelled'", 1, 30).await;
        assert!(!pid_file.exists(), "the helper removed its pid file when the Run exited");
        assert_eq!(gone(&ferro.dir).await, "", "nothing of the Run is left behind");
    }

    /// What a failing or panicking test leaves (ticket 126): `Drop for Ferro` runs the helper's `stop-all`, so the Run it held leaves nothing behind
    /// (its fake Pi, the hold's shell, the helper itself) rather than holding a Workspace of the next test.
    #[tokio::test]
    async fn a_held_run_is_stopped_when_the_ferro_drops() {
        let mut ferro = Ferro::start(dev(), json!([[{ "bash": "while [ -e $HOME/../hold ]; do sleep 0.05; done" }]])).await;
        held(&mut ferro).await;
        let dir = ferro.dir.clone();
        drop(ferro);
        assert_eq!(gone(&dir).await, "", "the held Run went with the Ferro");
    }

    /// The Agents these two use: `dev` alone, which is enough for one assigned issue.
    fn dev() -> Value {
        json!({ "dev": { "role": "implementer", "description": "builds", "model": "anthropic/m", "runTimeout": 60 } })
    }

    /// `ferro`'s `ferro/r2` issue 1 assigned to `dev`, the test's `hold` file, and one full pass: its Run id, once the fake Pi holds it.
    async fn held(ferro: &mut Ferro) -> i64 {
        ferro.api(Method::POST, "/orgs/ferro/repos", Some(json!({ "name": "r2", "auto_init": true, "default_branch": "main" }))).await;
        ferro.api(Method::POST, "/repos/ferro/r2/issues", Some(json!({ "title": "build it" }))).await;
        ferro.api(Method::PATCH, "/repos/ferro/r2/issues/1", Some(json!({ "assignees": ["dev"] }))).await;
        std::fs::write(ferro.dir.join("hold"), "").unwrap();
        ferro.pass().await;
        ferro.wait("select count(*) from runs where repo = 'ferro/r2' and state = 'running'", 1, 20).await;
        let id: i64 = sqlx::query_scalar("select id from runs where repo = 'ferro/r2'").fetch_one(&ferro.db).await.unwrap();
        for _ in 0..100 {
            if running(&ferro.dir).contains("fake-pi") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert!(running(&ferro.dir).contains("fake-pi"), "the fake Pi runs in the Run's own directory: {}", running(&ferro.dir));
        assert!(ferro.dir.join(format!("pid-{id}")).exists(), "the helper wrote the Run's process group down");
        id
    }
}

/// The processes whose command line names the test's directory, which is a Run's own: `pgrep -f`, as the ticket says to look.
fn running(dir: &std::path::Path) -> String {
    let out = Command::new("pgrep").args(["-af", dir.to_str().unwrap()]).output().expect("pgrep not on PATH");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// What `pgrep` still finds naming `dir`, waited for: killing a process group takes a moment.
async fn gone(dir: &std::path::Path) -> String {
    for _ in 0..50 {
        if running(dir).is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    running(dir)
}
