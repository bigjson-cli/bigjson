# bigjson phase 0: Foundations — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A contributor can build bigjson, test it and generate test files on macOS, Linux and Windows. Phase 0 gives users nothing yet.

**Architecture:** bigjson is a tool that views, filters and edits JSON and JSONL files of any size: a local Rust server with a web UI in TypeScript. Phase 0 creates one cargo workspace (the core library `bigjson-core`, the program `bigjson`, the developer commands `xtask`), the protocol types with the TypeScript types generated from them, a test-file generator, the web skeleton with a demo page, and the CI (continuous integration) workflow.

**Tech Stack:**

- Rust 1.96.0, edition 2024. regex 1.13.2, thiserror 2.0.23 (2.0.24 in the lock file), serde 1.0.230, serde_json 1.0.157, ts-rs 12.0.1, clap 4.6.10, libm 0.2.16. In tests: proptest 1.12.0, tempfile 3.27.0.
- `web/`: Node 22.12 or later, npm, TypeScript 7.1.2, Vite 8.4.5, Vitest 5.1.2, happy-dom 21.0.4, Biome 2.6.12, @types/node 24.19.5. No runtime dependency.
- CI: GitHub Actions (`actions/checkout@v7`, `actions/setup-node@v7`, `Swatinem/rust-cache@v2`) on `ubuntu-24.04`, `macos-26` and `windows-2025`, with Node 24.

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). `design/mockup/` holds the approved preview and is never changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`. Where this plan and the spec disagree, stop and report it. Do not pick one silently.
- Rust: edition 2024, toolchain 1.96.0 as pinned in `rust-toolchain.toml`. `unsafe` code is forbidden by the workspace lints.
- Dependencies: only the crates declared in `[workspace.dependencies]` of the root `Cargo.toml`, at the versions written there. A task that needs another crate says so in its report before it adds one.
- `web/` needs Node 22.12 or later; CI uses Node 24. npm is the package manager. `Cargo.lock` and `web/package-lock.json` are committed.
- Every number that the spec fixes (a size, a count, a time) is a constant in `crates/bigjson-core/src/limits.rs`. No other Rust file repeats such a number.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The files under `web/src/protocol/` are generated from the Rust protocol types and are never edited by hand.
- Text files have LF line ends (`.gitattributes`). A test file whose exact bytes matter is written by its test, or lies in a folder named `fixtures`.
- No personal data in code, tests or documents: no person's name, no e-mail address outside `example.com`-style domains, no home folder path.
- Commits: one for each step that says "Commit". The message is in the imperative with a prefix (`feat:`, `test:`, `chore:`, `docs:`) and carries no attribution trailer of any tool.
- English only, in code, comments, messages and documents.

---

## 1. For the owner

- Before the first session can start, `main` of the repository on GitHub must hold `docs/` and `design/mockup/`. Sessions in the cloud see only what is on GitHub.
- You merge one pull request for phase 0. No session merges. Use a merge commit, so that the commits stay as they are.
- The repository is private, so CI minutes are paid. Estimates with a filled build cache: a pull request $0.04, a push to `main` $0.43. The first runs fill the cache and cost more (estimated $0.06 and $0.70).
- Do not make the checks of CI *required* in the branch settings: a pull request that changes documents only starts no run, so it could then never be merged.
- Open questions a and d of the spec (the npm name, and whether the repository is public by the first release) do not block phase 0.

## 2. How this plan is laid out

The plan is in five parts. Each part is a complete plan with tasks, steps and the full code of every file. This page holds no task.

| Part | File | Packages of the spec | Tasks | Steps | What it produces |
|---|---|---|---|---|---|
| 1 | [part 1: core](2026-12-23-bigjson-phase-0-part-1-core.md) | 0a, 0e | 13 | 85 | The workspace, the interfaces of `bigjson-core`, the limits and the cases of the filter language |
| 2 | [part 2: protocol types](2026-12-23-bigjson-phase-0-part-2-protocol.md) | 0b | 6 | 43 | Every message between server and web UI as a Rust type, and the generated TypeScript types |
| 3 | [part 3: test-file generator](2026-12-23-bigjson-phase-0-part-3-generator.md) | 0d | 4 | 27 | `cargo xtask gen` |
| 4 | [part 4: web skeleton](2026-12-23-bigjson-phase-0-part-4-web.md) | 0c | 8 | 56 | `web/` with the empty product page, the `transport` interface and the demo page |
| 5 | [part 5: CI](2026-12-23-bigjson-phase-0-part-5-ci.md) | 0f | 3 | 15 | `LICENSE`, `README.md` and the CI workflow |

Together: 34 tasks and 226 steps.

### Do not retype code

The code in the parts was compiled and tested before it was written into them. The tool `docs/superpowers/plans/tools/write-files.mjs` ([README](tools/README.md)) writes the files of one step exactly as the plan has them. It needs Node 22 or later. Run it in the repository root.

The files of one step:

```sh
node docs/superpowers/plans/tools/write-files.mjs docs/superpowers/plans/<plan>.md --task 3 --step 1
```

The files of one task:

```sh
node docs/superpowers/plans/tools/write-files.mjs docs/superpowers/plans/<plan>.md --task 3
```

The list of which step writes which file (it writes nothing):

```sh
node docs/superpowers/plans/tools/write-files.mjs docs/superpowers/plans/<plan>.md --list
```

Where a task changes a file in more than one step, write the files step by step: `--task` alone leaves the last version of each file.

### Files that the tool does not write

A command of the plan makes these files.

| File | Made by | Part, task, step |
|---|---|---|
| `Cargo.lock` | copied from `docs/superpowers/plans/locks/` | part 1, Task 1, Step 6 |
| `crates/bigjson-core/tests/conditions/cases.json` | copied from `docs/superpowers/specs/` | part 1, Task 13, Step 3 |
| `web/src/protocol/index.ts` | `cargo protocol-types` | part 2, Task 5, Step 4 |
| `xtask/tests/fixtures/` (8 files) | `node xtask/tests/make-fixtures.mjs` | part 3, Task 3, Step 2 |
| `web/package-lock.json` | copied from `docs/superpowers/plans/locks/` | part 4, Task 1, Step 1 |

### The lock files

`docs/superpowers/plans/locks/` ([README](locks/README.md)) holds the `Cargo.lock` and the `package-lock.json` that the plan was tested with. Part 1 (Task 1, Step 6) and part 4 (Task 1, Step 1) copy them before the first build. So a later run of the plan uses the same version of every crate and package.

## 3. Order

Carry out part 1, then parts 2 and 3 in either order, then part 4, then part 5.

```text
part 1 ──┬──> part 2 ──┬──> part 4 ──> part 5
         └──> part 3 ──┘
