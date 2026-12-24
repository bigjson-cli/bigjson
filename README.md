# bigjson

bigjson opens JSON and JSONL files of any size in a web UI on your own computer.
Records can be filtered by conditions, checked against a JSON Schema, and edited
one at a time or in bulk. It is one Rust program.

## State

In development. Version 0.1, the read-only viewer, and the filter and export of
version 0.2 are built but not published yet: there is nothing to install from npm.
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
  bigjson ends. A JSON document opens when all of it is here.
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
