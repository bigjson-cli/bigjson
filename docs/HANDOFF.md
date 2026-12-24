# bigjson: hand-off

Written 2026-12-24 (UTC). Repository `nullseal/bigjson`. `main` after wave 2 of phase 2x is `d2b2d59d0ec2ecb1704b07bf0c0f523fd5b5db37` (plus this file).

## Where things stand

| Phase | State |
|---|---|
| 0 Setup | merged |
| 1 Viewer | merged |
| 2 Filter | merged (last follow-up: pull request 50). No acceptance report yet. |
| 2h Load files (`--from-file`, `--from-dir`, `--from-pipe`, close and find files in the page) | merged (pull requests 48, 52) |
| 2x Sessions and field indexes | design and plan merged (pull request 51); waves 1 and 2 merged (`s`: pull requests 54, 55; `c`, `w`, `a`, `b`: 57 to 60). Wave 3 is running. |
| 3 Editing, 4 Schema check, 5 Hardening | not planned, not started |

Authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md` (with the Conditions reference and the UI reference beside it).
Plans: `docs/superpowers/plans/` (phase 2: `2026-12-23-bigjson-phase-2-filter.md`; phase 2x: `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`).

## In flight

The owner gave the word to go on with phase 2x. Wave 3 runs in four cloud sessions, started from `d2b2d59`: `d` and `e1` on Opus, `f` and `g` on Sonnet. Each pushes once and reports to the coordinator.

Left open by the last reviews (not blocking, not started):
- Memory guess of filters: long paths of positions (`a[0][0]…`) are guessed about 5 times too low; five rules have no test; a client that never closes its old views can hold up to three times the 1 GiB limit.
- Memory guess of filters, from the fourth review: it is a tenth to a twentieth of the real memory for a class or an optional character behind a separator in a repeated group, such as `/-1(-\d){30}x/`. A hundred of these took 831 MB where 101 MB were guessed. Needs a follow-up.
- Package `s`: `saved_sessions.rs` has `#![allow(dead_code)]` for the whole module; package e1 removes it.
- Two older tests of the page fail by time under heavy load: `many texts to mark are spread over turns` (`marks.test.ts`), `row elements are kept for a while` (`scroller.test.ts`). The end-to-end test `keeps the record on top` (`filter.spec.ts`) can read an estimated number; package j mends it.
- `crates/bigjson/tests/sources.rs` and `tests/pipe.rs` fail clippy on Windows and macOS (an unneeded `mut`, unused imports); package e1 mends them.

## What comes next (not started)

Phase 2x by its plan: 11 packages in 6 waves. Running: wave 3. What wave 2 leaves for the later packages: `docs/superpowers/plans/2026-12-24-bigjson-phase-2x-notes-from-wave-2.md`.

| Wave | Packages |
|---|---|
| 1 | `s` seams (merged) |
| 2 | `a` columns and conditions, `b` saved record indexes and pass, `c` sessions on disk, `w` tab state and demo server (merged) |
| 3 | `d` field indexes on disk, `e1` sessions from the command line, `f` session pages, `g` index pages (running) |
| 4 | `e2` switching, sessions from open files, storage |
| 5 | `h` field indexes in the server |
| 6 | `j` joining |

Then: the phase 2 acceptance report, and phases 3, 4, 5, each planned (plan into `docs/` through a pull request) and then built.

## How the work is run

- One cloud session per package, started from `main`, on its own branch `claude/<phase>-<id>-<name>`. It gets the full brief, works test-first from the plan, pushes **once** at its end, and reports to the coordinator.
- The coordinator checks the commits, opens the pull request (`gh api`, REST only), has it reviewed by an Opus subagent on a detached worktree, sends must-fixes back to the same session, and merges with a merge commit.
- Models: as the plan says per package; reviews always on Opus.
- Finished sessions are archived.

## Rules of the owner (in force)