```

- Part 1 before part 2: part 2 needs the workspace of part 1.
- Part 1 before part 3: part 3 needs the workspace too.
- Parts 2 and 3 before part 4: part 4 imports the types that part 2 generates, and one of its tests reads `limits.rs` of part 1.
- Part 4 before part 5: part 5 runs the commands of all other parts.

Some files are written by two parts, so the order matters. The later part must come last.

| File | First written by | Replaced by |
|---|---|---|
| `.cargo/config.toml` | part 1 | part 2 |
| `crates/bigjson/Cargo.toml` | part 1 | part 2 |
| `crates/bigjson/src/protocol.rs` | part 1 | part 2 |
| `xtask/src/generate.rs` | part 1 | part 3 |

## 4. The repository after phase 0

The number in brackets is the part that creates the folder or file.

```text
.
├── Cargo.toml, Cargo.lock, rust-toolchain.toml      (1)
├── .gitignore, .gitattributes                       (1)
├── .cargo/config.toml                               (1, changed by 2)
├── LICENSE, README.md                               (5)
├── .github/workflows/ci.yml                         (5)
├── crates/
│   ├── bigjson-core/                                (1)
│   │   ├── src/                                     (1)
│   │   └── tests/                                   (1, with conditions/cases.json)
│   └── bigjson/                                     (1)
│       ├── src/                                     (1, protocol/ by 2)
│       └── tests/                                   (1, protocol/ and typescript/ by 2)
├── xtask/                                           (1)
│   ├── src/                                         (1, generate/ by 3)
│   └── tests/                                       (3, with fixtures/)
├── web/
│   ├── src/protocol/                                (2)
│   ├── src/demo/                                    (4)
│   ├── src/main.ts, src/transport.ts                (4)
│   ├── index.html, demo.html, package.json          (4)
│   └── test/                                        (4)
├── design/mockup/                                   (there before phase 0)
└── docs/                                            (there before phase 0)
```

## 5. Commands after phase 0

| Command | Run in | What it does |
|---|---|---|
| `cargo fmt --all --check` | repository root | Checks the format of the Rust code |
| `cargo clippy --workspace --all-targets -- -D warnings` | repository root | Lints the Rust code; a warning is an error |
| `cargo test --workspace` | repository root | Runs the Rust tests; fails when the generated TypeScript types are out of date |
| `cargo protocol-types` | repository root | Writes the TypeScript protocol types to `web/src/protocol/` |
| `cargo xtask gen [--dataset events\|orders\|users\|clickstream] (--size <SIZE> \| --records <N>) [--seed <N>] [--out <PATH>]` | repository root | Writes a test file and prints what is in it. The default data set is `events`, the default seed 0, the default path `target/gen/<data set>.jsonl` (`.json` for `orders`). A size is written like `500MB` or `1GiB`. |
| `npm ci` | `web/` | Installs exactly what the lock file names |
| `npm run check` | `web/` | Checks format and lint with Biome |
| `npm run typecheck` | `web/` | Compiles the TypeScript types, also the check in `crates/bigjson/tests/typescript/` |
| `npm test` | `web/` | Runs the tests with Vitest |
| `npm run build` | `web/` | Builds the product page into `web/dist/` |
| `npm run dev` | `web/` | Starts the development server: the product page at `http://localhost:5173/`, the demo page at `http://localhost:5173/demo.html` |

