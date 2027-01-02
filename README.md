# bigjson

**Work with huge JSON and JSONL files on your own computer.** Search, filter, edit and export them in
your browser.

- **Very big files:** a 10 GB file shows its first records in less than 0.1 seconds, and a filter
  takes less than 40 MB of memory.
- **Many files at once:** up to 150 files in one list, with one search and one filter.
- **100% local:** nothing leaves your computer. No account, no telemetry.

```sh not run: starts the program from npm
npx @bigjson/cli big.jsonl
```

[Website](https://bigjson-cli.github.io/bigjson/) · [Guide](https://bigjson-cli.github.io/bigjson/guide/files.html)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/view-dark.png">
  <img alt="The page of bigjson: the open file and its fields at the left, and beside them the search, the button Filter, and the 399 records that match the filter for slow errors" src="docs/images/view-light.png" width="1000">
</picture>

## Contents

- [How fast it is](#how-fast-it-is)
- [Install and start](#install-and-start)
- [Ten things to do](#ten-things-to-do)
- [Limits](#limits)
- [The guide](#the-guide)
- [Contribute](#contribute)

## How fast it is

Measured with a file of 10 GB and 29.5 million records, on 4 cores under Linux:

| What | Time |
|---|---|
| Open the file, to the first records | 16 ms |
| Jump anywhere in it | 3 ms |
| Filter all records, when each must be read as JSON | 9.1 s |
| Change a value in a million records, and save | 9.1 s |
| Copy the file with `cp`, to compare | 15.3 s |

A file of 100 GB works too. All numbers, and how they were taken: [speed and memory](docs/guide/performance.md).

## Install and start

```sh not run: installs the program from npm
npm install -g @bigjson/cli
bigjson big.jsonl
```

Node 18 or later, on macOS and Linux (x64 and arm64) or Windows (x64). It opens in the browser and runs until Ctrl+C.

## Ten things to do

The examples use test files that a checkout of the source makes. Your own files do as well:

```sh
cargo xtask gen --records 1000 --out events.jsonl
cargo xtask gen --records 50 --out monday.jsonl
cargo xtask gen --dataset orders --records 200 --out orders.json
```

**1. Open files**, by name, by folder (`--from-dir logs`), or what another program writes
([more](docs/guide/files.md)):

```sh
bigjson events.jsonl monday.jsonl orders.json
```

**All files** in the sidebar shows them in one list, and the boxes choose some.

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

**9. Look at a file on a server** through SSH, so that nothing is open to the network
([more](docs/guide/remote.md)):

```sh not run: needs a server
ssh -t -L 4191:127.0.0.1:4191 user@example.com 'bigjson --no-open --port 4191 /var/log/app.jsonl'
```

With `--host` instead, there is no password and no encryption: whoever has the link can read and
write your files. So prefer SSH.

## Limits

| Limit | What to do |
|---|---|
| No compressed files, and text must be UTF-8 | Unpack or convert the file first |
| A JSON document is read from its start on one core | A JSONL file has no such limit |
| Pending changes live in memory only | Save often |
| Save needs free disk space for a second copy of the file | Keep that much free |
| On Windows bigjson cannot save in place yet | `Save as…` |
| With several files in view there is no bulk change and no export | Show one file |

All limits: [limits](docs/guide/limits.md).

## The guide

[Open files](docs/guide/files.md) · [search and filter](docs/guide/filter.md) ·
[edit and save](docs/guide/edit.md) · [export](docs/guide/export.md) ·
[sessions](docs/guide/sessions.md) · [a file on a server](docs/guide/remote.md) ·
[keys](docs/guide/keyboard.md)

## Contribute

[How to build and test](docs/contributing.md). License: [MIT](LICENSE).