- Commits only as `ltmin` (set with `git config --local` in each checkout; never `--author` or the `GIT_*` variables). No name or mail with `claude` or `anthropic`. Cloud sessions see a hook asking to re-author commits because GitHub shows them as "Unverified": they do not.
- Commit messages: one line with a prefix, no line about any tool. Pull request texts likewise (the platform appends its own footer; it cannot be removed).
- Never push to `main`; no tag, no release, no publish to npm or crates.io; no other repository; nothing under `design/`; no personal data or secrets in files.
- Never look up the package name on the npm registry; never start a workflow by hand; the paid release run waits for the owner.
- **No test runs on GitHub.** The workflows "CI" (id 465661512) and "End to end" (id 466014273) are disabled; "Release" is manual. Re-enable only at the owner's word. GitHub Actions also refused jobs for an account billing reason.
- If the network refuses a download: stop and report the host name.
- Spec changes are allowed through pull requests. Merging by the coordinator is allowed.

## What the proof does and does not cover

- Everything since the pass-locks package (pull request 44) was proven on **Linux only**, in cloud sessions and reviews, with **Chromium only**.
- Never run since then: Windows, macOS, Firefox, WebKit. File locks and file times on Windows, and the handle limit on macOS, were judged by reading.
- Nothing above 10 GB was measured.

## Open decisions for the owner

Each stands at the default named until he says otherwise.

**Phase 1 and 2**
- Default port 4190 is refused by Firefox and Safari. Recommended: 4191 to 4290. Not changed.
- Marks on JSON text; three spec places (sections 15 and 20 shares without `≈`; section 4 "blocking threads"; the first page's status line).
- The 1 GiB limit for open filters, and 1 GiB for all small filters together (chosen by the coordinator).
- Pass order "fewest chunks first" departs from the phase 2 plan.
- Patterns such as `(?-u:\B)` now follow `find`, not `is_match`.
- Percentages are written `0.1%` (UI reference), where the approved preview writes `0.10%`.
- The phase 2 plan's own 10 questions.

**Load files (2h)**
- The copy of piped data is deleted when bigjson ends. Default: yes.
- More than 100 files need `--yes`; 500 is a hard limit. Default: keep.
- `Find a file`, `Close N files`, `Close the others`. Default: keep.
- In phase 3, Save on piped data leads to "Save as". Default: yes.

**Sessions and field indexes (2x)**: the plan's "Questions for the owner" has 15. The main ones:
- Build this phase before editing (phase 3). Default: yes.
- No field index offered below 256 MiB. Default: yes.
- All field indexes in one sessions folder limited to 50 GB; building stops there, nothing is deleted.
- Sessions are unencrypted; indexed values from the files lie in the session folder. With `--session-dir` in a project, bigjson writes a `.gitignore` there.
- A second bigjson on the same session is refused.
- Keys `Shift S` (sessions) and `I` (indexes).

**Decided by the coordinator in wave 2** (each stands until he says otherwise):
- `session.save` gets an optional field `session`, so that a tab that has not heard of a switch cannot write into the new session. Package e2 does it. The other way would be a guard in the server alone.
- What a session leaves out when it is saved is asked with `Locked::refused()`; package e1 must call it. A return value that cannot be forgotten would change a seam.
- Stricter than the spec: no project where the folder around contains the home folder, or contains or lies inside bigjson's data folder. The spec should say so.
- An existing `.gitignore` is never touched, also when it is empty. A session state above 500,000 values, or with a field twice in one object, counts as damaged.
- The summary of a column answers "true for all" also for ranges of numbers; the spec names only dates. The review judged it sound. The spec should get the line.
- Up to 64 open records of a chunk are read one by one (the plan's first number was 16, left to a measurement).
- A field index is refused for `inside` first, then `small`, then `session`.
- No field of the protocol says that a file changed since the session was used, so the banner of UI reference 15 has no source yet. Package e1 is asked to provide one or to report.

## Checks only the owner can do

- A real 10 GB file (open, scroll, filter, cancel a search).
- Dropping a file from Downloads; the clipboard in Safari.
- The paid `release.yml` run and everything about npm.
- GitHub billing, if runs on GitHub are wanted again.

## Housekeeping

- Remote branch `claude/exciting-euler-h6pwrl` holds only a probe commit. It must never be merged and can be deleted.
- About 45 merged `claude/…` branches remain on the remote.
- Known, not fixed: a panic inside a container's own answers is still unguarded in the pass.