## 6. How phase 0 is carried out

These are decisions of the plan's author.

- **Before the first session:** `main` of the repository on GitHub holds `docs/` and `design/mockup/`, and nothing else. Putting them there is the owner's step.
- **One chain, one pull request.** One session carries out parts 1 to 5 in order, on one branch, and opens one pull request. Reason: the parts build on each other, and only part 3 could run beside another. One chain gives the owner one pull request to merge. (The other way, part 3 in a session of its own beside part 2, would end about twenty minutes earlier and give the owner two more merges.)
- **Who does what:**

  | Step | Who | Model |
  |---|---|---|
  | Parts 1 to 4, and part 5 up to the open pull request with a passing run on Linux (Task 3, Step 5) | one session in the cloud, on its own branch | Sonnet: every file is written out in the plan |
  | Review of the pull request | a second session | Opus: reviews are always on Opus |
  | Merge | the owner | |
  | After the merge, Steps 6 to 8 of part 5, Task 3: the run on `main` on macOS, Linux and Windows (acceptance point 1), the probe for stale types (acceptance point 2), clean-up | a short session | Sonnet |

- **One subagent for each task.** The session uses the sub-skill that the header names: one fresh subagent for each task, on Sonnet, with the text of the task as its brief. The subagent writes the files of each step with the tool and runs the step's commands.
- **No review after each task.** The sub-skill asks for two reviews after every task. Here they are left out: every file comes from the plan through the tool, and every run step states the result it must give, so the gate of a task is that its run steps give exactly those results. One review of the whole pull request follows, on Opus. It compares the branch with the plan (the tool can write the plan's files into an empty folder for a comparison) and reads what the plan could not prove: the commits, the workflow's first run.
- **What the review finds** goes back to the first session as a message, and that session mends it on the same branch. The owner merges after the review has no open point.
- **Before the pull request is opened**, the session checks: `git status --porcelain` prints nothing; `cmp Cargo.lock docs/superpowers/plans/locks/Cargo.lock` and `cmp web/package-lock.json docs/superpowers/plans/locks/package-lock.json` print nothing; the branch has one commit for each step that says "Commit" (34 commits: 13 in part 1, 6 in part 2, 4 in part 3, 8 in part 4, 3 in part 5).
- **Limits of every session.** No session pushes to `main`, merges, tags, releases or publishes. A session pushes only the one branch that its brief names. Part 5 says what to do where its steps name other branches.
- **Steps that need `gh`.** Steps 4 to 8 of part 5's Task 3 use `gh`. A session that has no `gh`, or no right for a command, pushes its branch, stops at that step and reports it. The coordinator (the session on the owner's computer that started it) then carries out the `gh` steps.
- **The session after the merge** may push one branch, and it needs that branch for the probe of Step 7. So when the run on `main` fails in Step 6, it does not start the repair: it stops and reports, and the repair is a session of its own with a branch of its own. If it cannot delete the probe's branch in Step 8, it says so, and the owner deletes it.
- **The step that needs a browser.** Part 4, Task 8, Step 8 looks at the demo page. A session without a browser runs `npm run dev`, checks with `curl` that `http://localhost:5173/` and `http://localhost:5173/demo.html` answer with status 200, stops the server, and writes into its report that nobody looked at the page in this run. The look itself was done in the check of all parts (section 8), and `test/page.test.ts` checks the same content without a browser.
- **When a result differs.** If a step does not give the result that the plan states, the session stops and reports the step, the command and the output. It does not repair the plan on its own.

