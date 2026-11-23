//! Chat Memory (ticket 57): one Markdown file per chatable Agent, `<dir>/<agent>.md`, owned by the backend's user in a
//! directory only it can enter. `ferro-run` hands a Chat Run its content as a credential, and the `memory` tool's
//! updates reach this module over Pi's RPC (`pi::Record::memory_update`), so a pool user never touches the file.
//! The Operator's editor (ticket 58) reads and writes the same file through `GET`/`PUT /api/agents/{name}/memory`, and every
//! write records who made it in a sidecar, `<agent>.json`, so the memory can be traced to a Conversation (or to the Operator).
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Mutex, time::{SystemTime, UNIX_EPOCH}};

/// About 16 KB, in bytes of UTF-8.
pub const MAX_BYTES: usize = 16 * 1024;

/// Only one write at a time, so two Runs of the same Agent never interleave their temp file. ponytail: one lock for all Agents.
static WRITING: Mutex<()> = Mutex::new(());

/// Who last wrote the memory, and when: a small sidecar next to it, so the memory itself stays plain Markdown.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Change {
    /// Seconds since the Unix epoch, UTC; the UI formats it.
    pub at: u64,
    /// The Conversation whose Chat Run's `memory` tool wrote it; null for the Operator's editor.
    pub conversation: Option<i64>,
    /// The Operator's login; null for the tool.
    pub actor: Option<String>,
}

impl Change {
    pub fn tool(conversation: i64) -> Self {
        Change { at: now(), conversation: Some(conversation), actor: None }
    }

    pub fn operator(login: &str) -> Self {
        Change { at: now(), conversation: None, actor: Some(login.into()) }
    }
}

/// The one clock (`scheduler::sweep` reads it too): seconds since the epoch, and 0 for a clock before 1970, which no real host has.
pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The memory as saved. A file that is missing (never written, or cleared) is empty memory.
pub fn read(dir: &Path, agent: &str) -> String {
    std::fs::read_to_string(dir.join(format!("{agent}.md"))).unwrap_or_default()
}

/// The last write, if one was recorded. A file written before ticket 58 has no record; so does a half-written sidecar.
pub fn last_change(dir: &Path, agent: &str) -> Option<Change> {
    serde_json::from_slice(&std::fs::read(dir.join(format!("{agent}.json"))).ok()?).ok()
}

/// Replaces the Agent's memory with `content` (the last write wins) and records `by`. `content` is a `&str`, so it is UTF-8 already:
/// Pi's line was decoded as such before it got here. `Err` is what the Agent reads as the tool's error (and the editor's 413); the
/// file is then untouched.
pub fn replace(dir: &Path, agent: &str, content: &str, by: Change) -> Result<(), String> {
    if content.len() > MAX_BYTES {
        return Err(format!("Chat Memory is limited to {MAX_BYTES} bytes and this is {} bytes: shorten it. Nothing was saved.", content.len()));
    }
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let (file, tmp) = (dir.join(format!("{agent}.md")), dir.join(format!("{agent}.md.tmp")));
    // Renamed into place, so `ferro-run` never reads half of one.
    std::fs::write(&tmp, content).and_then(|()| std::fs::rename(&tmp, &file)).map_err(|e| format!("The memory could not be saved: {e}"))?;
    // Best effort, unlike the memory itself: a sidecar that cannot be written costs the editor its "last changed", not the note.
    let _ = std::fs::write(dir.join(format!("{agent}.json")), serde_json::to_vec(&by).unwrap_or_default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_write_wins_and_an_oversize_one_leaves_the_file_alone() {
        let dir = std::env::temp_dir().join(format!("ferro-memory-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let read = || std::fs::read_to_string(dir.join("boss.md")).unwrap();
        replace(&dir, "boss", "one", Change::tool(3)).unwrap();
        replace(&dir, "boss", "two", Change::operator("op")).unwrap();
        assert_eq!(read(), "two");
        // The cap is in bytes: exactly it fits, one more does not, and 'é' is two bytes.
        replace(&dir, "boss", &"x".repeat(MAX_BYTES), Change::tool(3)).unwrap();
        for over in ["x".repeat(MAX_BYTES + 1), "é".repeat(MAX_BYTES / 2 + 1)] {
            let e = replace(&dir, "boss", &over, Change::tool(3)).unwrap_err();
            assert!(e.contains("limited to 16384 bytes") && e.contains("Nothing was saved"), "{e}");
        }
        assert_eq!(read().len(), MAX_BYTES, "unchanged");
        replace(&dir, "boss", "", Change::tool(3)).unwrap();
        assert_eq!(read(), "", "empty clears it");
        assert!(replace(&dir.join("gone"), "boss", "x", Change::tool(3)).unwrap_err().contains("could not be saved"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_reader_and_the_record_of_who_last_wrote_it() {
        let dir = std::env::temp_dir().join(format!("ferro-memory-who-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read(&dir, "boss"), "");
        assert_eq!(last_change(&dir, "boss"), None, "no file, no record");
        let before = now();
        replace(&dir, "boss", "notes", Change::tool(7)).unwrap();
        let tool = last_change(&dir, "boss").unwrap();
        assert_eq!((tool.conversation, tool.actor.clone()), (Some(7), None));
        assert!((before..=now()).contains(&tool.at), "the time of the write");
        replace(&dir, "boss", "notes", Change::operator("op")).unwrap();
        assert_eq!(read(&dir, "boss"), "notes");
        let op = last_change(&dir, "boss").unwrap();
        assert_eq!((op.conversation, op.actor.as_deref()), (None, Some("op")));
        // A sidecar that is not ours reads as no record, not as an error.
        std::fs::write(dir.join("boss.json"), "not json").unwrap();
        assert_eq!(last_change(&dir, "boss"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
