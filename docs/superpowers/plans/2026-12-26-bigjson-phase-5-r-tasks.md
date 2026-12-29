# bigjson phase 5, package r: task list

**Package:** "Package r: Release checks" of `2026-12-26-bigjson-phase-5-hardening.md`, taken forward for the first release, `0.2.0`. Branch `claude/p5-r-release`, from `fa71cb9`.

**Goal:** a list that the owner can go through in an hour, and a command that does all of it that a machine can. No version is raised, no tag is made, nothing is published, no name is looked up on the registry of npm.

## Decisions

- **One licence file for each platform.** `node npm/check.mjs --write-licences <DIR>` writes `<DIR>/<platform>/THIRD-PARTY.txt`, beside the program of that platform; `cargo xtask npm` takes it from there and ends when it is missing. The crates differ by platform, and the check that reads the packages cannot also be the one that makes them.
- **What stands in it:** each crate that `bigjson` needs on that platform (normal dependencies, also those that only the compiler runs: rather one too many), the Rust standard library, musl on Linux, and the three fonts. The page has no npm package in it: `web/package.json` has no `dependencies`, and the check fails when that changes and nothing is said about it.
- **A licence is read, never guessed.** An unknown word, a missing licence and a crate without a licence text for which there is no standard text all fail.
- **OFL-1.1 fits for the fonts** and for nothing else.
- **Three results:** `ok`, `FAILED`, and `not run` with its reason. A check that this machine should be able to do and could not counts as failed for the exit code. `look` marks what somebody else must do, or a warning; it does not change the exit code.
- **The tables of `docs/measurements/`** are a warning for this release. `cargo xtask guide` is left out: package q does not exist.
- **The secrets check knows home folders of all systems,** not only that of this machine: the programs are built on five others.
- **No new crate, no npm package.** The archive is read in the script, as `smoke.mjs` does.

## Task 1: Windows and macOS, as far as Linux can see

- [x] Clippy with all tests for `x86_64-pc-windows-gnu` and `aarch64-apple-darwin`
- [x] Read the tests; mend those that cannot hold there, each with its reason; list what may be a real fault
- [x] Commits `test: …` / `fix: …`

## Task 2: the licences

- [x] `npm/licences.mjs` with its tests: terms with `OR`, `AND`, `/`, parentheses; an unknown one fails
- [x] `cargo xtask npm` puts the file into each platform package
- [x] Commit `feat: put the licences of others into each platform package`

## Task 3: the check

- [x] `npm/check.mjs` and `npm/test/check.test.mjs`: each check fails on a folder that was made wrong for it
- [x] Commit `feat: check the packages before a release`

## Task 4: the workflow

- [x] The paths of the build machine go out of the programs; the check runs before `smoke`
- [x] Every step that Linux can run, by hand
- [x] Commit `chore: check the packages in the release run`

## Task 5: the document

- [x] `docs/releasing.md`
- [x] Commit `docs: say how a release is made`

## Task 6: end

- [x] each guard taken out once; join `main`; all checks; one push; the report