## 7. Acceptance

The four points are from the design spec, section 19, phase 0, word for word.

### Point 1

> CI is green on macOS, Linux and Windows, checked on a run on `main`.

Proved by part 5, Task 3, Step 6, after the merge:

```bash
git switch main
git pull --ff-only
RUN=$(gh run list --workflow ci.yml --branch main --event push --limit 1 --json databaseId --jq '.[0].databaseId')
gh run watch "$RUN" --exit-status
gh run view "$RUN" --json jobs --jq '.jobs[] | "\(.conclusion) \(.name)"'
```

It must show, in any order:

```text
success rust (ubuntu-24.04)
success rust (macos-26)
success rust (windows-2025)
success web
```

### Point 2

> Changing a protocol type without generating the TypeScript types makes CI fail.

Proved by part 5, Task 3, Step 7: a throw-away branch `ci-probe` adds a field to the protocol type `HistoryEntry` without `cargo protocol-types`, and a draft pull request runs CI. The step gives the command that adds the field. Then:

```bash
git add crates/bigjson/src/protocol/files.rs
git commit -m "test: change a protocol type without generating the TypeScript types"
git push -u origin ci-probe
gh pr create --draft --base main --title "Probe: CI must fail" --body "This run must fail. Never merge."
gh pr checks --watch
gh run view --log-failed "$(gh run list --branch ci-probe --limit 1 --json databaseId --jq '.[0].databaseId')"
```

`gh pr checks` must end with a code other than 0: `web` passes and `rust (ubuntu-24.04)` fails. The failing step is `Test`, and its log has the line `test typescript_types_are_up_to_date ... FAILED`. Step 8 removes the branch.

### Point 3

> `cargo xtask gen` writes a 1 GB JSONL file whose number of records and of broken lines it prints.

Proved by part 3, Task 4, Step 5:

```bash
cargo xtask gen --dataset events --size 1GiB
```

It must show:

```text
path: target/gen/events.jsonl
bytes: 1073742067
records: 3170754
broken: 1634
missing-user-id: 38178
bad-email: 12631
latency-as-text: 9469
```

Step 6 of the same task counts the file a second time, without the generator: 3170754 lines and 1634 broken ones. The command needs about 1.1 GB of free disk space.

### Point 4

> `web/` builds and its demo transport shows records.

Proved by part 4:

