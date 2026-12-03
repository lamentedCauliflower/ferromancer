//! Whether a Resolution's commit may merge unreviewed (ADR 0005): a single merge commit of the base into the approved head that changes nothing beyond
//! the conflicted files. It needs no Workspace: it fetches the three commits from Gitea into a scratch bare repository and lets `git` compare them.
//!
//! Gitea's own repository on disk is not read: `/state/gitea` and its repositories are 0750 `gitea:gitea` and the `ferromancer` user is not in that
//! group, so reading it would mean widening what the backend (which holds the Operator's token) can see, and tying it to Gitea's layout.
use crate::provision::Gitea;
use std::{collections::HashSet, path::{Path, PathBuf}, process::{Output, Stdio}, time::Duration};
use tokio::process::Command;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Debug, PartialEq)]
pub enum Check {
    Accepted,
    /// Why not, one line per cause, in words a Hand-back comment can quote as they are.
    Rejected(String),
}

/// A whole check gives up after this long: a hung `git fetch` must not stop the sweep (as for Gitea's own calls, ticket 131).
const LIMIT: Duration = Duration::from_secs(300);

/// Whether `new`, the pull request's head after a Resolution, may merge without review, given the `approved` head and the `base` head, all of `repo`.
/// An `Err` is a check that could not run (Gitea or git failed), never a rejection.
/// The scratch repository is under `FERRO_SCRATCH_DIR` (on the state volume in the guest: its root is tmpfs, and a repository can be large).
// ponytail: a full fetch of the repository's history per check, then deleted; a persistent bare mirror per repo if a check ever takes too long.
#[allow(dead_code)] // its callers are tickets 04 and 05
pub async fn check(g: &Gitea, repo: &str, approved: &str, base: &str, new: &str) -> Result<Check> {
    check_in(&std::env::var_os("FERRO_SCRATCH_DIR").map_or_else(std::env::temp_dir, PathBuf::from), g, repo, approved, base, new).await
}

pub(crate) async fn check_in(scratch: &Path, g: &Gitea, repo: &str, approved: &str, base: &str, new: &str) -> Result<Check> {
    // The ids go to git as arguments: only a full hex id can never be an option.
    for id in [approved, base, new] {
        if !matches!(id.len(), 40 | 64) || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("{id:?} is not a commit id").into());
        }
    }
    let dir = Scratch::make(scratch)?;
    let url = format!("{}/{repo}.git", g.base.trim_end_matches('/').trim_end_matches("/api/v1"));
    tokio::time::timeout(LIMIT, async {
        ok(output(git(&dir.0, &["init", "-q", "--bare", "."])).await?)?;
        // The token is in the environment of git and its credential helper alone (as the Runs' is, src/supervisor.rs), never in an argument or a file.
        // The empty `credential.helper` first forgets any the system's git config names.
        let mut fetch = git(&dir.0, &["fetch", "-q", "--no-tags", "--no-write-fetch-head", &url, approved, base, new]);
        fetch.env("GIT_CONFIG_COUNT", "2").env("GIT_CONFIG_KEY_0", "credential.helper").env("GIT_CONFIG_VALUE_0", "")
            .env("GIT_CONFIG_KEY_1", "credential.helper")
            .env("GIT_CONFIG_VALUE_1", "!f() { echo username=$FERRO_GIT_USER; echo password=$FERRO_GIT_TOKEN; }; f")
            .env("FERRO_GIT_USER", &g.operator).env("FERRO_GIT_TOKEN", g.token());
        ok(output(fetch).await?)?;
        judge(&dir.0, approved, base, new).await
    }).await.map_err(|_| "the check timed out")?
}

