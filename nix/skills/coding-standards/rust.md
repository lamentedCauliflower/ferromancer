# Rust

## Checks

When the repository documents no checks of its own, these are the gate. With a `devenv.nix` they belong in its `enterTest` ([devenv.md](devenv.md)).

```sh
cargo fmt --all --check
CARGO_BUILD_WARNINGS=deny cargo clippy --all-targets --all-features
cargo test --all-features                            # or `cargo nextest run` where the repository uses nextest
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps       # a library: broken doc links fail
```

- Deny warnings with `CARGO_BUILD_WARNINGS=deny` (Cargo 1.97+). It fails on any rustc or clippy warning in the workspace's own crates and leaves every compiled crate fresh.
- `RUSTFLAGS="-D warnings"` changes every crate's flags, dependencies included. Every crate then compiles again and misses the shared cache.
- **`#![deny(warnings)]`** in source is the anti-pattern: the next toolchain's new lint breaks the build for everyone. Deny named lints in `[lints]` instead.

## Project setup

- A new crate is `edition = "2024"`. A library also sets `rust-version`, a few releases behind stable, and raises it only in a minor release.
- `main.rs` stays thin: it parses arguments, sets up logging and calls into `lib.rs`, where the logic and its tests live. Several binaries go in `src/bin/`.
- A workspace keeps its crates side by side under `crates/`. It pins shared versions once, in `[workspace.dependencies]` and `[workspace.lints]`, and each member takes `foo.workspace = true` and `lints.workspace = true`.
- Lint levels live in `Cargo.toml`, never in `lib.rs` attributes. A new crate starts from the block below, plus a `clippy.toml` holding `allow-unwrap-in-tests = true`. An existing crate keeps its lint set and fixes what it reports.

  ```toml
  [lints.rust]
  unsafe_code = "deny"

  [lints.clippy]
  pedantic = { level = "warn", priority = -1 }
  dbg_macro = "warn"
  todo = "warn"
  unwrap_used = "warn"
  ```

- One lint silenced at one site is `#[expect(clippy::some_lint, reason = "...")]`. Unlike `#[allow]`, it warns once the lint stops firing, so stale exemptions surface.
- Formatting is `rustfmt` with its defaults. Add a `rustfmt.toml` only when the ticket asks.

## Crates to reach for

New code reaches for these; code already built on an alternative keeps it. Add a crate with `cargo add <crate>` (the latest release) and name only the features you use.

