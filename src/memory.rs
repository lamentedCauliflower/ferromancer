//! Chat Memory (ticket 57): one Markdown file per chatable Agent, `<dir>/<agent>.md`, owned by the backend's user in a
//! directory only it can enter. `ferro-run` hands a Chat Run its content as a credential, and the `memory` tool's
//! updates reach this module over Pi's RPC (`pi::Record::memory_update`), so a pool user never touches the file.
use std::{path::Path, sync::Mutex};

/// About 16 KB, in bytes of UTF-8.
pub const MAX_BYTES: usize = 16 * 1024;

/// Only one write at a time, so two Runs of the same Agent never interleave their temp file. ponytail: one lock for all Agents.
static WRITING: Mutex<()> = Mutex::new(());

/// Replaces the Agent's memory with `content` (the last write wins). `content` is a `&str`, so it is UTF-8 already: Pi's
/// line was decoded as such before it got here. `Err` is what the Agent reads as the tool's error; the file is then untouched.
pub fn replace(dir: &Path, agent: &str, content: &str) -> Result<(), String> {
    if content.len() > MAX_BYTES {
        return Err(format!("Chat Memory is limited to {MAX_BYTES} bytes and this is {} bytes: shorten it. Nothing was saved.", content.len()));
    }
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let (file, tmp) = (dir.join(format!("{agent}.md")), dir.join(format!("{agent}.md.tmp")));
    // Renamed into place, so `ferro-run` never reads half of one.
    std::fs::write(&tmp, content).and_then(|()| std::fs::rename(&tmp, &file)).map_err(|e| format!("The memory could not be saved: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_write_wins_and_an_oversize_one_leaves_the_file_alone() {
        let dir = std::env::temp_dir().join(format!("ferro-memory-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let read = || std::fs::read_to_string(dir.join("boss.md")).unwrap();
        replace(&dir, "boss", "one").unwrap();
        replace(&dir, "boss", "two").unwrap();
        assert_eq!(read(), "two");
        // The cap is in bytes: exactly it fits, one more does not, and 'é' is two bytes.
        replace(&dir, "boss", &"x".repeat(MAX_BYTES)).unwrap();
        for over in ["x".repeat(MAX_BYTES + 1), "é".repeat(MAX_BYTES / 2 + 1)] {
            let e = replace(&dir, "boss", &over).unwrap_err();
            assert!(e.contains("limited to 16384 bytes") && e.contains("Nothing was saved"), "{e}");
        }
        assert_eq!(read().len(), MAX_BYTES, "unchanged");
        replace(&dir, "boss", "").unwrap();
        assert_eq!(read(), "", "empty clears it");
        assert!(replace(&dir.join("gone"), "boss", "x").unwrap_err().contains("could not be saved"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
