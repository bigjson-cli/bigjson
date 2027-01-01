# bigjson: design

Date: 2026-12-23. Status: Approved by the owner on 2026-12-23. Corrected the same day while phase 0 was planned; section 23 lists every correction.

Companion documents:

- [Conditions reference](2026-12-23-bigjson-conditions-reference.md): the filter language in full.
- [UI reference](2026-12-23-bigjson-ui-reference.md): every screen, control, shortcut and color of the approved preview, in the words of the product.

## For the owner

**What bigjson is**

1. A tool that opens JSON and JSONL files of any size in your browser, on your own computer.
2. You start it with `npx @bigjson/cli big.jsonl`, choose files in a dialog, or drop them on the page.
3. Scrolling stays smooth anywhere in a file. You can filter records, check them against a JSON Schema, and edit them one at a time or in bulk.
4. Nothing in a file changes until you press Save.
5. Nothing leaves your computer: no accounts, no telemetry, no update check.

**Decisions waiting for you.** Each default applies unless you say otherwise.

| | Question | Default |
|---|---|---|
| a | npm names | `bigjson`, platform packages under `@bigjson`. Nobody has checked that they are free, and npm may refuse the plain name (from memory: `big-json` exists, and names that differ only by punctuation are refused). Fallback: a name under your npm scope, which still installs the command `bigjson`. |
| b | License | MIT |
| c | Platforms | macOS (Apple and Intel chips), Linux (x64 and arm64), Windows (x64) |
| d | Will the GitHub repository be public by the first release? | No default; needed before the first release is published. If it stays private: each build minute costs 0.006 US dollars on Linux, 0.010 on Windows and 0.062 on macOS (checked on 2026-12-23), so pull requests are tested on Linux only ([section 18](#18-testing)); and npm does not support its "provenance" proof of where a package was built. A public repository pays nothing for builds. |

**Limits of version 1** (approved)

1. Save writes a new copy beside the file, then swaps it in. It needs free disk space equal to the size of the new file.
2. Pending changes live in memory. They are lost if bigjson is killed or crashes. It warns before quitting, in the terminal and in the browser.
3. No compressed files (`.gz`, `.zst`).
4. Text must be UTF-8. UTF-16 and UTF-32 files are refused with a clear message.
5. A single JSON document is read from its start on one processor core, and you cannot scroll past the part read so far. JSONL files have neither limit.

Smaller limits are in [section 20](#20-limits).

**What differs from the preview you approved** (full table in [section 15](#where-the-product-differs-from-the-preview))

- Record numbers are estimates marked `≈` until a file is indexed.
- The filter also works on the members of an object.
- A bulk change waits for the complete count.
- Bulk edit is also offered in Schema check.
- Patterns follow Rust's rules (no look-around, no back-references), and filters can calculate.
- Very large records open in parts.
- Settings and filter history are kept between runs.
- Percentages count bytes, not records. In a list of at most 400 records, or matches, the place counts the lines as they are expanded now.
- A single JSON document cannot be scrolled past the part read so far.

**Phases** (approved; 0.2x was asked for by the owner later)

| Release | You can |
|---|---|
| 0.1 Viewer | open, scroll, collapse, expand and zoom into files |
| 0.2 Filter | filter, count, see suggestions, export matches |
| 0.2x Sessions | keep files, filters and indexes in a named session, and index fields so that filters on them need not read the file |
| 0.2y Queries | export what a query makes of the records, as JSONL, JSON, CSV or TSV, also from the command line without the page |
| 0.2z Stages | filter step by step, go back, branch, and see all stages of a file as a tree that the session keeps |
| 0.3 Editing | edit records singly and in bulk, undo, save |
| 0.4 Schema check | find records that break or fit a schema |
| 1.0 | rely on it: speed work, very large files, accessibility, documentation |

**Changed since the first design talk**

- Files are read piece by piece, not "memory-mapped". A memory map crashes the program when another program shortens the file, and on Windows it would block Save.
- No SolidJS and no CodeMirror. The approved preview works without them, so it is carried over as it is, with fewer parts from outside.
- The server analyzes the filter text (colors, errors, completions), so the language is written once.

**Changed after your approval:** corrections found while phase 0 was planned in detail, and while phases 1 and 2 were planned and built. On 2026-12-24 the owner added more ways to give files on the command line ([section 13](#13-command-line)). [Section 23](#23-changed-after-approval) lists each one.

---

The rest of this document is for implementers.

## Words used here

| Word | Meaning |
|---|---|
| record | One item of the list on screen: a line of a JSONL file, an item of an array, or a member of an object |
| container | A list of records: a file, or any array or object inside it |
| zoom | To make a container inside a record the one on screen |
| collapse | To close a record or a value to one line; expand opens it |
| anchor | The place on screen: a record, a line in it, and the pixels of that line already scrolled past |
| window | A run of neighboring visible records that the server sends to the UI |
| spec | What a view shows: everything, a filter, or a schema check |
| session | A named set of files with their filters, places and indexes, kept on the disk (section 14a) |
| record index | Where each record starts (section 6) |
| field index | The values of one field, kept so that a filter need not read the file (section 8a) |
| view | One container shown with one spec, for one browser tab |
| chunk | A piece of a container that is indexed or tested as one job |
| pass | Testing every record of a container against a spec |
| overlay | The ordered list of pending changes, laid over the file when records are read |
| frozen set | The records a bulk change applies to, fixed when the change is added |
| identity | Size, modification time, and hashes of the start and end of a file |
| stub | A closed stand-in for a large value: it shows size and number of children |

These are the words of this document. What a user reads is said in the words of the dictionary, [`crates/bigjson-text/words.toml`](../../../crates/bigjson-text/words.toml), by the [style guide](2026-12-26-bigjson-style-guide.md): there a container is a "list", a member a "key" and a condition a "filter".

KiB, MiB and GiB are powers of 1,024. "Broken" means: not one valid JSON value, or not valid UTF-8.

"The preview" is always the approved UI preview in `design/mockup/`.

**Decision** marks a detail that the design talk left open and this document settles.

## 1. Purpose

bigjson opens JSON and JSONL files of any size in a web UI on the user's own computer. Several files can be open at once. They are given on the command line, piped in, chosen in a file dialog, or dropped on the page. Records can be filtered by conditions, checked against a JSON Schema, and edited one at a time or in bulk. It is one Rust program, started with `npx @bigjson/cli` or installed with `npm install -g @bigjson/cli`.

Not in version 1: use by several people or over the internet; compressed files; encodings other than UTF-8; a jq-compatible query language; a table view; plugins; languages other than English.

## 2. Settled by the owner

1. **Editing.** Single records: a value, a key, the whole record as JSON, insert, duplicate, delete, undo and redo. Bulk, on all records that match the current filter: set, remove or rename a field, delete the records. Export of the matching records. Changes are pending until Save.
2. **Architecture.** A local Rust server. `npx @bigjson/cli` starts it and opens the browser. Files are read in place.
3. **Filter.** A short typed language called Conditions. A Schema check mode, delivered after the filter.
4. **Languages.** The UI is TypeScript; everything else is Rust.
5. **Preview.** The UI preview in `design/mockup/` is approved. It is the reference for layout and behavior; since 2026-12-29 the look comes from the owner's design system ([UI reference](2026-12-23-bigjson-ui-reference.md)), which is in [`design/`](../../../design/README.md) with every screen.
6. **Name.** The tool and its command are called `bigjson`.
7. **Limits.** The five limits of version 1 on the first page.
8. **Phases.** Delivery in phases, each a usable release (section 19).
9. **Repository.** `bigjson-cli/bigjson` on GitHub. It is public.
10. **Sessions and indexes.** Named sessions that remember files, their filters, places and indexes, in the user's data folder or in a folder that the user gives. Indexes on fields that the user picks. Both are managed in the page. Asked for after the approval; sections 8a and 14a.

## 3. Waiting for the owner

The open questions, a to d, and their defaults are in the table on the first page. Implementers work with the defaults. Question d has no default. Only publishing waits for it, and for the check of the npm names in question a. Package 1h (npm packages and release workflow) can be built before the answers: it keeps the package name in one place, and packing the packages needs no account.

## 4. Parts

```text
 browser tab                          bigjson (one process)
+----------------------+   HTTP      +-------------------------------+
| web/ (TypeScript)    |<------------| crates/bigjson                |
|  panels, scroller    |  static,    |  command line, HTTP, WebSocket|
|  window cache        |  up/download|  file browsing, embedded UI   |
|  protocol client     |<----------->|  async (tokio)                |
+----------------------+  WebSocket  +---------------+---------------+
                          JSON       blocking threads| rayon pool
                                     +---------------v---------------+
                                     | crates/bigjson-core           |
                                     |  source  jsonl  scan  doc     |
                                     |  cond  formats  profile       |
                                     |  schema  pass  overlay  save  |
                                     +---------------+---------------+
                                                     | positioned reads
                                                files on disk
```

| Part | Does | Used through | Depends on |
|---|---|---|---|
| `crates/bigjson-core` | Everything about files and records. No network, no async. | Rust functions, from `crates/bigjson` | no other part |
| `crates/bigjson` | Command line, HTTP and WebSocket server, file browsing, preferences, embedded UI | The `bigjson` program; a library entry point for tests | `bigjson-core`, the built files of `web/` |
| `web/` | The UI | A browser; talks only the protocol of section 12 | the generated protocol types |
| `npm/` | Launcher and platform packages | `npx @bigjson/cli`, `npm install -g @bigjson/cli` | the built binaries |
| `xtask/` | Developer commands: `gen` writes test files, `npm` assembles the npm packages | `cargo xtask <command>` | `bigjson-core` for `gen` only |

The core runs on blocking threads. Passes run on (cores − 1) threads of their own, at least 1, so one core stays free for answers to the UI.

Modules of `bigjson-core`:

| Module | Does | Used by calling it for | Depends on |
|---|---|---|---|
| `limits` | Holds every number of this document | constants | none |
| `span`, `truth`, `kind`, `cancel`, `record`, `path`, `error` | The words that the other modules share: byte spans, three-valued logic, kinds of files and values, the cancel signal, record ids, paths, errors with their codes | types | none, except `path`: `record` |
| `source` | Reads bytes at an offset; takes and compares identities; refuses a file that is not UTF-8 and finds where the first record starts (steps 1 and 2 of opening, section 6) | "read n bytes at offset", "identity now", "where does the first record start" | `error`, `kind`, `span` |
| `scan` | JSON scanner over bytes in memory. Its validation is also the kind `json` of the filter language. | validate a value; pick named fields with their byte spans; list the children of a container | `kind`, `path`, `span` |
| `container` | The trait for a list of records. `jsonl` and `doc` implement it. | "which records are near this place", "how far is the index" | `cancel`, `error`, `kind`, `record`, `scan`, `source`, `span` |
| `jsonl` | Line index and its cache | record number ↔ byte offset; neighbors of a record | `cancel`, `container`, `error`, `kind`, `source` |
| `saved` | The seal, and the folder of a file's indexes in a session | "is this mine", "for which state of the file is this" | `error`, `source` |
| `column` | The values of one field in one chunk, and their summary | "add this value", "read these bytes" | `cond` for how values compare, `kind` |
| `fields` | Field indexes on the disk: building, following growth, answering a chunk | "index these fields", "what do the indexes say about this chunk" | `column`, `cond`, `container`, `pass`, `saved` |
| `query` | Reads, analyzes and runs a query ([section 11a](#11a-export-with-a-query)) | "read this text", "what does it make of this record", "which columns" | `scan`, `cond`, `kind` |
| `table` | The bytes of a format: JSONL, JSON, CSV, TSV | "write this output" | |
| `doc` | Decides the kind of a file (steps 3 to 5 of opening; step 4 needs the scanner). Containers inside a JSON value, zoom. The text of records for both kinds of file, and the outline of a large record. | the same questions as `jsonl`, for a container path; "draw this record", "read this value" | `cancel`, `container`, `error`, `kind`, `path`, `scan`, `source` |
| `formats` | Format tests such as email or uuid | "is this text an email" | none |
| `cond` | Conditions: lexer, parser, editor analysis, planner, evaluator | "compile this text", "does this record match" | `error`, `kind`, `path`, `truth`; `profile`, as plain data for completions |
| `profile` | Sampling, field list, suggestions, schema inference | "profile this container", "infer a schema" | `cancel`, `container`, `error`, `formats`, `path` |
| `schema` | Schema check | "compile this schema", "violations of this record" | `formats`, `scan` |
| `overlay` | Pending changes, undo and redo, frozen sets | "this record as it looks now" | `scan` |
| `pass` | Chunk order, matches, counts, density | "start this pass", "next match from here" | `jsonl`, `doc`, `overlay`; the test on a record is handed in, so it does not depend on `cond` or `schema` |
| `save` | Writer, swap, conflict check, export | "save", "save as", "export" | `source`, `jsonl`, `doc`, `overlay` |

For the modules whose interfaces phase 0 fixes (all but the last four), the column "Depends on" lists what those interfaces use. The code behind them adds to it: `cond` will use `scan` and `formats`, and `profile` will use `scan`. Any module may use `limits`.

Modules of `crates/bigjson`: `cli`, `server` (HTTP routes and access checks), `protocol` (message types), `session` (one per WebSocket: requests, views), `files` (the open files, shared by all tabs), `browse` (`fs.*`, drop, upload), `prefs`, `saved_sessions` (named sessions on the disk, section 14a), `assets` (the embedded UI), `failure` (one error type for everything that is reported to a page), `folders` (where the cache, the copies and the preferences lie), `sources` (which files a manifest, a folder or a list of paths names), `pipe` (the copy of standard input).

Intended crates: clap, axum (with its WebSocket support), tokio, serde, serde_json (with raw values), rayon, memchr, regex, jsonschema, notify, rust-embed, directories, open, ts-rs, sha2, mimalloc (the musl allocator is slow with many threads; a benchmark must confirm this), proptest, criterion. Names and versions were checked on 2026-12-23. See section 22.

Added for phase 1: `if-addrs` 0.16.0, used by `crates/bigjson` to list the computer's network addresses for `--host 0.0.0.0` and `--host ::`. Checked on 2026-12-23: it is the newest version, its license is MIT OR BSD-3-Clause, and it builds with Rust 1.96.0 on macOS arm64. Linux and Windows are not checked.

Added for phase 2: `regex-automata` 0.4.19, a part of `regex`, used by `bigjson-core` so that a search with a regular expression can be stopped.

Phase 2x adds no crate. `roaring`, a compression crate and a memory map were looked at and are not needed (section 8a).

The fonts of the page are from outside: Poppins (`@fontsource/poppins` 6.0.0) and Lora (`@fontsource/lora` 6.0.1), both under the SIL Open Font License 1.1. Their files are in `web/src/fonts/`.

## 5. Records, containers, ids

- A JSONL file is a container whose records are its lines. In a single JSON document the root value is a container: the records of an array are its items, the records of an object are its members.
- **Decision:** a document whose root is neither an array nor an object is a container with that value as its only record.
- **Lines.** Every line of a JSONL file is a record, also a blank or broken one. The record number is the line number, starting at 1. A final newline does not make one more record. `\r\n` line ends are accepted and kept.
- **Zoom.** Any array or object inside a record can become the container on screen. The breadcrumb shows every level.
- **Container path.** A list that leads from the file down to the container. `[]` is the file itself. Otherwise the first entry is a record id and the others are keys (text) and array positions (numbers, from 0): `["8421376", "items", 3]`. Keys mean the names in the opened file, before pending changes.
- **Containers inside a container. Decision:** a record of a container that is not the file itself is named by its position or key, not by its id. The path of a value inside the record `r`, reached by `steps`, is:

  | Container on screen | Path |
  |---|---|
  | the file, `[]` | `[r.id, ...steps]` |
  | a list at `path` | `[...path, r.number - 1, ...steps]`; its numbers are exact, because it is indexed from its start |
  | an object at `path` | `[...path, r.key, ...steps]` |

  A member whose name is very long or not valid UTF-8 cannot always be reached this way: see [section 20](#20-limits).

- **Record id.** The byte offset of the record's first byte in the file as it was opened. For a line that is the first byte of the line; for an array item, the first byte of the value; for an object member, the opening quote of its key. It is known anywhere in the file without an index, and does not change until Save.
- **Ids of inserted records.** `<id>+<n>`: the id of the record it follows, plus a sequence number `n` counted per file. **Decision:** `<id>` is always a record of the file. A record inserted after another inserted record uses the same `<id>`, and the overlay keeps the order. A record inserted at the start is `start+<n>`. Ids travel as text and the UI never computes with them. Between two answers of the server, the order in the answer is the only order.
- **Record number.** Exact once the index has reached the record. Until then the UI shows an estimate marked `≈`: byte offset divided by the average record size so far. An inserted record has no number until Save; the UI shows `new`.
- **Scrollbar.** The server sends with every record its byte offset in the file as it was opened (`at`). The thumb position is that offset within the container's byte span; until the container's end is known, the end of the file is used. An inserted record has the offset of the record it follows, and 0 at the start. So the scrollbar works before indexing or counting ends, and in a list that stays long a filter never moves it. In a list of at most 400 records, or matches once these are counted, the thumb stands for the place in the lines instead: see "Scrollbar" in the UI reference.
- **Duplicate keys.** Both members are shown. A path always names the last one, as in the filter. **Decision:** inside a record, a member that a path does not name can be changed only by editing the whole record, which works up to 1 MiB. In a larger record it cannot be changed. In an object that is itself the container on screen, each member is a record with its own id and can be edited directly. In the UI, line keys get an occurrence number, because two lines would otherwise have the same key.
- **Duplicate keys in a very large object. Decision:** in an object whose text is larger than 64 MiB, a path names the first member with that name. The text of an object is everything from `{` to `}`, both included. Finding the last one would mean reading the whole object before a zoom opens. No filter reads such an object, because a record above 64 MiB is not tested, so a path and a filter never disagree about a record that both can read. The rule depends only on the bytes of the file, never on how far an index is.
- **What a path cannot reach.** A path can name only one of the members with a duplicated name, so opening a stub or zooming into the other one leads to the member that the path names.

## 6. Reading

### Bytes and identity

Files are read with positioned reads on a handle opened for shared access (on Windows: shared for reading, writing and deleting). Identity = size, modification time, SHA-256 of the first 64 KiB, SHA-256 of the last 64 KiB. For a file shorter than 64 KiB both hashes cover the whole file.

### Encoding and kind

Order of steps when a file is opened:

1. Look at the first 4 bytes. A UTF-16 or UTF-32 byte-order mark, or a zero byte among them, means the file is refused.
2. A UTF-8 byte-order mark is skipped and kept. The first record starts after it.
3. `--as` or the UI's choice decides the kind, if given.
4. Otherwise the content decides. If the first line is one complete JSON value and something other than white space follows after the newline, the file is JSONL.
5. Otherwise the extension decides. `.jsonl` and `.ndjson` (in any case) mean JSONL, anything else means a single document.

**Decisions:**

- If there is no newline in the first 64 MiB, step 5 applies. White space after the first line is looked at only within the first 64 MiB.
- An empty file is JSONL with no records, unless `--as` or the UI's choice says otherwise. A file that holds only a byte-order mark counts as empty.
- A zero byte among the first 4 bytes gives the message for UTF-16 or UTF-32 when the pattern of zero bytes fits one of them, otherwise "This file is not text. bigjson reads UTF-8 only."

So a one-line `.jsonl` file is JSONL with one record, and a `.jsonl` file with a broken first line stays JSONL. Without such an extension, both are taken for a document. The UI offers "Reopen as JSONL" and "Reopen as JSON" in the file's menu ([UI reference](2026-12-23-bigjson-ui-reference.md), sections 3 and 8), and "Reopen as JSONL" also in the error row of a document.

### JSONL index

- The file is cut into chunks of 4 MiB. A record belongs to the chunk it starts in.
- Per chunk bigjson keeps the number of line starts and the offset of every 64th of them.
- Chunks are indexed in parallel, the chunk under the view first.
- To find line N: binary search in the running totals of the chunks, then at most 63 newline searches.
- Memory: about 125 MB per billion records.
- When a pass reads a chunk that is not indexed yet, it indexes it from the same bytes.

### Single JSON document

- One sequential pass finds where each record of the container starts and keeps every 64th offset. Records appear as they are found. The first screen shows at once.
- A container inside the document is indexed when it is zoomed into. During any pass, a nested container larger than 64 MiB is indexed in the same pass, so zooming into it does not read the file again.
- **Decision:** a chunk of such a container is a run of whole 64-record blocks that together hold at least 4 MiB. Passes use these chunks in parallel, as soon as they are indexed.

### Index cache

For files of 256 MiB or more the index is saved in the user's cache folder, keyed by path and identity. It is reused when the identity matches. The cache is capped at 1 GiB, oldest out first. A damaged or unreadable cache file is deleted and the index is built again. `--no-cache` turns the cache off.

**In a session** ([section 14a](#14a-sessions)) the index of every file of 1 MiB or more is saved with the session instead, for a document that of each container of that size. It is not part of the cache: it does not count towards the 1 GiB, is not removed by the oldest-out rule, by `--clear-cache` or by `--no-cache`, and stays as long as the file is in the session. When the file has only grown, bigjson goes on from the saved end. While a file keeps growing, its index is saved at most once a minute, and when the file is closed.

### How much of a record is sent

| Case | What the server sends |
|---|---|
| Record on one line | Its "one-line text": at most 4 KiB, cut between characters, with a mark that it was cut |
| Opened, 1 MiB or smaller | The whole text |
| Opened, larger | An outline: each nested value above 256 KiB is a stub with its size and number of children |
| A stub is opened | The whole value if it is 1 MiB or smaller; otherwise the UI zooms into it |

**Decisions:**

- In the one-line text, white space outside strings is removed, so that a pretty-printed record fits one line. A broken record keeps its white space, with each line break shown as one space: it is not JSON, so nothing tells its strings from the rest.
- An outline is itself at most 1 MiB. This counts its texts, not the stubs. If the record has too many small members, the outline is cut after a whole item or member, and its last line offers "Zoom in to see all".
- Opening a record above 1 MiB as an outline reads the whole record once, because a stub needs its size and its number of children. For a very large record that takes time; it can be canceled.
- A text value above 256 KiB is a stub too. If it is above 1 MiB it cannot be zoomed into, so opening it shows its first 4 KiB, its size and "Copy value".
- A record above 1 MiB is not checked for validity just to draw it, whatever the container: a line of a JSONL file, an item of an array, a member of an object. Its `valid` is `null` until it is opened or a pass has tested it.
- A broken record above 1 MiB opens like a large text value: its first 4 KiB and its size.
- Zooming in does not depend on the record being valid. An array or object inside a broken record can still become the container on screen when the text before it can be read; if it cannot, the answer is `container_gone`. The container is then read like a document: a syntax error inside it ends it, with the error row, and bytes that are not UTF-8 count as in a document ("Broken records" below).
- A member name above 4 KiB is cut in a row and ends with `…`.
- The size of a record can be unknown for a while. In `{"orders":[ … ]}` the member `orders` is on screen, and can be zoomed into, before the index has found its end.

Text is shown exactly as written: number digits, key order, duplicate keys, escapes. The UI colors, collapses and expands the text itself and never turns a record into JavaScript values for display. Collapse and expand are described in the UI reference.

### Broken records

- A line that is not one valid JSON value, or not valid UTF-8, is shown as text with a reason. `$valid` is false for it. Bytes that are not UTF-8 are shown as `�`. A blank line is broken with the reason "empty line".
- **Decision:** the reason is one of seven fixed texts: "empty line", "not valid UTF-8", "the value is not complete", "unexpected character", "escape that JSON does not allow", "control character in a string", "text after the end of the value".
- In a single document a syntax error ends the container. The records before it are shown. Then one error row gives the byte offset, the reason and the next 200 bytes.
- **Decision:** a byte that is not UTF-8 in a single document counts by its place:
  - Inside a string of a record's text, it breaks only that record. The record is shown as broken with the reason "not valid UTF-8", and the container goes on, because the structure around the string can still be read. This is the same as for a line of a JSONL file.
  - Outside strings, it is a syntax error like any other unexpected character: it ends the container, with the error row.
  - In the name of a member of the container on screen, such bytes are shown as `�` and break nothing. The name is not part of the record's text, which is the member's value. The member is a valid record when its value is valid.

### Changes on disk

The file is watched. Its identity is also checked when the page gets the focus and before Save.

macOS tells of a write only when the program that writes closes the file, and one that writes a log has it open all the time. **Decision:** there bigjson also asks for the size and the time of the open files once a second. It opens none of them for that, and only a file with another size or time is compared. Nothing is asked when no file is open. Not on Linux, which tells of each write, and not on Windows, which can tell late: the time of a file that is open changes later than its size there, so lines that were added would count as a change when the file is closed.

| What happened | How bigjson knows | What it does |
|---|---|---|
| Grown by appending (JSONL) | Larger; the first 64 KiB and the 64 KiB before the old end are the same | Indexes the new part, also for the field indexes (section 8a). A notice says how many records were added; while the file goes on growing, one every 10 seconds gives the sum. The view does not move. The identity is updated. A running or finished pass goes on over the new part, so counts stay complete. |
| Gone | No file at the path | A banner; Save as is offered |
| Changed in any other way | The identity differs | A banner offers Reload. With pending changes, the banner says that they cannot be applied to the changed file, and offers "Export pending changes" (a JSON list) before Reload. |

**Decisions:**

- A document that grew counts as changed: text after its end makes it a different document.
- When the new part of a grown file is indexed, the server sends three events, in this order: `index.progress` with `done: true`; `files.updated`, because `size` and `records` of the file changed; `file.changed` with `what: "grown"`. Until then `records` of the file keeps its old number. `added` is left out when the index was not complete before the file grew.
- If the old file had no final newline, appended text can extend its last record. That record is read again. If it has pending changes, the file counts as changed.
- An empty file that gets content has grown. A file below 4 bytes whose new start is refused, or has a new byte-order mark, has changed.
- A file whose modification time alone differs counts as changed, because its middle may differ.
- After a change in place the open handle reads the new bytes, so records on screen can be wrong. The banner says so and passes stop.

## 7. Scrolling

- The UI keeps an anchor: record id, line within the record, pixels scrolled past. There is no tall scrolling element. The header of `design/mockup/js/scroller.js` explains why.
- The UI asks for windows: "the next N visible records from this id, in this direction". N is at most 200. **Decision:** an answer also holds at most 4 MiB of text, so it can have fewer than N records (section 12, "Rules for windows").
- An answer can be partial and marked pending. The rest follows as an event when it is found.
- When a window ends at a syntax error of a document, its answer carries the error row: offset, reason and the next 200 bytes.
- The UI caches windows around the anchor and fetches ahead in the direction of scrolling. **Decision:** it asks when less than two screens of records are left on that side, and keeps at most 3,000 records.
- Dragging the thumb asks for the window at a byte fraction of the container. The server takes the first record that starts at or after that place; past the last record start it takes the last record. The UI sends one such request at a time and always the newest.
- Per file and container the UI remembers anchor, which records are expanded, filter and mode.

```text
UI                                      server
 | view.window id=7 from X, dir 1 ------> |
 | <------ re=7, 40 records, "pending"    | (finished chunks answer at once)
 |  draws 40 rows and "Searching…"        | tests the next chunks first
 | <------ view.records re=7, 160 records |
 |  draws the rest                        |
```

## 8. Conditions and the filter pass

### The language

The [Conditions reference](2026-12-23-bigjson-conditions-reference.md) defines it. Its section 15 lists every difference from the preview's implementation. The main ones:

- Arithmetic on numbers: `+ - * / %`.
- `$key`, the member name, in an object container.
- Integers are exact in 64 bits.
- Regular expressions use the syntax of the Rust `regex` crate, not JavaScript's: linear time, no look-around, no back-references.
- Dates must exist in the calendar.
- A `-` that touches a name is an error, so `user-agent` is never silently a subtraction.

There is one implementation, in Rust. The lexer, parser and evaluator serve the pass. The analysis for the editor gives tokens for coloring, the error with its span, and completions that use the field profile. **Decision:** positions in filter text are counted in UTF-16 units, as JavaScript does. The column shown to the user is the position plus 1.

### Testing one record

The record is checked to be one valid JSON value, and the fields the condition names are picked out in the same pass. The whole record is never built in memory. If a key occurs twice, the last one counts.

A record with pending changes is tested as it looks now. `$raw` is its current text and `$bytes` the size of that text. `$line` stays its number in the file. An inserted record has no number, so `$line` is missing for it.

Broken records use three-valued logic, as in the preview:

- A test that reads a field is "unknown".
- `not unknown` is unknown. `unknown and false` is false. `unknown or true` is true.
- A record matches only on true.
- Tests on `$valid`, `$line`, `$bytes`, `$raw`, `$key` and text search work on broken records.

**Decision:** a record above 64 MiB is not read by a filter or a schema check. For a filter only `$line`, `$bytes` and `$key` are known; every other test on it is "unknown", with the logic above. The search still finds a member by its key. A schema check lists it under neither `Does not fit` nor `Fits`. The status bar says how many records had an unknown result for this reason: "2 records untested". Records above 16 MiB are tested one at a time, to keep memory low. **Decision:** the filters and the field profile together hold at most 4 records above 4 MiB in memory at one time, and so does each export, whatever the number of cores.

### Speed-ups

All are exact: they never change a result.

- **Skipping unparsed.** When a condition can only be true if a given text occurs in the record, a record without that text and without any backslash is skipped. This is not done for a record with pending changes.
- Only the named fields are read.
- All cores but one work.
- A pass stops when its filter is replaced.
- What an index on fields can answer is not read ([section 8a](#8a-field-indexes)).

### The pass

1. It works through the chunks, nearest to the anchor first. It re-orders when the user jumps.
2. Per chunk it yields which records match, how many, and their density. The matches are kept for each chunk as a list of positions or as one bit for each record, whichever is smaller. **Decision:** positions are counted within the chunk, so a chunk can finish before the ones ahead of it are indexed. Only a condition with `$line` waits for them.
3. Density is counted in 1,024 equal parts of the container's bytes. It draws the marks on the scrollbar.
4. Windows are answered from finished chunks. A window request moves the chunks it needs to the front.
5. The count is shown as "so far" until every chunk is done. When the file has grown, the new chunks are tested, and of the old ones these again: the last one if it was not full, and the one in which the last record starts if the file had no final newline.

```text
UI                                      server                     pass threads
 | view.open {filter} ------------------> | compile, start pass -----> |
 | <------------------- re: view          |                            | chunks near
 | view.window from the anchor ---------> | moves chunks to the front  | the anchor
 | <------------------- records           | <------ matches, count --- | first, then
 | <------------------- view.count        | <------ matches, count --- | the others
 | view.hint {anchor} ------------------> | re-orders ---------------> |
 | <------------------- view.count, done  | <------ last chunk ------- |
```

A kept result holds the matches, and for each chunk its density and a few numbers. Its memory, without the filter itself, is at most 1 bit per record, 256 KiB, and about 200 bytes for each 4 MiB of the container. Over chunks with pending changes it is up to 4 bits per record. The current result and up to 2 earlier ones of the same container are kept, within 256 MB (256,000,000 bytes) for all files together. **Decisions:** earlier results are dropped first, oldest first; results in use are always kept, even if they alone pass that size. An earlier result is reused only if no change was made since. Passes of several tabs take turns, chunk by chunk.

There are no search or count limits. A search for the next match runs until it finds one or reaches the end of the file. It shows how many records were checked and can be canceled. Canceling a count stops the pass; windows then test only the chunks they need.

### Field profile and suggestions

- The server starts the profile of a file's own container when the file is opened. It starts the profile of a container inside the file when the first view on it is opened, or when it is first asked for.
- A profile samples 200 evenly spaced places, 100 records at each. In JSONL a place is a byte offset, and its first record is the next one that starts there, so sampling needs no index. A place ends where the next one begins, and (**decision**) after 1 MiB.
- **Small files. Decision:** a container under 64 MiB is indexed first. It is then read whole if it has 20,000 records or fewer, and sampled otherwise. A larger JSONL file is sampled at once.
- **Large documents. Decision:** a place in a document needs the index. While a container of 64 MiB or more is still being indexed, the first sample is its first 20,000 records. The even sample replaces it when indexing ends.
- From the sample it derives the field list (path, types, share of records that have it), value statistics, and suggested filters: rare values, missing fields, type outliers, format outliers, numbers above the 95th percentile, nulls and empties, broken records, very large records (above the 99th percentile of sizes).
- **Decision:** of one record at most the first 100,000 values are looked at. If a record has more, the profile does not count as whole, and it says that fields may be missing.
- Every share from the sample is marked `≈`, with one exception: when the sample holds every record of the container (a small container read whole), the shares are exact and are not marked. Even then, the median and the 95th percentile of a field are estimates when the numbers of all fields take too much memory to keep them all, and so is the share of a suggestion for numbers above that percentile. These stay marked.
- The profile is taken again after a bulk change, an undo of one, and Save. It is also taken again when the file has grown by at least a tenth since the last profile, or by any amount if that profile covered the whole file, had fewer than 1,000 records, and the file was smaller than 4 MiB.

### Object containers

The filter works on each member's value, and `$key` is its name.

**Decision (owner):** the search works in an object as well. It finds a member when its key or its value has the text, in any letter case. The two are looked at each on its own, so no match runs from the key into the value. The key counts as `$key` has it: with its escapes read, and with its new name when a rename is pending. So a member whose value is above 64 MiB is found by its key; when the key does not have the text, the member stays unknown and is counted as too large.

**Decision:** an object with 1,000 members or fewer also reports its members. A reported member is its record id, its name, the type of its value, and the number of items or members of that value (unknown while the index is inside it). The sidebar then lists them, and the strip offers "Zoom in", as in the preview. A larger object is profiled like a list.

## 8a. Field indexes

**Not on the page since 2027-01-01:** the owner wants one set of indexed fields for a session, for all its files, which is not designed yet. Until then nothing on the page makes, shows or rebuilds an index on a field. The program and the protocol have them as described here, and a session with such indexes goes on using them.

A filter reads the whole container. With an index on the fields that it names, it reads only what the index kept of them. An index is made only when the user asks for it, and it is kept in a session ([section 14a](#14a-sessions)).

### What is kept

An index is made chunk by chunk, with the chunks of the pass ([section 6](#6-reading)). For each chunk and each field it keeps:

| Part | Holds |
|---|---|
| The values | Each different JSON text of the field once, as it is written in the file, and for each record which one it has, or that the field is missing |
| The summary | The smallest and the largest number, the smallest and the largest moment, which types occur, whether the field is missing in a valid record, whether a value was too long to keep, and a Bloom filter over the values (10 bits for each different value) |

One more part of each chunk serves all fields: where each record starts, its size, and whether it is valid, broken or too large to test.

**Decisions:**

- **One column for each chunk, not one sorted list for the file.** The index is built in any order and in parallel, needs no sorting on the disk, can be stopped and continued, is used as far as it is built, and follows a file that grows by adding chunks. A sorted list finds one value a little faster, but it needs a sort of all values and has to be merged when the file grows.
- **The values are kept as they are written.** So `1` and `1.0`, a number of 30 digits, a text with escapes, a list and an object are all kept, and the language decides what they mean.
- A value above 1 KiB is not kept. The index then says "look at the record".
- **The last chunk of a JSONL file is never kept**, and neither is one whose last record ends with the file: they can still change. They are read by the pass, at most a few MiB.
- No new crate and no memory map. The files are read with positioned reads.

### How a filter uses it

**Decision:** the evaluator of the pass runs on the kept values. There is no second implementation of any operator. So an index answers every test that reads only indexed fields, `$valid`, `$bytes` and `$line`: `==`, `!=`, `in`, ranges, `exists`, `missing`, `is`, `startswith`, `contains`, `matches`, calculations, and `any`, `all` and `count` on an indexed list, a text search on its items included: `any(tags, "x")` looks at the item, not at the record. Of several fields, those whose index covers the chunk are used, also while others are still being built.

1. A test that reads one field and nothing else is answered once for each different value of the chunk, not once for each record. One that also reads `$line`, `$bytes` or a second field is answered record by record.
2. Before the values are read, the summary is asked. `==` and `in` with a value that the Bloom filter does not know, and ranges outside the smallest and largest number or moment, are false for the whole chunk. A range of dates that holds all of them is true for the whole chunk, when every value is such a text and none is missing.
   - **The summary speaks only of the field itself.** It is asked only when one side of the test is exactly the indexed path, with no further step, function or calculation, and the other side is a literal. So with an index on `tags`, a test on `tags[*]`, `tags[0]` or `len(tags)` always reads the values.
   - The Bloom filter is never asked about a date literal, also not inside `in [...]`. A range of texts has no summary.
   - A value that was too long to keep is in neither the smallest and largest nor the Bloom filter. In a chunk with one, the records that have it stay open.
   - "False for the whole chunk" and "true for the whole chunk" hold for its valid records only. Broken records are unknown, and records that were not read are open.
3. The parts of a condition are joined with sets of possible results. For each record and each part it is noted whether the result can be true, can be false, and can be unknown. A part that no index answers can be true or false for a valid record, and is unknown for a broken one, unless it reads no field: then it can be anything. `and`, `or` and `not` join these sets by the tables of the Conditions reference, section 11.
4. A record whose result can only be true is a match. One whose result cannot be true is none. All others are read and tested as in a pass without an index.

So `level == "error" and msg contains "lock"` with an index on `level` reads only the records with `error`. `level == "error" or msg contains "lock"` reads nearly all of them, and gains nothing.

**The result is exactly that of a pass without indexes**: the same matches, counts, marks, and numbers of broken and of too large records. A property test compares both on generated files ([section 18](#18-testing)).

### Which fields

- A field is a path of names, as in the field list: `level`, `user.id`. For a field inside a list, such as `items[].price`, bigjson indexes the list, `items`.
- At most 16 fields in one container.
- The container is a JSONL file, or in a document any container that can be zoomed into. A container inside a line of a JSONL file cannot have indexes.
- **Decision:** indexes are offered from 256 MiB on. A smaller container is filtered in about 0.2 seconds or less without one, once the system has it in memory (measured on 4 cores).

### Building

- Building is a pass that finds nothing. It takes turns with the filters, chunk by chunk, on the same threads. Windows and searches go before it. Several fields that are asked for together are read in one pass.
- It can be stopped. What is built stays, is used, and is not built again.
- Memory: for each thread and field at most the values of one chunk. It does not grow with the file, but with the number of cores.
- **Limits.** All field indexes in one folder of sessions together take at most 50 GB (50,000,000,000 bytes). Two programs that build at the same time can pass that by what they build in that moment. When that is reached, or the disk is full, building stops with a message and what is built stays. bigjson never deletes an index to make room for another one. **Decision:** an index that has grown to more than half the size of the chunks it covers, after at least 64 chunks, is given up and deleted: reading it would save too little.

### When the file changes

| What happened | What happens to the field indexes |
|---|---|
| The file has grown | The new full chunks are added. Until then the pass reads them. |
| Changed in any other way, and read again | They are deleted, and those on the same fields are built again. Until then the pass reads the file. **Decision:** this holds for the file's own container and for containers that are reached by names alone, such as `orders`. Any other container is named by a place in the old file, which can be another record now: its indexes are dropped. |
| Gone | They stay as long as the file is in the session |

**Lost growth.** What was indexed after the file had grown counts only when the grown state was saved too. If bigjson is killed in between, and the file is cut back and grows in another way, the parts of the lost growth are never used, also not when the file has the same size again. Each part carries a number of the run that wrote it, and the saved state says for each run up to which size its parts count. It has room for 1,024 runs; when it is full, all numbers go and the indexes on fields are built anew.

**Rebuild.** The user can have all indexes of a file built again, the record index and those on fields. It deletes them and then reads the file again as "Reload" does, so views open anew and nothing old stays in memory. **Decision:** always all of them. They describe the same bytes, so if one is wrong, the others are too, and building them together costs one pass.

**With editing (phase 3). Decisions:**

- An index always describes the file on the disk, never pending changes.
- A record that a pending change touches is read and tested as it looks now, whatever the index says. All others are answered from the index. Undo and redo only change which records are touched, so no edit ever changes an index.
- An inserted record is in no index and is always tested.
- After Save the file is another one. Its indexes are deleted and built again in the background, as after any other change.

### When an index is damaged

Every part has a seal of its own, and every file a format version ([section 14a](#14a-sessions), "What is trusted"). A part that is damaged, half written or of another state of the file is not used: the pass reads that chunk. An index in which this happens is built again, once in a run. A filter never fails because of an index, and is never wrong because an index is damaged, half written or forged. What no index can notice is a change of the file that its identity does not show ([section 20](#20-limits)).

## 8b. Stages

**Approved on 2026-12-30, not built yet:** the [simple view](2026-12-30-bigjson-simple-view-design.md) takes the stages off the page. Search, filter and schema check narrow the list together. The stages of a session are read as one filter, and stay in the session.

**Approved by the owner on 2026-12-25.** He asked for: filtering step by step, each step on what the one before left; going back to an earlier step and starting another from it; all of it saved, and shown as a tree. He approved the rest as proposed, with the four defaults marked **Decision (owner)** below.

A filter so far is one text for a container. To narrow it, the user makes the text longer. With **stages** he narrows step by step:

```
All records                      2,000,000
└─ level == "error"                 41,200
   ├─ service == "pay"               3,900
   │  ├─ msg contains "timeout"        212
   │  └─ the rest                    3,688
   └─ service == "auth"              9,100
```

### What a stage is

- A stage has a parent, a filter of [Conditions](#8-conditions-and-the-filter-pass), and a name if the user gives one. Without a name it is shown by its filter.
- Its records are those of its parent that match its filter. The top of each tree is the container itself, with all its records.
- **The rest. Decision (owner):** Beside a stage, the user can open its counterpart: the records of the parent that the filter did not match, broken ones included, and those above 64 MiB, which no filter can read. So a pile of records can be sorted away kind by kind until nothing is left.
- The stages of one container form a tree. Each container of each file has its own tree.
- **Limits:** a chain is at most 20 stages deep, and a tree has at most 500 stages.

### How it is answered

**Decision:** a stage keeps no list of its records. Its view is a view with a filter, whose condition is the conditions of the chain joined: each must be true, and for a "rest" stage the condition must be **not true**: false or unknown. That is not the `not` of the language, for which unknown stays unknown. So windows, the count, the marks on the scrollbar, export, growth of the file and field indexes work as for one filter, and a stage is right again by itself after the file has changed. A pass tests a record against the chain from the top and stops at the first stage that drops it.

- The text that is marked in the rows is that of the stage's own filter.
- A filter that does not parse cannot become a stage.
- A stage whose parent is changed or deleted follows: its records are counted again when it is shown.
- Kept results of earlier stages, so that a stage on a small part need not test the whole file, are not in this version ([section 21](#21-later)).

### In the page

- **The chain** stands above the filter bar: `All › errors 41,200 › pay 3,900 › timeout 212`. Each part can be clicked and reached by keyboard; the last is where the user is.
- **Next stage** (a button beside the filter bar, and a key) makes the applied filter a stage and empties the filter bar. What is typed next applies to that stage's records only. With an empty filter bar the button is off.
- **Going back.** A click on a part of the chain shows that stage as it was left, with its place. The filter bar holds nothing, because the stage's own filter belongs to the chain now. **Edit** on a stage puts its filter back into the bar; applying it changes the stage and all below it.
- **Another branch.** From any stage, Next stage with another filter adds a stage beside the ones that are there.
- **The tree** is a panel in the sidebar, "Stages": every stage of the container with its name or filter and its count, the one on the screen marked. It is a tree for assistive technology, used with the arrow keys. For each stage: show, rename, edit, "The rest", delete (with the stages below it, after a question when there are any), "Copy as one filter".
- A count in the chain or the tree that is not known yet shows "…" and is filled when the stage is shown; stages that are not shown are not counted by themselves.
- **When a stage is empty** the list says "No records are left at this stage" and offers to go back to the parent.
- The status bar, the count and the export are those of the stage on the screen. A query ([section 11a](#11a-export-with-a-query)) starts from its records: `$` is the stage.

### What is kept

- **In a session:** the trees of every container that the session remembers, with names, filters, the place in each stage, and the stage that was on the screen. They are part of the state file, and they come back when the session is opened.
- **Without a session. Decision (owner):** the trees live as long as bigjson runs and the file is open.
- **On another file. Decision (owner):** not in this version. "Copy as one filter" gives the chain as one filter, which can be used anywhere.

### Protocol

`spec` of `view.open` gets `within?`: the chain above, as a list of `{text, rest?}` from the top. The tree of a container is read with `stages.get` and changed in steps with `stages.change`; `stages.updated` tells the other tabs, and `stages.text` gives a chain as one filter. `session.save` carries the trees: for each place `stages` (`id`, `parent?`, `name?`, `text`, `rest?`, `anchor?`, `fraction`) and `stage?`, the one on the screen. The rows are in [section 12](#12-server-and-protocol).

## 9. Schema check

- A second mode of the same view. It shows the records that break, or fit, a JSON Schema. The reason is beside each record. It counts the records per kind of violation, and can narrow to one kind.
- **The schema** is pasted by the user or inferred. Draft 2020-12. References to other files or to URLs are not followed, and the error says so. `$defs` inside the schema work. `format` is checked: the standard leaves that optional, bigjson does it and says so in the UI.
- **Engine:** the `jsonschema` crate on fully parsed records, so it is slower than a filter. It uses the same pass machinery: chunks, matches, counts, cancel. `pattern` uses the same regular expressions as the filter.
- **Formats.** `email`, `uuid`, `date-time`, `date` and `ipv4` exist in Conditions and in schemas. Both use one implementation, the module `formats`, as the Conditions reference defines them, so the two modes never disagree. Other formats use the `jsonschema` crate's own tests.
- **A violation kind** is the place in the schema plus the keyword that failed, worded as in the preview: `user.email · format`. A broken record has one violation, of the kind `not valid JSON`.
- **Decision:** at most 1,000 kinds are counted separately. The others are counted together as "other kinds".

Inference from the field profile:

| Rule | When |
|---|---|
| `type` | **Decision, as in the preview:** one type if at least 99% of the sampled values have it, otherwise all types seen |
| `required` | The field is present in every sampled record (inside an object: in every sampled object there) |
| `enum` | Text fields with at most 12 distinct sampled values |
| `format` | At least 99% of the sampled values fit; only `email`, `uuid` and `date-time`, and not together with `enum` |

## 10. Editing

### The overlay

Pending changes are an ordered list per file. The file is not touched until Save. A record looks like its bytes in the file plus the changes that target it, in order.

| Kind | Effect |
|---|---|
| set a value | Replaces exactly the bytes of that value. Every other byte of the record stays. |
| rename a key | Replaces exactly the bytes of the key. Refused if the object already has that name. |
| replace the record | Raw edit: new text for the whole record |
| insert | A new record after a given record, or at the start |
| duplicate | An insert with the current text of a record |
| delete | Marks the record deleted |
| bulk change | An action applied to a frozen set |

Rules:

- **Nested containers.** A change belongs to the bytes it touches, not to the container it was made in. So an item edited in a zoomed list also looks edited from the record around it, and the other way round.
- **Decision:** when a pending change replaces or deletes a value, a container inside that value closes. The UI goes to the nearest container that is still there. A value that exists only in memory (inserted, duplicated or replaced) cannot be zoomed into until Save.
- **Object containers. Decision:** insert and duplicate are not offered, because a new member needs a name. Set, rename, raw edit, delete and bulk changes are.
- **A change whose target is gone.** When the value or the record that a change belongs to is no longer there, because an earlier change was reverted or a later one took it away, the change rests: it stays in the list and does nothing, and Save leaves it out. **Decision:** the Changes drawer marks such a change. An edit never goes to another value instead. **Decision:** a text that a bulk change set goes on being the value that was edited: when an earlier rename is taken back and the text comes back as a new member, the edit stays with that member, also when the old one is there again.
- **Drafts. Decision:** an open editor of a new record stays open, with its text, when another tab deletes the record beside it and saves. The new record then goes to the nearest place that is still there. An editor of a record that is gone closes, and the page says that the text is lost.
- **Sizes. Decision:** a raw edit is offered for records up to 1 MiB, a duplicate up to 16 MiB. Larger records can still be edited value by value.

### Spacing of a raw edit

A raw edit must be valid JSON to be accepted. Number digits and escapes stay as typed; only the spacing is rewritten:

- In JSONL, one line. A space follows `:` and `,` if the first one outside a string in the old record had it. Otherwise compact.
- In a pretty-printed document, indented like its neighbors.
- An inserted record takes the spacing of the record before it, or after it at the start. In an empty container it is compact.

The same applies to a new value that contains line breaks. If only the spacing of the text was changed, no change is recorded.

### Bulk changes

A bulk change is an action plus its frozen set: the records that matched the applied filter or schema check when the change was added, without the records marked deleted. It can be added only when the count is complete, because the frozen set is the finished result of the pass. Until then the button in the dialog is disabled and says "Still counting". The dialog shows the number of records and the first three before and after.

| Action | On each record |
|---|---|
| set | Replaces the value. If the field is absent but the object around it exists, the member is added at its end. Otherwise the record stays as it is. |
| remove | Removes the member. Array items are not removed by position. |
| rename | Renames the member in place. Another member that already has the new name is removed. |
| delete | Marks the record deleted |

When a name occurs more than once in an object, set changes the last member with it, remove takes out all of them, and rename renames all of them, each in its place. **Decision:** a rename of a single member on the screen is another matter: only the member that was clicked gets the new name.

A path with `[]`, such as `items[].price`, applies to each item. An added member takes the spacing of the member before it. These rules are the preview's. Set, remove and rename leave broken records as they are; delete works on them. Where a value has the text already that set would give it, nothing is changed, and a later edit there belongs to the old value.

### Undo and redo

**Decision, as in the preview:** undo and redo walk the states of the list, so "Revert" and "Discard all" can be undone too. A bulk change is one step. Reverting an insert also drops later edits to that record. Save empties both directions.

Each file has its own steps. With several files in view the page goes through them in the order in which the tab made them: [UI reference](2026-12-23-bigjson-ui-reference.md), "Editing several files".

### Rules approved in the preview

1. The count and the bulk edits always follow current content.
2. A record changed since the filter was last applied stays listed, with the badge `no longer matches`, until the filter is applied again or the changes are saved or discarded.
3. A record marked deleted stays listed where it is, struck through, with Restore, until Save. It is not counted, bulk edits skip it, and it cannot be edited before it is restored. A record deleted by a bulk change is restored by reverting that change.
4. One edit never restarts a count. Only the touched records are evaluated again; after a bulk change, only the records of its frozen set.

### Who owns what

Open files and their pending changes belong to the server and are shared by all browser tabs. What a tab looks at (container, filter, place) belongs to the tab. Closing a tab closes its views, not the files.

## 11. Save

### Order of steps

1. Compare the file's identity with the known one. If it differs, refuse.
2. Refuse if the file has more than one hard link or its folder does not accept a new file. A symbolic link is followed: the target is replaced and the link stays.
3. Compare free space with the size of the new file. If it is short, refuse with both numbers. **Decision:** for bulk changes the size is an estimate from the number of records; if the disk fills up anyway, step 5 fails and the cleanup below applies.
4. Create `.<name>.bigjson-<random>.tmp` in the folder of the file itself, with the permission bits of the original. When the path is a symbolic link, that is the folder of the link's target.
5. Write the whole result. Untouched byte ranges are copied unchanged. The new index is produced and the anchors of open views are translated to the new ids at the same time.
6. Flush the temporary file to disk.
7. Compare the identity again. **Decision:** this second check catches a change made while writing.
8. Close bigjson's own handles on the original. Requests that need the file wait.
9. Rename the temporary file over the original. This is atomic on all three systems. On Unix, flush the folder entry.
10. Open the new file, take its identity, empty the pending changes, start the passes of open views again. In a session, build its field indexes again (section 8a).

If anything fails before the rename, the original is untouched, the temporary file is removed and the pending changes stay. The same happens on `cancel`, which is accepted until step 8. If the rename is refused (on Windows, when another program holds the file), bigjson opens the original again, says why and offers Save as.

While a save runs, the file can be read and scrolled, and changes to it are refused with "Wait until the save is done". Progress is reported in bytes.

### What is kept

| Kept | Not kept |
|---|---|
| Every byte of untouched records; line ends; a byte-order mark; permission bits | Owner, group, access-control lists, extended attributes |

- A new record takes the line end of the record before it.
- A file without a final newline stays that way, also when its last record is deleted or a record is added after it.
- In a document, a deleted item takes one comma and the white space beside it with it. An inserted item takes the separator used between its neighbors.
- In a document that ends in a syntax error, everything after the last good record is copied unchanged.

### Save as and export

- **Save as** writes to a path the user gives, with the same writer and no swap, then opens that file. **Decision:** the new file takes the place of the old one in the UI; the old one is closed without being changed. If the target exists, the UI asks before replacing it, and the replacement uses the temporary file and rename above.
- **Permission bits of a Save as file. Decision:** a new file is no more open to others than the old file and is always writable by its owner. When the target exists, the new file keeps the target's permission bits.
- **Save as after a change on disk. Decision:** it is offered only if bigjson's open handle still reads the original bytes, that is, if the file was deleted or replaced by another file. If it was changed in place, the original bytes are gone and a copy would be damaged. Then only "Export pending changes" and Reload are offered.
- **Export** writes only the records that match the current filter or schema check, with pending changes applied and without records marked deleted. It goes to a path or a download, in one of two formats:
  - **JSONL:** one record per line. A record that spans several lines gets one line: each newline in it becomes a space. Otherwise a broken record is written as it is.
  - **JSON array:** broken records are left out, because they would break the file. The dialog says before the export how many that will be; the result says how many it was. **Decision:** while that number is still being counted, the dialog says "Broken records are left out".

  An export of the members of an object writes their values, without the names. Before it writes, an export removes temporary files that an earlier, ended export or save left beside its own target, as Save does. An export never replaces a file that is open in bigjson, whatever path or link leads to it: it is refused with `write_failed`, and the user chooses another name.

## 11a. Export with a query

**Approved by the owner on 2026-12-25.** He decided: a language of bigjson's own that looks like JavaScript; it does not replace the filter bar; `filter`, `map` and `flatMap` over the records, each record by itself; a setting for values that are not there; broken records are left out; JSONL, JSON, CSV and TSV. He approved the rest as proposed, with the four defaults marked **Decision (owner)** below. **On 2026-12-29 he changed one point:** a query asks whether to keep something in the language of the filter bar, by the design [one filter syntax](2026-12-29-bigjson-one-filter-syntax-design.md), which is built. The example and the decisions below say it as it is now.

An export so far writes whole records ([section 11](#11-save)). With a **query** it writes what the query makes of each record: some of its fields, under other names, in another structure, or one output for each item of a list in it.

```js
$.filter(level == "error" and any(orders, total > 0))
 .map(r => ({
   time: r.ts,
   who: { id: r.user.id, name: r.user.name ?? "unknown" },
   big: r.orders.filter(total > 100).map(o => o.id)
 }))
```

### What a query is

- `$` is the records of the view: the container on the screen, after the filter of the filter bar, in the order of the file, with pending changes applied (phase 3). A member of an object container is its value; its name is `$key`.
- After `$` come steps, any number in any order: `.filter(condition)`, `.map(f)`, `.flatMap(f)`. `$` alone exports as section 11 does.
- **`filter`** keeps a record when the condition is true for it. **Decision (owner, 2026-12-29):** the condition is one of Conditions, the language of the filter bar, and means the same there and here. It stands also in the methods `filter`, `some`, `every` and `find` of a list, where it looks at the item. Before, a function stood there, and only `true` kept.
- **`map`** writes what `f` gives, one output for a record.
- **`flatMap`** writes one output for each item when `f` gives a list, and one output otherwise.
- A step sees what the step before it gave. Each `f` takes one name: `r => …`. In a condition `$record` is the record of the file, in every step.
- **Each record by itself. Decision:** no step sees another record, the number of outputs so far, the time or chance. So a query gives the same output each time, the pass can work on chunks in any order, and an export can be stopped and takes no memory that grows with the file. Sorting, grouping and totals over all records are not in this version ([section 21](#21-later)).
- **One language for filters. Decision (owner, 2026-12-29):** Conditions decide in the filter bar, in stages, in bulk changes, behind `--filter` and inside of a query; `r => …` stays for shaping. This replaces the decision "Beside the filter bar". The bar is applied first, with its speed-ups and field indexes. A `filter` step of the query is tested record by record, without indexes. So the coarse choice still belongs in the bar.

### The language inside `f`

`f` is the function of `map`, `flatMap` and `reduce`. What a condition can say is in the [Conditions reference](2026-12-23-bigjson-conditions-reference.md). The language of a query is defined in a **Queries reference** with a cases file, as Conditions are; package s of phase 2y writes both. In outline:

| | What there is |
|---|---|
| Values | numbers, texts (`"…"`, `'…'`, and `` `…${x}…` ``), `true`, `false`, `null`, lists `[a, b, ...c]`, objects `{k: v, k, "odd name": v, ...o}` |
| Access | `r.a`, `r["a"]`, `r[0]`, `r.at(-1)`; `?.` is allowed and means the same as `.` |
| Operators | `+ - * / %`, `== != < <= > >=` (`===` and `!==` mean the same), `&& \|\| !`, `c ? a : b`, `a ?? b`, `"k" in o` |
| Lists | `map filter flatMap some every find includes slice at concat join reduce`, `length`. **Decision (owner):** `reduce` is in the first version; the limit on the work for one record holds it |
| Texts | `includes startsWith endsWith toLowerCase toUpperCase trim slice split replaceAll padStart`, `length`; `/re/.test(s)` with the regular expressions of Conditions |
| Objects | `Object.keys`, `Object.values`, `Object.entries`, `Object.fromEntries` |
| Others | `Number(x)`, `String(x)`, `JSON.parse(s)`, `JSON.stringify(x)`, `Array.isArray(x)`, `Math.floor ceil round trunc abs min max`, `is(x, "date-time")` with the kinds of Conditions |
| Meta | `$line`, `$key`, `$bytes` of the record that is being worked on |

**Where it differs from JavaScript. Decisions:**

- **It always ends.** There are no statements, no names that are set, no loops, and no `function`. An arrow function stands only as the argument of `map`, `flatMap` and `reduce`: it is no value, so it cannot be kept, handed on or called, and nothing can call itself.
- **Nothing fails half way.** Reading a member of something that is not an object, or an item that is not there, gives a value that is *not there* (`undefined`), never an error. A query that parses runs over every record.
- **What is not there equals nothing,** not even another value that is not there, as in Conditions. The word `undefined` asks for it: `r.a == undefined`.
- **Nothing is converted silently.** `"1" == 1` is false, `1 + "a"` is not there. `Number` and `String` convert on request.
- **Numbers are exact as in Conditions:** integers in 64 bits. A number that is only copied is written with the digits it has in the file: `1.0` stays `1.0`.
- **Objects keep the order of their members** as in the file.
- **Work on one record is limited.** A record whose outputs would take more than 64 MiB, or more than a fixed number of steps, is left out and counted as `failed`; the result names the first one.

### What is not there

A value that is not there can end up in an output. The export has one setting for that, in the dialog and as `--missing`:

| Setting | In an object | In a list | In a table |
|---|---|---|---|
| Leave it out (the default) | the member is not written | `null`, as `JSON.stringify` does, so that the places stay | an empty cell |
| Write `null` | `null` | `null` | an empty cell |
| Write this value | the value, any JSON | the value | the value |

`a ?? b` decides for one place: `r.user.name ?? "unknown"`. When a whole output is not there, the record gives no output under "Leave it out", and the value otherwise.

### Which records are left out

- **Broken records** are left out in every format when there is a query, and counted in `skipped`. Without a query section 11 holds.
- A record that the pass cannot test for its size, or that breaks the limit above, is counted in `failed`.
- The dialog and the command line say both numbers at the end.

### What is read

The query is read once before the pass. The scanner picks only the fields that the query names, in the same go as the filter of the bar, and a value that is handed on unchanged is copied as bytes. A query that needs the whole record, such as `{...r, x: 1}` or `Object.keys(r)`, has it built in memory and is slower; the answer to `query.analyze` says so, and the dialog shows it.

### Formats

| Format | How |
|---|---|
| JSONL (`.jsonl`, `.ndjson`) | one output on a line, written compact |
| JSON (`.json`) | one array of the outputs |
| CSV (`.csv`) | RFC 4180: a line of names first; a cell with a comma, a quote or a line break is quoted, quotes doubled; UTF-8 |
| TSV (`.tsv`) | a line of names first; a tab, a line break and a backslash in a cell are written `\t`, `\n`, `\r`, `\\` |

- **A table needs columns that the text tells. Decision:** for CSV and TSV the last step must give `{…}` with fixed names, or for `flatMap` a list of such. An object inside becomes columns `who.id`, `who.name`. A cell holds a text as it is, a number as written, `true` or `false`; a list or an object that is no literal is written as JSON in the cell. A query whose columns the text does not tell is refused: "A table needs a query that ends in `{…}` with fixed names"
- **Start from the fields.** The dialog can write a first query from the field profile: `$.map(r => ({a: r.a, b: r.b}))`. For CSV and TSV without a query it does so by itself.
- **Decision (owner):** a text cell that begins with `=`, `+`, `-`, `@`, a tab or a carriage return gets a `'` in front, because spreadsheet programs can run such cells as formulas. A switch "Write texts as they are" turns it off.
- The `'` is put before texts and before the names in the first line, in CSV and TSV; never before a number, and never before the text that the user gives for values that are not there. `null` is an empty cell.
- A table without a query takes the fields of the record itself from the sample of the profile. Above 1,000 fields it is refused. The page and the command say that a rare field can be missing.
- **Decision (owner):** CSV lines end with `\r\n`, as RFC 4180 says, and TSV lines with `\n`. A switch "For Excel" adds the mark that Excel needs to read UTF-8.
- **Other well-known formats, not in this version:** each of the four compressed (`.gz`, `.zst`); Parquet; Excel (`.xlsx`, at most 1,048,576 lines); SQLite; a Markdown table for the clipboard. The first two are the most useful next; all need crates that bigjson does not have yet.

### In the page

The export dialog gets a field for the query, of several lines. It colors the text, completes field names from the profile after `r.` and in a condition, and the methods after a value, and shows an error with line and column. Below it, a **preview** shows the first outputs as they will be written, and follows the typing. Recent queries are kept and can be starred, as filters are; in a session they belong to it. **Decision (owner):** the query exported last from a list is remembered with that list, as its filter is; a query for `orders` says nothing about the rest of its file. In a session it is kept with the place. The button that opens the dialog is there for every list, not only for a filtered one. Without a filter the new file is suggested as `events.export.jsonl`, with one as `events.filtered.jsonl`, each with the ending of its format; the same for a download. The UI reference gets a section for the dialog.

### On the command line

`bigjson export [OPTIONS] <FILE>` writes an export and ends. It starts no server and no browser.

| Option | Meaning |
|---|---|
| `--filter <TEXT>` | A filter of Conditions, as in the filter bar |
| `--query <TEXT>`, `--query-file <PATH>` | The query |
| `--format <jsonl\|json\|csv\|tsv>` | Without it, by the ending of `--out`, else `jsonl` |
| `--missing <omit\|JSON>` | What stands for a value that is not there; `omit` is the default, `null` writes `null` |
| `--in <PATH>` | Export this list inside a document, not its top |
| `-o, --out <PATH>` | Without it, standard output |
| `--overwrite` | Replace the file of `--out` |
| `--no-guard` | Do not put a `'` before texts that begin with `=`, `+`, `-` or `@` |
| `--excel` | Begin a table with the mark that Excel needs |
| `--as`, `--no-cache` | As in [section 13](#13-command-line) |

- `-` as the file reads standard input. It is copied to the disk to its end first, so a pipe that never ends gives nothing; the copy is deleted when the command ends.
- Ctrl+C ends with code 1 and leaves no file. A signal that comes after the new file has its name ends with code 1 and leaves a complete file; bigjson says so.
- **Decision:** `export` as the first word is this command. A file of that name is given as `./export`.
- Progress and the closing sentence ("Exported 1,204 records. Left out 3 broken records.") go to the error output, so that standard output holds only the export. When the reader of standard output stops, as with `| head`, bigjson ends quietly with code 0.
- Exit code 1: the file cannot be read or written, also when a document breaks off before all that was asked for was there. What was there is written, and the sentence says where the document breaks off. Exit code 2: a wrong option, or a filter or query that does not parse; the message has line and column.
- The page and the command line write the same bytes for the same file, filter, query and settings.

### Protocol

`export` takes `query?`, `missing?` and the two new formats, and answers with `failed` beside `skipped`. `query.analyze` gives tokens, the error, completions, the columns of a table, and whether the whole record is needed. `export.preview` gives the first outputs as text; it looks at no more than the first 1,000 records of the view and says when none of them gave an output. The history of queries uses the keys `queryUse`, `queryStar` and `queryClear` of `prefs.set`. A query that does not parse is the error `query`. The rows are in [section 12](#12-server-and-protocol).

## 12. Server and protocol

### Start

bigjson binds `127.0.0.1` on the first free port from 4190 up (**decision:** to 4289), or on `--port`. It prints `http://127.0.0.1:<port>/?t=<token>` and opens it in the default browser, unless `--no-open` is given.

### Access

- Each run has a random 128-bit token. `GET /?t=<token>` answers with the page itself and sets a cookie `bigjson_<port>` (HttpOnly, SameSite=Strict). A script file of the page then removes the token from the address bar with `history.replaceState`. The printed URL works for the whole run.
- There is no redirect, for this reason: a `SameSite=Strict` cookie is not sent on a redirect that ends a navigation started from another site. A link clicked in a web-based terminal or chat would end on the 401 page.
- **Decision:** `<port>` in the cookie's name is the port in the request's `Host`. Cookies are shared by all ports of a host name, so a forwarded server and a local one would otherwise overwrite each other's cookie.
- Every WebSocket upgrade and every request needs the cookie, except static files and the link with the token. **Decision:** static files live under `/assets/`. `/` without the cookie answers 401 with a plain page: "Open the link that bigjson printed in the terminal".
- `Host` is accepted when its name is `127.0.0.1`, `localhost` or `[::1]`, with any port, so that a forwarded port works. This is the defense against DNS rebinding: a foreign web page that makes its own name point to this computer still fails, because its name is none of these.
- `Origin` must be `http://` plus the request's own `Host` value, for the WebSocket and for every request that is not GET.
- Tokens are compared in constant time.
- `--host <addr>` binds another address. bigjson prints a warning: anyone who has the link can open and change every file that the user can, and the connection is not encrypted, so others on the network can read the link. Accepted `Host` names are then the three above and that address. **Decision:** with `0.0.0.0`, the IPv4 addresses of the computer's network interfaces are accepted beside the three, and one link is printed for each. With `::` it is their IPv6 addresses, without the link-local ones (`fe80::/10`), written in brackets. For any other `--host`, only the link with that address is printed.

### File access

Any path the user can read, and any that the user can write. Whoever has the link can do the same, also over the network with `--host`. There is no option that limits this: the owner decided so on 2026-12-30.

A path is made canonical first (links resolved), and exactly that path is opened. For a file that does not exist yet, this holds for its folder, and its name must be one that every system can have. What a session names has rules of its own (section 14a, "What is trusted"). Only the command line can name the folder of `--session-dir`.

### Page safety

Files are untrusted. Record content is put into the page only as text nodes. Every response carries `X-Content-Type-Options: nosniff` and this header:

```text
Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self';
  img-src 'self' data:; font-src 'self'; connect-src 'self' ws://<host>;
  base-uri 'none'; form-action 'none'; frame-ancestors 'none'
```

It is sent as one line. `<host>` is always the request's `Host` value, port included, after the check above. There is no inline script or style. The server writes the theme into the `data-theme` attribute of the page it serves. If no theme was chosen yet, a script file sets it from the system's preference.

There is no telemetry, no update check and no outgoing connection of any kind.

### Transport

One WebSocket per browser tab carries JSON messages. A request has an `id`, its answer has `re` with that id, a server event has `ev`:

```json
{"id": 7, "op": "view.window", "view": 3, "from": {"id": "8421376"}, "dir": 1, "count": 200, "inclusive": true}
{"re": 7, "rev": 12, "records": [], "end": "pending", "checked": 51200}
{"ev": "view.count", "view": 3, "matched": 812, "checked": 90000, "total": null, "share": 0.09, "done": false, "skipped": 0, "broken": 0, "elapsed": 140, "ticks": [0, 0, …]}
```

`ticks` is shortened here: a real message has all 1,024 numbers.

- A failed request is answered by the event `error` with its `re`. An `error` without `re` is not tied to a request.
- **Decision:** a message is at most 40 MiB. This fits a valid 16 MiB record even if every character is a quote or a backslash, which doubles when encoded. A record whose encoded text would pass the limit is answered with `too_large`: a broken record full of control characters grows sixfold.
- `rev` is the number of the file's latest change state. The UI drops windows that are older than the newest `rev` it knows.
- Times are in milliseconds. Shares are between 0 and 1.
- A field that may be `null` (`spec`, `anchor`, `after`) is still required.
- Fields that a receiver does not know are ignored.

HTTP serves only this:

| Route | Purpose |
|---|---|
| `GET /?t=<token>` | The page; also sets the cookie. A wrong token gets the 401 page. |
| `GET /` | The page; needs the cookie |
| `GET /assets/*` | Static files of the UI |
| `GET /ws` | The WebSocket, by upgrade. The page uses `ws://`, the host of the page and `/ws`. |
| `POST /upload` | A dropped file; its name is in the header `X-File-Name`, percent-encoded. Success: status 200 and JSON `{"path": "<path of the copy>"}`. Failure: status 500 and JSON `{"code": "upload", "message": "…"}`. 401 and 403 are the plain pages. |
| `GET /download/<id>` | An export. **Decision:** the id is random, works once and expires after 60 seconds. |

Message types are defined once, as Rust types. The TypeScript types are generated from them with ts-rs and checked in: `cargo protocol-types` writes `web/src/protocol/index.ts`. A test in `cargo test` fails when that file is not what the Rust types give.

The name in `X-File-Name` is used for display and for the extension only. The server chooses the stored name itself and never builds a path from the header. **Decision:** beside the copy it writes a small text file, `<stored name>.name`, that holds the name the file was dropped with: the decoded header, only the part after the last `/` or `\`, without control characters, at most 255 bytes, cut between characters.

### Requests

**Approved on 2026-12-30, not built yet:** the [simple view](2026-12-30-bigjson-simple-view-design.md) and the [filter popup](2026-12-30-bigjson-filter-popup-design.md) add `tally.open` and `tally.close` (counts of many files), `tree` in `analyze`, a search in `within`, `more` files in `analyze`, `profile.get` and `export`, and `seq` in `change.undo`. `stages.change` goes.

A field with `?` is optional. The last column is the phase that delivers the message.

| Name | Fields | Answer | Phase |
|---|---|---|---|
| `hello` | | `version`, `run`, `limits`, `files`, `openDialog?`, `session?`, `showsFile?`: `finder`, `explorer` or `folder` | 1; `session` from 2x |
| `prefs.get` | | all preferences | 1 |
| `prefs.set` | `key`, `value` | empty | 1 |
| `fs.list` | `path`, `all` | `path`, `parent`, `entries` (`name`, `kind`, `size`, `mtime`), `cut` | 1 |
| `fs.complete` | `prefix` | `paths` (at most 20) | 1 |
| `fs.recent` | | `files` (`path`, `name`, `size`, `mtime`) | 1 |
| `fs.locate` | `name`, `size`, `mtime`, `head?`, `tail?` | `matches` (`path`), `sure` | 1 |
| `file.open` | `path`, `as?` | `file` (`id`, `path`, `name`, `kind`, `size`, `pending`, `records`, `input?`) | 1 |
| `file.close` | `file` | empty | 1 |
| `file.reload` | `file`, `as?` | `file` | 1 |
| `file.show` | `file` | empty | 1 |
| `view.open` | `file`, `container`, `spec` | `view` (`id`, `kind`: `list` or `object`, `records`, `start`, `end`, `highlights?`, `unindexed?`) | 1; specs from 2 and 4; `unindexed` from 2x; `within` in `spec` from 2z |
| `view.window` | `view`, `from`, `dir`, `count`, `inclusive`, `whole?` | `records`, `end`, `checked`, `rev`, `syntaxError?` | 1 |
| `view.hint` | `view`, `anchor`, `keep?`, `focus?` | empty | 1 |
| `view.close` | `view` | empty | 1 |
| `record.get` | `file`, `container`, `record`, `path?`, `full?` | `text`, or `outline`; `rev`, `bytes`, `cut?`, `valid`, `reason?` | 1 |
| `profile.get` | `file`, `container` | `fields`, `members?` (`id`, `key`, `type`, `children`), `suggestions`, `sampled`, `whole`, `partly?` | 1; suggestions from 2 |
| `analyze` | `file`, `container`, `text`, `cursor` | `tokens` (`start`, `end`, `type`), `error` (`start`, `end`, `message`), `completions` (`label`, `kind`, `detail`, `insert`, `from`, `to`) | 2 |
| `export` | `view`, `format`: `jsonl` or `json`, from 2y also `csv` or `tsv`, `path?`, `overwrite?`, from 2y `query?`, `missing?` (`"omit"` or `{value}`), `guard?`, `excel?` | `records`, `skipped`, from 2y `failed` and `firstFailed?`, `path` or `download` | 2; queries 2y |
| `query.analyze` | `file`, `container`, `text`, `cursor`, `format?` | `tokens`, `error` (`start`, `end`, `message`), `completions`, `columns?`, `whole` | 2y |
| `export.preview` | `view`, `query?`, `missing?`, `guard?`, `format` | `text`, `outputs`, `looked`, `skipped`, `failed`, `end`: `all`, `limit` or `time` | 2y |
| `cancel` | `target` | empty | 1 |
| `session.list` | | `folder`, `sessions` (`id`, `name`, `state`, `files`, `first`, `piped`, `bytes`, `usedAt`) | 2x |
| `session.open` | `session` (an id) or `null`, `force?` | `session` (`id`, `name`, `folder?`, `view`, `missing`) or `null` | 2x |
| `session.create` | `name`, `files`: `current` or `none`, `force?` | `session` | 2x |
| `session.rename` | `session`, `name` | empty | 2x |
| `session.duplicate` | `session`, `name` | `id` | 2x |
| `session.delete` | `session` | empty | 2x |
| `session.save` | `view` (`active`, `places`: `file`, `container`, `filter?`, `anchor?`, `fraction`, from 2z `stages?` (`id`, `parent?`, `name?`, `text`, `rest?`, `anchor?`, `fraction`) and `stage?`) | empty | 2x |
| `session.mend` | `files`, `how`: `open`, `move` or `remove`, `path?` | empty | 2x |
| `index.list` | `file`, `container` | `file`, `container`, `records`, `fields`, `refused?` | 2x |
| `index.create` | `file`, `container`, `fields` | empty | 2x |
| `index.rebuild` | `file` | empty | 2x |
| `index.stop` | `file`, `container` | empty | 2x |
| `index.delete` | `file`, `container`, `fields` | empty | 2x |
| `stages.get` | `file`, `container` | `stages` (`id`, `parent?`, `name?`, `text`, `rest?`) | 2z |
| `stages.change` | `file`, `container`, `change` | `stage?` (after `add`), `stages` | 2z |
| `stages.text` | `within` | `text` | 2z |
| `storage.get` | | `folder`, `cache`, `copies`, `sessions`, `fieldIndexes`, `fieldIndexesMax`, `unused` | 2x |
| `storage.clear` | `what`: `cache`, `copies` or `unused` | `freed` | 2x |
| `change.add` | `file`, `change`, `rev?` | `seq`, `id?` (of a new record) | 3 |
| `change.undo`, `change.redo`, `change.discard` | `file` | empty | 3 |
| `change.revert` | `file`, `seq`, `rev?` | empty | 3 |
| `container.find` | `file`, `container`, `record`, `path` (as the record looks now), `rev?` | `container` (the path in the file) | 3 |
| `container.named` | `file`, `name` | `container` (where the array or object with this name is, in the object that a document is) | 3 |
| `change.list` | `file` | `changes`, `undoable`, `redoable` | 3 |
| `changes.export` | `file` | `download` | 3 |
| `bulk.preview` | `view`, `action` | `count`, `complete`, `tooLarge?` (records above 64 MiB, which stay as they are), `samples` (`id`, `number`, `before`, `after`) | 3 |
| `save` | `file` | `file`, `identity`, `anchors` | 3 |
| `save.as` | `file`, `path`, `overwrite?` | `file` | 3 |
| `schema.infer` | `file`, `container` | `schema` (text) | 4 |

Details:

- **`cancel`.** Every message has its own `id`, so the request to stop is named in `target`. For a `view.window` it stops that search. For a `view.open` it stops the count, also long after its answer: the view stays, and its windows still find records. To count again, the page opens the view again, and the chunks that are tested already are used. For a `record.get` it stops the reading. For `save`, `save.as` and `export` it stops the writing. The stopped request ends with the error `cancelled`; a stopped count ends with a `view.count` that has `cancelled: true`. A `cancel` of a request that has already ended gets an empty answer, not an error.
- **`container`** in a request: if its path cannot be opened, the answer is `container_gone`, whatever is wrong with the path, also when the record id at its start does not exist. `bad_id` is only for a record or a value inside an open container.
- **`view`** in a request: a view belongs to the tab that opened it. A request that names a view of another tab gets `not_open`.
- **`file.open`** for a file that is already open answers with that file and ignores `as`. `file.reload` changes the kind.
- **After `file.reload`** the file keeps its id. Its views are gone in every tab: a request to one gets `not_open`. `files.updated` follows. A page that gets `not_open` for the view on screen opens it again at the same fraction.
- **A list that is on the screen while its file is read again.** When the file is another one now, a record id leads elsewhere, and so does the path of a list. `moved` of the file in `files.updated` counts how often that was so, and the page asks with `container.named` where a list with a name is now. When nothing has that name any more, the page shows the document instead. Inside of a list an item has only its position, so a list below an item is given up for the list around that item. A save does not count: it tells the new ids. **Known limit:** a list that a session brought back and that nobody has looked at yet is given up without that question.
- **`name`** of an open file and of a recent file is the last part of the path. For a copy (section 14) it is the text in its name file, if that is there and not empty.
- **`profile.get`** answers with the profile that is there. If none is there yet, it waits for the first one. The page sends it when it shows a container, and again on `profile.ready` for the container on screen.
- **`analyze`.** A newer one ends the older ones of the same tab with the error `cancelled`.
- **`spec`** is `null`, or `{mode: "filter", text}`, or `{mode: "schema", schema, show: "violations" | "matches", kind?}`. `schema` is text. Opening a view is what "applying the filter" means: the server notes the change state, for rule 2 of section 10. A filter text that is empty or only white space counts as `null`. Until phase 4, `mode: "schema"` is refused with `internal` and "This version of bigjson cannot do this yet".
- **`within`**, from phase 2z: a filter spec is `{mode: "filter", text, within?}`. `within` is the chain of stages down to the one on the screen, from the top, as a list of `{text, rest?}`; only their records are tested against `text`. `text` may be empty then: the view shows the stage. When `text` is empty and there is no `within`, the spec counts as `null`.
- **A search in `within`**: a link `{text, search: true}` is no condition. Its text is looked for in the whole record, and in an object also in the key of each member, in any letter case, as it is written and with every escape of JSON read. A text of blanks alone is no search. With **`in?`** it looks in one value of each record:
  - `{path}`: a path of [Conditions](#8-conditions-and-the-filter-pass), such as `stock.berlin` or `items[*].title`, from the record on; in an object, from the value of each member on. With `[*]` a match in any item is enough.
  - `{key}`: only in an object, the value of the members with this key. In a list nothing has a key, so nothing matches. In `tally.open`, whose files can be of both kinds, it is the field of this name in a file that is a list.
  - The keys inside of the value count, the name of the field itself does not. A list and an object are searched as a whole, and no match runs from one item of `[*]` into the next. Of a name that occurs twice in a record, the last one counts, as in a filter. In a record without such a value, and in a broken one, there is no match; one above 64 MiB is counted as too large, as for a filter.
  - A path that cannot be read is refused with the code `filter`, with `link`, and with a `span` over the whole path. `in` without `search: true` is a `bad_request`. The path or the key counts for the limit of all texts of a chain together.
  - The marks are those of any search. The page shows them only inside of the field.
  - **Decision:** a record is read as JSON only when the text stands somewhere in it, or when it has a `\`, with which the text can be there and look different. An index on the field answers for a search with `path`: it has each value as it is written.
  - In a session it is `searchIn` beside `search`, for the files in view and for each place. One that cannot be read, or that has no search, is left out, and the search stays.
- **`change`** of `stages.change` is `{kind: "add", parent?, text, rest?}`, `{kind: "edit", stage, text}`, `{kind: "rename", stage, name?}` or `{kind: "delete", stage}`. An `add` of a stage that the parent has already changes nothing and names that one. `edit` changes a stage and its rest. `delete` takes all below it.
- **Stages** work without a session. In a list of stages a parent stands before its children. An id is never given twice in a tree while the file is open.
- **`stages.text`** gives a chain as one filter with the same records.
- **Queries**, from phase 2y. `missing` is `"omit"` or `{"value": TEXT}`, where TEXT is JSON as text, so that a number keeps its digits. `records` in the answer to `export` counts outputs. A newer `query.analyze` ends the older one of its tab, and so does a newer `export.preview`. `cancel` works for `export.preview`. A preview answers after 2 seconds with what is there, and `end` is `time` then. `span` comes with the code `query` too. `prefs.get` gives `queries`, as it gives `history`; a place in `session.save` carries `query?`.
- **`view.open`** with a filter compiles it first. If that fails, the answer is the error `filter` or `regex`, no view is made, and the other views of the tab stay.
- **`highlights`** of a view are the texts to mark in its records (Conditions reference, section 9), in the order of the condition: `{kind: "text", text, ignoreCase}` or `{kind: "pattern", pattern, flags}`. It is left out when there are none.
- **`from`** is `{id}`, `{fraction}` or `{number}`. `{number}` serves "Go to"; if the index has not reached that record, the answer is pending ("Rules for windows" below). `dir` is 1 or -1. `inclusive` says whether the record named by `from` may be in the answer.
- **`records`** are in file order in both directions. **`end`** is `null` (there may be more), `"end"` (nothing further that way) or `"pending"` (the rest follows as `view.records`).
- **`syntaxError`** is `{offset, reason, context}`: the error row of a document. `context` is the text of the next 200 bytes. It is present when `end` is `"end"` in direction 1 and a syntax error ended the container.
- **`view`.** `records` and `end` are `null` until known. With `done: true`, `bytes` of `index.progress` is the size of the container, so the `end` of the view is its `start` plus that.
- **`whole`** in `view.window` asks for whole texts instead of one-line texts, for records up to 1 MiB. The UI uses it when records start open ("Expand all"). In the answer to `profile.get`, `whole` says that the sample holds every record, so its shares are exact, except those of suggestions that rest on an estimated number (`estimated` below). **`partly`** says that the field list leaves fields out ([section 20](#20-limits)).
- **`numbers?`** of a field in `fields` is `{min, median, p95, max, estimated?}`. `estimated` says that `median` and `p95` are estimates. The page then shows `≈` before them, and before the share of the suggestion for numbers above the 95th percentile, also when `whole` is true.
- **`members`.** `type` is the type of the member's value, and `children` its number of items or members (section 8, "Object containers").
- **`record.get`.** The record's id is in `record`, because `id` is the number of the request. In the answer, `bytes` is the size of the whole record or value. `cut` says that `text` is only the start: of a text value above 1 MiB, or of a broken record too large to send. `valid` and `reason` are as in a window record; opening a large record is what checks it.
- **`keep`** lists up to 1,000 record ids that the tab wants translated at the next Save, because the user expanded or collapsed them by hand. **`focus`** tells the server that the page got the focus, so it checks the file's identity.
- **`full`** returns the whole text of a record or value up to 16 MiB, for copying.
- **`export`** works while the count runs, and also after it was stopped: it tests what is missing. A stopped export leaves no file.
- **`skipped`** in the answer to `export` is the number of broken records left out of a JSON array. For JSONL it is 0.
- **`outline`** is `{parts, cut}`. `parts` is a list of texts and stubs in order. A stub is `{path, kind: "array" | "object" | "string", bytes, children}`.
- **`run`** is a random name for this run of the server. After a lost connection the UI uses it to see whether it reached the same run.
- **`limits`** holds the limits that the UI must know: `windowRecords` (most records in a window), `openWhole` (largest record or value sent whole when opened), `copy`, `rawEdit` and `duplicate` (largest record for each), `keepIds` (most ids in `keep`), `hash` (how much of a file's start and end `head` and `tail` cover) and `message` (largest message). Sizes are in bytes.
- **`openDialog`** is a folder given on the command line.
- **`file.show`** shows an open file in its folder, on the screen of the computer on which bigjson runs. macOS and Windows select the file, Linux opens the folder; so it is also when the file is gone and its folder is not. `showsFile` says which of the three it is. It is absent, and the request is refused, when the connection of the page does not come from this computer, when bigjson was started over SSH, on a Linux without a screen or without a program that opens folders, and on a Windows whose Explorer is not found by its whole path. A copy in a folder of bigjson is never shown. One request of a page works at a time.
- **`input`** of a file is there only for the copy of standard input (section 14): `"arriving"` while more can come, then `"ended"`.
- **`fs.locate`** without hashes answers `sure: false`, and the user confirms.
- **`fs.list`** returns at most 10,000 entries and sets `cut` if there are more. With an empty `path` it lists the folder in which bigjson was started. `size` and `mtime` may be `null`, here and in `fs.recent`.
- **`records`** of a file may be `null`: it is not known until the file is indexed.
- **`anchors`** is a list of `{view, container, anchor, ids}`. `ids` maps the old ids of `keep` to new ones. `container` is `null` if it no longer exists.

Sessions, indexes and storage:

- **`state`** of a session is `free`, `open` (here), `elsewhere` (in another bigjson) or `damaged`. `first` has the names of the first three files, `piped` is the number of files that came through a pipe, of which there is no other copy, and `bytes` is the size of the whole folder.
- **`session.open`** and **`session.create`** act for all tabs ([section 14a](#14a-sessions), "Switching"). The answer comes when the files are open or are in `missing`. `files.updated` and `session.updated` follow. Failures: `not_found`, `session_busy`, `session_damaged`, `busy`; for `create` also `bad_name` and `exists`. After a failure nothing has changed. With `session: null` the open session is left, and no session and no file is open afterwards. When no session is open, it does nothing, and the open files stay.
- **`session.create`** with `current` closes nothing: the open files, and the views, stay as they are ([section 14a](#14a-sessions), "A session from open files").
- **`id`** of a session is the name of its folder. A request names the session in `session`, because `id` is the number of the request. bigjson takes it from the page only when it has the form of a name that it makes itself. Anything else is `not_found`, before the disk is touched.
- **`session.rename`** and **`session.duplicate`** fail with `bad_name` or `exists`. **`session.delete`** of the session that is open here fails with `busy`, and of one that is open elsewhere with `session_busy`. A duplicate has the same files, filters, copies and indexed fields. The indexes themselves are built when it is opened.
- **`session.save`** carries what a tab shows. The page sends it 2 seconds after the last change, at most every 5 seconds, and when it becomes hidden. The tab that made a session sends it at once after the answer to `session.create`, because nothing else would tell the server what is on the screen. Without an open session it fails with `no_session`. Files in it that are not open are left out.
- **`folder?`** of the open session (`hello`, `session.updated`) is the folder of sessions, only when it was given with `--session-dir`. The page needs it for the command that starts bigjson again.
- **`missing`** lists the files of the session that are not open: `path`, `name`, `why`, `message`. `why` is the code of the failure, or `held` for a file that somebody else named, or `link` for one whose link leads out of the project now, in a session of the user's own ([section 14a](#14a-sessions)). **`session.mend`** is for any number of them: `open` tries again, or opens those that are `held` or `link`; `remove` takes them out; `move`, for one file only, opens it from `path`. The answer comes when all are done, followed by one `files.updated` and one `session.updated`. What could not be opened is still in `missing`, with its reason.
- **`index.list`** works without a session too. `records` and each entry of `fields` have `state` (`building`, `ready`, `stopped`, `failed`), `share`, `bytes`, `builtAt` and `message?`; an entry of `fields` also has its `path`. `refused` says why no field can be indexed: `session` (none is open), `small` (below 256 MiB) or `inside` (a container inside a line).
- **`index.create`** starts the building and answers at once; `index.updated` tells the progress. A field whose index was stopped or has failed goes on; for one that is ready nothing happens. It fails with `no_session`, or with `index_refused` and a sentence: too small, more than 16 fields, no field path, no room.
- **`index.rebuild`** deletes all indexes of the file and reads it again. For the pages it is a `file.reload`: the answer, then `files.updated`, and views answer `not_open`. The fields that had an index get a new one. Without a session it fails with `no_session`.
- **`indexes?`** of an open file (`hello`, `file.open`, `files.updated`) is what its field indexes take, in bytes. It is left out when there are none. The page asks before it closes such a file.
- **`index.stop`** and **`index.delete`** do nothing for a field that is not being built, or has no index.
- **`unindexed`** of a view are the fields that its filter reads, that have no index and could have one, at most 4. It is left out when there are none.
- **`storage.clear`** never touches what an open file uses, and answers with the bytes that it freed.
- The page cannot choose the folder of the sessions. Only the command line can.

Rules for windows:

- `checked` is 0 in a view without a spec. With a spec it is the number of records that were tested since this search began and that lie in its direction, so it never goes down.
- With a spec, `{id}` may name a record that does not match: the search starts there. `bad_id` comes only when no record starts at that offset. `{fraction}` and `{number}` lead to a record of the container as without a spec, and the search starts at that record.
- Without a spec, `end` is `"end"` as soon as the last record that way is in the answer. The UI does not need a further, empty answer to learn it.
- In a view with a spec, a window that finds fewer than `count` records is answered at once with what is there and `"pending"`. The rest follows as `view.records`, until `count` records were sent or every record that way was tested, which is `"end"`. While nothing is found, a `view.records` without records brings a new `checked`, at most 10 a second.
- In a view with a spec, `end` is `null` only in an answer or event with records, or for a `count` of 0: the server does not search further than `count` to find out whether more follow. The next request then gets the answer, which can be empty with `"pending"` or `"end"`.
- After a fault in a pass ([section 17](#17-errors)) the windows of its view fail with the same error. "Try again" opens the view again.
- A `count` above the limit is lowered without an error. 0 is allowed, and then gives no records and `end: null`.
- A `{number}` below 1 leads to the first record, and one past the last record to the last.
- A `view.window` with a `{number}` that is not indexed yet, or for a part of a document that is not read yet, is answered at once with no records and `end: "pending"`. The records follow as `view.records`. `cancel` ends it with the error `cancelled`.
- A `{fraction}` below 0 counts as 0, and one above 1 as 1. The offset is the start of the container plus the fraction of its length, rounded down. The server takes the first record that starts at or after that offset; past the last record start it takes the last record.
- `inclusive: false` leaves out the record that `from` leads to, also for a fraction or a number.
- An answer holds at most 4 MiB, counted in bytes of the texts in it. The record that would take it above 4 MiB is left out. At least one record is always sent.

A record in a window:

| Field | Meaning |
|---|---|
| `id` | The record id |
| `at` | The record's byte offset in the file as it was opened, for the scrollbar (section 5) |
| `number` | The record number, or `null` |
| `estimate` | An estimated number, when the exact one is not known yet |
| `key` | The member name, in an object container |
| `bytes` | Size of the record's text (of the value, for a member), or `null` while the index has not found its end |
| `valid` | `true`, `false`, or `null` when not checked yet |
| `reason` | Why it is broken, or the first schema violation |
| `violations` | In a schema check: list of `{path, message}`, at most 20 |
| `state` | `edited`, `inserted`, `deleted`, or absent |
| `kept` | It no longer matches but is still listed |
| `changed` | Paths that were changed |
| `kinds` | Kinds of violation |
| `text` | The one-line text, or the whole text with `whole` |
| `cut` | The text was cut |

A change in `change.add`. `path` in a single change is a list of keys and positions; in a bulk action it is path text such as `items[].price`, as in the Conditions reference.

| `kind` | Fields |
|---|---|
| `set` | `container`, `id`, `path`, `text` |
| `rename` | `container`, `id`, `path`, `to`, `nth?`; an empty `path` renames only the member that `id` names, in an object container; an `nth` beside it must be its own number. With a `path`, `nth` says which of the members with the last name is meant, from 1 in the order of the text; without it all of them are renamed |
| `replace` | `container`, `id`, `text` |
| `insert` | `container`, `after` (an id, or `null` for the start), `text` |
| `duplicate` | `container`, `id` |
| `delete` | `container`, `id` |
| `bulk` | `view`, `action`: `{op: "set", path, text}`, `{op: "remove", path}`, `{op: "rename", path, to}` or `{op: "delete"}` |

**`rev`** in `change.add`, `change.revert` and `container.find` is the `rev` of the answer in which the page saw the record or the change. If the file was read again or saved since, the answer is `not_open`, so that an edit never reaches another record that has the same id now. A step that was made since does not matter.

An entry in `change.list` has `rests: true` when the target of the change is gone (section 10). It has `seq`, `kind`, and what the Changes drawer shows: `container`, `id`, `number`, `path`, `before`, `after` (each cut after 400 characters), and for a bulk change `action`, `where` (the filter text, or the schema check) and `count`. For an inserted record, `number` is that of the record it follows.

### Events

| Name | Fields | Notes |
|---|---|---|
| `index.progress` | `file`, `container`, `bytes`, `records`, `done`, `size?` | For the container of the file itself: to all tabs. For a container inside the file: to the tabs that have a view on it. At most 10 a second for each container; the event with `done: true` is always sent. `size` is the size of the container, there as soon as its end is known, also before `done`. |
| `profile.ready` | `file`, `container` | When the first profile of a container is there: to every tab except those whose waiting `profile.get` this profile has just answered. Again, to all tabs, when a better profile replaces a provisional one, or when the profile was taken again because the file has grown. |
| `view.count` | `view`, `matched`, `checked`, `total`, `share`, `done`, `cancelled?`, `skipped`, `broken`, `elapsed`, `ticks`, `kinds?`, `fromIndex?` | The first one follows the answer to `view.open` at once, also when it says 0. Then at most 10 a second for each view; the last one, with `done: true` or `cancelled: true`, is always sent. After the file has grown, the events go on with `done: false` and end with `done: true` again. `total` is the number of records of the container, and `null` until its index is done, `share` is the part of the bytes done, `ticks` has 1,024 numbers, `skipped` counts records too large to test. `broken` counts the matches that are broken records, for the export dialog. `fromIndex` is the part of the bytes that field indexes answered. It is left out when it is 0. |
| `view.records` | `view`, `re`, `records`, `end`, `checked`, `rev`, `syntaxError?` | late records of a pending window; they continue where the last answer stopped |
| `changes.updated` | `file`, `count`, `rev`, `touched`, `undoable`, `redoable` | to all tabs. `touched` is a list of ids, or `null` for "any record". |
| `files.updated` | `files` | to all tabs, when a file was opened, closed, reloaded or saved under another name (closes that come within 20 milliseconds are told together), when the new part of a file that grew is indexed (section 6, "Changes on disk"), and when standard input has ended. `files` is the list of all open files, as in `hello`. If a request caused it, it comes after the answer to that request, and the asking tab gets it too. Phase 1. |
| `file.changed` | `file`, `what`: `grown`, `changed` or `gone`; `added?`, `canSaveAs` | A pass that stops because the file changed sends no `error` of its own. |
| `save.progress` | `file`, `written`, `total`, `done`, `anchors?` | to all tabs. The last one has `done: true` and the tab's own `anchors`. |
| `session.updated` | `session` or `null` | to all tabs, when a session was opened, made, left or renamed, or its `missing` has changed; after the `files.updated` that belongs to it. Closing files that are open does not change it, so nothing is sent then. The asking tab gets it after its answer. Phase 2x. |
| `stages.updated` | `file`, `container`, `stages` | to all tabs except the one that asked, when the tree of a container has changed. Phase 2z. |
| `index.updated` | as the answer to `index.list` | to the tabs that have a view on the container. At most 10 a second for each container; the last one, when nothing is being built any more, is always sent. The progress of a record index stays in `index.progress`. Phase 2x. |
| `error` | `re?`, `code`, `message`, `view?`, `file?`, `span?`, from 2z `link?` | `message` is a sentence for the user. `span` (`start`, `end`) is the part of the filter text to underline, only with the codes `filter` and `regex`. `link` is the place in `within`, from 0, of the filter that is wrong; `span` counts in its text then. An `error` that answers a request carries `re` and neither `view` nor `file`. One that answers no request carries `view` or `file` when it is about one, and neither otherwise: a file from the command line that cannot be opened, preferences that cannot be read. These two are sent to the first tab only, right after its answer to `hello`. Of the files that cannot be opened, the first tab hears of at most 3 and of the number of the others; the terminal names all. A fault of standard input that shows later goes to all tabs (section 14). A message whose `id` cannot be read is answered with `bad_request` without `re`. |

### Preferences

The server stores preferences, history and recent files in the user's configuration folder, in one JSON file that only the user can read. They are not in the browser, because the port changes between runs, and with it the browser's storage.

Stored: theme, wrap, colors, default depth, whether the suggestion strip is collapsed, recent files, and the filter history with its stars. The history is one list for all files, as in the preview. **Decisions:** 20 recent files; 200 filters, starred ones not counted. The file is read again before each write, and replaced by rename. If it cannot be read, bigjson uses defaults and says so once.

The history changes in steps, so that two tabs do not overwrite each other's filters. A used filter comes first; if it was there already, it moves and keeps its star, and the oldest ones without a star are dropped when there are too many. A star is set or taken away without moving the filter; for a text that is not in the list this does nothing. "Clear history" drops every filter without a star.

`prefs.set` takes these keys: `theme`, `wrap`, `colours`, `depth`, `stripFolded`, and for the history `historyUse` (the text of a filter), `historyStar` (`{text, starred}`) and `historyClear` (`{}`). Recent files come only from `fs.recent`.

The queries that were exported are kept as the filters are: 200 without a star, 2 MiB of text together, with the keys `queryUse`, `queryStar` and `queryClear`. While a session is open, the list is that of the session.

While a session is open ([section 14a](#14a-sessions)), the history of `prefs.get` and the three history keys are those of the session, by the same rules. The user's own history is not changed.

## 13. Command line

`bigjson [OPTIONS] [FILES]...`

| Option | Meaning |
|---|---|
| `-p, --port <PORT>` | Use this port |
| `--host <ADDR>` | Bind this address instead of `127.0.0.1`; prints a warning |
| `--no-open` | Do not open the browser |
| `--as <json\|jsonl>` | Read the given files as this format |
| `--from-file <MANIFEST>` | Open the files that this JSON array of paths names; repeatable |
| `--from-dir <DIR>` | Open the JSON and JSONL files in this folder; repeatable |
| `--recursive` | With `--from-dir`: also those in its subfolders |
| `--from-pipe[=<WHAT>]` | Read standard input. `data`, also when nothing is said: JSON or JSONL to show. `paths`: a list of files to open, one path on each line. `paths0`: the same with a zero byte after each path |
| `--no-cache` | Do not read or write the index cache |
| `--clear-cache` | Clear the index cache first, and delete the copies of dropped files |
| `--session <NAME>` | Open this session, or make it |
| `--session-dir <DIR>` | Keep the sessions in this folder instead of the user's data folder |
| `--sessions` | List the sessions and exit |
| `-v, --verbose` | Log to the terminal what bigjson does, never the content of records |
| `-V, --version` | Print the version |
| `-h, --help` | Print help |

- A folder in place of a file opens the file dialog there. Without files the page shows its empty screen.
- **Decisions:** a file that cannot be opened is reported in the terminal and on the page, and the others open. If none of the given files can be opened, bigjson exits with code 1. A wrong option exits with code 2. `--clear-cache` without files clears the cache and exits with code 0.
- **With `--session`** the files on the command line, and those of `--from-file`, `--from-dir` and `--from-pipe`, are added to the session, and the last of them is on the screen. A file that is in it already is not added twice. The limit of 150 files counts only what the command line names: a session keeps all of its own, up to 500. Without files, the session opens as it was left. That files cannot be opened, even all of them, is no reason to exit: the page shows them as missing. The option `--as` holds for one run and is not stored; the kind of a file that it gave is.
- `--session` needs a name. **Decision:** `--session` alone does not list the sessions, because the next word on the line could be a file; `--sessions` does. It prints name, files, size and last use, one session on a line, the one used last first.
- `--session-dir` makes the folder if it is not there. Without `--session` it only sets the folder that the page lists.
- Exit code 1 with a sentence: the session is open in another bigjson, is damaged, or was made by a newer version; the folder of `--session-dir` cannot be used. Exit code 2: a name that is not allowed.
- `--no-cache` and `--clear-cache` are about the cache only. They leave sessions alone.
- With files given in any of the ways of "Several files at once" below, `--clear-cache` clears the cache first and then opens them.
- The server runs until Ctrl+C. With unsaved changes, the first Ctrl+C prints which files have pending changes and asks for a second Ctrl+C to quit. During a save, the first Ctrl+C says so; the second cancels the save, removes the temporary file and quits.
- The page asks before closing while changes are pending.
- **For tests:** when the environment variable `BIGJSON_DATA_DIR` is set, the cache, the copies, the preferences and the sessions lie below that folder. It is not in `--help`.

### Several files at once

Files can be given as plain arguments, in a manifest, by a folder, and through standard input. All of these can be given together, and all but `--from-pipe` more than once.

```text
bigjson a.json b.jsonl
bigjson --from-file manifest.json
bigjson --from-dir logs --recursive
kubectl logs my-pod | bigjson --from-pipe
find . -name '*.json' -print0 | bigjson --from-pipe=paths0
```

- **Order. Decision:** the files open in the order of the command line, whatever way each was given; those of a manifest or a list in its order. A file that is named twice, also under two names, opens once, at its first place.
- **Standard input** can be read only once, so `--from-pipe` given twice is a wrong option, whatever it is to read. The word after `=` has to be joined to the option: in `--from-pipe paths`, `paths` is a file.
- **Manifest.** A JSON array. An item is a path as text, or an object `{"path": "…", "as": "json" | "jsonl"}`, where `as` can be left out. Relative paths count from the folder of the manifest, as it was named. The manifest is UTF-8; a byte-order mark is accepted. **Decisions:** an object with any other name in it is refused, because a misspelled `as` would otherwise do nothing. One wrong item refuses the whole manifest, and the message says which item it is.
- **Folder.** The files that the Open dialog shows as JSON-like (section 14), by name in the order of the dialog. With `--recursive`, the files of a folder come before those of its subfolders. **Decisions:** links to folders are not followed, so there are no loops; subfolders whose name starts with a dot, and those named `node_modules`, are left out. A folder that is itself given with `--from-dir` is read whatever its name is. A subfolder that cannot be read is reported, and the others are read.
- **List of paths** (`paths`, `paths0`). Relative paths count from the folder in which bigjson was started. A line ends with `\n` or `\r\n`. Blank lines are left out. There are no comments: `#` can start a file name. The whole list is read before the page opens. On Linux and macOS a path can be any bytes, on Windows it has to be UTF-8.
- **Kind.** `--as` holds for all given files, those of a manifest, a folder and standard input included. The `as` of an item in a manifest wins for that item.
- **A folder in a manifest or a list** is reported as a file that cannot be opened. Only a plain argument opens the dialog.
- **Faults.** A manifest, a folder or a list that cannot be used is treated as a file that cannot be opened: it is reported in the terminal and on the page, and the others open. This holds for a manifest that is missing, too large, not JSON, no array or has a wrong item; for a folder that is missing, is no folder, cannot be read or holds no JSON-like file; and for an empty manifest or list. If nothing at all can be opened, bigjson exits with code 1.
- **150 files. Decision:** the command line opens the first 150 files that it names, in the order of "Order" above: plain arguments, manifests, folders and lists together, a file that is named twice once. A folder given as a plain argument is for the file dialog and is no file; piped data is not counted. A name counts whether or not a file is there. The others are left out and not read, the start is a normal one, and the terminal and the page say once: "bigjson opens only the first 150 files. The others were left out." A folder is not looked through further after the first file that is left out.
- **Handles.** While it opens the files of the command line, bigjson keeps 64 handles back for its own work. If the system gives no more, the remaining files are not opened, one message says how many, and the server runs with the others. macOS usually allows 256 handles, and the 150 files of the command line fit into them.
- **Size.** A manifest or a list of paths has at most 4 MiB.

| Exit code | When |
|---|---|
| 0 | bigjson was ended with Ctrl+C or by the system, or `--clear-cache` was given alone |
| 1 | None of the given files can be opened, or the server cannot start |
| 2 | A wrong option; `--from-pipe` without piped data |

What `--from-pipe` does with data is in section 14, "Standard input".

### Remote use

To read a file on a server: run `bigjson --no-open <file>` there, forward the port with SSH, and open the printed link on your own computer, with the forwarded port in it. Everything about files then means the server's disks: paths, the Open dialog, and the search for a dropped file. A file dropped from your own computer is not found there, so it is offered as "Open a copy".

## 14. Opening files

1. **On the command line** (section 13).
2. **In the Open dialog**, a file browser served by bigjson: a path field with completion, folders and files with size and date, recent files, several files at once. It shows JSON-like files by default (`.json`, `.jsonl`, `.ndjson`) and has an "All files" switch.
3. **By dropping files on the page.**

A browser never tells a page where a dropped file lives, so bigjson looks for it:

1. The page sends the name, size, modification time and the SHA-256 of the first and last 64 KiB.
2. Within 2 seconds the server looks in the folders of recent and open files; in the folder bigjson was started in, 4 levels deep; in Downloads, Desktop and Documents, 3 levels deep; and on macOS in the Spotlight index (`mdfind`), if present.
3. A file with the same name, size and time whose hashes match is opened in place. Several matches: the user picks one.
4. No match: the dialog asks for the path, or offers "Open a copy". The page then copies the file into bigjson's cache folder. The dialog says that edits change the copy and that Save as writes it elsewhere.

**Decision:** copies are deleted when they are 7 days old, at the start of bigjson, and by `--clear-cache`, which also deletes exports that wait for their download. A copy and the file that holds its name (section 12, "Transport") are deleted together. Copies do not count towards the 1 GiB of the index cache. A copy that is open in a bigjson is deleted by no other one, neither for its age nor with `--clear-cache`: it has a lock as that of standard input does (below). The copy of standard input goes earlier: see below. While a session is open, copies are made in the session and stay as long as it has the file ([section 14a](#14a-sessions)).

The hashes need a secure context, which `127.0.0.1` is. With `--host` over plain HTTP the page cannot hash. The match is then by name, size and time only, and the user always confirms.

Opening a file that is already open shows the open one.

### Standard input

`--from-pipe` shows what another program writes, for example `kubectl logs -f my-pod | bigjson --from-pipe`. The data can be larger than memory and it can go on for hours, so bigjson writes it to a copy in its cache folder as it arrives, beside the copies of dropped files, and opens that. The name on the page is `stdin`. Everything else works on it as on any file: edits change the copy, and Save as writes it elsewhere.

- **It grows** as a file on disk does (section 6, "Changes on disk"): the records that are there can be used, and new ones follow. The writer tells the watcher of each part, because macOS and Windows may report the writes to an open file late. While bigjson compares the file with its identity it writes nothing, so that size and time fit together.
- **Kind. Decision:** `--as` decides, if given. Otherwise the first line that is not blank does, as soon as it can:

  | The first line that is not blank | Kind | Opens |
  |---|---|---|
  | starts with another character than `{` or `[` | JSONL | at once |
  | cannot be the start of a JSON value, such as `[INFO] ready` | JSONL | when the line is complete |
  | is one complete JSON value | JSONL if anything but white space follows; a document if nothing does | when something follows, or at the end |
  | is the start of a longer value | document | at the end |

  Only a first line of up to 4 MiB is looked at like this. After a longer one the kind is decided at the end, by steps 4 and 5 of section 6. An input without anything but white space is JSONL.
- **A document opens when all of it is here**, because one that grows is another document each time.
- **Waiting.** bigjson waits up to one second for the input to open, so that a short one is there when the page comes. After that it starts without it, says so in the terminal, and the file appears on the page by itself.
- **The end** of the input changes only `input` of the file (section 12), and the file no longer grows. A program that was killed and one that has finished look the same from here. A last line without a line end is a record like any other.
- **Memory.** The input is read in parts of 64 KiB, and each is written before the next one is read. If the disk is slower than the other program, that one waits.
- **Not UTF-8.** Input that starts like UTF-16, UTF-32 or something that is not text is refused as a file is, and its copy is deleted.
- **A fault** while reading or writing, such as a full disk, ends the reading. A message in the terminal and on the page gives the reason. What arrived until then stays open. The other program then waits, or fails, with its next write.
- **No piped data.** If standard input is a terminal, bigjson says so and exits with code 2. It never waits for typing.
- **Closing. Decision:** closing the file on the page ends the reading and deletes the copy at once. The piped data cannot be opened again, so the page asks first, also when the input has ended: title `Close stdin?`, buttons `Cancel` and `Close and delete`. If other files are closed with it, the question says so and how many ([UI reference](2026-12-23-bigjson-ui-reference.md), section 8). The other program then waits with its next write until bigjson ends, or fails if it ends itself.
- **Ctrl+C** in a terminal reaches both programs, so it ends bigjson too.
- **`--no-cache`** turns off saved indexes. The copy is needed, so it is written all the same. Its index is never saved, with or without this option.
- **Deletion. Decision:** the copy is deleted when bigjson ends, also by Ctrl+C, unlike the copies of dropped files. Closing the file and Save as delete it earlier. What is piped is often a log, with private data in it and gigabytes long, and nobody expects a pipe to leave it on the disk; and it can usually be made again. `--help` says so. The same holds for the other ways to ask a program to end: a closed terminal, SIGTERM, and Ctrl+\\ on Linux and macOS. If bigjson is killed or crashes, the copy stays, and goes after 7 days or with `--clear-cache`, as the others do.
- **Another bigjson** never deletes a copy that is in use, neither when it is old nor with `--clear-cache`. **Decision:** beside the copy lies `<stored name>.lock`, which bigjson keeps locked as long as it has the copy. The system gives the lock back when the program ends, in whatever way, so it is sure and needs no clock. The copy itself is not locked, because on Windows it could then not be read. On a network drive that knows no locks, the rule does not hold.
- **Recent files** do not name the copy.

## 14a. Sessions

A session is a named piece of work: files, what was looked at in them, their filters and their indexes. Without a session, bigjson works as described everywhere else in this document, and remembers nothing more than that.

(In `crates/bigjson`, the module `session` is one browser tab's connection. The module for this section is `saved_sessions`.)

### What it remembers

| Part | Detail |
|---|---|
| The files | Path, the kind if it was given (for standard input always), and where it came from: named by the user, a manifest, a folder, a pipe, a dropped copy |
| What was on the screen | The active file. For each file the containers that were looked at (at most 20, newest first), each with its applied filter and its place |
| The filter history | With the stars. It takes the place of the user's own history as long as the session is open |
| The queries | The history of queries with its stars, and for each place the query exported last. A new session starts with the starred ones |
| The record index of every file of 1 MiB or more | So a file opens with exact numbers at once. **Decision:** a smaller file is indexed as fast as its saved index would be read. |
| The indexes on fields | [Section 8a](#8a-field-indexes) |
| Copies | Piped data, and dropped files that were copied, as long as the session has them |

**Approved on 2026-12-30, not built yet:** with the [simple view](2026-12-30-bigjson-simple-view-design.md) a session also remembers the search and which files are in view, and one filter counts for all of them.

Not remembered: pending changes, text in the filter input that was not applied, which records are expanded, the current line, exports.

**Decisions:**

- Open files are shared by all browser tabs, and so is the session. Of several browser tabs, the one that showed something last decides what is remembered as "on the screen".
- A new session starts with the starred filters of the history that was in use before it.
- Theme, wrap, colors, depth and the recent files belong to the user, not to a session.

### On the disk

Sessions lie in the folder `sessions` in the user's data folder, or in the folder given with `--session-dir`. Each session is a folder:

```text
sessions/
  api-errors-3f9a61c2/
    session.jsonl          the state, and its seal
    lock                   held by the bigjson that has it open
    indexes/9c1e…/         one folder for each file: record index, field indexes
    copies/                data of pipes, and dropped copies
```

- **What is a session.** Only a folder that lies directly in the folder of sessions, is not a link, has a name of the form below, and contains a `session.jsonl`. Everything else there is not listed and never touched: with `--session-dir` the folder can be a project with other things in it.

- **The name** has 1 to 64 characters, without control characters, `/` and `\`. White space around it is left out. Two sessions in one folder cannot have names that differ only in the case of their letters.
- **Decision:** the name of the folder is made once: the ASCII letters and digits of the name in lower case, with `-` for everything between them, at most 32 characters, then `-` and 8 random hex digits. It never changes. So any name works on all three systems, and renaming writes one file. If two sessions have the same name all the same, because a folder was copied by hand, `--session` opens the one that was used last and says so.
- **The state** is one line of JSON with `format: 1`, and a second line with the seal. It is replaced by rename. A file with a higher format is not touched: "The session `<name>` cannot be read: it was made by a newer version of bigjson".
- **Paths** are absolute. **Decision:** with `--session-dir`, the path of a file below the folder around the session folder is stored relative to that folder, as `./logs/a.jsonl`, with `/` on every system. So a project with its sessions in it can be moved. A copy is stored by its name only and is looked for only in the folder `copies` of its session. A file whose path is not valid UTF-8 can be opened but not remembered; bigjson says so once.
- **With `--session-dir`** bigjson writes a `.gitignore` into the folder of sessions, unless there is one: it leaves out `indexes`, `copies` and `lock` of every session, because they hold values of the files. The state is not left out: whoever wants to share a session can.
- Folders are made with the permission bits `700` and files with `600`. A session is private: it holds paths, filters, and in the indexes and copies the values of the files.
- **When it is written.** A change of the files, the name, the indexes or the history: within a second. A change of the stages: the page tells it at once, or a second after the last one that it told, and it is written within a second of that. What is on the screen: at most every 5 seconds while it changes, and when the session is closed or bigjson ends, in each of the ways that [section 14](#14-opening-files) names. After a crash at most the last 5 seconds are missing.
- **Too large a state.** When it would pass 64 MiB, the oldest filters without a star are dropped first, then the oldest places: those without stages before those with stages, and the file on the screen last, of which the list that it shows is the very last. When stages have to go, bigjson says so once for each file; the server has them until the file is closed, the session is left or bigjson ends. A file that still does not fit is opened but not remembered; bigjson says so once.
- **A state that is larger than a message. Decision:** a message has at most 40 MiB ([section 12](#12-server-and-protocol)), and the answers and events that tell of a session have all of its view. What they have no room for beside the files is left out **there only**, and nothing is told: the state on the disk and the server keep it. First goes the tree of a list, that of the file on the screen last: the names and the filters of its stages, which stage each stands in, and which of them are a rest. Its place then has its `stages` with an empty `text`, which no stage has: only `id` and where each was left. The page asks for the tree (`stages.get`) before it opens the list, and shows it as it was left. When its stage is gone by then, the list opens at the top, the filter stands in the bar and is not applied, and the user is told. In a `session.save` it says such stages again as they came, and the server takes only the places from them. Only when even that is too much, whole places go, the file on the screen last; a place that no page was told of stays when a page saves without it. In the other direction, the places in `session.save` take at most 32 MiB. The file on the screen comes first; other files are named with all of their places or not at all, and the session keeps what it has of a file that is not named.
- **Damaged state.** The session is listed as damaged, cannot be opened, and can be deleted. bigjson never writes over it.

### One bigjson at a time

**Decision:** a session is open in one bigjson at a time. Opening it a second time is refused: "The session `<name>` is open in another bigjson". Two programs that write one state would lose each other's work, and a read-only second one would need rules of its own. The lock is one of the system, so it ends with the program, also after a crash. To list the sessions, bigjson tries each lock for a moment; so opening tries for 200 milliseconds before it says that a session is open elsewhere. Where the system has no locks, as on some network drives, bigjson says so in the terminal and goes on without one.

A session that was just left can still be held by work that has not ended. Opening, renaming, duplicating and deleting it wait for that, at most 5 seconds. Then the answer is `read_failed`, and the user can try again.

### Opening a session

The files are opened as if they stood on the command line, those that were open last first. Then each is compared with the state for which its indexes were saved ([section 6](#6-reading)):

| The file is | What bigjson does |
|---|---|
| the same | Uses the indexes. The place and the filter are restored. |
| larger, and has only grown (JSONL) | Uses the indexes for the old part and goes on from there |
| another one | Deletes the indexes and builds them again. The filter is restored, and the place by its share of the bytes. In a document, lists inside it are restored only when they are reached by names alone. |
| gone, or cannot be opened | Stays in the session and in the sidebar, with the reason. The user can point to where it is now, try again, or remove it from the session. |

A folder or a manifest is not read again. The same command, run again with the session, adds what is new.

A file that is opened while a session is open belongs to it. Closing a file removes it from the session and deletes its indexes. **Decision:** the page asks first when the file has indexes on fields.

### A session from open files

`Save as session…` makes a session from what is open. Nothing is closed.

- The record indexes that are complete are saved into it at once, the others when they are.
- Dropped copies, and the copy of standard input when that has ended, are copied into the session, with their names and their modification times. The open file goes on reading the old copy; "Reload" and the next start read the one in the session. **Decision:** it is copied and not moved, because an open file cannot be moved on every system. The old copy goes as it would without the session. When it lies in the folder of an earlier session it stays there, because that session still has it, and that folder stays allowed as long as the file is open.
- Standard input that is still arriving cannot be copied yet: the answer is `busy`. With `force` that file stays open but is not in the session.
- When another session is open, that one is written and let go as soon as the new one is on the disk. It keeps its files, and its building stops. The new one gets the same files, filters and places and the names of the indexed fields. The indexes on fields are built again.

### Switching

A session can be opened, made and left in the page without a new start of bigjson. All browser tabs follow, because they share the open files.

1. The other session is locked and read first. If that fails, nothing changes.
2. Without `force`, the answer is `busy` when something would be lost or cut off: a running export, standard input that is still arriving, and its copy when no session has it. From phase 3 on, pending changes too. With `force` the export is stopped and the reading ends. A copy that belongs to the session stays in it with what has arrived; one that belongs to none is deleted, as when its file is closed. The answer is also `busy` when the state of the open session cannot be written: then what has changed in it would be lost. Nothing has changed, and `force` goes on without it. When there are several reasons, one message names them all.
3. The state of the old session is written. Its passes and the building of its indexes stop. What was built is used the next time.
4. All files are closed, and the views in every browser tab with them. The files of the other session are opened. The list of open files changes in one step, so no page is told a list that mixes the two sessions. `session.updated` follows the new list.

### What is trusted

A session folder can come from somebody else: in a shared project, or from the internet.

- **Nothing in it is ever run.** It holds data only.
- **The seal.** Each user has a secret of 32 random bytes in the data folder, in a file that only the user can read. The seal of a state, and of every single part of an index, is a SHA-256 over the secret, what it is for, and the content. "What it is for" is its kind, the name of the session's folder and the key of the file. So bigjson knows what it wrote itself for this user, and a sealed part of one session or file is worth nothing in another. A session folder that was given another name by hand counts as made by somebody else.
- **Indexes without the right seal are deleted and built again.** A forged index could hide records.
- **Files of a session without the right seal are not opened on sight**, with one exception. **Decision:** with `--session-dir`, those below the folder around the folder of sessions, the project, are opened without asking. The others are listed with "Not opened: somebody else made this session", and the user opens each one or all of them. On Windows, a path alone can make the computer log in to a foreign server.
  - Without `--session-dir`, or when the folder around it is the user's home folder or the root of a drive, there is no project and nothing is opened on sight.
  - A link inside the project counts by where it ends. bigjson reads the link itself, step by step, and never follows one that leads outside the project to find out.
  - **In a session with the right seal**, too, a file of the project whose link leads out of it now is not opened on sight: the link was made later, because the state names real paths. It is listed with "Not opened: a link leads out of the project now", and the user opens it in the same way.
  - A file that waits for the user has `held: true` in the state, and stays so until the user opens it. **Decision:** when its link is the reason, it has `link: true` beside that, because bigjson does not look at the file again at the next start. `link` counts only in a state with the right seal, only beside `held`, and only for a path that is written as one in the project: else somebody else could call the files that they named the user's own. The path is asked for too, because an older bigjson keeps the field that it does not know, and gives the state its own seal.
- **Copies.** A forged state cannot name a copy outside of the session's own folder, so nothing else is ever deleted as a copy.
- bigjson writes only below the session's own folder, under names that it makes itself. The one exception is the `.gitignore`, which is made only when nothing has that name, not even a link. A session folder, or a folder in it, that is a link is not used.
- Every size, count and offset read from a session is checked against the limits of [section 20](#20-limits) and the size of the file before it is used.

### Copies in a session

While a session is open, standard input and dropped files are copied into its folder `copies`. These copies are not deleted after 7 days, not by `--clear-cache`, and **not when bigjson ends**: that rule of [section 14](#14-opening-files) for standard input holds only without a session. Their record index is saved as for any file of the session. The kind of standard input is stored, because the copy alone does not tell it. They go when the file is closed, which removes it from the session, or when the session is deleted. The page asks before it closes piped data, also after a new start: `input` of the file is `ended` then. When a session is made from the open files, their copies are copied into it.

When a copy that lies in the cache or in another session is opened while a session is open, it is copied into the open session and opens under its path there. This does not hold for bigjson's own copy of the standard input of this run, nor when the session has no folder for copies.

A copy that was not opened is deleted when the reading ends. When a session is opened, files in `copies` that its state does not name are deleted. The name file of a copy that is named stays.

- **No lock file. Decision:** the copy of standard input gets no `<stored name>.lock` in a session. The lock of the session already keeps every other bigjson away, and nothing outside of the session deletes in its folder. When such a copy is copied into a session, its lock file is not. One that lies there all the same, because somebody copied it by hand, is deleted as a file that nobody names.
- **Order.** The copies and indexes of files that were closed are deleted after the state that no longer names them is on the disk, for all of them together. After a crash between the two, copies that nobody names go when the session is opened, and indexes of files that are not in the session count as unused (below).
- **Copies of dropped files** are deleted when the file is closed too, but the page does not ask for that alone: the file that was dropped is still where it was.

### Storage

The page shows what sessions, indexes and the cache take, and clears on request:

- the index cache, and the copies outside of sessions that no open file uses. The copy of standard input that another bigjson still has is neither counted nor deleted ([section 14](#14-opening-files), "Another bigjson")
- **Unused indexes:** those of sessions that were not opened for 30 days, and those of files that are no longer in their session. The sessions stay, and build their indexes again when they are opened.

What is deleted, and when:

| What | Only |
|---|---|
| Files of the user | Never |
| A session, its filters and places | When the user deletes the session |
| A copy | When the user takes the file out of the session, or deletes the session |
| An index | The same, and: when the user deletes or rebuilds it or clears the storage; when it no longer fits its file, is damaged or has a wrong seal; when it turns out to be too large ([section 8a](#8a-field-indexes), "Building") |

Deleting a session first renames its folder to `.deleted-<8 hex digits>`. Then `session.jsonl`, `lock`, `indexes` and `copies` in it are deleted, and the folder itself if it is empty then. What a crash leaves behind under such a name is deleted in the same way at the next start. Anything else that somebody has put there stays.

A new session is built under the name `.new-<8 hex digits>` and gets its real name as the last step, when its state is on the disk. The seals use the real name from the start, and the lock is taken after the renaming. What a crash leaves behind is deleted at a start like `.deleted-…`, but only when nothing in it has changed for a day: another bigjson may be building it.

## 15. UI

**Approved on 2026-12-30, not built yet:** the [simple view](2026-12-30-bigjson-simple-view-design.md) and the [filter popup](2026-12-30-bigjson-filter-popup-design.md) replace the filter bar, the suggestion strip and the view bar.

A TypeScript port of `design/mockup/`, module for module, with no UI framework. Strict TypeScript, Vite for building, Vitest for unit tests, Playwright for end-to-end tests. The [UI reference](2026-12-23-bigjson-ui-reference.md) says what each screen does.

### Modules

| Preview module (`design/mockup/js/`) | In the product |
|---|---|
| `app`, `bulk`, `completion`, `conditions`, `dom`, `drawers`, `editing`, `filterbar`, `format`, `help`, `layers`, `openfiles`, `pending`, `rowactions`, `schemapanel`, `scrollbar`, `sidebar`, `statusbar`, `suggestbar` | Carried over |
| `scroller`, `lines`, `render`, `files`, `session` | Carried over with the changes below |
| `data`, `view`, `worker`, `profile`, `schema`, `query`, `query-parse`, `query-complete`, `predicate`, `changes`, `recount`, `record`, `formats` | Replaced by the server. Small helpers that panels still need (writing a path, naming a type, wording a change) move to `paths` and `format`. |
| New | `transport` (interface), `client` (protocol over WebSocket), `windows` (window cache), `jsontext` (record text → tokens and members, without building values), `paths` |

Changes to carried-over modules:

- **`scroller`:** its source answers from the window cache and says "pending" when a record is not there yet, which the scroller already handles. Everything that computes with ids or with the number of records (`#idAt`, `#updateBar`, `goTo(0)`, `goToEnd`) uses byte fractions and the server's order instead. The thumb's height is the visible bytes divided by the container's bytes.
- **`lines`, `render`:** work on tokens of `jsontext`. They must accept a text that was cut. They build text nodes, not HTML strings.
- **`files`, `session`:** hold only what belongs to the tab. Changes, counts and profiles come from the server.
- Positions and sizes are set through `element.style`, never through a `style` attribute, which the page's security policy blocks. The preview uses the attribute in `render.js` and `editing.js`.

The preview's simulated data layer is kept behind the `transport` interface as a demo transport, for UI tests and for development without the binary. It is not in the shipped bundle. It answers an `op` for which it has no handler with the code `internal` and a message that names the `op`, while the real server answers an unknown `op` with `bad_request`; the difference is intended, because it shows a developer that the demo lacks a handler.

### Where the product differs from the preview

| Subject | Preview | Product |
|---|---|---|
| Record numbers | Always exact | Estimates marked `≈` until indexed |
| Search and count | Stop after 2,000,000 and 1,000,000 records | No such limits; each can be canceled |
| Object containers | Filter disabled | Filter works, with `$key`; the search looks at keys and values; members can be deleted and renamed |
| Regular expressions | JavaScript's | Rust `regex` crate |
| Conditions | No arithmetic; integers rounded above 2^53; days such as 31 February accepted by `is date` | Arithmetic; integers exact in 64 bits; dates must exist; a `-` touching a name is an error. Full list: Conditions reference, section 15 |
| Bulk change | Can be added while counting, with a projected `≈` number; later applied by its condition | Waits for the complete count; applies to a frozen set |
| Bulk change and the count | Counts everything again | Evaluates only the frozen set again |
| Bulk edit in Schema check | Hidden | Offered, on the records the check shows |
| Large records | Always whole | Open in parts, with stubs |
| One-line text | At most 700 characters, 6,000 with Wrap | The same, but never more than the 4 KiB sent |
| Record text | Rewritten from parsed values | Exactly as written in the file |
| Drawing | HTML strings with escaping | Text nodes only |
| Filter colors, errors, completions | In the page | From the server. New text stays uncolored until the answer comes; answers to older text are dropped. |
| Label "Preview · sample data" and "Preview only" notes | Shown | Gone |
| Single JSON document | Can be scrolled anywhere | Not past its indexed part |
| Percentages (thumb, "Go to 60%") | Share of records | Share of bytes; in a list of at most 400 records, share of lines |
| Field sample | First 20,000 records plus 20,000 spread out | 200 places with 100 records each |
| Shares from a sample that holds every record | Marked `≈` like all others | Exact, shown without `≈` |
| Density marks | 400 parts | 1,024 parts |
| Inferred `enum` | At most 8 distinct values of any type | At most 12 distinct texts |
| Inferred `required` | Present in 99% of the sample | Present in all of the sample |
| Schema keywords | A short list | All of draft 2020-12, without outside references |
| Export | A toast, no file | A file at a path, or a download |
| Breadcrumb and Backspace | One level; Backspace goes to the file | Every level; Backspace goes up one |
| Menu for a file | None | A button `More` in the file's row in the sidebar, before its `×`. The menu has "Reopen as JSON" for a JSONL file and "Reopen as JSONL" for a document. |
| Zoom | Only into marked lists | "Zoom in" in the More menu for any array or object that is not empty |
| Rename a key, insert at the start | Not offered | "Rename key…" in the More menu; "Insert record above" on the first record |
| Filter history, theme, wrap, colors, depth, collapsed suggestion strip | Lost on reload, except the theme, which the browser stores | All stored by the server and kept between runs; history has "Clear history" |
| Drop, no match | "Copy it in instead" | "Open a copy" |
| Keyboard | "Show more", "Expand a record fully" and picking a value in a closed record need a pointer | Everything has a key or a menu entry; the UI reference, section 13, lists the gaps to close (phase 5 at the latest) |
| Changes during a save | Insert, duplicate, delete, restore, bulk edit and revert still work | Every change to that file is refused until the save ends |
| Messages of a dialog that closes at once ("Added to pending changes", the export result) | Never seen, because they close with the dialog | Shown after the dialog has closed |
| Many open files | The list of files pushes the fields out of the sidebar | The list takes at most 45% of the sidebar and scrolls. The message that bigjson stopped, which names all files, takes at most 40% of the window and scrolls. |
| Click on a field in Schema check | Writes into the hidden filter text | No effect on the filter |
| Shortcuts dialog | Leaves out some shortcuts that work | Lists every shortcut of the UI reference, section 10 |
| Double-click on a file in the Open dialog | Not certain to work: the row is rebuilt between the clicks | Opens the file; an end-to-end test covers it |

### Other rules

- **Browsers:** the current and the previous version of Chrome, Edge, Firefox and Safari.
- **Accessibility:** everything reachable by keyboard (shortcuts are in the UI reference), roles as in the preview, text contrast at WCAG AA, reduced motion respected.
- **The list of open files** ([UI reference](2026-12-23-bigjson-ui-reference.md), section 8). **Decision:** files that came from the command line, in whatever way, are closed and joined by others like any file. The menu of a file has `Close the others`. With more than 20 open files, `Find a file` above the list shows those whose name contains a text, without regard to case; the number of files stays the total. While it holds a text, `Close N files` closes the files that are listed. The list scrolls to the file that becomes active. Closing changes nothing on the disk, so only standard input is asked about (section 14).
- **Go to:** a record number (waits for the index when needed, with Cancel), a percentage, `first` or `last`.
- **Copying** a record or value larger than 16 MiB is refused with a hint to export.
- **Lost connection. Decision:** the page tries again once a second for 5 seconds. If it reaches the same `run`, it opens its views again and goes on. Otherwise it says that bigjson stopped and that pending changes are lost.
- **Sessions and indexes** are not in the preview. Their screens are in the UI reference, sections 15 to 18: a menu for the session in the top bar, the dialog `Sessions`, and the dialog `Storage`. New modules: `savestate`, `sessionspanel`, `storagepanel`. The panel `Indexes` is not on the page since 2027-01-01 (section 8a).
- **Version. Decision:** if `hello` reports another version than the page was built for, the page reloads once.

## 16. Distribution

- **Packages.** `@bigjson/cli` holds a small Node launcher (`bin/bigjson.js`, Node 18 or later) and lists one package per platform in `optionalDependencies`: `@bigjson/darwin-arm64`, `@bigjson/darwin-x64`, `@bigjson/linux-x64`, `@bigjson/linux-arm64`, `@bigjson/win32-x64`. Each platform package declares `os` and `cpu` and holds only the binary. npm installs the one that fits.
- **Name.** The package is `@bigjson/cli` and gives the command `bigjson`. It is started with `npx @bigjson/cli`. The plain name differs from an older package by punctuation alone, which npm most likely refuses.
- **Linux** binaries are static (musl), so they run on glibc and musl systems.
- **Launcher.** It finds the platform package, runs the binary with the same arguments, input and output, passes signals on, and returns its exit code. If no platform package is there, it names the supported platforms and says how to report the gap.
- **No install scripts** and no download at install time. It works offline from the npm cache and with scripts disabled.
- **Versions.** All packages carry the same version. Semver, 0.x until the first stable release.
- **Size target:** under 10 MB per compressed platform package.

Release workflow (GitHub Actions, on a version tag):

1. Build the UI once.
2. Build the binary per target: macOS on macOS runners, so the linker signs the binaries ad hoc; Linux musl; Windows MSVC.
3. Run the tests.
4. Assemble the npm packages with `cargo xtask npm`.
5. Publish the platform packages first, `@bigjson/cli` last. With npm provenance if the repository is public, otherwise without (question d on the first page).

Publishing needs a secret that the owner sets up. Publishing is always the owner's decision: step 5 waits for approval in GitHub.

## 17. Errors

Messages are full sentences. Each says what happened and what the user can do. `code` is the value in the `error` event.

| Situation | What the user sees | What bigjson does |
|---|---|---|
| File not found (`not_found`) | "No file at `<path>`" | Opens the other files |
| No permission (`no_permission`) | "You are not allowed to read `<path>`" | The same |
| A folder given as a file | The file dialog, at that folder | Command line only; `file.open` answers `is_folder` |
| Not UTF-8 (`encoding`) | "This file is UTF-16. bigjson reads UTF-8 only.", or the same with "UTF-32" or "not text" | Refuses the file |
| A manifest that cannot be used (`read_failed`; `not_found` and the like as for a file) | "`<path>` is not a manifest: …", with the reason: the place of the JSON error, "it is not an array", "item 3 must be …", "it names no files", or the limit of 4 MiB | Opens the other files |
| `--from-dir` on something that is no folder, or without a JSON-like file in it (`not_found`) | "`<path>` is not a folder"; "No JSON or JSONL files in `<path>`" | The same |
| A list of paths that cannot be used (`read_failed`) | "The piped data is not a list of paths: …", with the reason | The same |
| More than 150 files named on the command line (`too_large`) | That only the first 150 are open | Goes on with those |
| No more file handles while the files of the command line are opened (`read_failed`) | How many files were not opened, and that the system's limit for open files is the reason | Goes on with those that are open |
| `--from-pipe` with a terminal as standard input | In the terminal: "--from-pipe needs piped data, for example: …" | Exits with code 2 |
| Standard input cannot be read any further (`read_failed`), or its copy cannot be written (`no_space`, `write_failed`) | The reason, and that what came until then stays open | Ends the reading |
| Broken record | The text of the line with the reason | Goes on; `$valid` is false |
| Syntax error in a document | The records before it, then a row with offset, reason and the next 200 bytes; "Reopen as JSONL" | Ends the container there |
| File changed on disk | A banner with Reload; with pending changes also "Export pending changes" | Stops passes; refuses Save |
| File deleted on disk | A banner with Save as | Goes on reading from its open handle |
| Record no longer there (`bad_id`) | Nothing; the UI asks again by fraction | Answers with the error |
| Container replaced or deleted, or a container path that cannot be opened (`container_gone`) | The nearest container around it, and a short note | Closes the view, if there is one |
| Filter does not parse (`filter`) | The message with its column, as in the preview; the last results stay, dimmed | Keeps the old view |
| Unsupported regular expression (`regex`) | For example "Look-around such as (?=…) is not supported", with the column; wording in the Conditions reference | The same |
| Schema does not parse (`schema`) | "Not valid JSON: …" or "Not a valid schema: …" in the drawer | Keeps the last good schema |
| Schema with outside references (`schema_ref`) | "References to other files or URLs are not followed: `<reference>`" | The same |
| Bulk change before the count is complete (`counting`) | "Still counting" on the disabled button | Refuses the change |
| Record too large to edit, duplicate or copy (`too_large`) | The size, the limit, and a hint (edit single values; export) | Refuses the action |
| Save: changed on disk (`changed`) | "The file changed since it was opened", with Reload, and Save as if the original bytes can still be read | Writes nothing |
| Save: no space (`no_space`) | Needed and free space; Save as | Writes nothing |
| Save: hard links, folder not writable (`cannot_replace`) | The reason; Save as | Writes nothing |
| Save: held by another program (`locked`) | "Another program has this file open"; Save as | Removes the temporary file |
| Save fails midway (`write_failed`) | The system's reason, and "Your file is unchanged and your changes are still pending" | Removes the temporary file |
| Export or Save as: target exists (`exists`) | "`<name>` exists. Replace it?" | Waits for `overwrite` |
| The copy of a dropped file fails (`upload`) | The reason, and the path field again | Deletes the partial copy |
| Port taken (`--port`) | In the terminal: "Port `<n>` is in use. Choose another with --port." | Exits with code 1 |
| No free port from 4190 to 4289 | The same hint | Exits with code 1 |
| Browser cannot be opened | In the terminal: "Open this link in your browser", and the URL | Goes on |
| Connection to the server lost | "bigjson has stopped" with the command to start it again, and "Pending changes are lost" when there were some | Section 15, lost connection |
| Internal error in a pass (`internal`) | "Something went wrong while filtering", with Try again | Ends that view's pass; the server keeps running |
| Wrong or missing token | A plain 401 page: "Open the link that bigjson printed in the terminal" | Refuses the request |
| Wrong `Host` or `Origin` | A plain 403 page | Refuses the request |
| A file of a session that somebody else made, or one behind a link that leads out of the project (`held` or `link` in `missing`; no error code) | Below its name in the list of files, why it was not opened (section 14a) | Opens it only when the user says so |
| Change while saving (`saving`) | "Wait until the save is done" | Refuses |
| The system reports an error while a file is read, for example a disk that was removed (`read_failed`) | "The file cannot be read: …", with the system's reason | Ends the request; the server keeps running |
| A request stopped with `cancel` (`cancelled`) | Nothing more: the user asked for it | Ends the request |
| A message that cannot be read, an unknown `op`, or a field that is missing or of the wrong type (`bad_request`) | Nothing: it is a fault of the page, not of the user. The page logs it. | Answers with the error; without a readable `id` it has no `re` |
| The file or view that a request names is not open, or not any more (`not_open`) | Nothing; the page opens the file or view again | Answers with the error |
| Session open in another bigjson (`session_busy`) | "The session `<name>` is open in another bigjson" | Refuses; exits with code 1 when it was named on the command line |
| Session whose state cannot be read, or was made by a newer version (`session_damaged`) | "The session `<name>` cannot be read: …" with the reason | The same; never writes over it |
| A name that is not allowed (`bad_name`), or is taken (`exists`) | "A name has 1 to 64 characters, without `/` and `\`", or "There is a session `<name>` already" | Refuses |
| An export runs while the user leaves a session, or the open session is to be deleted (`busy`) | "An export is running. Stop it and switch?" | Waits for `force` |
| The state of the open session cannot be written when the user opens, makes or leaves a session (`busy`) | Title "The session cannot be saved", text "The session `<name>` cannot be saved: … Switch and lose what changed?", buttons "Cancel" and "Switch anyway" | Waits for `force` |
| A stage that cannot be added or changed (`stage_refused`) | The reason: "Stages can be at most 20 deep", "A list has at most 500 stages. Delete some first.", "The filters of these stages are too long together. Delete some stages first.", "There is a stage with this filter already", or "This stage is no longer there" | Refuses; the tree stays as it was |
| A query cannot be read, or gives no columns for a table (`query`) | The message with line and column, below the query field; on the command line with exit code 2 | The export does not start |
| Something that needs a session, without one (`no_session`) | "Indexes are kept in a session", with "Save as session…" | Refuses |
| A field that cannot be indexed (`index_refused`) | The reason: the limit, or that the file is small | Refuses |
| No space while an index is built (`no_space` in `index.updated`) | "There is not enough space for the index" at the index, with "Continue" | Stops building; what is built stays |
| Damaged index | Nothing; the index shows `building` again | Reads the file instead, and builds it again |
| The state of a session cannot be written (`write_failed`) | "The session cannot be saved: …", once | Goes on, and tries again at the next change |

## 18. Testing

**Core.** Unit tests per module, and property tests:

- the scanner against serde_json on generated JSON
- index lookups against a naive line split
- a single-value edit leaves every other byte unchanged
- Save against a simple in-memory model
- the evaluator against a reference evaluation on parsed values
- skipping records never changes a result
- adjusted counts equal counts made from scratch
- a filter with field indexes gives exactly what it gives without them: matches, count, marks, and the numbers of broken and too large records. On generated files whose chunks have few values and many, mixed types, doubled names, broken records and long texts, with random conditions, and with indexes that are complete, half built, damaged, and from before the file grew

**Conditions.** The cases file of the Conditions reference ([2026-12-23-bigjson-conditions-cases.json](2026-12-23-bigjson-conditions-cases.json)) is loaded by the Rust tests, so the engine matches the approved preview.

**Queries.** The cases file of the Queries reference is run by the program, by the demo server and by Node. A checked-in file holds the outputs that Node gives for generated queries, wherever the reference says that the two agree; both implementations must give the same.

**Server.** Tests start the server in-process on a free port and speak the protocol. Security tests: no token, wrong token, wrong `Host`, wrong `Origin`.

**UI.** Unit tests for the logic modules. End-to-end tests against the real binary on small fixture files, in Chromium, Firefox and WebKit. A fixture with HTML and script text in its keys and values must render as text.

**Sessions.** A crash at each step of writing leaves the old or the new state. Two programs on one session. Security tests: a forged session with paths outside the project, links, wrong sizes and counts, and an index with a wrong seal.

**Save safety.** A failure before the rename leaves the original intact (a test hook fails each step of section 11 in turn); conflict detection; hard links and symbolic links; permission bits; `\r\n` files; a file without a final newline.

**Large files.** `cargo xtask gen` writes synthetic JSONL and JSON of a given size with deliberate oddities, by the recipe in `design/mockup/js/data.js`. Benchmarks cover index, pass and save. A manual or nightly job uses a 10 GB file and also checks the memory ceiling.

**CI** on macOS, Linux and Windows: format, lint with warnings as errors, tests, generated types up to date. The scanner and the conditions parser are fuzzed in phase 5.

- **When each system runs.** While the repository is private, a pull request runs the Rust checks on Linux only. A push to `main` or a manual run uses all three systems. The reason is cost: a macOS minute costs about ten times a Linux minute. In a public repository runs are free, and all three can run for every pull request.
- **Changes to documents only** start no CI run, with one exception: the cases file of the Conditions reference. So these checks must not be made required in the branch settings: a pull request with documents only would wait for them for ever.
- **Rust version.** Rust is pinned to 1.96.0 in `rust-toolchain.toml`, because the plans were compiled with it. Raising it is a change of its own.

**Targets.** These are goals to measure against, not promises. Nothing has been measured yet.

| What | Target |
|---|---|
| `file.open` to the first window, JSONL of any size | under 100 ms |
| A jump with the scrollbar | under 200 ms |
| A window while scrolling | within 30 ms |
| Indexing a JSONL file | limited by the disk; at least 1 GB a second on an NVMe SSD |
| Indexing a single JSON document | at least 0.5 GB a second on one core |
| A filter pass, condition on two fields | at least 300 MB a second per core |
| Memory while filtering a 100 GB JSONL file, without the system's file cache | under 300 MB |
| Memory while field indexes are built, without the system's file cache | under 300 MB on 4 cores; at most 5 MB for each thread and field |
| Building one field index | at least half as fast as a filter on that field without an index |
| A filter that indexes answer alone, for each GB of the file | under 100 ms on 4 cores for a value or a range; under 300 ms for a text search over values that are all different |
| Opening a session with a 10 GB file that has not changed, to the first window | under 200 ms |

## 19. Phases

Each phase gets its own implementation plan. Phases 0 and 1 are planned first. The work packages of a phase touch different files and can be built at the same time, unless "Needs" names another package.

### Phase 0: Foundations

At its end: nothing for users yet. A contributor can build, test and generate test files on all three systems.

| Package | Files | Needs |
|---|---|---|
| 0a Workspace, crate skeletons, interfaces between the modules of `bigjson-core`, `limits` | `Cargo.toml`, `crates/` | |
| 0b Protocol types and TypeScript generation | `crates/bigjson/src/protocol*`, `web/src/protocol/` | 0a |
| 0c `web/` skeleton, `transport` interface, demo transport | `web/` without `protocol/` | 0b |
| 0d Test-file generator | `xtask/` | 0a |
| 0e Conditions cases file, placed where the Rust tests load it | `crates/bigjson-core/tests/conditions/` | |
| 0f CI, license, README | `.github/`, `LICENSE`, `README.md` | |

0c needs 0b because the `web/` skeleton imports the generated protocol types. The modules of `crates/bigjson` get their interfaces in phase 1.

Acceptance:

1. CI is green on macOS, Linux and Windows, checked on a run on `main`.
2. Changing a protocol type without generating the TypeScript types makes CI fail.
3. `cargo xtask gen` writes a 1 GB JSONL file whose number of records and of broken records it prints.
4. `web/` builds and its demo transport shows records.

### Phase 1: Viewer (release 0.1), read-only

At its end the user can start bigjson with `npx`, open files of any size in all three ways, scroll, collapse, expand, zoom, go to a place, see the field list, and switch theme, wrap and colors. There are no controls for filtering or editing.

| Package | Files | Needs |
|---|---|---|
| 1a Bytes, identity, JSONL index, cache | core `source`, `jsonl` | |
| 1b Scanner, documents, zoom | core `scan`, `doc` | |
| 1c Formats and field profile | core `formats`, `profile` | 1b |
| 1d Server, access control, WebSocket, open files, file watching | `crates/bigjson`: `server`, `session`, `files`, `assets` | 1a, 1b, 1e |
| 1e Command line, file browsing, drop, upload, preferences | `crates/bigjson`: `cli`, `browse`, `prefs` | |
| 1f UI: client, window cache, text model, scroller, rendering | `web/`: `client`, `windows`, `jsontext`, `lines`, `render`, `scroller`, `scrollbar` | |
| 1g UI: top bar, sidebar, toolbar, status bar, Go to, Open dialog, drop, help | the other panels in `web/` | |
| 1h npm packages, launcher, release workflow | `npm/`, `xtask` command `npm`, `.github/` release file | nothing to build it; only publishing waits for the answers to questions a and d |
| 1i Joining: end-to-end tests with the real program in a browser, on generated files; the check of the five acceptance points | end-to-end tests in `web/` | all other packages of the phase |

1f and 1g are built against the demo transport.

The phase 1 plan refines this table in three places: 1f is built as two packages, 1f-1 (what belongs to the tab: client, window cache, files, session) and 1f-2 (the data view: text model, lines, rendering, scroller, scrollbar), and 1f-2 and 1g start after 1f-1 is merged; 1c waits for 1a as well as 1b, because its tests use JSONL lines; 1d waits for 1f-1 too, for its last check with the real page.

1d needs 1e because the server calls the command-line options, the checks of paths and the preferences store that 1e writes. Once the program embeds the built UI (1d), the Rust job of CI needs `web/dist` before it compiles. The package that adds the embedding changes the workflow.

Acceptance:

1. A 10 GB JSONL file shows its first screen, and the thumb can be dragged to the end, while indexing still runs.
2. In a document such as the preview's `orders.json` the user zooms into `orders` and back, and the place is kept.
3. A dropped file from the Downloads folder is opened in place, not copied.
4. All security tests of section 18 that apply pass.
5. `npx` with the packed packages starts bigjson on each supported platform.

### Phase 2: Filter (release 0.2)

At its end the user can filter with completion, errors and history, see the count and where matches are, use suggestions, show a match in context, and export the matches.

| Package | Files | Needs |
|---|---|---|
| 2a Conditions engine (can be built alongside phase 1) | core `cond` | 0a, 0e |
| 2b The pass, windows under a filter | core `pass`; core `container` (going through chunks, handing back an index) and `cond` (the text that a record must hold); core `jsonl` and `doc`, which implement `Container`; `session` in `crates/bigjson` | 2a |
| 2c Suggestions | core `profile` | |
| 2d Filter bar, completion, history, cheat sheet, suggestion strip | `web/`: `filterbar`, `completion`, `suggestbar`, `conditions` | |
| 2e Count, density marks, show in context | `web/`: `statusbar`, `scrollbar`, `rowactions` | |
| 2f Export | core `save` (export part), `web/`: `bulk` (export dialog) | 2b |

2a works against the interfaces of phase 0. The finished `scan` (1b) and `formats` (1c) are needed only for its last step, joining them.

2b extends two traits of phase 0. `Container` gets the way a pass goes through the chunks and hands back an index that it made on the way. `Condition` gets the text that a record must hold to match. Phase 0 left both out, because nothing in phase 1 needs them.

Acceptance:

1. Every case of the Conditions cases file passes.
2. While a count runs, scrolling stays within the target for windows.
3. A filter with one match at the end of a 10 GB file finds it, shows progress and can be canceled.
4. The number of lines exported as JSONL equals the count. Exported as a JSON array, items plus records left out equal the count.

### Phase 2x: Sessions and field indexes (release 0.2x)

At its end the user can keep work in a named session, come back to it with every file, filter and place as it was, switch between sessions in the page, index fields so that filters on them need not read the file, and see and clear what all this takes on the disk.

It builds on package 2h of phase 2: opening many files at once (`--from-file`, `--from-dir`, `--from-pipe`) and the list for them. A session records where its files came from.

| Package | Files | Needs |
|---|---|---|
| s Seams | the types of all others | phase 2 |
| a Columns and how conditions use them | core `column`, `cond` | s |
| b Saved record indexes, whole chunks in the pass | core `saved`, `source`, `jsonl`, `doc`, `pass` | s |
| c Sessions on the disk | `saved_sessions`, `folders` in `crates/bigjson` | s |
| w Tab state and demo server | `web/`: `session`, `savestate`, `demo` | s |
| d Field indexes on the disk | core `fields` | a, b |
| e1 Sessions from the command line | `cli`, `server`, `files`, `session` in `crates/bigjson` | b, c |
| e2 Sessions and storage in the server | `files`, `session` in `crates/bigjson` | e1 |
| f Sessions and storage in the page | `web/`: `sessionspanel`, `storagepanel`, `sidebar` | w |
| g Indexes in the page | `web/`: `indexpanel`, `statusbar` | w |
| h Field indexes in the server | `files`, `session` in `crates/bigjson` | d, e2 |
| j Joining | contract and end-to-end tests in `web/` | all others |

The plan is `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md` in the workspace repository.

Acceptance:

1. A session with a file of 10 GB is closed and opened again: the first window, the exact record numbers, the filter and the place are there without indexing the file again.
2. Every filter of the property test gives the same result with and without indexes.
3. On a file of 10 GB, a filter on an indexed field with few values, and a range of dates on an indexed timestamp, are complete in under a second.
4. A session is made, renamed, duplicated, switched and deleted in the page, by keyboard alone, and a second browser tab follows.
5. A session that somebody else made opens no file outside its project without a word of the user, and none of its indexes is used.
6. Killed at any moment, bigjson opens the session again, with at most the last 5 seconds missing.

### Phase 2y: Queries (release 0.2y)

At its end the user can export what a query makes of the records of a view, as JSONL, JSON, CSV or TSV, see the outputs before they are written, and do the same from the command line without the page ([section 11a](#11a-export-with-a-query)).

| Package | Files | Needs |
|---|---|---|
| s Seams, the Queries reference and its cases file | the types of all others | phase 2x |
| a The language: lexer, parser, analysis | core `query` (new) | s |
| b Running a query on a record | core `query`, `scan` | a |
| c Writers: outputs as JSONL and JSON, tables as CSV and TSV | core `save` (export part), core `table` (new) | s |
| d Export with a query in the pass and the server | core `pass`; `session` in `crates/bigjson` | b, c |
| e The command `bigjson export` | `cli` in `crates/bigjson` | d |
| f The dialog: query field, completion, preview, history; demo server | `web/`: `bulk`, `queryfield` (new), `demo` | s |
| j Joining | contract and end-to-end tests in `web/`, README | all others |

The plan is `2026-12-25-bigjson-phase-2y-queries.md` in the workspace repository.

Acceptance:

1. Every case of the Queries cases file passes, in the program and in the demo server.
2. For generated records, the outputs of a set of queries equal those of the same text run by a JavaScript engine in the tests, wherever the reference says that the two agree.
3. An export of 10 GB with a query that names three fields takes no more than one and a half times as long as the export without a query, and its memory does not grow with the file.
4. The page and the command line write the same bytes for the same file, filter, query and settings.
5. A CSV and a TSV file that bigjson wrote are read back by an independent reader to the values of the outputs.
6. The outputs of `$.map(r => r)` as JSONL are as many lines as the count, less the broken records.

### Phase 2z: Stages (release 0.2z)

**Decision (owner):** it is built alongside phase 2y. The seams of phase 2y are merged first and those of this phase follow them; after that the packages of both phases run side by side.

At its end the user can filter step by step, go back to any stage, branch from it, sort the rest away, and find the whole tree again when the session is opened ([section 8b](#8b-stages)).

| Package | Files | Needs |
|---|---|---|
| s Seams | the types of all others | package s of phase 2y |
| a A chain as one condition | core `cond`, `pass` | s |
| b Stages in the server and in the session | `session`, `saved_sessions` in `crates/bigjson` | a |
| w Tab state and demo server | `web/`: `session`, `savestate`, `demo` | s |
| f The chain, Next stage and the tree | `web/`: `stagebar` (new), `stagespanel` (new), `filterbar`, `sidebar` | w |
| j Joining | contract and end-to-end tests in `web/`, README, UI reference | all others |

The plan is `2026-12-25-bigjson-phase-2z-stages.md` in the workspace repository.

Acceptance:

1. For generated records and chains, the records of a stage equal those of the chain written as one filter, with and without field indexes.
2. The records of a stage and of its "rest" are together those of the parent, and no record is in both.
3. A tree of 50 stages on a file of 10 GB is saved with its session and is there again after bigjson was killed and started.
4. Stages are made, shown, renamed, edited and deleted in the page by keyboard alone, and a second browser tab follows.

### Phase 3: Editing (release 0.3)


At its end the user can make every edit of section 10, undo and redo, review the changes, and save.

| Package | Files | Needs |
|---|---|---|
| 3a Overlay and frozen sets | core `overlay` | |
| 3b Writer, swap, conflict check, Save as | core `save` | 3a |
| 3c Counts and windows with pending changes | core `pass` | 3a |
| 3d Change and save messages, disk conflicts, quitting | `crates/bigjson`: `session`, `files`, `cli` | 3a |
| 3e Editing in place, raw edit, insert, duplicate, delete, rename | `web/`: `editing`, `rowactions` | |
| 3f Pending bar, Changes drawer, bulk dialogs, banners | `web/`: `pending`, `bulk` | |

Acceptance:

1. After changing one value and saving, every other byte of the file is the same.
2. The four rules approved in the preview hold, also in a second tab.
3. A bulk change on 1,000,000 records can be added, undone and saved.
4. A failure at any step before the rename leaves the file unchanged and the changes pending.

### Phase 4: Schema check (release 0.4)

At its end the user can check records against an inferred or pasted schema, see each reason, and narrow to one kind.

| Package | Files | Needs |
|---|---|---|
| 4a Schema engine, violation kinds | core `schema` | |
| 4b Inference | core `profile` | |
| 4c Schema specs in views, counts per kind | core `pass`, `session` in `crates/bigjson` | 4a |
| 4d Schema bar and drawer, reasons in rows | `web/`: `schemapanel`, `render` | |

Acceptance:

1. On generated files, for each oddity that an inferred schema can catch, the number of violations of that kind equals the number that the generator printed. These are `latency-as-text`, `bad-email` and broken records. `missing-user-id` and `long-notes` are not flagged: a field that is absent in 1.2% of the records is not inferred as required, and a long text breaks no inferred rule.
2. Kinds are worded as in the preview.
3. A schema with an outside reference is refused, and no connection is opened.
4. A bulk change on the records of one kind works.

### Phase 5: Hardening (release 1.0)

At its end the user can rely on bigjson for very large files.

| Package | Files | Needs |
|---|---|---|
| 5a Benchmarks and speed work | core, `benches/` | |
| 5b Fuzzing of scanner and conditions parser | `fuzz/` | |
| 5c Large-file job with memory check | `.github/`, `xtask/` | |
| 5d Accessibility pass | `web/` | |
| 5e User documentation | `README.md`, `docs/` | |

Acceptance:

1. Each target of section 18 is measured, and the result is written down, met or not.
2. The large-file job passes on a 10 GB file.
3. Fuzzing runs for 1 hour per target without a crash.
4. Every action can be done by keyboard, and contrast meets WCAG AA in both themes.

### Open points for later phases

| Phase | To settle |
|---|---|
| 3 | An inserted record in `change.list` can be recognized only by the `+` in its id. |
| 3 | The error code for renaming a key to a name that exists. |
| 3 | Section 8 takes the profile again after a bulk change, an undo of one, and Save. `profile.ready` tells the page of a new profile after the file has grown; nothing says yet that it also does so in these three cases. |
| 3 | The copy of standard input is deleted when bigjson ends, so Save on it keeps nothing. To settle: whether Save leads to Save as there, and whether the question before quitting names such a copy when it was changed and saved. |
| 3 | `file.reload` drops the pending changes of the file. Nothing says yet that "Reopen as JSON" and "Reopen as JSONL" ask first, as closing a file does. |
| 3 | Pending changes are a reason to ask before a session is left, as a running export is, and before the indexes of a file are rebuilt (section 14a). The dialogs and their texts are to be written. |

## 20. Limits

| Limit | Detail |
|---|---|
| Save needs space for a whole new file | Approved limit 1 |
| Pending changes live in memory only | Approved limit 2 |
| No compressed files | Approved limit 3 |
| UTF-8 only | Approved limit 4. A UTF-8 byte-order mark is accepted and kept. |
| Single documents: indexed from the start, on one core, no scrolling past the indexed part | Approved limit 5 |
| A raw edit rewrites the spacing of its record | Section 10 |
| Ownership, access-control lists and extended attributes are not kept by Save | Only the permission bits are |
| Files with several hard links, or in folders that accept no new file, cannot be saved in place | Save as works |
| Save as is not possible after the file was changed in place | Section 11 |
| Pending changes cannot be moved to a file that changed on disk | They can be exported as a list |
| Opened whole up to 1 MiB; larger records open in parts | Section 6 |
| Raw edit up to 1 MiB; duplicate and copy up to 16 MiB | Sections 10 and 15 |
| Records above 64 MiB are not read by filters and schema checks | Only `$line`, `$bytes` and `$key` work on them. The number skipped is shown. |
| Inserted, duplicated or replaced values cannot be zoomed into before Save | They open in place |
| No inserting or duplicating in object containers | Edit the record around it |
| A member whose name is not valid UTF-8 cannot always be reached by a path, wherever on the path it stands. In a container that is not the file itself, the same holds for a member whose name is longer than 4 KiB. | A path names a member by its name, and the page has only the name it was sent: with `�`, or cut. The request can end in `container_gone`. A record of the file's own container is not affected, because it is named by its id. |
| Inside a record, a member with a duplicate key that a path does not name can be changed only by a raw edit, so not in a record above 1 MiB | Paths name the last one. In an object whose text is larger than 64 MiB, a path names the first member with that name. |
| Bulk changes wait for the complete count | Section 10 |
| Patterns: no look-around, no back-references | Section 8 |
| At most 100 regular expressions in one filter | One with more is refused |
| A filter text of at most 1 MiB | A longer one is refused, also for the history |
| The texts of the filter history take at most 4 MiB together | The oldest ones without a star are dropped first. If the starred ones leave no room, a used filter is not added. |
| Outside schema references are not followed | `$defs` work |
| At most 1,000 violation kinds counted separately | Section 9 |
| Export as a JSON array leaves broken records out | Their number is shown. Export as JSONL keeps them. |
| Field list, suggestions and inferred schemas come from a sample | At most 20,000 records; marked `≈`, unless the sample holds every record |
| At most 10,000 fields in the field list; inside one field at most 1,000 names; no path with more than 64 steps or 4 KiB of names | `partly` in the answer to `profile.get` tells that fields are left out |
| The kind of a file can be guessed wrong if its JSONL has one line or a broken first line, and its name does not end in `.jsonl` or `.ndjson` | "Reopen as JSONL" or `--as` |
| No encryption with `--host` | bigjson warns |
| On a computer shared with other people, the link with its token can show in the list of running programs while the browser starts | `--no-open` avoids that |
| Dropped files are matched by name, size and time only with `--host` | The user confirms |
| Uploaded copies are deleted after 7 days | Section 14 |
| The copy of standard input is deleted when bigjson ends | Section 14 |
| Standard input that is a JSON document opens only when all of it is here | Section 14 |
| Closing standard input on the page does not end the other program | It waits with its next write. bigjson cannot close its standard input without code that this project forbids. |
| A pipe that never ends fills the disk | The reading then ends with a message |
| The command line opens the first 150 files that it names | On 2027-01-01, on Linux with a limit of 256 handles: 150 files open, in one folder or each in its own, and need a limit of 226 while they open; in the page at most 171 handles were open. With 100,000 files in one folder the start took 0.15 s and 45 MB at most, against 0.06 s and 14 MB with 150. Measured on 2026-12-24 on Linux with 4 cores and files of 20 lines, without a limit: 500 files took 0.2 seconds, 20 MB of memory and 513 handles; 1,000 files 1.3 seconds, 31 MB and 1,013 handles; 10,000 files 34 seconds, and then the server did not answer in time |
| A manifest or a list of paths has at most 4 MiB | Section 13 |
| The name that a copy was dropped with is kept up to 255 bytes | Section 12, "Transport". A longer name is cut between characters; this changes only the name shown. |
| Folders with more than 10,000 entries are listed in part | The path field reaches the others |
| A session is open in one bigjson at a time | Section 14a |
| The view of a session is told up to what a message of 40 MiB takes beside the files, and the page saves at most 32 MiB of places | More stays in the session: see [section 14a](#14a-sessions), "On the disk" |
| A session has at most 500 files, and its state at most 64 MiB | Every open file takes a handle, and Linux usually allows a program 1,024 of them. Further files can be opened but are not remembered. When a session opens and the system gives no more handles, the other files are missing with that reason. |
| At most 20 places are remembered for each file | The oldest are dropped |
| Pending changes are not kept in a session | Approved limit 2 |
| Field indexes: from 256 MiB on, at most 16 fields in a container, all in one folder of sessions together at most 50 GB | Section 8a. bigjson stops building and never deletes one by itself. |
| Values above 1 KiB are not in a field index | Such records are read. A filter on a field of long texts gains little. |
| No field indexes for a container inside a line of a JSONL file | The line itself is a record, and its fields can be indexed |
| A query | 256 KiB of text, 200 levels of nesting, 16 regular expressions. For one record 10,000,000 steps, 64 MiB of outputs and 1,000 levels of made values; above 64 MiB of made values one record at a time. A preview: 1,000 records, 20 outputs, 64 KiB. A query from the fields: 1,000 fields. 256 KiB for the value that stands for what is not there |
| The field profile looks at the first 100,000 values of a record | Section 8. Fields that come later in such a record can be missing from the list, and the profile says so. |
| A change in the middle of a file is not noticed when size and time are the same, or when the file has grown as well: then only its first 64 KiB and the 64 KiB before the old end are compared | Section 6, "Bytes and identity" and "Changes on disk". Then filters and record numbers can be wrong, and with saved indexes also after a new start. "Rebuild" reads the whole file again. It is there only with a session; without one, a start with `--clear-cache` does the same for the saved index of a file of 256 MiB or more. |
| A session is not encrypted | It holds paths, filters and values of the files. Only the permission bits protect it. |
| English only; one user | Section 1 |

## 21. Later

Not in version 1:

- **extensions** that open data from other places, such as AWS or MongoDB, and **import** of CSV and other structured files as JSON, in stages such as flatten: next on the roadmap, built only when the owner asks (the research is in the workspace repository)
- a jq mode; a table view; compressed files
- for stages: kept results, so that a stage tests only its parent's records; a chain used on another file
- in queries: sorting, grouping and totals over all records; helpers for dates; a `filter` step that uses field indexes; an export written from field indexes alone
- exports as Parquet, Excel or SQLite, and compressed exports
- follow mode for growing files
- a journal that keeps pending changes across a crash
- saving without a full copy; parallel indexing of single documents
- the conditions parser built to WebAssembly
- Homebrew and `cargo install`
- time helpers and `keys()` in Conditions

## 22. To verify at implementation time

### Verified on 2026-12-23

The checked versions are listed in the phase 0 index, `2026-12-23-bigjson-phase-0-foundations.md` in the workspace repository.

- Names and current versions of the crates in section 4 and of the npm packages.
- The interfaces that the plans use of ts-rs, axum, rust-embed, notify, directories and open.
- `jsonschema` fetches outside references by default. Phase 4 must turn off its default features `resolve-http`, `resolve-file` and TLS.
- GitHub Actions: the runner names for each target, and the price of a minute in a private repository. A macOS minute costs about ten times a Linux minute, a Windows minute less than twice.
- npm: how trusted publishing is set up, and that provenance is not supported for a private source repository.
- The colors of the preview, measured against WCAG AA (a contrast of 4.5 for text) with the values of `design/mockup/css/tokens.css`:
  - On the main background every text color reaches 4.5, except that of punctuation: 4.3 in the dark theme and 4.2 in the light one.
  - On the highlight background (`--bg-active`: the active file, a pressed button, a hovered stub) the faint text has 3.6 in the dark theme and 3.9 in the light one. In the light theme three syntax colors are below 4.5 there: 4.1 for booleans, 3.9 for `null`, 3.3 for punctuation.
  - So the accessibility pass of phase 5 (package 5d) has to change colors, which the preview does not have yet. Phase 1 carries the preview's colors over unchanged.

### Still open

These points come from memory or have not been tried. Check each before use, and write the result into the implementation plan.

- The first run of the CI workflow on GitHub.
- Linux and Windows: the Rust code of the plans was compiled and tested on macOS only.
- That `jsonschema` can run with the linear-time `regex` engine.
- The lock of a session (`File::try_lock` of the standard library) was tried on Linux only: that it ends with the program on macOS and Windows, and what network drives answer.
- The Windows call and flags for replacing a file, and its behavior when another program holds the file open.
- The Spotlight query for a file by name and size.
- Whether `'self'` in `connect-src` covers WebSocket in every supported browser. If it does, the `ws://` entry can go.
- That the `SameSite=Strict` cookie set by the answer to `/?t=...` is sent with the WebSocket request and on reload in every supported browser, also when the link was opened from another web page.
- That the `jsonschema` crate lets a custom test replace a built-in format. If it does not, bigjson renames the five shared formats of section 9 to private names in its copy of the schema before compiling, and maps the messages back.
- That the npm names of question a are free: that npm has a package `big-json`, and that it refuses a new name which differs from an existing one only by punctuation.

## 23. Changed after approval

The owner approved this document on 2026-12-23. The corrections below were found while phase 0 was planned in detail with compiled code, and while phases 1 and 2 were planned and built.

| Section | It said | It says now | Why |
|---|---|---|---|
| 4 | The module table had no shared modules | Rows for `span`, `truth`, `kind`, `cancel`, `record`, `path`, `error`, and for `container` | Several modules need the same words and the same trait |
| 4 | `source` only reads bytes and handles identities | It also refuses files that are not UTF-8 and finds the first record | Steps 1 and 2 of opening had no owner |
| 4 | `scan` makes the outline; nothing decides the kind of a file | `doc` makes the outline and the text of records, and decides the kind | A record can be larger than memory, and `scan` works on bytes in memory; step 4 needs the scanner |
| 4 | Nothing about the filter kind `json` | It is the validation of `scan` | `formats` depends on no other module |
| 4 | "Depends on" was planned | It follows the compiled interfaces | The two differed |
| 5 | Thumb position = record id divided by file size | The server sends each record's offset as `at`, and the thumb uses that | The same section says that the UI never computes with ids |
| 5, 20 | A path always names the last of two equal keys | In an object above 64 MiB it names the first; the other one cannot be opened or zoomed into by path | Finding the last one would mean reading the whole object before a zoom opens |
| 6 | Nothing about `--as` on an empty file, a file with only a byte-order mark, or white space beyond 64 MiB | `--as` wins; such a file counts as empty; only the first 64 MiB are looked at | Gaps |
| 6, 17 | A zero byte at the start refuses the file | The message names UTF-16 or UTF-32 only if the pattern fits, otherwise "not text" | The message would be wrong for other binary files |
| 6 | White space outside strings is removed from one-line text | A broken record keeps it, with line breaks as spaces | It is not JSON, so nothing tells its strings from the rest |
| 6, 12 | Nothing about opening a broken record above 1 MiB | It shows its first 4 KiB and its size | An outline needs a valid record |
| 6 | An outline is at most 1 MiB | Only its texts count, and it is cut after a whole item or member | It was not said what counts |
| 6 | Nothing about the cost of an outline | It reads the whole record once and can be canceled | A stub needs its size and number of children |
| 6 | Nothing about very long member names | Above 4 KiB they are cut and end with `…` | Gap |
| 6, 12 | A record always has a size | The size can be unknown for a while (`bytes` is `null`) | A member can be on screen before its end is found |
| 6 | One reason for broken records, "empty line" | Seven fixed reasons | Gap |
| 6 | Nothing about empty and very small files that change | An empty file has grown; a file below 4 bytes with a refused start or a new byte-order mark has changed | Gap |
| 7, 12 | No message carried the error row of a document | `syntaxError` in the answer to `view.window` and in `view.records` | Section 6 promises that row |
| 8, 12, 20 | Every share from the sample is marked `≈` | Not when the sample holds every record (`whole` in `profile.get`) | Those shares are exact |
| 8, 12 | Members are reported, without saying what a member is | Id, name, type, number of children | Gap |
| 8 | 256 MB for kept results | The same, with 256,000,000 bytes beside it | It could be read as 256 MiB |
| 12 | CI fails when the TypeScript types are out of date | `cargo protocol-types` writes them, and a test in `cargo test` fails | It says how it works |
| 12 | The example of `view.count` left out required fields | It has all of them | The example contradicted the table |
| 12 | `record.get` has a field `id` for the record | The field is `record` | `id` is the number of every request |
| 12 | `record.get` answers with text or outline and `rev` | Also `bytes`, `cut?`, `valid`, `reason?` | Opening a large record is what checks it |
| 12 | `limits` without its fields | They are named | Gap |
| 12 | `records` and `end` of a view, without saying when they are known | `null` until known; `index.progress` gives the end | Gap |
| 12 | No message told other tabs about opened and closed files | The event `files.updated` | Open files are shared by all tabs (section 10) |
| 12 | Preference keys not named; no first folder for `fs.list` | Keys named; recent files only from `fs.recent`; an empty `path` is the start folder | Gaps |
| 12 | No general rules on units, `null` and unknown fields | Three rules under "Transport" | Gaps |
| 17 | No rows for `bad_request`, `not_open`, `read_failed`, `cancelled` | One row for each | These cases had no code, or no row |
| 18, 19 | CI on all three systems | On pull requests Linux only while the repository is private; all three on `main` and by hand | A macOS minute costs about ten times a Linux minute |
| 18 | No Rust version | Pinned to 1.96.0 | The plans were compiled with it |
| 19 | 0c needs nothing; 0a fixes all interfaces | 0c needs 0b; 0a fixes those of `bigjson-core` | `web/` imports the generated types; the others come in phase 1 |
| 19 | 1d needs 1a and 1b | It needs 1e too | The server calls what 1e writes |
| 19 | No package joined the parts of phase 1 | Package 1i | Nobody checked the acceptance points with the real program |
| 19 | Nothing about CI and the built UI | From 1d on, the Rust job needs `web/dist` first | The program embeds the UI |
| 19 | Nothing about the traits that 2b needs | 2b extends `Container` and `Condition` | Nothing in phase 1 needs those parts |
| 19 | Phase 4: violations equal all oddities of the generator | Only for the three that an inferred schema can catch | The other two break no inferred rule |
| 19 | No list of open points | Four points, each with its phase | They must be settled later |
| 4, 22 | Everything was from memory | What was verified on 2026-12-23 is apart from what is open | It was checked |
| First page | Status: waiting for the owner's approval | Approved, and corrected the same day | The owner approved it |
| First page, question d | macOS and Windows minutes count several times over, from memory | The checked prices, and what follows for pull requests. The question stays open. | They were checked |
| First page, 3, 19 | Package 1h waits for questions a and d | Only publishing waits for them | Packing the packages needs no account, and the name is kept in one place |
| 5, 20 | An earlier duplicate can only be changed by editing the whole record | The same for any member that a path does not name, up to 1 MiB; in a larger record it cannot be changed | In an object above 64 MiB a path names the first member, and a raw edit stops at 1 MiB |
| 12 | `cancel` did not name `record.get` | It stops the reading | Section 6 says that opening a very large record can be canceled |
| 12 | Nothing about `null` for `records` of a file, or for `size` and `mtime` in `fs.list` and `fs.recent` | They may be `null` | They can be unknown |
| 12 | Nothing about `number` of an inserted record in `change.list` | It is that of the record it follows | An inserted record has no number of its own |
| 15 | No row about exact shares | They are shown without `≈`; the preview always shows it | Follows from the change in section 8 |
| 18 | Nothing about changes to documents only | They start no CI run, except for the cases file; the checks must not be made required | A pull request with documents only would wait for ever |
| 19 | 2b needs nothing and names only `pass` and `session` | It needs 2a and names `container` and `cond` | It adds to both, and 2a writes `cond` |
| 5, 20 | The rule on editing duplicates did not say where it holds | It holds inside a record. In an object that is the container on screen, each member can be edited directly. | There each member is a record with its own id |
| 6 | Nothing about a byte that is not UTF-8 in a document | Inside a string of a record's text it breaks only that record; in the name of a member of the container on screen it breaks nothing; outside strings it ends the container | Around a string the structure can still be read, and a member's name is not part of the record's text |
| 19 | The files of 2b left out `jsonl` and `doc` | They are named | Both implement the trait that 2b extends |
| 12 | Nothing about `checked` without a spec | It is 0 | Nothing is tested then |
| 12 | Not said when `end` becomes `"end"` | Without a spec, as soon as the last record that way is in the answer. With a spec it is `null` as long as records that way are not tested. | It saves an empty answer; with a spec, finding out could mean testing the rest of the file |
| 12 | Nothing about a `count` above the limit, or 0 | Lowered without an error; 0 gives no records and `end: null` | Gap |
| 12 | Nothing about a `{number}` outside the container | It leads to the first or the last record | Gap |
| 7, 12 | A fraction leads to "the next record start" | The offset is defined, with fractions below 0 and above 1; the record starts at or after it | "Next" left open whether a record exactly there counts |
| 12 | `inclusive` spoke of the record named by `from` | It holds for a fraction and a number too | Gap |
| 7, 12 | An answer is cut "after 4 MiB of text" | At most 4 MiB of texts, but always at least one record | It was not said whether the record that crosses the limit is sent |
| 12, 17 | `container_gone` was for a container replaced or deleted | Also for a container path that cannot be opened; `bad_id` only inside an open container | The two codes overlapped |
| 12 | Nothing about `as` for a file that is already open | It is ignored; `file.reload` changes the kind | Gap |
| 12 | Nothing about the order of `files.updated` | After the answer, and to the asking tab too | Gap |
| 12 | Nothing about `cancel` of a request that has ended | An empty answer, not an error | Gap |
| 12 | Nothing about a request that names a view of another tab | `not_open` | A view belongs to its tab |
| 12 | Not said when `error` has `view` or `file` | Only when it answers no request and is about a view or a file | Gap |
| 15 | Nothing about an `op` that the demo transport lacks | `internal`, with the `op` in the message | It shows a developer that a handler is missing |
| 8 | The tests that work on broken records left out `$key` | It is in the list | The Conditions reference has it, and a member of a document can be a broken record |
| 6, 12 | A *line* above 1 MiB is not checked just to draw it | Any record above 1 MiB, whatever the container | The reason is the size, not the kind of container |
| 6 | Nothing about zooming into a broken record | It works when the text before the array or object can be read; otherwise `container_gone` | A large record with one bad byte can still be read item by item |
| 12 | No address for the WebSocket | `GET /ws` | Gap |
| 12 | `POST /upload` answers with the path of the copy | The status and the JSON for success and for failure | The form was not given |
| 12 | Not said how failures at the start reach the page | As `error` events to the first tab, right after its answer to `hello` | Gap |
| 8, 12 | Profiles are taken "on open"; `profile.ready` is sent also when a better profile replaces the first | When each profile starts, when `profile.get` waits, and which tabs get `profile.ready` | Containers inside a file, and several tabs, were left out |
| 6, 12 | `files.updated` had four causes; no order of events for a file that grew | Growth is the fifth cause; three events in a fixed order | `size` and `records` of the file change, and every tab shows them |
| 12, 14 | The name of a dropped file is used for display, without saying how | It is kept in a small file beside the copy, and deleted with it | Otherwise a tab would show the name that the server chose |
| 12 | `--host` with `0.0.0.0` or `::` accepts the addresses of all network interfaces | IPv4 addresses for the first, IPv6 without link-local ones for the second | bigjson listens on that family |
| 12 | `index.progress`: at most 10 a second | Which tabs get it, the rate for each container, and that the last one is always sent | Gap |
| 12 | Nothing about views after `file.reload` | They are gone in every tab, and the page opens the one on screen again | Gap |
| 12 | A `{number}` "waits for the index" | The answer comes at once and is pending; the same for a part of a document that is not read yet | It was not said what is sent while it waits |
| 5 | Nothing about the path of a record of a container inside the file | It is named by position or key, not by id | A path has a record id only at its start |
| 4 | No modules `failure` and `folders` in `crates/bigjson` | They are listed | The phase 1 plan needs them |
| 13 | No way for tests to move the cache, the copies and the preferences | The variable `BIGJSON_DATA_DIR` | Tests must not touch the user's own folders |
| 19 | 1f is one package, and 1c needs only 1b | A sentence below the table: 1f is built in two parts, and 1c waits for 1a too | The phase 1 plan refines the table |
| 22 | Nothing about the contrast of the preview's colors | The measured values, and that package 5d has to change colors | They were measured on 2026-12-23 |
| 5, 20 | Nothing about paths to members with very long names or names that are not UTF-8 | A limit: a name that is not UTF-8 anywhere on a path, or a name above 4 KiB in a container that is not the file itself, can end in `container_gone` | A path names a member by its name, and the page knows only the name it was sent |
| 19 | The open points did not name the profile taken again after a change | A fifth point, for phase 3 | No message announces the new profile |
| 4 | `if-addrs` was not among the intended crates | It is, with what was checked | The standard library cannot list network addresses |
| 19 | 1d waits for 1a, 1b and 1e | The sentence below the table adds 1f-1 | Its last check uses the real page |
| 6, 15 | "Reopen as …" is in the file's menu, which was described nowhere | A button `More` in the file's row in the sidebar opens it; the UI reference describes it | The preview has no menu for a file |
| 20 | The limits did not name the length of a copy's name | 255 bytes | The table gathers the limits of this document |
| 4, 8 | Passes run on a rayon pool; `roaring` is among the intended crates | They run on threads of their own, as many as before; `roaring` is not in the list | The threads need a larger stack, because a condition can be nested 200 levels deep; the matches of a small chunk need no crate |
| 4, 8, 9 | The matches are a compressed bitmap; nothing about the old chunks of a file that grew | For each chunk a list of positions or one bit for each record, whichever is smaller; which old chunks are tested again | For the small chunks of a pass a compressed bitmap can take more; the records of these chunks can have changed |
| 12 | `prefs.set` stores the whole `history`; `view.open` and `profile.get` without `highlights` and `partly`; few rules for views with a filter | Three keys for the history; the two fields; rules for `analyze`, for opening a filter, for its windows, its count and its export, and for a pass that is stopped, has a fault or meets a changed file | The core had the texts to mark, and no message carried them; the page and the server need the same rules |
| 12 | The history is stored as one list | It changes in steps: a used filter, a star, "Clear history" | Two tabs could overwrite each other |
| 12 | `index.progress` without the size of the container; `error` without a place in the filter text | `size?` and `span?` | The page shows a percentage for a zoomed container, and underlines what is wrong in a filter |
| 8, 12 | Nothing about the profile of a file that grows | It is taken again after growth by a tenth, or by any amount if it covered the whole file, had fewer than 1,000 records, and the file was smaller than 4 MiB; `profile.ready` tells it | In a small file each new record can change the profile much, and a sample costs next to nothing; a log that grows all the time costs one sample for each tenth |
| 11 | Nothing about exporting records that span several lines, members, or to a file that is open | One line for each record; only the values of members; never over an open file | JSONL has one record per line; the names would need an object, which is no list; the export holds only a part of the file |
| 19 | Two open points for phase 2: the texts to mark, and the filter history of two tabs | They are gone | Section 12 settles both |
| 20 | No limits for the regular expressions, the length of a filter, the size of the history and the number of fields | 100 regular expressions; 1 MiB for a filter, 4 MiB for the history; 10,000 fields, 1,000 names in one field, 64 steps and 4 KiB for a path | Each regular expression takes memory; the history must fit in one message; a file can have any number of names |
| 8 | A kept result takes at most 1 bit per record | That holds for the matches; the density and the fixed data of the chunks have a bound of their own | A container with few large records has more fixed data than matches |
| 8, 12 | All shares are exact when the sample holds every record; nothing about estimated numbers | The median, the 95th percentile and the suggestion that rests on it can still be estimates; `estimated?` tells it | With very many numbers only a part of them is kept |
| 19 | No message tells the page that a new profile is there | `profile.ready` does after growth; open are a bulk change, an undo of one, and Save | Phase 2 takes the profile again after growth |
| First page, 23 | All corrections come from planning phase 0 | They come from phases 0, 1 and 2 | The table has rows from all three |
| Conditions reference, 14.5, 14.6 | No error for too many regular expressions or a very long filter | Both, with their messages | The limits of section 20 need them |
| 4 | `regex-automata` was not among the intended crates | It is | `regex` cannot be stopped during a search, and a search in a long text can take hours |
| First page, 2, 19 | No sessions and no indexes on fields | Phase 2x: named sessions and field indexes, managed in the page | The owner asked for them after the approval |
| 8a | No such section | Field indexes: one column for each field and chunk, on which the evaluator of the pass runs | A filter on a large file takes as long as reading it; the result must stay exactly the same |
| 14a | No such section | Sessions: what they hold, their folder, the lock, opening, switching, what is trusted, storage | The owner asked for them |
| 4 | No modules for either | `saved`, `column`, `fields` in the core; `saved_sessions` in the program | They hold sections 8a and 14a. `session` is the name of a tab's connection already |
| 6 | The index is saved for files of 256 MiB or more, in the cache | The same without a session. In a session, for every file of 1 MiB or more, in the session, and it goes on after the file has grown | Reopening a session is to be instant. Below 1 MiB a saved index saves nothing |
| 11 | Save starts the passes again | In a session it also builds the field indexes again | An index describes one state of the file |
| 12 | No messages for sessions, indexes and storage | 15 requests, 2 events, `session` in `hello`, `indexes` of a file, `unindexed` in a view, `fromIndex` in `view.count`, 6 codes | The page manages them |
| 12 | `session.open`, `session.rename`, `session.duplicate` and `session.delete` have a field `id` for the session | The field is `session` | `id` is the number of every request |
| 12 | The filter history belongs to the user | While a session is open, the history is the session's | The owner wants it so |
| 13 | No options for sessions | `--session`, `--session-dir`, `--sessions` | Section 14a |
| 14 | Copies are deleted after 7 days, and that of standard input when bigjson ends | Not those in a session | The session would lose its file |
| 17, 18, 20 | Nothing about sessions and indexes | Rows for their faults, tests, targets and limits | They follow from sections 8a and 14a |
| 13, 17, 20 | Files are given as plain arguments only | Also with `--from-file`, `--from-dir`, `--recursive` and `--from-pipe=paths`; `--yes` above 100 files, and none above 500; a table of exit codes | The owner asked for these ways on 2026-12-24; every open file takes a handle, and the system has a limit |
| 14, 17, 20, 21 | Reading from standard input comes later | `--from-pipe` writes it to a copy that is opened and grows | The owner asked for it |
| 14 | Copies are deleted after 7 days | The copy of standard input goes when bigjson ends | It is often a log with private data, and nobody expects it on the disk |
| 12 | Files of the command line that cannot be opened are told to the first tab one by one | At most 3 and the number of the others; a fault of standard input that shows later goes to all tabs | A list can name hundreds of missing files, and the page shows one message after the other |
| 4 | No modules `sources` and `pipe` in `crates/bigjson` | They are listed | The new ways need them |
| 6 | A notice for each growth of a file | One at once, then one every 10 seconds with the sum | A file that grows all the time would fill the page with messages |
| 19 | Nothing about Save on a copy that goes at the end | An open point for phase 3 | Save comes with phase 3 |
| 15 | Nothing about many open files | The list of files and the message that bigjson stopped have a largest height | With 500 files there was no field left on the screen |
| 12, 14, 15 | Nothing about closing standard input; `file` has no field that tells it from others | `input?` of a file; closing it ends the reading and deletes the copy, after a question | On 2026-12-24 the owner asked that files can also be added and removed on the page; what was piped cannot be opened again |
| 15, 20 | Nothing about finding or closing files among many | `Find a file` above 20 files, `Close N files`, `Close the others` | The same wish: a folder can bring hundreds of files |
| 14 | `--clear-cache` and the start of bigjson delete every copy, or every old one | Not the copy of standard input that another bigjson still has, told by a lock file | The other one would go on filling a deleted file, and its page would show nothing new |
| 12 | `files.updated` follows each close at once | Closes within 20 milliseconds are told together | With 500 files the whole list went out 499 times |
| UI reference, 3, 8, 11 | Nothing about many files, and nothing about closing standard input | `Find a file`, `Close N files`, `Close the others`, the place of the focus, the question about `stdin` | They follow sections 14 and 15 |
| 11, 12, 13, 19, 21 | An export writes whole records, as JSONL or a JSON array, from the page only | Section 11a and phase 2y: an export with a query, also as CSV and TSV, also from the command line | The owner asked for it and approved it on 2026-12-25 |
| 8, 12, 14a, 15, 19, 21 | One filter for a container | Section 8b and phase 2z: stages, a tree of filters on filters | The owner asked for it and approved it on 2026-12-25 |
| 4, 11a, 12, 14a, 17, 18, 20 | Section 11a left open what the plan of phase 2y decided | The modules `query` and `table`; where the last query is kept; names of new files; the guard in detail; `--no-guard`, `--excel`; the preview's `end`; the history of queries; the code `query`; the limits | The owner took every default of the plan on 2026-12-25 |
| 8, 20 | Nothing about long records that are held at the same time, about records with very many values in the profile, and about the length of a default in a query | At most 4 records above 4 MiB for the filters and the profile together, and for each export; the first 100,000 values of a record; 256 KiB | Phase 5 measured what these cost without a limit, and the owner took its plan on 2026-12-26 |
| 8, 10, 12, 18 | A rename always renames all members with the name; nothing about changes whose target is gone, about the draft of a new record, or about an edit that crosses a reload; one target for indexing and one for filters that indexes answer; 1 bit per record for kept results | Only the clicked member; a mark; the draft stays; `rev`, `nth` and `rests`; targets by kind; up to 4 bits over chunks with changes | The owner took the advice on the open decisions of the hand-off on 2026-12-29 |
| 2, 15 | The preview is the reference for the look | The look (colors, fonts) comes from the owner's design system; the preview stays the reference for layout and behavior | On 2026-12-29 the owner chose a new look |
| Words used here, 8, 12 to 15, 17 | Messages and help in the words of the phases that built them; "fold" and "unfold" | The words of the dictionary, `crates/bigjson-text/words.toml`; "collapse" and "expand" | One thing has one word on the page, in the terminal and here. The owner decided on collapse and expand on 2026-12-30 |
| 10, 12, 13, 14a, 17 | `--read-only` and `--root`, with the codes `read_only` and `outside_root` for them, and `readOnly` and `roots` in `hello` | They are gone. `outside_root` is still among the codes, and no answer has it: files of a session that are not opened on sight have `held` or `link` | On 2026-12-30 the owner decided that the command line opens files and has no options that limit what the page may do |
| 13, 17, 20 | `--yes` above 100 files, and none above 500 | No `--yes`: the command line opens the first 150 files that it names and says that the others were left out; a session keeps up to 500 | On 2027-01-01 the owner first asked to "support 150 files", then: "no need --yes, but limit to max first 150 files" |
| 10, 15 | One change log for each file, and the bar, the drawer, undo and save for the file on the screen; nothing is edited while several files are in view | One change log for each file as before, and the page brings those of the files in view together: undo and redo in the order in which the tab made the steps, save and discard over all of them | On 2027-01-01 the owner asked: "should also support edit when select mutltiple file, because it only mutate the original file" |
| 15 | `Bulk edit` and `Export…` are off with several files in view, with a reason | They are not in the menu then | On 2027-01-01 the owner asked: "please also hide features that not ready" |
