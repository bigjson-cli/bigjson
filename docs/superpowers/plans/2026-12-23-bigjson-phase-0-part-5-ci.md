# bigjson phase 0, part 5: CI, licence and README — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The repository has a licence, a README and a CI workflow that checks format, lints, tests (which include the check of the generated types) and the web build.

**Architecture:** One GitHub Actions workflow with two jobs, `rust` and `web`. The repository is private and minutes are paid for, so a pull request runs `rust` on Linux only; a push to `main` and a manual run use Linux, macOS and Windows. A change to documents only starts no run.

**Tech Stack:** GitHub Actions (`actions/checkout@v7`, `actions/setup-node@v7`, `Swatinem/rust-cache@v2`), runners `ubuntu-24.04`, `macos-26` and `windows-2025`, Rust 1.96.0, Node 24, npm, GitHub CLI (`gh`).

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

This part is carried out last. Parts 1 to 4 have created the Rust workspace and the folder `web/`. Task 3 ends with steps on GitHub. They need the right to push to `nullseal/bigjson` and a GitHub CLI (`gh`) that is signed in.

### Task 1: Licence

**Files:**
- Create: `LICENSE`

**Interfaces:**
- Consumes: nothing. The root `Cargo.toml` already says `license = "MIT"`.
- Produces: `LICENSE` in the repository root. The README links to it.

There is no behaviour here, so there is no test to see fail.

- [ ] **Step 1: Write the licence file**

**File: `LICENSE`**

```text
MIT License

Copyright (c) 2026 bigjson contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

- [ ] **Step 2: Check the copyright line**

```bash
grep -n '^Copyright' LICENSE
```

Expected, exactly one line:

```
3:Copyright (c) 2026 bigjson contributors
```

- [ ] **Step 3: Commit**

```bash
git add LICENSE
git commit -m "chore: add the MIT licence"
```

### Task 2: README

**Files:**
- Create: `README.md`

**Interfaces:**
- Consumes: `LICENSE` (Task 1); the three Rust checks; `cargo protocol-types` (part 2); the npm scripts `check`, `typecheck`, `test` and `build` of `web/package.json`; `cargo xtask gen` (part 3).
- Produces: `README.md` in the repository root.

There is no behaviour here, so there is no test to see fail.

- [ ] **Step 1: Write the README**

**File: `README.md`**

````markdown
# bigjson

bigjson opens JSON and JSONL files of any size in a web UI on your own computer.
Records can be filtered by conditions, checked against a JSON Schema, and edited
one at a time or in bulk. It is one Rust program.

## State

In development. There is nothing to install yet.

## Layout

| Folder | What it holds |
|---|---|
| `crates/bigjson-core` | Everything about files and records. No network, no async. |
| `crates/bigjson` | Command line, HTTP and WebSocket server, file browsing, preferences, embedded UI |
| `web/` | The UI, in TypeScript |
| `npm/` | Launcher and platform packages (not there yet) |
| `xtask/` | Developer commands |
| `design/mockup/` | The approved preview of the UI |
| `docs/` | The design spec and the plans |

## For contributors

You need [rustup](https://rustup.rs) and Node 22.12 or later. `rustup toolchain install`
installs the Rust version that `rust-toolchain.toml` pins.

Rust checks, in the repository root:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`cargo protocol-types` writes the TypeScript protocol types to `web/src/protocol/`.
`cargo test` fails when they are out of date. Commit them with the Rust change.
Do not edit them by hand.

UI, in `web/`:

```sh
npm ci
npm run check
npm run typecheck
npm test
npm run build
```

Test files are written by a developer command:

```sh
cargo xtask gen --dataset events --size 1GiB
```

It prints where it wrote the file and what is in it. `cargo xtask gen --help`
lists the options.

## Documents

- [Design spec](docs/superpowers/specs/2026-12-23-bigjson-design.md)
- [Plans](docs/superpowers/plans/)

## Licence

[MIT](LICENSE)
````

- [ ] **Step 2: Check the links**

```bash
for p in docs/superpowers/specs/2026-12-23-bigjson-design.md docs/superpowers/plans LICENSE; do
  test -e "$p" && echo "ok $p" || echo "MISSING $p"