| Part 4 | Command, in `web/` | It must show |
|---|---|---|
| Task 8, Step 4: the demo page shows the records of the demo transport (`test/page.test.ts`) | `npx vitest run test/page.test.ts` | `Tests  5 passed (5)` |
| Task 8, Step 5: the shipped build holds no demo code (`test/shipped.test.ts`) | `npx vitest run test/shipped.test.ts` | `Tests  1 passed (1)` |
| Task 8, Step 7: all checks, with the tests of the demo transport (`test/transport.test.ts`, `test/views.test.ts`, `test/files.test.ts`) and the build | `npm run check && npm run typecheck && npm test && npm run build` | no error, `Tests  130 passed (130)`; the build lists two files, without `demo.html` |

Then the look at the demo page (Task 8, Step 8): run `npm run dev` and open `http://localhost:5173/demo.html`. It must show four buttons with the names of the sample files. A click on one shows 50 records, one on each line, and "Next records" adds 50 more. `orders.json` shows three members; "Zoom in" beside `orders` shows its records, and "Back to the file" leads back.

## 8. What was checked, and what was not

### Checked by the writers of the parts on 2026-12-23, on macOS arm64 with Rust 1.96.0

| Part | What was checked |
|---|---|
| 1 | Format, lint and documentation clean; 46 tests pass, 28 are ignored. The tasks were carried out in order in an empty copy. The 22 usage tests of `source`, `jsonl`, `scan`, `doc`, `formats` and `profile` also passed against simple throwaway bodies, which are not part of the plan. |
| 2 | Carried out in order in an empty copy. Format and lint clean; 33 tests pass, 1 is ignored (the writer of the types). The check for stale types fails after a change, an addition and a removal. TypeScript 7.1.2 compiles the types. |
| 3 | Format, lint and documentation clean; the 29 tests of `xtask` pass. All 800 first records and the 27 rarer records equal those of the preview's recipe. The 1 GiB run with a second count in Node. |
| 4 | Carried out in order in an empty copy. In `web/`: `npm ci`, `check`, `typecheck`, `build`, and 130 tests in 10 files pass. `npm run dev` with `curl`: status 200 for both pages, their scripts and the style sheet. |
| 5 | The workflow file is valid YAML. The three Rust checks pass. The probe of acceptance point 2 fails in `typescript_types_are_up_to_date` only. `cargo xtask gen --dataset events --size 1MiB` ends with exit code 0. |

### The check of all parts together

The plan's author carried out all five parts together on 2026-12-23, on macOS arm64 with Rust 1.96.0, Node 24.22.2 and npm 11.19.1. The folder was empty except for `docs/` and `design/mockup/`. Every file was written by `write-files.mjs` from the plan files, in the order 1, 2, 3, 4, 5. Then the commands of the plans that make files were run: the copies of the two lock files and of the conditions cases, `cargo protocol-types`, `node xtask/tests/make-fixtures.mjs` and the install in `web/`. Then:

| Command | Result |
|---|---|
| `cargo fmt --all --check` | no difference |
| `cargo clippy --workspace --all-targets -- -D warnings` | no warning |
| `cargo test --workspace` | 107 passed, 0 failed, 29 ignored |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` | no warning |
| `npm ci`, in `web/` | passes |
| `npm run check` | 35 files, no error and no warning |
| `npm run typecheck` | no error |
| `npm test` | 130 tests in 10 files pass |
| `npm run build` | `web/dist/index.html` and one script under `web/dist/assets/` |
| `web/src/protocol/index.ts` as generated | the same bytes as the file that the writer of part 2 generated |
| `Cargo.lock` and `web/package-lock.json` after all commands | the same bytes as the files in `docs/superpowers/plans/locks/` |

The 29 ignored tests are 28 usage tests of the core interfaces, which wait for the packages of phases 1 and 2 that write the bodies, and the test that writes the TypeScript types, which runs as `cargo protocol-types`.

The demo page was opened in a browser (`npm run dev`, then `/demo.html`): the four sample files open; a window of 50 records shows and "Next records" adds 50; `orders.json` shows its three members; "Zoom in" on `orders` shows the first of 250,000 records and "Back to the file" returns; the sample of 412 GB shows its first records at once; the console has no error; the page has no inline script and no `style` attribute.

What this check did not do:

- The folder was not a git repository. In a second check on the same day, every `git add` and `git commit` line of the five parts was replayed in a scratch repository, task by task: the files of each task were written by the tool, and the files that a command makes were copied from the checked folder. All 34 `git add` and 34 `git commit` commands ended with exit code 0, `git status --porcelain` printed nothing after every task, and the files after the last commit equal the checked folder, apart from what `.gitignore` leaves out. No cargo or npm command ran in that replay.
- No push and no `gh` command of the plan was run: the push, the pull request and all of part 5's Task 3 from Step 4 on are unproved.
- `rust-toolchain.toml` was set aside and the installed Rust 1.96.0 was used, which is the version it pins. So the file itself was not exercised.
- It ran on one system. Nothing was compiled or tested on Linux or Windows.
- The run of `cargo xtask gen --dataset events --size 1GiB` (acceptance point 3) was made by the writer of part 3, not repeated here.

### Not checked

- **The CI workflow has never run on GitHub.** The path filter, the expression that picks the systems, the runner labels, the actions, the cache and `rustup toolchain install` on a runner are unproved until its first run. `actionlint` was not used.
- **Linux and Windows.** Nothing was compiled or tested there. One test of part 1 (`usage_source.rs`) deletes a file while it is open, which on Windows depends on how package 1a opens the file.
- **Node 22.** `web/` was not run with it.
- **Push and `gh`.** No push and no `gh` command of the plan was run. The `git add` and `git commit` steps were replayed (see above).
- **`gh` in a session in the cloud.** Whether such a session can open a pull request, watch a run, start a workflow or delete a branch with `gh` is not checked.
- **The web commands on a GitHub runner.** They ran on macOS only.
- **Run times and costs of CI.** They are estimates.
- **Six usage tests of `cond`** (part 1) have not been run against an implementation.
- **Speed.** Nothing was measured against the targets of spec section 18, except the generator: it writes 1 GiB in about 4 seconds on the machine that was used. That the interfaces are fast enough for those targets is not checked.
- **The name on npm.** Nobody has looked up whether `bigjson` and the scope `@bigjson` are free. That lookup sends the project's name to npm, so it waits for the owner's word.
- **npm's rule on similar names.** That npm refuses a name which differs from an existing one only by punctuation is remembered, not found in its documentation.
- **Spotlight.** No `mdfind` query found a test file on the machine, and the state of its index there is not known. Whether dropped files can be located through Spotlight is still open (spec, section 14).

## 9. Facts checked on 2026-12-23

### Tools on the machine where the plans were checked

| Tool | Version |
|---|---|
| rustc, cargo | 1.96.0 |
| rustfmt | 1.9.0 |
| clippy | 0.1.96 |
| rustup | 1.29.0 |
| Node | 24.22.2 |
| npm | 11.19.1 |
| git | 2.37.2 |

- The machine is macOS on arm64, with 8 cores and 16 GB of memory.
- The newest stable Rust on that day was 1.100.1. The plans pin 1.96.0, because every line of Rust in them was compiled with exactly that version.
- `rustup toolchain install` without a name installs the toolchain that `rust-toolchain.toml` pins (read in its `--help`).
- The newest Node LTS (long-term support) line was 26. The plans use Node 24 in CI, and `web/` needs 22.12 or later.

### Crates, newest stable versions

| Crate | Version | Note |
|---|---|---|
| anyhow | 1.0.105 | |
| axum | 0.8.9 | the feature `ws` is not on by default |
| axum-extra | 0.12.7 | not used so far |
| clap | 4.6.10 | with `derive` |
| cookie | 0.18.4 | not used so far |
| criterion | 0.8.2 | not declared yet; phase 1 adds it for benchmarks |
| directories | 6.0.0 | |
| futures-util | 0.3.34 | |
| getrandom | 0.4.4 | |
| jsonschema | 0.67.0 | its defaults turn on `resolve-http`, `resolve-file` and TLS; phase 4 must turn them off |
| libm | 0.2.16 | without default features |
| memchr | 2.8.4 | |
| mimalloc | 3.7.3 | not declared yet; phase 1 decides after a benchmark |
| mime_guess | 2.0.5 | through rust-embed's feature `mime-guess` |
| notify | 9.0.1 | needs Rust 1.91 |
| open | 5.4.5 | |
| percent-encoding | 2.3.2 | |
| proptest | 1.12.0 | |
| rand | 0.10.5 | not used; `getrandom` is enough |
| rayon | 1.12.0 | |
| regex | 1.13.2 | |
| roaring | 0.12.0 | needs Rust 1.90; not declared yet, phase 2 adds it |
| rust-embed | 8.14.0 | |
| serde | 1.0.230 | |
| serde_json | 1.0.157 | with `raw_value` |
| sha2 | 0.11.3 | |
| subtle | 2.6.1 | |
| tempfile | 3.27.0 | |
| thiserror | 2.0.23 | |
| tokio | 1.55.0 | |
| tower-http | 0.7.1 | not declared yet |
| tracing | 0.1.45 | |
| tracing-subscriber | 0.3.24 | |
| ts-rs | 12.0.1 | |

Note: the versions that the plan was tested with are in the lock file `docs/superpowers/plans/locks/Cargo.lock`. Its patch versions can be newer than in this table: it has thiserror 2.0.24.

### npm packages

| Package | Version | Note |
|---|---|---|
| typescript | 7.1.2 | used |
| vite | 8.4.5 | used; needs Node `^20.19.0 \|\| >=22.12.0` |
| vitest | 5.1.2 | used; needs Node `^22.12.0 \|\| ^24.0.0 \|\| >=26.0.0` |
| @playwright/test | 1.66.1 | phase 1 |
| jsdom | 31.3.0 | not used: it needs Node 22.22.2 or later |
| happy-dom | 21.0.4 | used |
| @types/node | 26.6.12 | newest; the plan uses 24.19.5, the major that fits Node 24 |
| @biomejs/biome | 2.6.12 | used |

Note: the choice of happy-dom over jsdom, the version of `@types/node` and Biome are newer facts from part 4.

### Runner labels and prices

| Runner label | System |
|---|---|
| `ubuntu-24.04` | Linux x64 |
| `ubuntu-24.04-arm` | Linux arm64 |
| `windows-2025` | Windows x64 |
| `macos-26` | macOS arm64 |
| `macos-26-intel`, `macos-15-intel` | macOS x64 |

Price of one minute in a private repository:

| System | US dollars |
|---|---|
| Linux x64 | 0.006 |
| Linux arm64 | 0.005 |
| Windows | 0.010 |
| macOS | 0.062 |

- Included each month: 12 dollars on the Free plan, 18 dollars on Pro and Team.
- Runs in a public repository cost nothing.
- Actions: `actions/checkout@v7`, `actions/setup-node@v7`, `actions/upload-artifact@v7`, `actions/download-artifact@v8`, `Swatinem/rust-cache@v2`. The cache step comes after the toolchain is installed.

### npm publishing

- Provenance (npm's proof of where a package was built) is not supported when the source repository is private.
- Trusted publishing needs no long-lived token. It needs npm 11.5.1 or later, Node 22.14.0 or later, a GitHub-hosted runner and the permission `id-token: write`. It is set up in the settings of each package.
- A trusted-publishing configuration made after 2026-09-03 allows only `npm stage publish`, unless `npm publish` is ticked.
- A new configuration expires when nothing is published within 2 days.

## 10. After phase 0

- The plan for phase 1 is `2026-12-23-bigjson-phase-1-viewer.md`.
- The points left open for later phases are in section 19 of the [design spec](../specs/2026-12-23-bigjson-design.md).
- Every correction to the spec that planning brought is in its section 23.
