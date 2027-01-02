# Contributing to bigjson

[What bigjson is](../README.md) · [the user guide](guide/files.md) · [how filters, queries and schemas work, exactly](reference/filters.md)

## Layout

| Folder | What it holds |
|---|---|
| `crates/bigjson-core` | Everything about files and records. No network, no async. |
| `crates/bigjson` | Command line, HTTP and WebSocket server, file browsing, preferences, embedded UI |
| `web/` | The UI, in TypeScript |
| `npm/` | Launcher, package names and the smoke test of the npm packages |
| `xtask/` | Developer commands |
| `vendor/` | Code of others with a change of ours: [`vendor/README.md`](../vendor/README.md) says which and why |
| `design/` | The design system and every screen; how they stay up to date: [`design/README.md`](../design/README.md) |
| `design/mockup/` | The first approved preview of the UI |
| `docs/` | The website (`index.html`), the user guide, the references of the languages, the feature maps, the measurements |
| `local.sh`, `Dockerfile.*` | Building and testing on your own computer |

## Everything with one command

`./local.sh` builds and tests bigjson on your own computer and publishes nothing. macOS runs at
home, the other systems in Docker.

| Command | What it does |
|---|---|
| `./local.sh build` | The page and the program for this computer |
| `./local.sh build-all` | The programs for macOS, Linux and Windows, without a test |
| `./local.sh test` | The tests on this computer: Rust, page, browser. It goes on after a failure, and lists what failed at its end |
| `./local.sh retest` | Only the parts that failed the last time: of the Rust tests each group with a failure, of the browser tests each failed one |
| `./local.sh linux` | Docker: both Linux programs, and the Rust tests for this computer's kind of chip |
| `./local.sh windows` | Docker: `bigjson.exe`, without a test: Docker on a Mac runs no Windows |
| `./local.sh mac-intel` | The program for Macs with an Intel chip, on a Mac |
| `./local.sh all` | `build-all`, and the tests of `test` and `linux` |
| `./local.sh clean` | Deletes what the builds leave behind: `target/`, `web/dist/`, `web/node_modules/` and what Docker keeps for bigjson. The programs in `dist/` stay |

The programs land in `dist/<system>/`. You need [rustup](https://rustup.rs), Node 22.12 or later, and
for Linux and Windows a running Docker with about 20 GB of free disk. The programs that npm ships
come from `.github/workflows/release.yml`, not from here.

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

The design in `design/` is always that of the page. `npm test` compares its style
sheets, and this compares every screen:

```sh
npm run design
```

A change of the look, or of what a screen shows, changes the design in the same pull
request: `npm test -- test/design.test.ts -u` and `npm run design -- -u` write it
again. [`design/README.md`](../design/README.md) has the rest.

The program and the page together are tested in `web/`, after `npm run build`
and `cargo build --release -p bigjson`:

```sh
npm run contract   # the demo server, a JavaScript engine and Python agree with the program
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

## The feature maps

`docs/spec/<feature>/map.md` and `docs/flows/*.json` say what bigjson does, from the code alone.
Their form is in [`docs/spec/FORMAT.md`](spec/FORMAT.md).

- A change to the logic of a feature updates its map and its flow in the same change.
- When a function changed, read it again, correct the lines that name it, and then write the lock
  again: `node docs/spec/tools/lock.mjs <feature>`. For a flow, look at each picture first and name
  it: `node docs/spec/tools/lock.mjs <flow> <picture>`. Never write a lock without reading.
- Before every release both of these must name no error:

```sh
node docs/spec/tools/check.mjs
node --test docs/spec/tools/*.test.mjs
```

- After a release set the new `release` line in each map, and build the page of the flows again
  with `node docs/spec/tools/page.mjs`.

## The website

GitHub Pages builds it from `docs/` with Jekyll: `docs/index.html` is the first page, and the guide
on it is `docs/guide/` itself. `docs/_config.yml` names what stays out. To look at it on your
computer, with Ruby:

```sh
cd docs
printf 'source "https://rubygems.org"\ngem "github-pages", group: :jekyll_plugins\n' > Gemfile
bundle install && LANG=C.UTF-8 bundle exec jekyll serve
```

The `Gemfile` is only for your computer: git passes over it.

## The pictures of the README

`docs/images/view-light.png` and `view-dark.png` show `events.jsonl` of
`cargo xtask gen --records 20000 --out events.jsonl` with the filter
`level == "error" and latency_ms > 500`. Take them again when the page changes. After
`npm run build` in `web/` and `cargo build --release -p bigjson -p xtask`, in `web/`:

```sh
npm run pictures
```

Two runs on one computer write the same bytes: the time that the count took is shown as
`0.0 s`. `BIGJSON_CHROMIUM` names another browser, as above, and `BIGJSON_BIN`
another program.
