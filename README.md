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
