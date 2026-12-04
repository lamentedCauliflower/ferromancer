# Python

New code is typed Python, checked by `mypy`, formatted and linted by `ruff`, tested by `pytest`, with `uv` owning the dependencies. At the pinned devenv that is Python 3.14 and uv 0.13 ([devenv.md](devenv.md)).

## Checks

When the repository documents no checks of its own, these are the gate. With a `devenv.nix` they belong in its `enterTest`, and the toolchain comes from `languages.python` with uv ([devenv.md](devenv.md)).

```sh
uv sync --locked
uv run ruff format --check
uv run ruff check
uv run mypy
uv run deptry src
uv run pytest
```

- Every tool is a `dev` dependency (`uv add --dev ruff mypy pytest deptry`), so `uv.lock` pins its version. Run it as `uv run <tool>`: a devenv that enables `uv.sync` and not `venv` puts no tool on `PATH`.
- `uv sync --locked` fails when `pyproject.toml` and `uv.lock` disagree. `uv run` alone updates the lock quietly.
- `ruff check`, `mypy` and `deptry` exit 1 on any finding. `ruff format --check` exits 1 on a file it would change; `ruff format` fixes it.

## Project setup

- A new project is `uv init --package <name>`: a `src/<name>/` layout, the `uv_build` backend, a `[project.scripts]` entry and a `.python-version`. Commit `uv.lock` and `.python-version`.
- `requires-python` is `">=3.14"` for an application. A library names the oldest release that [devguide.python.org/versions](https://devguide.python.org/versions/) lists as supported (3.11 in December 2026).
- `.python-version` names the Python the devenv provides (`3.14`). devenv sets `UV_PYTHON_DOWNLOADS=never`, so another version fails with "No interpreter found".
- `pyproject.toml` exists before `uv.sync` is enabled in devenv: with none, the shell fails with "No pyproject.toml found". `uv init` writes it.
- `main` stays thin: `cli.py` holds `main(argv: Sequence[str] | None = None) -> int`, which parses arguments with `argparse`, configures logging and calls into modules that hold the logic. The entry point is `sys.exit(main())`, and only it exits.
- Imports are absolute (`from pkg.mod import x`). Tests sit in `tests/` and mirror the package.
- A new project starts from this block. An existing one keeps its configuration and fixes what it reports. Formatting is `ruff format` with its defaults.

  ```toml
  [tool.ruff.lint]
  select = [
    "E4", "E7", "E9", "F",  # ruff's defaults
    "A", "ANN401", "ASYNC", "B", "BLE", "C4", "C90", "D", "DTZ", "ERA", "FBT", "G", "I", "LOG", "N",
    "PGH004", "PLR0913", "PLR0917", "PT", "PTH", "RET", "RUF", "S", "SIM", "T20", "TRY", "UP",
  ]
  ignore = ["TRY003"]

  [tool.ruff.lint.per-file-ignores]
  "tests/**" = ["D", "S101"]

  [tool.ruff.lint.pydocstyle]
  convention = "google"

  [tool.ruff.lint.pylint]
  max-positional-args = 3

  [tool.ruff.lint.mccabe]
  max-complexity = 10

  [tool.mypy]
  strict = true
  files = ["src", "tests"]
  warn_unreachable = true
  enable_error_code = ["explicit-override", "ignore-without-code", "possibly-undefined", "truthy-bool"]

  [tool.pytest]
  strict = true
  testpaths = ["tests"]
  filterwarnings = ["error"]
  asyncio_mode = "auto"
  asyncio_default_fixture_loop_scope = "function"
  ```

- One lint silenced at one site is `# noqa: BLE001  # the worker must outlive one bad job`, and one type error is `# type: ignore[arg-type]  # reason`. The code is mandatory (`PGH004`, `ignore-without-code`), and an exemption that no longer fires fails the checks (`RUF100`, mypy's `unused-ignore`), so stale ones surface.

## Libraries to reach for

New code reaches for these; code already built on an alternative keeps it. The standard library comes first ([Dependencies](#dependencies)).

| Need | Library | How |
| --- | --- | --- |
| Parsing external data | `pydantic` | `model_config = ConfigDict(extra="forbid", frozen=True)` so an unknown key fails; `Model.model_validate_json(text)` at the edge; `Field(ge=1, le=65535)` for bounds |
| Settings | `pydantic-settings` | `class Settings(BaseSettings)` with `SettingsConfigDict(env_prefix="APP_", extra="forbid", frozen=True)`; built once, in `main` |
| Secrets in memory | `pydantic.SecretStr` | Its `repr` is `**********`; reading takes an explicit `.get_secret_value()` |
| HTTP client | `httpx2` | One `Client` or `AsyncClient` built once, with an explicit `timeout=` (default 5 s per phase); `r.raise_for_status()`; the body through a model. It continues `httpx` under Pydantic, and Starlette's `TestClient` warns on `httpx` |
| HTTP server | `fastapi`, run by `uvicorn` | Request and response bodies are pydantic models with `extra="forbid"` (an unknown key answers 422); `fastapi.testclient.TestClient` in tests |
| Database | `psycopg[binary]`, `psycopg-pool` | `conn.execute("... where id = %s", (id,))`; `row_factory=class_row(Model)`; one `ConnectionPool` per process; `connect_timeout` on every connection |
| Logging | `logging` (standard library) | `log = logging.getLogger(__name__)` per module; `logging.basicConfig(level=os.environ.get("LOG_LEVEL", "INFO"))` once in `main`; a library only emits records |
| Dates and times | `datetime`, `zoneinfo` (standard library) | `datetime.now(UTC)`; `ZoneInfo("Europe/London")` arithmetic keeps the wall-clock time across DST; `time.monotonic()` measures elapsed time |
| CLI | `argparse` (standard library) | `parse_args(argv)`; an unknown flag exits 2 |
| Environment files | `uv run --env-file .env` | `.env` is in `.gitignore`; the process reads `os.environ` once, through `Settings` |
| Tests | `pytest`, `pytest-asyncio` | [Tests](#tests) |
| Property tests | `hypothesis` | `@given(st.integers())` for invariants (round-trips, ordering) |
| Snapshot tests | `syrupy` | `assert value == snapshot`; `pytest --snapshot-update` writes `tests/__snapshots__/`, which is committed and reviewed like code |
| Faked time | `time-machine` | `@time_machine.travel(dt.datetime(2026, 1, 1, tzinfo=dt.UTC), tick=False)` |
| Unused dependencies | `deptry` | `deptry src` reports unused (DEP002), missing (DEP001) and transitive (DEP003) dependencies; one used only as a command (`uvicorn`) goes in `[tool.deptry.per_rule_ignores]` as `DEP002 = ["uvicorn"]` |

## Dependencies

- The standard library first. These already cover what the packages beside them were added for:
  - `pathlib` for `os.path`;
  - `tomllib` for `toml` and `tomli`;
  - `zoneinfo` for `pytz`;
  - `argparse` for `click` and `typer` in a small CLI;
  - `uv run --env-file` for `python-dotenv`;
  - `secrets` and `uuid.uuid4()` for tokens and ids from `random`;
  - `enum.StrEnum` for string constants, `dataclasses` for a hand-written `__init__`, `functools.cache` for memoising packages;
  - `ruff` for `black`, `isort`, `flake8` and `pyupgrade`; `uv` for `pip`, `poetry`, `pipenv` and `requirements.txt`.
- Before adding a package:
  - check that nothing already in `uv.lock` does the job (`uv tree`, and `uv tree --invert --package <name>` for what needs it);
  - check that it is maintained and widely used: `curl -s https://pypi.org/pypi/<name>/json | jq -r '.info.license_expression, .urls[0].upload_time'` prints the licence and the date of the latest release, which should fall within the last year;
  - check that its licence fits the repository's, and read its `requires_dist` (`jq .info.requires_dist`): each one is more code you run.
- Name the new dependency and why it was needed in the pull request description.
- `uv add <name>` records a runtime dependency in `[project].dependencies`, and `uv add --dev <name>` what builds, checks and tests, in the `dev` group. `uv pip install` writes to neither file, and the next `uv sync` uninstalls the package.
- `uv.lock` is committed, and `uv sync --locked` installs from it.
- `exclude-newer = "7 days"` under `[tool.uv]` makes uv skip versions uploaded in the last seven days, which gives the index time to pull a compromised release. It goes in before the first `uv add`: a `>=` bound already recorded for a newer release makes resolution fail.
- Before the push, `uv audit --locked --no-dev --preview-features audit-command` passes (it is experimental in uv 0.13 and exits 1 on a finding). A finding in a dependency the change added is fixed or named in the pull request.
- Each job has one package: one HTTP client, one validator, one logger.

## Naming and comments

- Names follow PEP 8, which the `N` rules enforce. An exception's name ends in `Error`.
- Names are short and leave out the module (`config.load`, not `config.load_config`).
- **Weasel words** (`Manager`, `Service`, `Helper`, `Util`, `Data`, `Info`) name nothing: name what the value holds or does (`Bookings`, `RetryPolicy`).
- A getter is a property named for the value (`user.name`), with no `get_` prefix. Predicates read as questions: `is_empty`, `has_children`.
- A quantity carries its unit in its type (`timedelta`, a `NewType`), and in its name (`timeout_s`, `ttl_seconds`) where a bare number cannot.
- A comment says *why* the code is as it is: the constraint, the invariant, the reason a simpler version fails.
  - What changed, and why, goes in the commit message and the pull request, so a comment never narrates the edit ("now uses X", "fixed").
  - Delete code rather than comment it out (`ERA001`); git keeps it.
- Every public module, class and function has a docstring whose first line is one sentence ending in a period. Its `Args:`, `Returns:` and `Raises:` sections (Google style) say what the signature cannot, and hold no types. Tests need none.

## Type hints and the type checker

- `mypy` runs in `strict` mode over `src` and `tests`, so every function is annotated.
- The syntax is the interpreter's own: `list[int]`, `X | None`, `type Alias = ...`, `def first[T](xs: Sequence[T]) -> T`. `UP` rewrites `typing.List` and `Optional`. 3.14 evaluates annotations lazily, so a forward reference needs no quotes and no `from __future__ import annotations`. `type` statements and `def f[T]` need 3.12, so a library whose `requires-python` is lower keeps `TypeVar`.
- **Parse, don't validate**: data from outside (`json.loads`, a response body, `os.environ`, a request body, a database row) becomes a typed value once, through a model, at the edge. Code past that edge takes the parsed type and checks nothing again.
  - `json.loads` returns `Any`, which `mypy` lets flow into any annotation.
  - **`cast` on external data** (`cast(Config, json.loads(text))`) is the anti-pattern: `mypy` stays silent, and nothing checked the shape. Its replacement is `Config.model_validate_json(text)`.
- **`Any`** spreads without a trace, and `ANN401` rejects it in a signature. Annotate `object` and narrow it with `isinstance`, `match` or a model.
- **NewType** each domain id and quantity, so `mypy` keeps them apart. The value is made only by the function that checks it:

  ```python
  UserId = NewType("UserId", str)


  def parse_user_id(raw: str) -> UserId:
      """Return raw as a UserId."""
      if not re.fullmatch(r"u_[a-z0-9]{8}", raw):
          raise ValueError(f"invalid user id {raw!r}")
      return UserId(raw)
  ```

- **Make illegal states unrepresentable**: a union of frozen dataclasses, each variant carrying its own fields, over one class of optional fields and flags that must agree. A `match` over it ends in `case _: assert_never(d)`, so a new variant fails `mypy` at every `match` that misses it.

  ```python
  @dataclass(frozen=True, slots=True, kw_only=True)
  class Pending: ...


  @dataclass(frozen=True, slots=True, kw_only=True)
  class Sent:
      at: float


  @dataclass(frozen=True, slots=True, kw_only=True)
  class Failed:
      reason: str


  type Delivery = Pending | Sent | Failed


  def describe(d: Delivery) -> str:
      """Describe d."""
      match d:
          case Pending():
              return "pending"
          case Sent(at=at):
              return f"sent at {at}"
          case Failed(reason=reason):
              return f"failed: {reason}"
          case _:
              assert_never(d)
  ```

- A `StrEnum` (`Visibility.PUBLIC`) over a `bool` parameter, which `FBT` rejects as a positional. `T | None` over a sentinel (`-1`, `""`).
- At most three positional parameters (`PLR0917`); the rest follow a `*`. More than five parameters in all (`PLR0913`, ruff's default) become one frozen dataclass or model. A function over complexity 10 (`C901`) splits.
- **Mutable default argument** (`def f(xs=[])`, `B006`): default to `None` and build the value inside. A dataclass field is `field(default_factory=list)`, which `dataclass` demands.
- A parameter that is only read is a `Sequence[T]`, `Mapping[K, V]` or `Iterable[T]` from `collections.abc`. Paths are `pathlib.Path` (`PTH`).
- `@override` marks every method that overrides one, and `mypy` fails one that does not (`explicit-override`).

## Errors

- A library raises its own errors: one base `class PkgError(Exception)` per package and a subclass per cause a caller can act on. Never `BaseException`. `raise NewError("invalid port 0") from exc` keeps the chain (`B904`), and messages are lowercase with no trailing period, since they are composed into longer chains.
- A `try` holds the one call that raises. The code that follows it goes in `else` (`TRY300`), and the `except` names the narrowest type.
- **Swallowed errors** (`except:`, `except Exception: pass`; `E722`, `BLE001`, `S110`) hide the failure. Handle it, or re-raise it. A deliberate ignore is `with contextlib.suppress(FileNotFoundError):`.
- An error is handled or raised, never both: `log.exception("...")` where it is handled (`TRY400`), without the exception repeated in the message (`TRY401`). Logging it and then re-raising it reports it twice.
- **`assert` as validation**: `python -O` strips it. `S101` fails an `assert` in `src`, which raises instead. Tests assert freely.
- A lookup that may find nothing returns `T | None`. A failure raises; it never comes back as a code or a tuple.
- An uncaught exception ends the process with a traceback and exit code 1. Keep that, and let only `main` return another code.
- A resource closes in a `with` block (`SIM115`).

## Async (asyncio)

- **Fire-and-forget `asyncio.create_task(coro())`** (`RUF006`): the loop keeps only a weak reference, so the task can be collected mid-run. Run the tasks under `async with asyncio.TaskGroup() as tg: tg.create_task(...)`. A task that must outlive its scope sits in a set, removed by `task.add_done_callback(tasks.discard)`.
- **`asyncio.gather`** leaves its siblings running after one fails. A `TaskGroup` cancels them and raises an `ExceptionGroup`, which `except* ValueError as eg:` handles.
- Every network or I/O call has a deadline: `async with asyncio.timeout(5):` raises `TimeoutError` outside the block. The caller sets it; an async function with its own `timeout` parameter fails `ASYNC109`. `httpx2` takes `timeout=`.
- Blocking calls stay out of a coroutine (`ASYNC210`, `ASYNC221`, `ASYNC230`, `ASYNC251`): `await asyncio.to_thread(fn, ...)` for blocking I/O, `asyncio.create_subprocess_exec` for a process, a `ProcessPoolExecutor` through `loop.run_in_executor` for CPU-heavy work, `asyncio.sleep` for a pause.
- `asyncio.CancelledError` is a `BaseException`, so `except Exception` lets cancellation through. `except BaseException` and a bare `except:` swallow it. Clean up in `finally`, and re-raise a `CancelledError` that was caught.
- Fan-out over a collection of unknown size runs under an `asyncio.Semaphore(n)` inside the `TaskGroup`. Queues are `asyncio.Queue(maxsize=n)`, so a slow consumer pushes back.
- `asyncio.run(main())` is called once, in the entry point.

## Security

- Secrets come from the environment or a file at run time, never from source (`S105`, `S106`, `S107`). A secret field is a `SecretStr`, and nothing logs it.
- SQL takes bound parameters (`conn.execute("... %s", (v,))`), never an f-string or `%` (`S608`). An identifier cannot be a parameter: `psycopg.sql.Identifier` composes it.
- A process runs as `subprocess.run([program, arg], check=True, timeout=30)`: each list item reaches the program as one argument, and `a; rm -rf x` stays an argument. `shell=True` (`S602`) and an interpolated string never.
- Input is never executed or unpickled: `pickle`, `marshal`, `yaml.load`, `eval` and `exec` (`S301`, `S506`, `S307`) give way to `json`, `yaml.safe_load`, `ast.literal_eval` and a model. `verify=False` (`S501`) never turns TLS checking off.
- Input from the network is untrusted: parse it with a model with `extra="forbid"` at the edge, and set timeouts. FastAPI and uvicorn cap no request body (a 20 MB JSON body answered 200), so the server in front of them does.
- A path built from input is resolved against a base and checked to stay under it. `resolve()` follows symlinks and removes `..`, and `is_relative_to` compares whole components, so `/srv/files-evil` is outside `/srv/files`. `str.startswith` accepts it.

  ```python
  root = base.resolve()
  target = (root / user_path).resolve()
  if not target.is_relative_to(root):
      raise ValueError(f"path escapes {root}")
  ```

- Tokens come from `secrets.token_urlsafe(32)`, never `random` (`S311`). Secrets are compared with `hmac.compare_digest` over `bytes`: it raises `TypeError` on a non-ASCII `str`. A password is stored as `hashlib.scrypt(pw, salt=os.urandom(16), n=2**17, r=8, p=1, maxmem=2**28)`, OWASP's minimum; without `maxmem` the call fails with "memory limit exceeded".

## Tests

`tdd` owns the method. In Python:

- Tests use `pytest`, configured by the block above. `strict = true` fails an unregistered marker, a duplicate parametrize id and an unexpected pass of an `xfail`. `filterwarnings = ["error"]` fails on any warning, which is why `asyncio_default_fixture_loop_scope` is set: `pytest-asyncio` 1.5 warns when it is unset.
- A test's name states the behaviour (`test_rejects_port_zero`). A comparison is a plain `assert`, which `pytest` rewrites into a diff, and a rejection is `with pytest.raises(ValueError, match="invalid port"):`. Parametrized cases carry `ids=`. A `unittest.TestCase` is not written (`PT`).
- State is a fixture: `tmp_path` for files, `monkeypatch.setenv` for the environment, `caplog` for log records. A test that touches Postgres takes a connection from a fixture in `conftest.py` that yields it and rolls back, so tests leave no rows.

  ```python
  @pytest.fixture
  def conn() -> Iterator[psycopg.Connection]:
      with psycopg.connect(os.environ["DATABASE_URL"]) as c:
          yield c
          c.rollback()
  ```

- An async test is an `async def test_...`, which `asyncio_mode = "auto"` runs. Time is faked with `time-machine`, never slept.
- A large output is `assert result == snapshot`. An invariant over generated inputs is a `hypothesis` property.

## Done

Before the push, each item holds:

- [ ] The repository's checks, or this page's [Checks](#checks), are green.
- [ ] The diff has no `print`, `breakpoint()`, commented-out code, `Any`, `cast` or comment narrating the edit.
- [ ] Each `# noqa` and `# type: ignore` has its code and its reason.
- [ ] Data from outside enters through a model, each I/O call has a deadline, and each task is in a `TaskGroup` or held.
- [ ] Each new dependency is named, with why, in the pull request description, and `uv.lock` is committed.
- [ ] Each new public item has its docstring.
