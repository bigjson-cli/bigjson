# bigjson

bigjson opens JSON and JSONL files of any size in a web UI on your own computer.
Records can be filtered by conditions, checked against a JSON Schema, and edited
one at a time or in bulk. It is one Rust program.

## State

In development. Version 0.1, the read-only viewer, the filter and export of version
0.2, sessions, field indexes and stages are built but not published yet: there is
nothing to install from npm.
To run it, build it as under "For contributors".

## Start

Once it is published:

```sh
npx bigjson [OPTIONS] [FILES]...
```

From a build of this repository:

```sh
target/release/bigjson big.jsonl
```

bigjson prints a link and opens it in the browser. It runs until Ctrl+C.
Without files the page is empty: open them there, or drop them on it.
`--no-open` only prints the link, and `--help` lists all options.

There are four ways to give files, and they go together:

```sh
bigjson a.json b.jsonl                          # by name
bigjson --from-file manifest.json               # ["a.json", {"path": "b.log", "as": "jsonl"}]
bigjson --from-dir logs --recursive             # the JSON and JSONL files in a folder
kubectl logs -f my-pod | bigjson --from-pipe    # what another program writes
```

- Paths in a manifest count from its folder. Without `--recursive`, `--from-dir`
  leaves out the subfolders.
- `--from-pipe` shows the data while it arrives, from a copy that is deleted when
  bigjson ends, unless a [session](#sessions) is open. A JSON document opens when
  all of it is here.
- `--from-pipe=paths` reads a list of files instead, one on each line:
  `ls -t logs/*.jsonl | bigjson --from-pipe=paths`. With `=paths0` they end with a
  zero byte: `git ls-files -z '*.json' | bigjson --from-pipe=paths0`.
- More than 100 files need `--yes`. More than 500 are refused, except by name.

## Filter and export

Press `/`, type a condition and press `Enter`. While the list of completions is
open, `Enter` takes the chosen one, and a second `Enter` applies the filter.

```text
level == "error" and latency_ms > 500
msg contains "timed out"
status in [500, 502, 503]
missing(trace_id)
```

The status bar shows the matches as they are counted; `Cancel` there stops the
count and the search. `Search on`, or scrolling on, starts the search again from
the same place. The two buttons beside the input show your recent filters and the
syntax, and the suggested conditions below can be clicked (Shift-click adds one
with `and`). The [conditions reference](docs/superpowers/specs/2026-12-23-bigjson-conditions-reference.md)
describes the whole language.

`Export…` writes the matching records to a path, or downloads them, as JSONL or as
a JSON array. A JSON array leaves broken records out and says how many. With
`--read-only` there is only the download.

## Stages

A stage is a filter on what the filter before it has left. So you can narrow a file
step by step, go back to any step, and start another way from there:

```text
All records                      2,000
└─ level == "error"                 62
   ├─ service == "api"              29
   └─ the rest                      33
```

Apply a filter and press `N`, or `Next stage` beside the filter. The filter becomes a
stage, the input is empty again, and the next filter searches only the records of that
stage. `Ctrl Enter` (`⌘ Enter` on a Mac) applies and makes the stage in one step. The
line above the filter shows the way from `All records` to where you are: click a part
to go back to it. The panel `Stages` in the sidebar shows all of them as a tree; `T`
goes there. In its menu you can rename a stage, edit its filter, which changes
everything below it, too, and delete it. The export writes the records of the stage on
the screen.

**The rest** of a stage, in the same menu, has the records that its filter did not
match. So you can put one kind of record after the other aside until nothing is left.
It is not the same as `not (…)`: a broken line has no `level`, so neither
`level == "error"` nor `not (level == "error")` finds it, and a filter cannot look into
a record above 64 MiB at all. The rest has both, so a stage and its rest are always all
records of the stage above.

`Copy as one filter` gives a stage, with all stages above it, as one condition that you
can use anywhere.

- Each file, and each list inside a JSON document, has a tree of its own, with at most
  500 stages, 20 below each other. A count that is not known yet shows `…` until you
  look at the stage.
- **Stages are kept in a [session](#sessions)**, with their names and the place in each,
  also after a crash. Without a session they are there until you close the file or
  bigjson ends.
- A session has room for the stages of 20 lists in each file, and for 64 MB in all. For
  stages that have no room bigjson shows a message, and they are gone when you close the
  file, leave the session or end bigjson.

## Sessions

A session is a named piece of work. It remembers the open files, their filters and
stages, the places you were at, the filter history and the indexes, so you can go on where you
stopped, also after a crash. Without one, bigjson remembers only recent files, recent
filters and the look of the page.

```sh
bigjson --session "api errors" events.jsonl     # makes it, or opens it and adds the file
bigjson --session "api errors"                  # goes on where you stopped
bigjson --sessions                              # lists them
```

In the page, the button beside the name `bigjson` saves the open files as a session,
switches to another one and leaves it. `Shift S` lists all sessions, to open, rename,
duplicate and delete them. All tabs of the browser show the same session.

- A large file opens at once with exact record numbers, because its record index is
  kept in the session. A file that has changed since is read again, and one that has
  moved can be found again in the page.
- A session is open in one bigjson at a time. A second one is refused.
- **A folder given with `--from-dir`, or a manifest, is not read again** when the
  session opens: it has the files that were there. Run the same command again with
  `--session` to add what is new.
- What comes through `--from-pipe` in a session, and dropped files that were copied,
  stay in the session until you close the file or delete the session.
- Closing a file takes it out of the session. Your own files are never deleted.
- Sessions are not encrypted. They hold paths and filters, and their indexes and
  copies hold values from your files. On Linux and macOS only your user can read them.

`Storage…` in the menu of the session button shows what sessions, indexes and copies
take, and clears what is not needed.

### Sessions in a project

Sessions are kept in your data folder. `--session-dir` keeps them somewhere else,
such as in a project:

```sh
bigjson --session-dir ./sessions --session "api errors" logs/a.jsonl
```

Paths of files inside the project, the folder around `sessions`, are stored relative
to it, so the project can be moved or shared with its sessions. bigjson writes a
`.gitignore` into the folder, unless one is there. It leaves out `indexes`, `copies`
and `lock` of every session, because indexes and copies hold values from your files.
The state itself, `session.jsonl`, with its paths and filters, is not left out.

When somebody else made a session, bigjson opens only its files inside the project
by itself. It lists the others and asks first, and it builds all indexes anew.

## Indexes on fields

A filter reads the whole file. An index on the fields that it names saves that. It is
made only when you ask for it: press `I`, or `Index this field` in the card of a
field, or take the offer in the status bar after a slow filter. Indexes are kept in a
session, and are offered for files, and for lists in a JSON document, from 256 MiB on.
A filter that was answered from one says `· index` in the status bar. Its result is
always the same as without.

Measured on 10 GB of log lines (29.5 million records) on a cloud machine with 4
virtual cores at 2.1 GHz, one run each:

| Filter | Without an index | With one |
|---|---|---|
| `level != "info"` | 9.0 s | 0.15 s |
| five minutes of `ts` | 10.4 s | 0.11 s |

Building both indexes took 10.8 seconds and at most 35 MB of memory. They take about
1.1 GB on the disk, nearly all of it for the timestamps.

**They are good for** fields with few different values, numbers and dates, and most
of all for files that are larger than your memory.

**They do not help**

- a rare literal text, such as `user.id startswith "da28"`: without an index bigjson
  skips records without the text already, so an index saves no computing time, only
  reading from the disk. `startswith` on an indexed field is no faster than without;
- a filter that searches the whole record (`"timeout"`), or one that reads another
  field without an index and joins it with `or`;
- files below 256 MiB, which are filtered in about 0.2 seconds anyway.

When a file grows, its index grows with it. When it changes in any other way, its
indexes are built again. A file that was changed and then got its old content and its
old time back while an index was being built can leave a wrong index behind:
`Rebuild all…` makes all indexes of a file anew. All indexes on fields together take
at most 50 GB.

## Layout

| Folder | What it holds |
|---|---|
| `crates/bigjson-core` | Everything about files and records. No network, no async. |
| `crates/bigjson` | Command line, HTTP and WebSocket server, file browsing, preferences, embedded UI |
| `web/` | The UI, in TypeScript |
| `npm/` | Launcher, package names and the smoke test of the npm packages |
| `xtask/` | Developer commands |
| `design/mockup/` | The approved preview of the UI |
| `docs/` | The design spec and the plans |

## For contributors

You need [rustup](https://rustup.rs) and Node 22.12 or later. `rustup toolchain install`
installs the Rust version that `rust-toolchain.toml` pins.

The program holds the page of `web/`, so build the page first and the program
second:

```sh
(cd web && npm ci && npm run build)
cargo build --release
```

Without the page the program still builds, and says so in the browser. Tests that
need the page are then left out; with `BIGJSON_REQUIRE_PAGE=1` they fail instead.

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

The program and the page together are tested in `web/`, after `npm run build`
and `cargo build --release -p bigjson`:

```sh
npm run contract   # the demo server answers as the program does
npm run e2e        # in Chromium, Firefox and WebKit
```

The browsers come from `npx playwright install`; one is chosen with
`npm run e2e -- --project=chromium`.
Where the installed Chromium is another build than the one Playwright asks for,
name its program: `BIGJSON_CHROMIUM=<path to chrome> npm run e2e -- --project=chromium`.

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
