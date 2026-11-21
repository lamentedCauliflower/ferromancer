//! Gitea's system webhook (ticket 31, ADR 0004): only a wake-up for the sweep, which stays the truth. Gitea sends no `Origin` (so
//! `auth::csrf` is not layered here) and no session; a delivery is authenticated by its HMAC (`X-Gitea-Signature`, hex HMAC-SHA256 of the body)
//! under the secret bootstrap shares in a file. nginx does not proxy the path, so only the guest itself reaches it.
use crate::{provision::{self, Config}, runnable::REQUESTS_SETTLE};
use axum::{body::Bytes, extract::State, http::{HeaderMap, StatusCode}, routing::post, Router};
use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::Sha256;
use std::{sync::Arc, time::Duration};
use tokio::sync::Notify;

pub const PATH: &str = "/api/hooks/gitea";

#[derive(Clone)]
struct Hook { secret_file: String, wake: Arc<Notify>, cfg: Arc<Config> }

/// Read on every delivery, like the admin token: bootstrap may replace it while we run.
pub fn router(secret_file: String, wake: Arc<Notify>, cfg: Arc<Config>) -> Router {
    Router::new().route(PATH, post(deliver)).with_state(Hook { secret_file, wake, cfg })
}

/// Whether `signature` (hex) is the HMAC-SHA256 of `body` under `secret`; compared in constant time. An empty secret verifies nothing.
fn signed(secret: &[u8], body: &[u8], signature: &str) -> bool {
    let hex = |i| signature.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok());
    let Some(sig) = (0..signature.len()).step_by(2).map(hex).collect::<Option<Vec<u8>>>() else { return false };
    !secret.is_empty() && Hmac::<Sha256>::new_from_slice(secret).is_ok_and(|mut m| { m.update(body); m.verify_slice(&sig).is_ok() })
}

/// A valid delivery wakes the sweep (`Notify` keeps at most one wake-up pending, so a burst costs one extra sweep). A new repository is protected at once,
/// closing the window in which its creator holds the repo admin Gitea gives creators. A review request wakes it again once the request has stood quiet
/// (ticket 96): the sweep starts no review before that, and the next periodic sweep may be a minute away.
async fn deliver(State(h): State<Hook>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let secret = std::fs::read(&h.secret_file).unwrap_or_default();
    let header = |n: &str| headers.get(n).and_then(|v| v.to_str().ok()).unwrap_or_default();
    if !signed(secret.trim_ascii_end(), &body, header("x-gitea-signature")) {
        return StatusCode::UNAUTHORIZED;
    }
    let payload: Value = serde_json::from_slice(&body).unwrap_or_default();
    match header("x-gitea-event-type") {
        "repository" if payload["action"] == "created" => {
            if let Some(repo) = payload["repository"]["full_name"].as_str().filter(|r| r.starts_with(&format!("{}/", h.cfg.org))) {
                let (cfg, repo) = (h.cfg.clone(), repo.to_string());
                tokio::spawn(async move {
                    if let Err(e) = provision::protect_one(&cfg, &repo).await {
                        eprintln!("protecting new {repo} failed, the sweep will retry: {e}");
                    }
                });
            }
        }
        "pull_request_review_request" => {
            let wake = h.wake.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(REQUESTS_SETTLE as u64 + 1)).await;
                wake.notify_one();
            });
        }
        _ => {}
    }
    h.wake.notify_one();
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_secrets_hmac_of_the_body_verifies() {
        // RFC 4231 test case 2.
        let (key, body, sig) = (b"Jefe", b"what do ya want for nothing?", "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        assert!(signed(key, body, sig));
        assert!(signed(key, body, &sig.to_uppercase()));
        assert!(!signed(key, b"what do ya want for nothing", sig)); // another body
        assert!(!signed(b"Jef", body, sig)); // another secret
        assert!(!signed(key, body, "")); // missing
        assert!(!signed(key, body, &sig[..62])); // short
        assert!(!signed(key, body, &sig.replace('5', "g"))); // not hex
        let mut empty = Hmac::<Sha256>::new_from_slice(b"").unwrap();
        empty.update(body);
        let empty_sig: String = empty.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert!(!signed(b"", body, &empty_sig)); // a missing secret file must not make a forgery valid
    }
}
