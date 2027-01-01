# bigjson

bigjson opens JSON and JSONL files of any size in your browser, on your own computer.
You search and filter their records, and see them one, some or all at once.
You edit records one at a time or in bulk, and export what you need, also as a table.
It is one program, written in Rust, with no accounts and no telemetry.
Nothing leaves your computer.

In development. Nothing is published yet: there is nothing to install from npm.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/view-dark.png">
  <img alt="The page of bigjson: the open file and its fields at the left, and beside them the search, the button Filter, and the 399 records that match the filter for slow errors" src="docs/images/view-light.png" width="1000">
</picture>

## Install and start

Build it from the source. You need [rustup](https://rustup.rs) and Node 22.12 or later.

```sh not run: builds the program from the source
(cd web && npm ci && npm run build)
cargo build --release -p bigjson
```

The program is `target/release/bigjson`, written `bigjson` below: put that folder on your path,
or write the whole path. It prints a link and opens it in the browser, and runs until Ctrl+C.

<!-- after r: how to install: npm install -g @bigjson/cli, and the command is bigjson -->

The examples use files made by the repository:

```sh
cargo xtask gen --records 1000 --out events.jsonl
cargo xtask gen --records 50 --out monday.jsonl
cargo xtask gen --dataset orders --records 200 --out orders.json
```

## Ten things to do

**1. Open files**, by name, by folder, or what another program writes ([more](docs/guide/files.md)):

```sh
bigjson events.jsonl monday.jsonl orders.json
```

One file is shown first. **All files** in the sidebar shows the records of all in one list, and
the boxes choose some. `orders.json` is one object: its keys stand in the list, with their own
numbers.

**2. Search** all records for a text: type it in `Search the records`, or press `/`.

**3. Filter**: press `F`, choose `Code`, write the filter and press `Ctrl Enter`
([all of them](docs/guide/filter.md)):

```filters
level == "error" and latency_ms > 500
```

**4. Edit** a value: double-click it, type the new one as JSON, and press `Enter`.
Nothing changes in your file until you press `Save` ([more](docs/guide/edit.md)).

**5. Change many records at once**: search or filter first, then `⋮`, `Bulk edit`.

**6. Export** the records that are listed with `⋮`, `Export…`, or without the page
([more](docs/guide/export.md)):

```sh
bigjson export events.jsonl --filter 'level == "error"' --out only-errors.jsonl
```

**7. Make a table** with a query that says what to write of each record:

```sh
bigjson export events.jsonl --query '$.map(r => ({time: r.ts, who: r.user.id}))' --out who.csv
```

**8. Keep your work** in a session, with the files, the filter and the places
([more](docs/guide/sessions.md)):

```sh
bigjson --session api-errors events.jsonl
```

**9. Make a filter on a large file fast** with an index on a field, from 256 MiB on: in a
session, take `Index this field` in the card of the field ([more](docs/guide/sessions.md#indexes)).

**10. Look at a file on a server** through SSH, so that nothing is open to the network
([more](docs/guide/remote.md)):

```sh not run: needs a server
ssh -t -L 4191:127.0.0.1:4191 user@example.com 'bigjson --no-open --port 4191 /var/log/app.jsonl'
```

SSH is the safer way. With `--host` instead, there is no password: whoever has the link can
list every folder, open every file that you can read, and change or write files wherever you
can write. The link is `http://`, not encrypted, so whoever can read the traffic of the
network can read the key and the records.

## Limits

| Limit | What to do |
|---|---|
| No compressed files, and text must be UTF-8 | Unpack or convert the file first |
| A JSON document is read from its start on one core | A JSONL file has no such limit |
| Pending changes live in memory only | Save often |
| Save needs free disk space for a second copy of the file | Keep that much free |
| On Windows bigjson cannot save in place yet. There and on macOS only automated tests have saved files, and nobody by hand | `Save as…` |
| With several files in view there is no bulk change and no export | Show one file |
| English only, one user | |

All limits: [limits](docs/guide/limits.md). How fast it is: [speed and memory](docs/guide/performance.md).

## The guide

[Open files](docs/guide/files.md) · [search and filter](docs/guide/filter.md) ·
[edit and save](docs/guide/edit.md) · [export](docs/guide/export.md) ·
[sessions and indexes](docs/guide/sessions.md) · [a file on a server](docs/guide/remote.md) ·
[keys](docs/guide/keyboard.md)

## For contributors

[docs/contributing.md](docs/contributing.md) says how to build and test. The
[design spec](docs/superpowers/specs/2026-12-23-bigjson-design.md) says what bigjson is meant to do.

## License

[MIT](LICENSE)
