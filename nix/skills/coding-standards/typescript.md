# TypeScript and JavaScript

New code is TypeScript that Node runs as it is (type stripping), checked by `tsc`. At the pinned devenv that is Node 24, npm 11 and TypeScript 7, whose `tsc` is the native compiler. A repository of `.js` files keeps them ([JavaScript](#javascript)).

## Checks

When the repository documents no checks of its own, these are the gate. With a `devenv.nix` they belong in its `enterTest`, and the toolchain comes from `languages.javascript`, `languages.typescript` and `pkgs.biome` in `packages` ([devenv.md](devenv.md)).

```sh
npm ci
tsc --noEmit
biome ci --error-on-warnings .
node --test
```

- The lockfile names the package manager (`package-lock.json` npm, `pnpm-lock.yaml` pnpm, `bun.lock` bun, `yarn.lock` yarn). Run only that manager: another one's install writes a second lockfile. This page writes `npm`.
- `tsc --noEmit` is the type check. Node strips types without checking them, so a file that runs has proved nothing about its types.
- Biome's recommended rules mostly warn, and `biome ci` exits 0 on warnings. `--error-on-warnings` makes them fail.
- `typescript-eslint` supports TypeScript `>=4.8.4 <6.1.0`, so it cannot load the `tsc` 7 that devenv provides: Biome is the linter. A repository already on ESLint keeps it.
- A `typescript` devDependency shadows devenv's `tsc`, since the project's `node_modules/.bin` comes first on `PATH`. Keep one; `tsc --version` shows which runs.

## Project setup

- `package.json` holds `"type": "module"` and `"engines": { "node": ">=24" }`; an application adds `"private": true`. `.gitignore` lists `node_modules` and `dist`.
- A new project starts from this `tsconfig.json`. An existing one keeps its options and fixes what they report.

  ```json
  {
    "compilerOptions": {
      "module": "nodenext",
      "target": "esnext",
      "lib": ["esnext"],
      "types": ["node"],
      "noEmit": true,
      "strict": true,
      "noUncheckedIndexedAccess": true,
      "exactOptionalPropertyTypes": true,
      "noImplicitOverride": true,
      "noFallthroughCasesInSwitch": true,
      "noPropertyAccessFromIndexSignature": true,
      "noUnusedLocals": true,
      "noUnusedParameters": true,
      "verbatimModuleSyntax": true,
      "isolatedModules": true,
      "erasableSyntaxOnly": true,
      "allowImportingTsExtensions": true,
      "noUncheckedSideEffectImports": true,
      "skipLibCheck": true
    },
    "include": ["src"]
  }
  ```

- `erasableSyntaxOnly`, `verbatimModuleSyntax` and `allowImportingTsExtensions` are what let `node src/main.ts` run the code that `tsc` checked:
  - Relative imports carry the extension: `import { parsePort } from "./port.ts"`. Node fails on `"./port"` with `ERR_MODULE_NOT_FOUND`.
  - A type is imported with `import type` (or `import { fn, type Opts }`). Node keeps a plain import of a type, and the run fails with "does not provide an export named".
  - **`enum`**, `namespace` with values and constructor parameter properties are rejected, because Node cannot strip them. A set of named values is an `as const` object with a union type of the same name; a parameter property is a field assigned in the constructor.

    ```ts
    export const Role = { Owner: "owner", Planner: "planner" } as const;
    export type Role = (typeof Role)[keyof typeof Role];
    ```

- `types` is `["node"]` because TypeScript 7 includes no `@types/*` package on its own: without it `process` and `node:test` are unknown names.
- `src/main.ts` stays thin: it parses arguments and the environment, builds the dependencies and calls into modules that hold the logic and their tests. Tests sit beside their source as `*.test.ts`, and `include` covers them, so `tsc` checks them too.
- Named exports only. Re-exports belong in a package's entry `index.ts`, never as a barrel per folder.
- A published library is compiled, because Node refuses TypeScript under `node_modules`. Its `tsconfig.json` drops `noEmit` and adds `"outDir": "dist"`, `"rootDir": "src"`, `"declaration": true`, `"isolatedDeclarations": true` (every export names its return type) and `"rewriteRelativeImportExtensions": true`, with `"types": []` unless it uses Node's. Its `package.json` has `"exports": { ".": { "types": "./dist/index.d.ts", "default": "./dist/index.js" } }` and `"files": ["dist"]`.
- Browser code (`*.tsx`) has its own `tsconfig.json` for the bundler: `"module": "esnext"`, `"moduleResolution": "bundler"`, `"jsx": "react-jsx"`, `"lib": ["esnext", "dom", "dom.iterable"]`, and in `types` the bundler's (`"vite/client"`) instead of `"node"`.
- Lint and format are Biome's. A new project runs `biome init`, which writes `biome.json` with the installed `$schema`, then sets the block below and runs `biome check --write .` once to format. An existing project keeps its rule set.

  ```json
  {
    "linter": {
      "rules": {
        "preset": "recommended",
        "style": { "noDefaultExport": "error", "noNonNullAssertion": "error", "useThrowOnlyError": "error" },
        "suspicious": { "noConsole": "error", "noEmptyBlockStatements": "error", "noExplicitAny": "error" },
        "nursery": {
          "noFloatingPromises": "error",
          "noMisusedPromises": "error",
          "useExhaustiveSwitchCases": "error",
          "usePromiseRejectErrors": "error"
        }
      }
    }
  }
  ```

  The `nursery` rules can be renamed by a Biome update, which `biome ci` reports as an unknown key.
- One lint silenced at one site is `// biome-ignore lint/suspicious/noConsole: the CLI's own output`, and the reason is mandatory. A type error silenced at one site is `// @ts-expect-error <reason>`: it fails once the error is gone, so stale exemptions surface. **`@ts-ignore`** never goes in, since it stays silent forever.

## JavaScript

- A repository of `.js` files is checked with `"allowJs": true` and `"checkJs": true` in the `tsconfig.json` above, without `erasableSyntaxOnly`, and its types are JSDoc (`@param {string} raw`, `@returns {number}`, `@typedef`). A repository that cannot turn that on at once adds `// @ts-check` to each file as it is touched.
- A new file in a TypeScript repository is `.ts`.

## Libraries to reach for

New code reaches for these; code already built on an alternative keeps it. Node's own modules come first ([Dependencies](#dependencies)).

| Need | Library | How |
| --- | --- | --- |
| Parsing external data | `zod` | `z.strictObject({...})` so an unknown key fails; `Schema.safeParse(x)` at the edge; `type T = z.infer<typeof Schema>` |
| HTTP client | `fetch` (built in) | `signal: AbortSignal.timeout(ms)`, a `res.ok` check, `res.json()` (an `unknown`) through a schema |
| HTTP server | `fastify` | Set `bodyLimit` (default 1 MiB), `requestTimeout` and `connectionTimeout` (both default 0, no limit); a route parses its body with `safeParse` and answers 400 |
| Database | `pg`, with `@types/pg` | One `Pool` per process; `pool.query(text, [values])`; each row through a schema |
| Logging | `pino` | One logger built in `main`, `level` from `LOG_LEVEL`, `redact: ["password", "req.headers.authorization"]`; a library takes a logger as a parameter |
| Dates and times | `temporal-polyfill` | `Temporal.ZonedDateTime` arithmetic is DST-correct (Node 24 has no `Temporal`); `performance.now()` measures elapsed time |
| CLI arguments | `parseArgs` from `node:util` (built in) | `strict: true`, so an unknown flag throws |
| Environment | `node --env-file-if-exists=.env`, `process.env` | Parsed once at startup by a schema ([Security](#security)) |
| Bounded concurrency | `p-limit` | `const limit = pLimit(4)`, then `limit(() => work(item))` |
| Tests, mocks, snapshots | `node:test` (built in) | [Tests](#tests) |
| Property tests | `fast-check` | `fc.assert(fc.property(fc.integer(), n => ...))` for invariants (round-trips, ordering) |
| Unused dependencies | `knip` | `knip --dependencies`; a `knip.json` with `ignoreBinaries` lists the tools devenv provides (`tsc`, `biome`) |

## Dependencies

- Node first. These already cover what the packages beside them were added for:
  - `fetch` for `axios` and `node-fetch`;
  - `node --test` for `jest` and `mocha`;
  - `node file.ts` for `ts-node` and `tsx`, with the syntax limits above;
  - `crypto.randomUUID()` for `uuid`;
  - `structuredClone` for `lodash.clonedeep`;
  - `--env-file` for `dotenv`;
  - `parseArgs` for `yargs` and `commander` in a small CLI;
  - `node --watch` for `nodemon`.
- Before adding a package:
  - check that nothing already in `package-lock.json` does the job (`npm ls <name>`);
  - check that it is maintained (`npm view <name> time.modified`, a release within the last year) and widely used;
  - check that its licence (`npm view <name> license`) fits the repository's, and read its `dependencies`: each one is more code you run.
- Name the new dependency and why it was needed in the pull request description.
- `dependencies` is what runs in production; what builds, checks and tests goes in `devDependencies` (`npm install -D`).
- `@types/node` has Node's major version (`npm install -D @types/node@24`): a plain install takes the newest major (26 when this was checked), not the runtime's.
- `package-lock.json` is committed, and `npm ci` installs from it. `npm install` is for changing dependencies, and the lockfile change goes in the same commit.
- A new project's `.npmrc` holds the install-time defences, each checked here:
  - `ignore-scripts=true` stops a dependency's `postinstall` from running. A package that needs its script gets `npm rebuild --ignore-scripts=false <name>`, named in the pull request.
  - `min-release-age=7` installs only versions published more than seven days ago, which gives the registry time to pull a compromised release.
- Before the push, `npm audit --omit=dev --audit-level=high` and `npm audit signatures` pass. A finding in a dependency the change added is fixed or named in the pull request.
- Each job has one package: one HTTP client, one validator, one logger. `npm ls --all` marks repeats as `deduped`, and `npm dedupe` merges the compatible ones.

## Naming and comments

- Names are short and leave out the module and the kind: `User`, not `IUser` or `UserType`; `Role`, not `RoleEnum`.
- **Weasel words** (`Manager`, `Service`, `Helper`, `Util`, `Data`, `Info`) name nothing: name what the value holds or does (`Bookings`, `retryPolicy`).
- A getter is the property's name (`user.name`), with no `get` prefix. Predicates read as questions: `isEmpty`, `hasChildren`.
- A quantity carries its unit in its name, since a `number` cannot (`timeoutMs`, `ttlSeconds`), and in a `Temporal.Duration` where one is used.
- A comment says *why* the code is as it is: the constraint, the invariant, the reason a simpler version fails.
  - What changed, and why, goes in the commit message and the pull request, so a comment never narrates the edit ("now uses X", "fixed").
  - Delete code rather than comment it out; git keeps it.
- Every export has a `/** */` comment whose first line is one sentence saying what it is or does. In a `.ts` file it holds no types (`@param raw`, not `@param {string} raw`), because the signature has them.

## Types

- **Parse, don't validate**: data from outside (`JSON.parse`, `res.json()`, `process.env`, a request body, a database row) becomes a typed value once, through a schema, at the edge. Code past that edge takes the parsed type and checks nothing again.
  - `JSON.parse` returns `any`, which `tsc` lets flow into any type unchecked: `Config.parse(JSON.parse(text))`.
  - **`as` on external data** (`JSON.parse(text) as Config`) is the anti-pattern: it asserts a shape nothing checked. Its replacement is the schema above.
- **`any`** spreads without a trace. Use `unknown` and narrow it with a schema, `typeof`, `in` or `instanceof`.
- **Brand** each domain id, unit and quantity, so the compiler keeps them apart. The value is made only by the function that checks it:

  ```ts
  export type UserId = string & { readonly __brand: "UserId" };
  export function parseUserId(raw: string): UserId {
    if (!/^u_[a-z0-9]{8}$/.test(raw)) throw new RangeError(`invalid user id ${raw}`);
    return raw as UserId;
  }
  ```

- **Make illegal states unrepresentable**: a union of objects tagged by `kind`, each variant carrying its own fields, over one object of optional fields and flags that must agree. A `switch` over the tag ends in `default: return s satisfies never;`, so a new variant fails `tsc` at every switch that misses it.
- A union of string literals (`"public" | "private"`) over a `boolean` parameter. Absence is `undefined`, and `null` appears only where a boundary uses it (JSON, SQL), converted at the edge.
- Four or more parameters, or two of the same type side by side, become one options object (`{ host, port, signal }`), destructured in the signature.
- **A non-null assertion** (`x!`) and an `as` cast tell the compiler to stop checking. Narrow with `if (!x) throw new Error("why x is set here")`, or fix the type where the value is made.
- `satisfies` checks a literal against a type and keeps its literal types: `const defaults = { port: 80 } satisfies Partial<Config>`.
- A parameter that is only read is `readonly T[]` or `Readonly<T>`.

## Errors

- A thrown value is an `Error`. A cause a caller can act on is its own subclass; `cause` keeps the chain:

  ```ts
  export class ConfigError extends Error {
    override name = "ConfigError";
  }
  throw new ConfigError(`invalid port ${raw}`, { cause });
  ```

  Messages are lowercase with no trailing period, since they are composed into longer chains.
- `catch (e)` binds an `unknown`. Narrow it (`e instanceof ConfigError`) before reading it, and `throw e` for what the block does not handle.
- A failure the caller expects and branches on (invalid input, not found) is a returned value, `{ ok: true, value } | { ok: false, error }`, which is the shape of `safeParse`. A throw means the unexpected.
- **Swallowed errors** (`catch {}`, `.catch(() => {})`) hide the failure. Handle it, or rethrow it. An error is handled or rethrown, never both: logging it and then throwing it reports it twice.
- **Rejecting with a string** (`reject("no")`, `throw "no"`) drops the stack. Reject with an `Error`.
- Node ends the process with exit code 1 on an unhandled rejection. Keep that: a `process.on("unhandledRejection")` handler logs the error and exits non-zero. Only `main.ts` calls `process.exit`, or sets `process.exitCode`.

## Async

- Every promise is `await`ed, returned or given a `.catch`. **Fire-and-forget** with `void p` passes the lint, and a later rejection then ends the process: write `p.catch((e) => log.error({ err: e }, "background job failed"))`.
- **`forEach(async ...)`** starts promises nothing waits for. Use `for (const x of xs) await f(x)` where order matters, and `await Promise.all(xs.map(f))` where it does not.
- Independent work runs together under `Promise.all`. It rejects at the first failure and leaves the rest running, so pass the same `AbortSignal` to all of them and abort it when one fails. `Promise.allSettled` is for when each outcome is needed.
- Fan-out over a collection of unknown size goes through `p-limit`.
- Every network or I/O call has a deadline: `fetch(url, { signal: AbortSignal.timeout(5_000) })` fails with a `TimeoutError`. A function that does I/O takes `signal?: AbortSignal` in its options object, and combines it with its own deadline through `AbortSignal.any([signal, AbortSignal.timeout(ms)])`.
- The event loop serves every request, so a long synchronous call stalls them all. `readFileSync`, `execSync` and other `*Sync` calls belong only in startup code, and CPU-heavy work runs in `node:worker_threads`.

## Security

- Secrets come from the environment or a file at run time, never from source. `.env` is in `.gitignore`. `main` parses the environment once (`const env = Env.parse(process.env)`), and `pino`'s `redact` keeps secrets out of logs.
- SQL takes bound parameters (`pool.query("select * from users where id = $1", [id])`), never a template string. An identifier cannot be a parameter: choose it from a fixed list.
- A process runs as `execFile(program, [arg, ...])` or `spawn(program, [arg, ...])`, which pass each argument as one string and no shell reads it. `exec(string)` and `shell: true` run through a shell, so an interpolated value can add commands.
- Input from the network is untrusted: parse it with a `z.strictObject` at the edge, cap body sizes (`bodyLimit`) and set timeouts.
- A path built from input is resolved against a base and checked to still start with that base plus `path.sep`, which also rejects `/srv/files-evil` for the base `/srv/files`. Where symlinks exist, check `fs.realpathSync` of it too: `path.resolve` follows none.
- Tokens come from `crypto.randomBytes(32)` or `crypto.randomUUID()`, never `Math.random()`. Secrets are compared with `crypto.timingSafeEqual` over buffers of equal length (it throws on unequal ones). Passwords are stored with `crypto.scrypt` and a random salt.
- `eval` and `new Function` never see input.

## Tests

`tdd` owns the method. In TypeScript:

- Tests use `node:test` and `node:assert/strict`. `node --test` finds every `*.test.ts` and `*.test.js`, and runs each file in its own process, in parallel with the others, so each file that touches Postgres creates a database named for itself and drops it after.
- A test's name states the behaviour (`rejects port zero`). Compare with `assert.equal` and `assert.deepEqual`, which print a diff; test a rejection with `await assert.rejects(p, { name: "TimeoutError" })`.
- Time is faked, never slept: `t.mock.timers.enable({ apis: ["setTimeout"] })`, then `t.mock.timers.tick(1000)`. `mock.fn` records calls, and it stands in for a collaborator only at the seams `tdd` allows.
- A large output is `t.assert.snapshot(value)`. `node --test --test-update-snapshots` writes the `*.snapshot` file, which is committed and reviewed like code. A run with no snapshot file fails.
- An invariant over generated inputs is a `fast-check` property.

## Done

Before the push, each item holds:

- [ ] The repository's checks, or this page's [Checks](#checks), are green.
- [ ] The diff has no debug `console.log`, `debugger`, commented-out code, `@ts-ignore`, `any`, non-null `!` or comment narrating the edit.
- [ ] Each `as` cast, `@ts-expect-error` and `biome-ignore` has its reason.
- [ ] Data from outside enters through a schema, and each promise is awaited, returned or caught, each I/O call with a deadline.
- [ ] Each new dependency is named, with why, in the pull request description, the lockfile is committed, and `@types/node` has Node's major version.
