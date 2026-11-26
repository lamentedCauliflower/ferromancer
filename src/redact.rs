//! An Agent can print its own provider key into its transcript (`env`, `echo $FERRO_API_KEY`), and the UI would show it to anyone looking. The backend holds no
//! key (guest.nix): at start it is given each key's length and SHA-256 (the file `FERRO_KEY_HASHES` names, one `length hex` line per key), and every session
//! file it reads is passed through `redact` first, which replaces each run of key characters whose length and hash match a key. The scan is over the raw JSON
//! lines, where a backslash escape (`\n` and the like) ends a run, so a key on a line of its own in a tool's output is still found; inside a longer run (a key
//! glued to a path) every window of the key's length is tried.
//! ponytail: one hash per window, so a run of m characters costs about m hashes per key; fine for transcripts, revisit if a session holds megabytes of base64.
//! A key character is ASCII alphanumeric or one of `-_.+/`, so a key with others (base64 `=` padding) is not found; widen `key_char` if a provider issues such
//! keys. The hashes are read once: a key changed while the backend runs is found after its next start.

use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::sync::OnceLock;

/// What a key is replaced with. No quote or backslash, so the JSON line stays valid.
pub const REDACTED: &str = "[provider key]";

fn key_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"-_.+/".contains(&b)
}

fn keys() -> &'static [(usize, String)] {
    static KEYS: OnceLock<Vec<(usize, String)>> = OnceLock::new();
    KEYS.get_or_init(|| std::env::var("FERRO_KEY_HASHES").ok().and_then(|p| std::fs::read_to_string(p).ok()).map(|s| parse(&s)).unwrap_or_default())
}

fn parse(list: &str) -> Vec<(usize, String)> {
    list.lines().filter_map(|l| {
        let (n, h) = l.trim().split_once(' ')?;
        Some((n.parse().ok()?, h.trim().to_ascii_lowercase()))
    }).collect()
}

/// The session file's text with every configured key in it replaced by `REDACTED`.
pub fn redact(text: String) -> String {
    match redact_with(&text, keys()) {
        Cow::Borrowed(_) => text,
        Cow::Owned(t) => t,
    }
}

fn redact_with<'a>(text: &'a str, keys: &[(usize, String)]) -> Cow<'a, str> {
    if keys.is_empty() {
        return Cow::Borrowed(text);
    }
    let b = text.as_bytes();
    let mut hits = Vec::new();
    let (mut i, mut start) = (0, None::<usize>);
    while i <= b.len() {
        let c = b.get(i).copied();
        if c.is_some_and(key_char) {
            start.get_or_insert(i);
            i += 1;
            continue;
        }
        // Key characters are ASCII, so a run starts and ends on a char boundary.
        if let Some(s) = start.take() {
            let mut w = s;
            while w < i {
                match keys.iter().find(|(n, h)| w + n <= i && format!("{:x}", Sha256::digest(&text[w..w + n])) == *h) {
                    Some((n, _)) => {
                        hits.push((w, w + n));
                        w += n;
                    }
                    None => w += 1,
                }
            }
        }
        i += if c == Some(b'\\') { 2 } else { 1 }; // an escape's letter (`n` of `\n`) is no key character
    }
    if hits.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (s, e) in hits {
        out.push_str(&text[at..s]);
        out.push_str(REDACTED);
        at = e;
    }
    out.push_str(&text[at..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_replaced_wherever_it_stands_and_nothing_else() {
        let key = "sk-0123456789abcdef0123456789abcdef";
        let keys = parse(&format!("{} {:x}\n", key.len(), Sha256::digest(key)));
        let line = format!(r#"{{"result":"PI_MODEL=x\nFERRO_API_KEY={key}\n{key}\nnot-{key}","note":"sk-0123456789abcdef0123456789abcdeX ünïcode"}}"#);
        let out = redact_with(&line, &keys);
        assert!(!out.contains(key), "{out}");
        assert_eq!(out.matches(REDACTED).count(), 3, "after `=`, after `\\n`, and glued to `not-`: {out}");
        assert!(out.contains("not-[provider key]") && out.contains("abcdeX ünïcode"), "a near miss stays: {out}");
        serde_json::from_str::<serde_json::Value>(&out).unwrap();
        assert!(matches!(redact_with("no keys here", &keys), Cow::Borrowed(_)));
        assert!(matches!(redact_with(&line, &[]), Cow::Borrowed(_)));
    }
}