| Need | Crate | How |
| --- | --- | --- |
| Library errors | `thiserror` | One enum per module boundary ([Errors](#errors)) |
| Application errors | `anyhow` | `anyhow::Result` with `.context(...)` |
| Serialisation | `serde`, `serde_json`, `toml` | `#[derive(Serialize, Deserialize)]`; config structs add `#[serde(deny_unknown_fields)]` so a typo fails loudly |
| CLI | `clap`, derive API | `#[derive(Parser)]`; `main` returns `std::process::ExitCode` or `anyhow::Result<()>` |
| Async runtime | `tokio` | List its features (`rt-multi-thread`, `macros`, `net`, ...); a library never enables `full` |
| HTTP server | `axum`, `tower-http` | `tower-http` layers for tracing, timeouts and compression; state through `State<AppState>` |
| HTTP client | `reqwest` | One `Client` built once with a timeout and reused, since it pools connections; rustls is its default TLS |
| Database | `sqlx` | Compile-checked `query!` and `query_as!`; migrations in `migrations/` |
| Logging | `tracing`, `tracing-subscriber` | The subscriber is set up once in `main` with an `EnvFilter` from `RUST_LOG`; a library only emits events |
| Dates and times | `jiff` | Time-zone and DST-correct arithmetic; `std::time::Instant` for measuring elapsed time |
| CPU parallelism | `rayon` | `par_iter()` on data-parallel loops |
| Secrets in memory | `secrecy` | `SecretString`: its `Debug` redacts, and reading takes an explicit `expose_secret()` |
| Snapshot tests | `insta` | `assert_snapshot!` or `assert_json_snapshot!` for large outputs; review changes with `cargo insta review` |
| Property tests | `proptest` | `proptest!` for invariants over generated inputs (round-trips, ordering) |
| Benchmarks | `criterion` or `divan` | Under `benches/`, run with `cargo bench` |

## Dependencies

- `std` first. `LazyLock`, `OnceLock` and `std::thread::scope` already cover what `lazy_static`, `once_cell` and `crossbeam`'s scoped threads were added for.
- Before adding a crate:
  - check that nothing already in `Cargo.lock` does the job;
  - check that the crate is maintained (a release within the last year) and widely used;
  - check that its licence fits the repository's.
- Name the new dependency and why it was needed in the pull request description.
- A library declares dependencies with `default-features = false` and the features it uses, so its users choose the rest.
- `Cargo.lock` is committed, for libraries as well as binaries.
- Each job has one crate: one HTTP client, one error crate per layer, one async runtime. `cargo tree --duplicates` shows a second version of a crate pulled in.
- Where the repository has a `deny.toml`, `cargo deny check` passes before the push.

## Naming and comments

- Names are short and leave out the module (`config::Error`, not `config::ConfigError`).
- **Weasel words** (`Manager`, `Service`, `Helper`, `Util`, `Data`, `Info`) name nothing: name what the type holds or does (`Bookings`, `RetryPolicy`).
- A getter is the field's name (`fn name(&self)`), with no `get_` prefix. Predicates read as questions: `is_empty`, `has_children`.
- A quantity carries its unit in its type (`Duration`, a newtype). Use a name suffix such as `timeout_secs` only where the type cannot carry it.
- A comment says *why* the code is as it is: the constraint, the invariant, the reason a simpler version fails.
  - What changed, and why, goes in the commit message and the pull request, so a comment never narrates the edit ("now uses X", "fixed").
  - Delete code rather than comment it out; git keeps it.

## Types

- **Newtype** each domain id, unit and quantity (`struct UserId(u64)`, `struct Cents(i64)`), so the compiler keeps them apart.
- **Parse, don't validate**: a type with an invariant keeps its field private.
  - It is built only through `TryFrom`, `FromStr` or a constructor returning `Result`.
  - Code past that boundary takes the parsed type and checks nothing again.
  - Its conversion from the weaker type is `TryFrom`, never `From`.
- **Make illegal states unrepresentable**: an enum whose variants carry their own data, over a struct of `Option` fields and flags that must agree.
- An enum over a `bool` parameter (`Visibility::Public`, not `true`). `Option<T>` over a sentinel (`-1`, `""`, `u64::MAX`).
- `#[non_exhaustive]` on a public enum or struct that will grow.
- `#[derive(Debug)]` on every type. Derive `Clone`, `PartialEq`, `Eq`, `Hash` and `Default` where they mean something.
- A type holding a secret writes its own `Debug`, printing a placeholder, or wraps the secret in `secrecy`.

## Functions

- One job per function. A function longer than a screen, or one whose name needs "and", splits.
- Four or more parameters, or two of the same type side by side, become a struct of named fields. A type with several optional settings gets a builder: setters named after their fields, infallible and chainable, with `build()` validating and returning `Result`.
- Return early. `let ... else` and let chains keep the happy path unindented:

  ```rust
  let Some(user) = users.get(&id) else {
      return Err(Error::UnknownUser(id));
  };
  if let Some(limit) = user.limit && used > limit {
      return Err(Error::OverLimit { used, limit });
  }
  ```

- Work that needs no receiver is a free function. An associated function is a constructor.

## Errors

- A library returns its own error type: a `thiserror` enum per module boundary, with one variant per cause a caller can act on.
  - `#[from]` or `#[source]` keeps the cause chain.
  - Messages are lowercase with no trailing period (`"invalid port {0}"`), since they are composed into longer chains.
- An application returns `anyhow::Result` and adds `.context("reading config")` wherever the cause alone would not say what failed.
- Propagate with `?`, converting through a `From` impl. `map_err` only adds context or wraps a foreign error.
- **A panic means a bug.** Input, I/O and anything a caller can cause returns `Err`.
  - Where a panic is correct (a broken invariant, a poisoned lock), use `expect("why this cannot fail")`, never `unwrap()`.
  - Tests unwrap freely.
- **Stringly typed** errors are the anti-pattern: `Result<T, String>`, or `Box<dyn Error>` in a library's API, drops the cause and cannot be matched.
- An error is handled or returned, never both: logging it and then returning it reports it twice.

## Ownership and borrowing

- A parameter borrows the most general form: `&str`, `&[T]`, `&Path` or `impl AsRef<Path>`. It takes ownership (`String`, `Vec<T>`) only when the function keeps the value.
- **Clone to satisfy the borrow checker** is the anti-pattern: a `.clone()` added to silence a borrow error, which leaves two copies that drift apart. Restructure instead:
  - end the borrow sooner;
  - split the struct so its fields borrow independently;
  - move out of `&mut` with `std::mem::take` or `mem::replace`;
  - return `Cow<'_, str>` for a value only sometimes owned.
- A deliberate clone of a shared pointer is written `Arc::clone(&x)`, so it reads as cheap.
- Ownership is a tree. A shared, mutable graph (`Rc<RefCell<_>>` threaded everywhere) becomes indices into a `Vec`, or one owner lending `&mut` down.

## API shape

- Conversions are the std traits: `From`, `TryFrom`, `AsRef`, `FromStr`, `Display`.
- Methods follow `as_` (a cheap borrow), `to_` (a costly copy) and `into_` (consumes `self`).
- A concrete type first, a generic when callers need to vary it, and `dyn Trait` only when the choice is made at run time.
- `impl Iterator<Item = T>` as a return type when callers iterate, over collecting into a `Vec` they did not ask for.
- Visibility starts private, then `pub(crate)`. `pub` is what callers use, reachable by one path and re-exported by name rather than through a `prelude` or `pub use module::*`.
- **Deref polymorphism** is the anti-pattern: `Deref` to an inner field to inherit its methods. Share behaviour through a trait, or write the delegating methods.

## Iterators and collections

- Iterator adapters over index loops (`for i in 0..v.len()`). Use `enumerate`, `zip` and `windows` where the index was only bookkeeping.
- Fallible items collect with `collect::<Result<Vec<_>, _>>()?`, which stops at the first error.
- `unwrap_or_else` and `ok_or_else` when the fallback allocates or computes.
- `Vec::with_capacity(n)` when `n` is known.
- A `HashMap` iterates in arbitrary order. Output a user or a test sees comes from a `BTreeMap`, or is sorted first.

## Async (tokio)

- A `std::sync::Mutex` guards a short critical section and is released before any `.await`. `tokio::sync::Mutex` is for a lock that must be held across one.
- Blocking I/O and CPU-heavy work run in `tokio::task::spawn_blocking` (or `rayon`), so the runtime's threads keep serving other tasks.
- Every branch of `tokio::select!` is cancellation-safe: a branch dropped mid-way loses no data, so keep partial reads in a buffer that outlives the loop.
- Each spawned task is awaited, or held in a `JoinSet`. A detached task is a commented choice.
- Network calls carry a `tokio::time::timeout`.
- Channels are bounded, so a slow consumer pushes back.
- Futures handed to `tokio::spawn` are `Send`, so `Rc` and `RefCell` do not live across an `.await`.
- `async fn` in a trait is native. `#[async_trait]` only when the trait must be used as `dyn`.

## Concurrency

- `std::thread::scope` for threads that borrow local data, and `rayon` for data-parallel work.
- Message passing (channels) over shared state. Where state is shared, `Arc<Mutex<T>>` with the lock held for the fewest lines. Reach for `RwLock` only when reads dominate and a measurement shows contention.
- An atomic's `Ordering` other than `SeqCst` carries a comment saying why it is enough.

## Performance

- Measure before optimising: a `criterion` or `divan` benchmark in `benches/`, run with `--release`.
  - Compare before and after within one Run. Other Runs share the machine, so numbers from different Runs are not comparable.
  - Benchmarks run one at a time, and under the same flags.
- Allocation in a hot loop moves out of it: reuse one buffer with `clear()`, and pass `&mut Vec<T>` or `&mut String` in for the callee to fill.
- Immutable shared text is `Arc<str>` (or `Box<str>` when owned once) over `String`, and constants are `&'static str`.

## Security

- Secrets come from the environment or a file at run time, never from source. They stay out of logs: `#[instrument(skip(password))]`, or `skip_all` with only safe fields recorded.
- SQL takes bound parameters (`query!`, `.bind()`), never `format!`.
- A process runs as `Command::new(program).arg(value)`, never as `sh -c` over an interpolated string.
- Input from the network is untrusted: cap body sizes (axum's `DefaultBodyLimit`), set timeouts, and parse it into typed values at the edge.
- A path built from input is joined to a base directory, canonicalised, and checked to still start with that base.

## Unsafe

`unsafe` is only for work safe Rust cannot do (FFI, a measured hot path), inside a small module whose safe API upholds the invariants. Each `unsafe` block carries a `// SAFETY:` comment naming the invariant that makes it sound. The crate's `unsafe_code = "deny"` is lifted with `#[expect(unsafe_code, reason = "...")]` on that module alone.

## Logging

- `tracing` events with structured fields (`info!(user = %id, "login")`), lowercase messages and the data in fields, over `println!` and `dbg!`. Those two belong only to a CLI's own output.
- Levels:
  - `error!`: an operation failed and someone must act.
  - `warn!`: a degraded path that still succeeded.
  - `info!`: lifecycle events.
  - `debug!`: what explains a failure.
  - `trace!`: per-item detail.

## Docs

- Every `pub` item has a `///` comment whose first line is one sentence saying what it is or does.
- Sections apply where they are true: `# Errors` lists when it returns `Err`, `# Panics` when it panics, `# Safety` what an `unsafe fn`'s caller must uphold, and `# Examples` shows a call. Examples are tests, run by `cargo test`.
- `//!` at the top of `lib.rs` and of each public module says what it is for and when to use it. Link items with intra-doc links: ``[`Client`]``.

## Tests

`tdd` owns the method. In Rust:

- Unit tests sit in `#[cfg(test)] mod tests` at the foot of the file they test, with `use super::*;`. Tests through the public API go in `tests/`.
- A test's name states the behaviour (`rejects_port_zero`), and the test fails with a message that says what differs (`assert_eq!` over `assert!(a == b)`).
- `cargo test` runs tests in parallel, so each test touching a database gets its own: `#[sqlx::test]` creates a fresh, migrated database per test.
- `sqlx`'s `query!` checks against a live `DATABASE_URL`, or against `.sqlx/` written by `cargo sqlx prepare`. When queries change, regenerate `.sqlx/` and commit it with them.

## Done

Before the push, each item holds:

- [ ] The repository's checks, or this page's [Checks](#checks), are green.
- [ ] The diff has no `dbg!`, `todo!`, `unimplemented!`, debug `println!`, commented-out code, or comment narrating the edit.
- [ ] Every `unwrap()` outside tests became `?` or an `expect` with its reason.
- [ ] Each new dependency is named, with why, in the pull request description, and `Cargo.lock` is committed.
- [ ] Each new `pub` item has its doc comment and the sections that apply.
- [ ] Each `#[expect]` and `unsafe` block has its reason.
