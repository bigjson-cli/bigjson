# bigjson phase 2, package 2g: joining — task list

Branch `claude/p2-2g-joining`. The section "Package 2g: Joining" of [the phase 2 plan](2026-12-23-bigjson-phase-2-filter.md) is the source; this list adds the order, the files and the decisions. It starts from the head of `claude/p2-2b-3-filtered-views`, which holds `main`.

Short names: `web/` paths are written without it. "The program" is the built `bigjson`.

## Order

1. Both servers say the same (task 1).
2. The mends for what the reviews of the server found, each with its own test first, each a commit (task 2a).
3. End to end (task 2b), then the targets (task 3), the README, and the acceptance.

`npm run contract` and `npm run e2e` run in the browsers that the machine has. Here that is Chromium only.

## Task 1: both servers say the same

Files: `contract/{contract.test.ts,servers.ts}`. The files are `events`, `users` and `orders` with 2,000 records, seed 0.

| Test | Input | Result |
|---|---|---|
| `filtered windows are equal` | ten conditions that both know, on `events` and `orders`, from both ends | equal records and `end` |
| `the last count is equal` | the same | equal `matched`, `total`, `broken` |
| `refused filters have the same code and span` | `level ==`, `(a == 1`, `a matches /(/` | equal |
| `an analysis is equal` | ten texts with a cursor | equal tokens and equal labels of the completions |
| `suggestions are of the same groups` | `users` | the same texts for `values` and `missing` |
| `the history is equal` | the three keys | equal lists |
| `a download has the name that the page suggests` (added) | files `events.log`, `a.b.jsonl`, `data`, `.hidden` of the program | the name of the download is the suggested name |

## Task 2a: what the reviews of the server found

Each is an end-to-end test; where the page is wrong, it is mended in a commit of its own.

| Test | File | Input | Result |
|---|---|---|---|
| `leaves counting when the file is cut` | filter | a large file, cut off while the count runs | no `counting…`, no Stop button, a message |
| `shows that a filter is being applied` | filter | `view.open` with a filter answers late (a held server) | `applying…` after `Enter`, then the records |
| `tells why a filter is refused without a place` | filter | a filter text above 1 MiB | the message without a column; the records stay |
| `shows an estimated number and then the exact one` | filter | a filter on a large file while it is indexed | `≈` numbers, then exact ones |
| `tells why a ninth download is refused` | export | nine downloads that nobody fetches | the message of the program |
| `stops a waiting export` | export | three exports, two held by size; `Cancel` | the dialog closes; nothing is written |
| `a download has the name that the page suggests` | export | `events.log` | the same name in the dialog and of the file |

## Task 2b: end to end

Files: `e2e/{filter,export}.spec.ts` (new), `e2e/{program,page}.ts`, `e2e/{keys,safety}.spec.ts`. The rows of the plan's task 2, under their names.

Unit tests of `web/test/` change only where a mend changes what they pin.

## Task 3: the targets

By hand, release build, 5 runs each, on a file of 2 GiB of `events`: a pass with a condition on two fields, one thread and all; 1,000 windows while it runs; the highest resident memory. The script lies outside the repository.

## Decisions left to the package

- **How the last line that matches is added:** the test copies the generated file of 2 GiB, appends the line with `appendFileSync` to the copy and renames it in place, once for a run; `xtask` is not changed. The shared 2 GiB file is not touched.
- **A slow count** (for `Cancel`, scrolling while it counts, a cut file): the file is dropped from the page cache first, as `drags to the end while indexing` does. These tests are skipped on macOS and Windows.
- **The history between two runs:** the second program gets the same data folder, so the same preferences.