/// The check itself, in a repository that holds the three commits.
async fn judge(dir: &Path, approved: &str, base: &str, new: &str) -> Result<Check> {
    let line = String::from_utf8(ok(output(git(dir, &["rev-list", "--parents", "-n1", new])).await?)?)?;
    let parents: Vec<&str> = line.split_whitespace().skip(1).collect();
    let mut why = vec![];
    if parents.len() != 2 {
        why.push(format!("The new head is not a merge commit of the base into the approved head: it has {} parent(s). A Resolution is that one merge commit, so a commit after it or instead of it is not accepted.", parents.len()));
    } else {
        if parents[0] != approved {
            why.push(format!("The first parent of the new head is {}, not the approved head {}.", short(parents[0]), short(approved)));
        }
        if parents[1] != base {
            why.push(format!("The second parent of the new head is {}, not the base head {}.", short(parents[1]), short(base)));
        }
    }
    if !why.is_empty() {
        return Ok(Check::Rejected(lines(&why)));
    }
    // git's own merge of the two heads: its tree, and the paths it could not settle (exit 1), which a Resolution may fill with anything.
    let merged = output(git(dir, &["merge-tree", "--write-tree", "-z", "--name-only", approved, base])).await?;
    if !matches!(merged.status.code(), Some(0 | 1)) {
        return Err(format!("git merge-tree: {}", String::from_utf8_lossy(&merged.stderr)).into());
    }
    let mut parts = merged.stdout.split(|&b| b == 0);
    let tree = String::from_utf8(parts.next().unwrap_or_default().to_vec())?;
    let conflicted: HashSet<&[u8]> = parts.take_while(|p| !p.is_empty()).collect();
    // `--no-renames`: a path that moved is one removed and one added, each named.
    let diff = ok(output(git(dir, &["diff-tree", "-r", "-z", "--raw", "--no-renames", &tree, &format!("{new}^{{tree}}")])).await?)?;
    let mut entries = diff.split(|&b| b == 0);
    while let (Some(meta), Some(path)) = (entries.next(), entries.next()) {
        if conflicted.contains(path) {
            continue;
        }
        let meta = String::from_utf8_lossy(meta);
        let f: Vec<&str> = meta.trim_start_matches(':').split_whitespace().collect();
        let (path, [old, new_mode, old_id, new_id, status]) = (String::from_utf8_lossy(path), [f[0], f[1], f[2], f[3], f[4]]);
        why.push(match status {
            "A" => format!("`{path}` is added by the new head, and it did not conflict."),
            "D" => format!("`{path}` is deleted by the new head, and it did not conflict."),
            _ => {
                let mut what = vec![];
                if old_id != new_id {
                    what.push("content".to_string());
                }
                if old != new_mode {
                    what.push(format!("mode ({old} became {new_mode})"));
                }
                format!("`{path}` did not conflict, but the new head changes its {} from git's own merge.", what.join(" and "))
            }
        });
    }
    Ok(if why.is_empty() { Check::Accepted } else { Check::Rejected(lines(&why)) })
}

fn lines(why: &[String]) -> String {
    why.iter().map(|w| format!("- {w}")).collect::<Vec<_>>().join("\n")
}

fn short(id: &str) -> &str {
    &id[..id.len().min(10)]
}

/// `git` in `dir`, with no user config and no prompt, and gone with the future that awaits it.
fn git(dir: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("git");
    c.arg("-C").arg(dir).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).kill_on_drop(true);
    c
}

async fn output(mut c: Command) -> Result<Output> {
    Ok(c.output().await.map_err(|e| format!("git did not run (is it on the service's PATH?): {e}"))?)
}

fn ok(o: Output) -> Result<Vec<u8>> {
    if o.status.success() { Ok(o.stdout) } else { Err(format!("git failed: {}", String::from_utf8_lossy(&o.stderr).trim()).into()) }
}

/// A directory of its own (0700) under `parent`, removed with the value: on success, on an error and when the check is cancelled.
struct Scratch(PathBuf);

