# Open files

bigjson opens JSON and JSONL files of any size in your browser, on your own computer. **Nothing leaves your computer** (see [what is sent where](remote.md#what-is-sent-where)). A JSONL file has one record on each line. A JSON file is read as one JSON document, and each item of its list, or each key of its object, is a record.

The rest of the guide: [edit and save](edit.md) · [filters](filter.md) · [export](export.md) · [sessions](sessions.md) · [a file on a server](remote.md) · [limits](limits.md) · [speed and memory](performance.md)

## Start

bigjson has no released package yet, so build it from the source. You need Rust and Node.js.

```sh not run: builds the program from the source
(cd web && npm ci && npm run build)
cargo build --release -p bigjson
```

The program is `target/release/bigjson`. The guide writes it as `bigjson`: put that folder on your path, or write the whole path.

<!-- after r: how to install: npm install -g @bigjson/cli, and the command is bigjson -->

`bigjson --help` lists every option, and `bigjson --version` prints the version.

```sh
bigjson --version
```
```text
bigjson …
```

## Example files

The examples in this guide use files made by the repository itself:

```sh
cargo xtask gen --records 1000 --out events.jsonl
cargo xtask gen --dataset orders --records 200 --out orders.json
cargo xtask gen --records 50 --out logs/monday.jsonl
cargo xtask gen --records 50 --out logs/old/sunday.jsonl
```

## Open a file from the terminal

```sh
bigjson events.jsonl
bigjson events.jsonl orders.json
```

bigjson prints a link and opens it in your browser. It runs until you press Ctrl+C. With `--no-open` it only prints the link.

A folder in place of a file opens the dialog that opens files, at that folder. Without any file, the page starts empty.

```sh
bigjson logs
bigjson --no-open events.jsonl
```

## Open many files

`--from-dir` opens the JSON and JSONL files of a folder: those whose names end with `.json`, `.jsonl` or `.ndjson`. With `--recursive`, also those of its subfolders, but not of hidden ones, of `node_modules` or behind symbolic links.

```sh
bigjson --from-dir logs
bigjson --from-dir logs --recursive
```

`--from-file` opens the files that a JSON file names. Relative paths count from the folder of that file. An item can be a path, or a path with the format to read it as.

<!-- file: manifest.json -->
```json
["events.jsonl", {"path": "logs/monday.jsonl", "as": "jsonl"}]
```

```sh
bigjson --from-file manifest.json
```

With a list on piped data, `--from-pipe=paths` takes one path on each line, and `--from-pipe=paths0` takes paths with a zero byte after each, as `find -print0` writes them.

<!-- file: list.txt -->
```
events.jsonl
orders.json
```

```sh
bigjson --from-pipe=paths < list.txt
```

```sh not run: find, ls and git need a shell
find . -name '*.jsonl' -print0 | bigjson --from-pipe=paths0
ls -t logs/*.jsonl | bigjson --from-pipe=paths
git ls-files -z '*.json' | bigjson --from-pipe=paths0
```

The command line opens at most 150 files, however they are named. They are the first 150 in the order in which you give them; those of a folder count by name, the folder's own files before those of its subfolders. The others are left out, and bigjson says so in the terminal and on the page.

## One, some or all files at once

When two or more files are open, the sidebar lists them under **All files**, each with a box. One open file stands under **File**, without a box. After opening several, one of them is shown first; a click on **All files** shows all. The records of all files in view stand in one list, one file after the other in the order of the sidebar, with a thin line between two files. The records of a file that is one object are its keys, with their own numbers. The status bar names the file and the record under the mouse, such as `events.jsonl · record 5` or `orders.json · key number 2`, else that of the first line.

| Click on | What happens |
|---|---|
| The name of a file | Only this file is in view, however often you click it. Shift, Ctrl and ⌘ change nothing |
| The box at its start | The file is added to the files in view, or removed from them. One file always stays in view |
| A box with Shift | Every file from the last one that you clicked to this one is added |
| The name **All files** | All files are in view |
| The box of **All files** | All files are in view. Once more: back to the files before |

The title says `2 files`, or `All 5 files`. The search and the filter stay with every choice. To zoom into a list of a record leaves only that file in view, and Backspace brings the files back. A file that becomes one object, or a list again, when it is read again stays in view with the others.

Each file says its size, and while a search or a filter narrows the list, how many of its records match and their size, such as `13 match · 4.8 KB`. **All files** has the sums: in records when one of the files is a list, and in keys when all are objects. The list of fields is headed `Fields of 2 files`, with the share of the records that have each field. Of an object these are the fields of the values of its keys. When a part of the list cannot be read, **Try again** stands there.

Everything else about a record works as with one file: expanding, copying, zooming in, **Go to** and [editing](edit.md#several-files-at-once). **Expand levels** and **Collapse all** act on all files in view. A bulk change and an export are for one file: **Bulk edit** and **Export…** are in the menu **⋮** (**More**) only while one file is in view.

## Read what another program writes

```sh not run: needs a cluster
kubectl logs -f my-pod | bigjson --from-pipe
```

Without `--from-pipe`, bigjson does not read piped data. With it, the data shows while it arrives, under the name `stdin`.

```sh
bigjson --from-pipe < events.jsonl
```

- bigjson writes the data to a copy of its own, so it can be larger than your memory. The copy is deleted when you close the file or save it under a name, and when bigjson ends, and Ctrl+C does not ask about it. In a [session](sessions.md) it stays.
- A JSON document opens only when all of it has arrived. Lines show while they arrive, from the second one on. With `--as jsonl` the first one shows at once.
- Closing `stdin` in the page asks first, because the data cannot be read again. The other program is not stopped.
- To keep it, use **Save as…** (see [edit and save](edit.md)).

## Open files in the page

**Open…** in the top bar, the plus beside **Files** in the sidebar, or the keys Ctrl O (⌘ O on a Mac) open the dialog **Open files**. It lists folders and JSON files; **All files** shows every file. You can type a path, and choose several files at once. **Recent** lists the files opened last.

You can also drop files on the page. A browser does not tell a page where a dropped file is, so bigjson looks for it on the disk by its name, size, time and content. When it finds it, the file is opened where it is, and changes go to your file. When it does not, you can paste its full path, or choose **Open a copy (needs … free)**. Changes then go to the copy, not to your file. A dropped folder cannot be opened: choose its files, or use `--from-dir`.

## JSON or JSONL

A name that ends with `.jsonl` or `.ndjson` is read as JSONL. Any other file is JSONL when its first line is one JSON value and more follows; else it is one JSON document. `--as json` or `--as jsonl` decides for the files of the command line and for piped data.

```sh
bigjson --as jsonl events.jsonl
```

When a file was read the wrong way, start bigjson again with the file and `--as`. In a session too: give the name of the session, `--as` and the file, and the session keeps the format. A JSON document with a syntax error also has the button **Reopen as JSONL** [beside the error](#broken-records).

## Show a file in its folder

The menu of a file in the sidebar (the button **More**) has **Show in Finder** on macOS, **Show in Explorer** on Windows, or **Open the folder** on Linux. On macOS and Windows the file is selected there. When the file was deleted or moved, its folder opens.

The button **More** is missing where that would be of no use: when bigjson runs on another computer ([over SSH or with `--host`](remote.md)), on a Linux without a desktop, and for a copy that bigjson keeps, of a dropped file or of piped data.

## Very large files

A file of any size shows at once. bigjson reads it in the background to know where every record starts. Until then the record numbers are marked `≈`, because they are estimates.

- In a JSONL file you can jump anywhere with the scrollbar or with **Go to** (the key `G`), also while it is read.
- The scrollbar and the percentage in the status bar show the place in the bytes of the list. In a list of up to 400 records, or matches, they show the place among the lines that you see: a collapsed record is one line, however large it is.
- A JSON document is read from its start on one processor core, and you cannot scroll past the part read so far.
- A record above 1 MiB opens in parts. A large list inside a record shows with its size and count, and you can **Zoom in** to read it.

## Broken records

A line that is not valid JSON, or not UTF-8, is shown as raw text with the reason. A blank line is broken with the reason `empty line`. A filter does not match a broken record, unless it asks for one: see [filters](filter.md#broken-records).

In a JSON document a syntax error ends the list. The records before it show, with the place and the reason of the error, and **Reopen as JSONL** when the file may have one value on each line.

A file that is UTF-16 or UTF-32, or starts like a binary file, is refused. bigjson reads UTF-8.

## A file that changes on the disk

| What happened | What bigjson does |
|---|---|
| A JSONL file has new lines at its end | They are added, and a short message says how many records. The page does not move |
| The file was deleted | A message above the records. bigjson still shows what it had open, and **Save as…** writes it elsewhere |
| The file changed in any other way | A message above the records with **Reload**. With pending changes, see [edit and save](edit.md#when-something-goes-wrong) |

## Close a file

The button at a file in the sidebar closes it. Nothing on the disk changes. With pending changes, bigjson asks first. In a session, closing a file removes it from the session.

## When a file does not open

bigjson says why in the terminal and in the page, and opens the others. When none of the files can be opened, it ends with exit code 1. With `--session` it starts all the same, and the session lists the files with the reason.

```sh
bigjson missing.json
```
```text exit: 1
No file at …
None of the files can be opened
```