done
```

Expected:

```
ok docs/superpowers/specs/2026-12-23-bigjson-design.md
ok docs/superpowers/plans
ok LICENSE
```

- [ ] **Step 3: Check the generator command that the README names**

```bash
cargo xtask gen --help
```

Expected: exit code 0, and a help text that starts with the description of the command and a `Usage:` line that shows `--dataset`, `--size` and `--records`.

- [ ] **Step 4: Commit**

```bash
git add README.md
git commit -m "docs: add the README"
```

### Task 3: CI workflow

**Files:**
- Create: `.github/workflows/ci.yml`

**Interfaces:**
- Consumes: `rust-toolchain.toml` (part 1); the workspace; `cargo test --workspace`, which includes the test `typescript_types_are_up_to_date` in `crates/bigjson/tests/protocol_typescript.rs` (part 2); `cargo protocol-types`, which writes `web/src/protocol/index.ts` (part 2); the struct `HistoryEntry` in `crates/bigjson/src/protocol/files.rs` (part 2); `web/package-lock.json` and the npm scripts `check`, `typecheck`, `test`, `build` (part 4).
- Produces: the workflow `CI` with the jobs `rust` (check names `rust (ubuntu-24.04)`, `rust (macos-26)`, `rust (windows-2025)`) and `web`.

**The workflow cannot be proved before its first run on GitHub.** On your computer you can only check that the file is valid YAML and that the commands in it pass. Steps 4 to 8 are the real test.

**Which systems the `rust` job uses.** The expression in `matrix.os` reads the name of the event:

| Event | `github.event_name == 'pull_request'` | `matrix.os` |
|---|---|---|
| `pull_request` | true | `["ubuntu-24.04"]` |
| `push` (to `main`) | false | `["ubuntu-24.04", "macos-26", "windows-2025"]` |
| `workflow_dispatch` | false | `["ubuntu-24.04", "macos-26", "windows-2025"]` |

**When it runs.** A pull request or a push to `main` that changes only documents (files under `docs/`, or `.md` files) starts no run. One document is an exception: the conditions cases file, which a test of `bigjson-core` compares with its copy. A manual run always runs.

GitHub's documentation ([workflow syntax](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax), `on.<pull_request|pull_request_target>.<paths|paths-ignore>` and "Filter pattern cheat sheet", read 2026-12-23) says:

- `paths` may hold patterns with `!`, if it also holds at least one without.
- The order matters. A matching `!` pattern after a positive match excludes the path. A matching positive pattern after it includes the path again.
- `**/README.md` matches a `README.md` anywhere, also in the root. So `**/*.md` covers the root `README.md`.
- When a workflow is skipped by a path filter, its checks stay "Pending". A pull request that *requires* those checks cannot be merged.

**What a run costs.** These are estimates. Prices per minute in a private repository: Linux x64 $0.006, Windows $0.010, macOS $0.062. These minutes are assumptions, not measurements; each job is counted in whole minutes:

| Run | Minutes assumed, filled cache | Cost | Minutes assumed, empty cache | Cost |
|---|---|---|---|---|
| Pull request | Linux 4, `web` 2 | $0.04 | Linux 8, `web` 2 | $0.06 |
| Push to `main`, or manual | Linux 4, macOS 5, Windows 8, `web` 2 | $0.43 | Linux 8, macOS 8, Windows 14, `web` 2 | $0.70 |

A change to documents only costs nothing. The plan of the account includes $12 (Free) or $18 (Pro and Team) each month. Without a payment method, runs are blocked when that amount is used up.

- [ ] **Step 1: Write the workflow**

**File: `.github/workflows/ci.yml`**

```yaml
# Format, lint, test and build.
#
# The repository is private, so every minute is paid for. Price per minute:
# Linux $0.006, Windows $0.010, macOS $0.062 (ten times Linux).
# A pull request therefore runs the Rust checks on Linux only: about $0.04 a run.
# A push to main and a manual run add macOS and Windows: about $0.40 a run, most
# of it macOS. Both figures are estimates with a filled build cache.
name: CI

# A change to documents only starts no run. Patterns are checked in order, so
# the last one brings one document back: a test of bigjson-core compares its copy
# of the conditions cases with that file. A manual run has no filter.
on:
  pull_request:
    paths:
      - '**'
      - '!docs/**'
      - '!**/*.md'
      - 'docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json'
  push:
    branches: [main]
    paths:
      - '**'
      - '!docs/**'
      - '!**/*.md'
      - 'docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json'
  workflow_dispatch:

# A newer run for the same branch or pull request cancels the older one.
concurrency:
  group: ${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: true

permissions:
  contents: read

jobs:
  rust:
    strategy:
      # A failure on one system does not stop the others: one run then shows
      # which systems are broken, and no second paid run is needed to find out.
      fail-fast: false
      matrix:
        # A pull request: Linux only. A push to main or a manual run: all three.
        os: ${{ fromJSON(github.event_name == 'pull_request' && '["ubuntu-24.04"]' || '["ubuntu-24.04", "macos-26", "windows-2025"]') }}
    runs-on: ${{ matrix.os }}
    timeout-minutes: 30
    defaults:
      run:
        # Also on Windows, so that every step is written once.
        shell: bash
    steps:
      - uses: actions/checkout@v7

      # Without a name, rustup installs the toolchain of rust-toolchain.toml.
      - name: Install the Rust toolchain
        run: rustup toolchain install

      # After the toolchain: the compiler version is part of the cache key.
      - uses: Swatinem/rust-cache@v2

      - name: Format
        run: cargo fmt --all --check

      - name: Lint
        run: cargo clippy --workspace --all-targets -- -D warnings

      # This also fails when the generated TypeScript types in web/src/protocol/
      # are out of date (the test protocol_typescript).
      - name: Test
        run: cargo test --workspace

  web:
    # The result does not depend on the system, so Linux, the cheapest, is enough.
    runs-on: ubuntu-24.04
    timeout-minutes: 10
    defaults:
      run:
        working-directory: web
    steps:
      - uses: actions/checkout@v7

      - uses: actions/setup-node@v7
        with:
          node-version: 24
          cache: npm
          cache-dependency-path: web/package-lock.json

      - run: npm ci
      - run: npm run check
      - run: npm run typecheck
      - run: npm test
      - run: npm run build
```

- [ ] **Step 2: Check that the file is valid YAML**

```bash
ruby -ryaml -e 'YAML.load_file(ARGV[0]); puts "ok"' .github/workflows/ci.yml
```

Expected:

```
ok
```

This checks the YAML only, not the meaning of the keys and expressions.

- [ ] **Step 3: Run what CI runs, then commit**

In the repository root:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: the first prints nothing, the second ends with `Finished`, and every `test result` line of the third says `ok`.

In `web/`:

```bash
npm ci && npm run check && npm run typecheck && npm test && npm run build
```

Expected: exit code 0.

Then, in the repository root:

```bash
git add .github/workflows/ci.yml
git commit -m "chore: add the CI workflow"
```

- [ ] **Step 4: Push the branch and open the pull request**

```bash
git fetch origin
git branch --show-current
```

If this prints `main`, move the new commits to a branch and put the local `main` back:

```bash
git switch -c phase-0
git branch -f main origin/main
```

Then:

```bash
git push -u origin HEAD
gh pr create --base main --title "Phase 0: foundations" --body "Workspace, protocol types, test-file generator, web skeleton, CI, licence and README."
```

Expected: `gh` prints the address of the new pull request.

- [ ] **Step 5: See the run pass on Linux**

```bash
gh pr checks --watch
```

(If it says that no checks are reported, wait some seconds and run it again.)

Expected: exit code 0 and two passing checks, `rust (ubuntu-24.04)` and `web`. There is no macOS or Windows check on a pull request.

If a check fails, read the log with `gh run view --log-failed "$(gh run list --branch "$(git branch --show-current)" --limit 1 --json databaseId --jq '.[0].databaseId')"`, fix the cause, commit and push. The push starts a new run. If the jobs do not start and GitHub names billing or a spending limit as the reason, tell the owner.

**Branch names in Steps 6 to 8.** Your brief may say that you can push only one branch, and name it. Then use that branch wherever these steps say `ci-probe` or `ci-fix`, and put its name into the commands. If that branch already has an open pull request, stop and ask.

- [ ] **Step 6: After the owner has merged, see the run on `main` pass on all three systems (acceptance point 1)**

The owner merges the pull request. Do not merge it yourself, and do not push to `main`. Tell the owner that the checks pass, and ask for a merge commit, so that the commits stay as they are. Wait until it is merged. Then:

```bash
git switch main
git pull --ff-only
```

Then watch the run that the merge started:

```bash
RUN=$(gh run list --workflow ci.yml --branch main --event push --limit 1 --json databaseId --jq '.[0].databaseId')
gh run watch "$RUN" --exit-status
gh run view "$RUN" --json jobs --jq '.jobs[] | "\(.conclusion) \(.name)"'
```

Expected, in any order:

```
success rust (ubuntu-24.04)
success rust (macos-26)
success rust (windows-2025)
success web
```

This is acceptance point 1 of phase 0 (design spec, section 19).

If macOS or Windows fails, fix it on a branch named `ci-fix`. A pull request does not run those systems, so start a run of all three by hand before the owner merges (estimated $0.43): `gh workflow run ci.yml --ref ci-fix`. A manual run is possible only when the workflow is on `main`.

- [ ] **Step 7: Prove that stale generated types fail CI (acceptance point 2)**

Make a throw-away branch from the new `main`:

```bash
git switch main
git pull --ff-only
git switch -c ci-probe
git status --porcelain
```

Expected: the last command prints nothing.

Add a field to the protocol type `HistoryEntry`, and do **not** run `cargo protocol-types`. The field is optional and left out when empty, so every other test still passes and only the check of the types can fail:

```bash
perl -0pi -e 's/(pub struct HistoryEntry \{\n    pub text: String,\n    pub starred: bool,\n)/$1    #[serde(default, skip_serializing_if = "Option::is_none")]\n    pub probe: Option<bool>,\n/' crates/bigjson/src/protocol/files.rs
git diff --stat
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: `git diff --stat` shows one file with 2 insertions (if it shows nothing, the struct has changed: add the two lines to it by hand). The format and lint checks pass. The tests fail:

```text
test typescript_types_are_up_to_date ... FAILED
out of date in web/src/protocol/: {"index.ts"}. Run `cargo protocol-types` and commit the result
error: test failed, to rerun pass `-p bigjson --test protocol_typescript`
```

This commit must fail its tests. It is the one exception to the rule about passing checks, and it never reaches `main`. Commit it and open a draft pull request:

```bash
git add crates/bigjson/src/protocol/files.rs
git commit -m "test: change a protocol type without generating the TypeScript types"
git push -u origin ci-probe
gh pr create --draft --base main --title "Probe: CI must fail" --body "This run must fail. Never merge."
gh pr checks --watch
```

Expected: `gh pr checks` ends with a code other than 0. `web` passes, `rust (ubuntu-24.04)` fails. (The run costs an estimated $0.04.)

Check that it failed for the right reason:

```bash
gh run view --log-failed "$(gh run list --branch ci-probe --limit 1 --json databaseId --jq '.[0].databaseId')"
```

Expected: the failing step is `Test`, and its log has the line `test typescript_types_are_up_to_date ... FAILED` of the test `protocol_typescript`. If anything else failed, the probe has proved nothing: find out why.

- [ ] **Step 8: Remove the throw-away branch**

```bash
git switch main
gh pr close ci-probe --delete-branch
git branch --list ci-probe
git ls-remote --heads origin ci-probe
```

Expected: the pull request is closed, and the last two commands print nothing.

---

## Decisions made in this part

- `fail-fast: false` in the `rust` job: one run shows every broken system, so no second paid run is needed to find out.
- Time limits: 30 minutes for `rust`, 10 for `web`. This leaves room for an empty cache and stops a hanging job.
- The concurrency group is `<workflow>-<ref>`, also on `main`. A second merge cancels the run of the first, which saves money; the newest commit is always checked.
- The `rust` job sets `shell: bash` for all its steps, so that Windows runs the same lines.
- The check of the generated types is the test `protocol_typescript` inside the `Test` step, not a step of its own. It needs no git, and it also finds a removed or renamed type.
- The probe of acceptance point 2 adds an optional field to `HistoryEntry`. A required field would make other protocol tests fail first, and cargo would then not reach the check of the types.
- The probe runs in a draft pull request, so that it uses Linux only.
- The path filter skips documents. Do not make these checks *required* in the branch settings: a pull request that changes documents only could then never be merged.
- For phase 1: once package 1d embeds `web/dist` into the program, the `rust` job needs the built UI before it compiles. The phase 1 plan must change the workflow then.
- The README is in the order: what it is, state, layout, contributor commands, documents, licence. It marks `npm/` as not there yet.

## Checked

In a scratch copy of the skeleton with the files of parts 1, 2 and 3, and Rust 1.96.0:

- The YAML check of Task 3, Step 2: `ok`.
- The two JSON lists inside the `matrix.os` expression parse, and are the lists of the table in Task 3.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`: pass, no warning.
- The probe of Task 3, Step 7: format and lint pass, and `cargo test --workspace` fails in `typescript_types_are_up_to_date` only.
- `cargo xtask gen --dataset events --size 1MiB`: exit code 0. It prints the path, the bytes, the records, the broken lines and the counts of the rare cases.

Not checked:

- The workflow has not run on GitHub. The path filter, the expression, the runner labels, the actions, the cache and `rustup toolchain install` on the runners are unproved until Task 3, Steps 5 to 7. `actionlint` was not used.
- The five `web` commands of the job were run on macOS in the check of all five parts together, which the index of the plan records (`2026-12-23-bigjson-phase-0-foundations.md`). They have not run on a GitHub runner.
- The `gh` and push commands of Task 3.
- The run times and therefore the costs.