impl Scratch {
    fn make(parent: &Path) -> Result<Scratch> {
        use std::os::unix::fs::DirBuilderExt;
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        std::fs::create_dir_all(parent)?;
        let dir = parent.join(format!("ferro-resolution-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir); // what an earlier backend of the same pid left
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdb::temp_dir;
    use std::os::unix::fs::PermissionsExt;

    /// A repository of the commits the cases need: `a` is the approved head (`conflict.txt` changed, `feat-only.txt` added, off `r`), `b` the base head (`conflict.txt`
    /// changed the other way, `trunk-only.txt` added, on top of `old`, which only added `old.txt`).
    struct Fx { dir: PathBuf, a: String, b: String, old: String }

    impl Fx {
        fn new() -> Fx {
            let dir = temp_dir("ferro-resolution-fx");
            std::fs::create_dir_all(&dir).unwrap();
            let mut fx = Fx { dir, a: String::new(), b: String::new(), old: String::new() };
            for args in [&["init", "-q", "-b", "main"][..], &["config", "user.name", "t"], &["config", "user.email", "t@t.invalid"]] {
                fx.git(args);
            }
            fx.write("conflict.txt", "base\n");
            fx.write("clean.txt", "1\n2\n3\n");
            fx.write("keep.txt", "keep\n");
            fx.commit("root");
            let r = fx.git(&["rev-parse", "HEAD"]);
            fx.write("old.txt", "old\n");
            fx.commit("old");
            fx.old = fx.git(&["rev-parse", "HEAD"]);
            fx.write("conflict.txt", "trunk\n");
            fx.write("trunk-only.txt", "trunk\n");
            fx.commit("base");
            fx.b = fx.git(&["rev-parse", "HEAD"]);
            fx.git(&["checkout", "-q", "--detach", &r]);
            fx.write("conflict.txt", "feat\n");
            fx.write("feat-only.txt", "feat\n");
            fx.commit("feat");
            fx.a = fx.git(&["rev-parse", "HEAD"]);
            fx
        }

        fn git(&self, args: &[&str]) -> String {
            let o = std::process::Command::new("git").arg("-C").arg(&self.dir).args(args).output().expect("git not on PATH");
            assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        }

        fn write(&self, name: &str, content: &str) {
            std::fs::write(self.dir.join(name), content).unwrap();
        }

        fn commit(&self, message: &str) {
            self.git(&["add", "-A"]);
            self.git(&["commit", "-qm", message]);
        }

        /// What `git merge <second>` makes on `first`, as the Resolution has it after `edit`: the conflict is left unresolved by the merge, `edit` settles it
        /// (and may do more), and the commit is made. Its id.
        fn merged(&self, first: &str, second: &str, edit: impl FnOnce(&Fx)) -> String {
            self.git(&["checkout", "-q", "--detach", first]);
            // Conflicts (exit 1) are the point: only the merge's start matters.
            let _ = std::process::Command::new("git").arg("-C").arg(&self.dir).args(["merge", "-q", "--no-commit", "--no-ff", second]).output();
            edit(self);
            self.commit("resolution");
            self.git(&["rev-parse", "HEAD"])
        }

        /// The usual resolution of `a` and `b` and what `edit` does besides.
        fn resolved(&self, edit: impl FnOnce(&Fx)) -> String {
            self.merged(&self.a, &self.b, |fx| { fx.write("conflict.txt", "feat\ntrunk\n"); edit(fx) })
        }

        async fn check(&self, new: &str) -> Check {
            judge(&self.dir, &self.a, &self.b, new).await.unwrap()
        }

        async fn rejected(&self, new: &str, words: &[&str]) {
            match self.check(new).await {
                Check::Rejected(why) => for w in words { assert!(why.contains(w), "{w:?} in: {why}") },
                Check::Accepted => panic!("accepted, expected a rejection naming {words:?}"),
            }
        }
    }

    impl Drop for Fx {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[tokio::test]
    async fn a_resolution_that_keeps_both_sides_is_accepted() {
        let fx = Fx::new();
        let new = fx.resolved(|_| ());
        assert_eq!(fx.check(&new).await, Check::Accepted);
    }

    #[tokio::test]
    async fn a_resolution_that_takes_one_side_whole_is_accepted() {
        let fx = Fx::new();
        let new = fx.merged(&fx.a, &fx.b, |fx| fx.write("conflict.txt", "trunk\n"));
        assert_eq!(fx.check(&new).await, Check::Accepted);
    }

    #[tokio::test]
    async fn an_extra_edit_in_a_file_that_merged_cleanly_is_rejected() {
        let fx = Fx::new();
        let new = fx.resolved(|fx| fx.write("feat-only.txt", "feat\nsneaked in\n"));
        fx.rejected(&new, &["`feat-only.txt` did not conflict", "content"]).await;
    }

    #[tokio::test]
    async fn a_new_file_is_rejected() {
        let fx = Fx::new();
        let new = fx.resolved(|fx| fx.write("extra.txt", "new\n"));
        fx.rejected(&new, &["`extra.txt` is added"]).await;
    }

    #[tokio::test]
    async fn a_deleted_file_is_rejected() {
        let fx = Fx::new();
        let new = fx.resolved(|fx| std::fs::remove_file(fx.dir.join("keep.txt")).unwrap());
        fx.rejected(&new, &["`keep.txt` is deleted"]).await;
    }

    #[tokio::test]
    async fn a_mode_change_outside_the_conflicted_files_is_rejected() {
        let fx = Fx::new();
        let new = fx.resolved(|fx| std::fs::set_permissions(fx.dir.join("keep.txt"), std::fs::Permissions::from_mode(0o755)).unwrap());
        fx.rejected(&new, &["`keep.txt` did not conflict", "mode (100644 became 100755)"]).await;
    }

    #[tokio::test]
    async fn a_resolution_followed_by_a_second_commit_is_rejected() {
        let fx = Fx::new();
        fx.resolved(|_| ());
        fx.write("clean.txt", "1\n2\n3\n4\n");
        fx.commit("second");
        let new = fx.git(&["rev-parse", "HEAD"]);
        fx.rejected(&new, &["not a merge commit", "1 parent"]).await;
    }

    #[tokio::test]
    async fn a_merge_of_an_older_base_is_rejected() {
        let fx = Fx::new();
        let new = fx.merged(&fx.a, &fx.old, |_| ());
        fx.rejected(&new, &["second parent", &format!("not the base head {}", short(&fx.b))]).await;
    }

    #[tokio::test]
    async fn swapped_parents_are_rejected() {
        let fx = Fx::new();
        let new = fx.merged(&fx.b, &fx.a, |fx| fx.write("conflict.txt", "feat\ntrunk\n"));
        fx.rejected(&new, &["first parent", "second parent"]).await;
    }

    #[tokio::test]
    async fn a_single_parent_commit_is_rejected() {
        let fx = Fx::new();
        fx.git(&["checkout", "-q", "--detach", &fx.a]);
        fx.write("conflict.txt", "feat\ntrunk\n");
        fx.commit("not a merge");
        let new = fx.git(&["rev-parse", "HEAD"]);
        fx.rejected(&new, &["not a merge commit", "1 parent"]).await;
    }
}
