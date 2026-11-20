# 77: Runs never hold the provider key

**What to build:** **Needs an Operator decision before it is built.** The spec's choice (ticket 16) gives each Run its provider key as `FERRO_API_KEY`. Pi spawns its bash tool and anything a repo's scripts or tests run with that environment. Runs have internet access, so a prompt-injected model, a malicious dependency or a hostile repo can read the key and send it out, and a model can print it into the transcript or a Gitea comment. The alternative is a small credential-injecting proxy in the guest, running as the backend or its own user, never a pool user. A Run reaches it on its own loopback via a pasta `-T` forward, as with Gitea. The bundle's `models.json` points the provider's `baseUrl` at it with a dummy `apiKey`, and the proxy adds the real key and forwards to the provider. That proxy is also the natural place for ticket 32's spend limits. Found reviewing ticket 16.

**Blocked by:** 16 (Real Pi runs with provider keys)

**Status:** done

- [x] The Operator chose to keep the env-var design (close this ticket) or to build the proxy. **Decision (2026-11-20): keep the env-var design.** The Operator accepts that tools and code a Run executes can read its provider key
- [ ] ~~If built: no process in a Run's unit has the real key in its environment, argv or readable files; the proxy is the only holder in the guest~~ Not built (Operator decision)
- [ ] ~~If built: the proxy forwards only to the Run's own provider endpoint, identifies the Run by the forwarded port or a per-Run token, and refuses other paths and hosts~~ Not built (Operator decision)
- [ ] ~~If built: the boot VM test shows the fake Pi's requests reach a stand-in provider with the real key while the Run's environment holds only the dummy~~ Not built (Operator decision)
- [ ] ~~If built: a real-provider smoke run (DeepSeek, as in ticket 16's notes) still records tokens and cost~~ Not built (Operator decision)
