# bigjson phase 1, package 1i: joining — task list

Branch `claude/p1-1i-joining`. The section "Package 1i: Joining" of [the phase 1 plan](2026-12-23-bigjson-phase-1-viewer.md) is the source; this list adds the order, the files and the decisions.

Short names: `web/` paths are written without it. "The program" is the built `bigjson`.

## Order

The tasks of the plan, in this order: 1 (one test for both servers), 2 (end to end), then two mends (7), then 3 (workflow), 5 (packages, acceptance), 6 (targets). Task 4 (allocator) is last and depends on the machine.

## Task 1: one test for both servers

Files: `contract/{servers.ts,contract.test.ts}`, `vitest.contract.config.ts`, `package.json` (script `contract`), `tsconfig.e2e.json`.

The files are those of `cargo xtask gen --records 2000` (seed 0) for `events`, `users` and `orders`, below `target/gen/contract/`.

| Test | Input | Result |
|---|---|---|
| `the first and last windows are equal` | 200 records from `fraction` 0 down and from `fraction` 1 up, for `events`, `users` and the list `orders` | equal records, and an equal `end` |
| `windows by number are equal` | `number` 1, 1,000, 2,000 and 9,999 in `events` | equal records |
| `zoom into orders is equal` | a view on the member `orders`, then on `lines` of its first item | the same kind, number of records and texts |
| `an opened record is equal` | `record.get` for 20 records of each file and for one value in them | equal texts without the white space at their end |
| `refusals have the same code` | a view that is not there, a path to a number, an unknown record, a file that is not there | `not_open`, `container_gone`, `bad_id`, `not_found` from both |
| `the profile has the same fields and types` | `profile.get` for `users` | the same paths with the same types |

Compared are `text`, `valid`, `reason`, `number`, `key` and the codes.

## Task 2: end to end

Files: `e2e/{page.ts,program.ts,scroll.spec.ts,zoom.spec.ts,open.spec.ts,safety.spec.ts,keys.spec.ts}`, `playwright.config.ts`, `package.json` (script `e2e`, `@playwright/test` 1.66.1), `package-lock.json`.

| Test | File | Input | Result |
|---|---|---|---|
| `shows the first screen` | scroll | 100,000 events | record 1 on top; no `t=` in the address; no console message |
| `scrolls without a jump` | scroll | 200 wheel events down and up | the same top row |
| `drags to the end while indexing` | scroll | a file of 2 GiB, the thumb dragged down at once | the last record while the status bar says `indexing`; fails with that reason when the index is done first |
| `goes to a number` | scroll | `G`, `50000`, `Enter` | record 50,000 on top and current |
| `follows a growing file` | scroll | 5 lines appended | the notice, and the new last record |
| `reloads a replaced file` | scroll | another file renamed over it, `Reload` | the new records |
| `zooms in and back` | zoom | `orders.json`, scroll in `orders`, `Backspace`, zoom in again | the same top row and open records |
| `row actions` | zoom | `Copy value`, `Copy path`, `Copy record as JSON`, `Zoom in`; the clipboard functions replaced | the texts as in the file; one more breadcrumb level |
| `opens by double click` | open | the Open dialog | the file is open |
| `opens a dropped file` | open | a `File` made from a file of the start folder | the original's path in the top bar; no copy |
| `offers a copy` | open | a dropped file that is nowhere on disk, `Open a copy` | its records |
| `keeps the settings` | open | theme, wrap, depth; a new start | the same; `data-theme` is in the HTML |
| `says that it stopped` | open | the program ended | `bigjson stopped.` within 7 s |
| `the default link opens` (added) | open | a start without `--port` | the page shows the records (the default port is 4190, which the Fetch standard lists as refused) |
| `shows HTML as text` | safety | `<script>`, `<img onerror>` in keys, values, a broken line, the file name | text only; no mark on `window` |
| `the policy holds` | safety | the pages of a session | no violation of the security policy |
| `every shortcut` | keys | each key of the shortcuts dialog | its action |
| `opens a large record in parts` (added) | zoom | a record above 1 MiB | stubs; the large list opens on its own |
| `shows where a document breaks, and reopens it as lines` (added) | zoom | a document with a syntax error | the error row; after `Reopen as JSONL` the lines |

## Task 7: two mends between packages

Each with a test that fails first, each a commit of its own.

| Fault | Files | Test and result |
|---|---|---|
| A zoomed container shows `indexing` without a count that grows: `Place` (1f-1) has no count, the status bar (1g) cannot show one (UI reference, section 9) | `src/{files,session,statusbar}.ts` | `test/statusbar.test.ts`, `a zoomed container that is indexed shows its count`: the count grows, then `indexed` |
| Two late texts within one frame move the rows (`#keepPlace` returns early before the frame) | `src/scroller.ts` | `test/scroller.test.ts`, `two texts within one frame do not move the rows` |

## Task 3: the workflow

`.github/workflows/e2e.yml`: a pull request that touches `crates/`, `web/`, `Cargo.*` or the workflow: Linux, Chromium, `npm run contract` and `npm run e2e`. A push to `main` and a manual run: Linux with three browsers; macOS and Windows only when the manual run asks. Screenshots of failed tests are uploaded.

## Task 5: the packages and the acceptance

- `.github/workflows/release.yml`: smoke level `start`. Not started.
- `test/start-command.test.ts`: `the start command names the package`.
- `crates/bigjson/tests/windows.rs`: the mark of `the_profile_of_a_file` is deleted.
- `README.md`: how to start it.
- The steps of "Acceptance" that this machine allows.

## Task 6: the targets

The first four rows of the spec's table "Targets" on a 2 GiB file, measured with a script outside the repository.

## Task 4: the allocator

Needs the target `x86_64-unknown-linux-musl` and a C compiler for it. When they are not on the machine, nothing is added and the report says how to measure it.

## What differs from the plan

- `drags to the end while indexing`: a 2 GiB file in the page cache is indexed in about 0.15 s, faster than a drag. The test drops the file from the page cache and opens it from the loaded page. Only Linux can be asked for that, so the test is skipped on macOS and Windows.
- `the default link opens` runs in Chromium only: Firefox and WebKit refuse port 4190. The default port waits for a decision of the owner.
- Still open: `indexing N%` for a zoomed container (UI reference, section 9). The protocol gives no end of a container before its index is done, so there is nothing to take a share of. The count grows; the text stays `indexing`.
- Task 4 was not done: the machine has no musl target and no C compiler for it.
- `biome.json`: the Playwright rules, which the new dependency switches on, are off for `test/` and `contract/`.

## Decisions left to the package

- **Which files the tests share:** `e2e/program.ts` writes the files that several tests use once for the whole run, below `target/gen/e2e/`, made by `cargo xtask gen`; files that a test changes are copies in the test's own folder. The contract test has its own folder.
- **How a test waits for a finished frame:** no test waits a fixed time. A test waits for what the frame shows (a row with a number, a text), with the polling assertions of Playwright. Where it must know that the rows have stopped moving, it reads the top row after two animation frames until two readings are equal.
- **The port:** tests pass `--port 0`, so that the system gives a free port that no browser refuses. One test starts without `--port`.
- **The browser:** `BIGJSON_CHROMIUM`, when set, is the Chromium that the tests start; for a machine whose installed Chromium is another revision than the one of `@playwright/test`.
