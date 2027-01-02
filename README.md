# bigjson

**Work with huge JSON and JSONL files on your own computer.** Open one file of many gigabytes, or a
whole folder of files at once, and search, filter, edit and export them in your browser.

[Website](https://bigjson-cli.github.io/bigjson/) · [Guide](https://bigjson-cli.github.io/bigjson/guide/files.html)

```sh not run: starts the program from npm
npx @bigjson/cli big.jsonl
```

- **Very big files.** The first records of a 10 GB file are there in less than 0.1 seconds, and a
  filter on it takes less than 40 MB of memory.
- **Many files at once.** Read a whole folder as one list, with one search and one filter for all.
- **100% local.** No account and no telemetry. Nothing leaves your computer.
- **Careful with your files.** Nothing in a file changes until you press `Save`.
- **No code needed.** Search, or build a filter with a few clicks.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/view-dark.png">
  <img alt="The page of bigjson: the open file and its fields at the left, and beside them the search, the button Filter, and the 399 records that match the filter for slow errors" src="docs/images/view-light.png" width="1000">
</picture>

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

It needs Node 18 or later and runs on macOS (Apple and Intel), Linux (x64 and arm64) and Windows
(x64). It prints a link and opens it in the browser, and runs until Ctrl+C. To build it from the
source instead, see [contributing](docs/contributing.md).

The examples use files that a checkout of the source makes. Your own files do as well:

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

**9. Look at a file on a server** through SSH, so that nothing is open to the network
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

All limits: [limits](docs/guide/limits.md).

## The guide

[Open files](docs/guide/files.md) · [search and filter](docs/guide/filter.md) ·
[edit and save](docs/guide/edit.md) · [export](docs/guide/export.md) ·
[sessions](docs/guide/sessions.md) · [a file on a server](docs/guide/remote.md) ·
[keys](docs/guide/keyboard.md)

## For contributors

[docs/contributing.md](docs/contributing.md) says how to build and test.

## License

[MIT](LICENSE)
