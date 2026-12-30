# bigjson

bigjson opens JSON and JSONL files of any size in a web UI on your own computer.
It filters records, edits them one at a time or in bulk, and exports them. It is one
Rust program.

## State

In development. Built: the viewer, the filter, editing, export, also with a query,
sessions, stages, and indexes on fields. The schema check is being built.

Nothing is published yet: there is nothing to install from npm. To run it, build it
as under "For contributors".

## Start

Once it is published:

```sh
npx @bigjson/cli [OPTIONS] [FILES]...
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
- `--from-pipe` shows the data while it arrives, from a copy. The copy is deleted when
  you close the file or save it under a name, and when bigjson ends, unless a
  [session](#sessions) is open then. A JSON document opens when all of it is here.
- `--from-pipe=paths` reads a list of files instead, one on each line:
  `ls -t logs/*.jsonl | bigjson --from-pipe=paths`. With `=paths0` they end with a
  zero byte: `git ls-files -z '*.json' | bigjson --from-pipe=paths0`.
- More than 100 files need `--yes`. More than 500 are refused, except by name.

## Filter and export

Press `/`, type a filter and press `Enter`. While the list of completions is
open, `Enter` takes the chosen one, and a second `Enter` applies the filter.

```text
level == "error" and latency_ms > 500
msg contains "timed out"
status in [500, 502, 503]
missing(trace_id)
```

The status bar shows the matches as they are counted; `Cancel` there stops the
count and the search. `Continue`, or more scrolling, starts the search again from
the same place. The two buttons beside the input show your recent filters and the
syntax, and the suggested filters below can be clicked (Shift click adds one
with `and`).

### The filter language

There is one language for filters. It is the same in the filter bar, in a stage,
after `--filter`, and in the `filter`, `some`, `every` and `find` of a
[query](#export-with-a-query).

| Write | It keeps a record when |
|---|---|
| `level == "error"` `status != 200` | the value is, or is not, this one; a missing value equals nothing, so `!=` keeps it |
| `latency_ms > 500` `ts >= 2026-12-15` | it is larger or smaller (`>` `>=` `<` `<=`); a date needs no quotes |
| `level == "error" and latency_ms > 500` | both pass; `or`, `not` and `( )` work too |
| `status in [500, 502]` `service not in ["auth"]` | the value is, or is not, one of the list |
| `msg contains "timed out"` | the text holds this; also `icontains` (ignores case), `startswith`, `endswith` |
| `msg matches /time(d)? ?out/i` | the text matches the regular expression |
| `"connection reset"` `/time(d)? ?out/i` | the text stands anywhere in the record |
| `user.plan` | the value is there and not `null` or `false` |
| `exists(trace_id)` `missing(trace_id)` | the field is there, or is not |
| `email is email` `latency_ms is not number` | the value is of this type or format: `string`, `integer`, `uuid`, `date-time`, `url`, `json` and more |
| `items[0].sku == "A1"` `tags[-1] == "beta"` | one item of a list; `[-1]` is the last one |
| `items[*].price > 100` | some item passes |
| `any(pairs, .[0] == "a" and .[1] > 1)` | the items of an item that is a list itself |
| `."user-agent" contains "curl"` | the key has characters such as `-`: write it in quotes after a `.` |
| `end_ms - start_ms > 1000` `total != price * qty` | calculating with `+ - * / %`; put spaces around `-` |
| `len(tags) > 1` `lower(name) == "ann"` `type(tags) == "array"` | the length, the text in lower case (also `upper`), the type |
| `any(items, price > 100 and qty >= 2)` `all(items, price > 0)` | one item passes, or every item; inside, paths start at the item |
| `count(items, qty > 1) >= 2` `sum(items, price * qty) > 200` | how many items pass, or what they add up to |
| `any(env, $name == "HOME")` `any(prices, . > 100)` | `any`, `all`, `count` and `sum` also go over the values of an object; `$name` is the key |
| `all(steps, no == $index + 1)` | `$index` is the position of the item, from 0 |
| `any(items, owner == $record.user)` | `$record` is the record, also inside of `any` |
| `number(amount) > 100` `text(code) startswith "5"` | a text that holds a number as a number, or a value as text |
| `json(payload).status == 500` | the JSON inside a text |
| `$line <= 2` `$bytes > 500` | the number of the record, and its size in bytes |
| `$valid == false` `$raw contains "retry"` | the record is broken; its text as it stands in the file |
| `$key startswith "user_"` | the key of the record, in an object |

A value that is not there never equals anything, a calculation without a number fails
every test on it, and nothing is converted by itself: `"5" == 5` is false. The
[filter reference](docs/superpowers/specs/2026-12-23-bigjson-conditions-reference.md)
describes the whole language.

**Two that surprise.**

- `.filter(Boolean)` looks for a field with the name `Boolean` and so keeps nothing;
  write `.filter(.)` to keep the values that are there and not `null` or `false`.
- As a step, `.filter(r.level == "error")` looks for a field with the name `r` and so
  keeps nothing; write `.filter(level == "error")`. In a method the name of a function
  around it is known: in `r.items.filter(r.level == "error")` the `r` is the record,
  not the item.

**Three habits from JavaScript** mean something else, without any message, in the filter
bar and in a step `$.filter(…)`:

| Not | But |
|---|---|
| `r.status == 200` | `status == 200`: fields stand alone |
| `trace_id != undefined` | `exists(trace_id)` |
| `tags.length > 1` | `len(tags) > 1` |

In a method the item itself is `.`: write `r.tags.some(. == "beta")`, not
`r.tags.some(t == "beta")`, which looks for a field `t` and finds nothing.

**What a filter cannot say:** cut or join texts (`slice`, `split`, `replaceAll`,
`trim`, one text made of two fields), round a number, look up a key whose name stands
in another value, and `? :`. In the filter bar `matches` and ranges cover most of
it: `ts >= 2026-12-15 and ts < 2026-12-16`. In a [query](#export-with-a-query), a
`map` before the filter makes the value, and a `map` behind it gives the record back
again:

```js
$.map(r => ({record: r, day: r.ts.slice(0, 10)})).filter(day == "2026-12-15").map(x => x.record)
$.map(r => ({record: r, s: Math.round(r.latency_ms / 1000)})).filter(s >= 2).map(x => x.record)
$.map(r => ({record: r, price: r.prices[r.currency]})).filter(price > 100).map(x => x.record)
$.map(r => ({record: r, max: r.plan == "pro" ? 1000 : 100})).filter(record.used > max).map(x => x.record)
```

### Export

`Export…` writes the records of the list on the screen, or those that match the filter,
to a path, or downloads them: as JSONL, a JSON array, CSV or TSV. JSONL without a
[query](#export-with-a-query) keeps broken records as they are; everything else leaves
them out and says how many. With `--read-only` there is only the download.

## Export with a query

A query says what to write of each record: some of its fields, under other names, in
another structure, or one output for each item of a list. It looks like JavaScript, and
where it chooses it takes a [filter](#the-filter-language):

```js
$.filter(level == "error" and latency_ms > 500)
 .map(r => ({
   time: r.ts,
   who: { id: r.user.id, plan: r.user.plan ?? "unknown" },
   skus: (r.items ?? []).map(i => i.sku)
 }))
```

Three habits from JavaScript mean something else in a filter: see [the filter language](#the-filter-language).

In the page the dialog of `Export…` has a field for it, which completes the names of your
fields and shows the first outputs while you type. `Start from the fields` writes a first
query, and the clock beside it has the queries that you used.

### On the command line

`bigjson export` writes the same bytes without the page, and starts no server:

```sh
bigjson export events.jsonl --filter 'level == "error"' -o errors.jsonl
bigjson export events.jsonl --query '$.map(r => ({time: r.ts, who: r.user.id}))' | head
bigjson export events.jsonl --query '$.filter(level == "error").map(r => r.user.id)'
bigjson export events.jsonl --query-file report.query --excel -o report.csv
bigjson export orders.json --in orders --format tsv > orders.tsv
kubectl logs my-pod | bigjson export - --as jsonl --filter 'status >= 500' > failed.jsonl
```

- Without `--format`, the ending of `--out` tells the format, else it is JSONL. A file that
  exists is replaced only with `--overwrite`. `bigjson export --help` lists all options.
- The export goes to standard output or to `--out`; progress and the closing sentence,
  such as `Exported 1,204 records. Left out 3 broken records.`, go to the error output.
- The exit code is 0 when the export is written, also when records were left out or
  `head` stopped reading; 1 when a file cannot be read or written, when a JSON document
  breaks off in the middle, or after Ctrl+C, which leaves no file; 2 for a wrong option,
  filter or query, with its line and column.
- A JSON document that breaks off in the middle is written up to there. A second sentence
  says so, and the exit code is 1.
- `-` reads piped data to its end before anything is written, so data that never ends
  gives nothing. A single line is read as one JSON document, whose keys or items are
  then the records: for a log, which can have one line only, give `--as jsonl`.

### The language

`$` stands for the records of the list after the filter. Behind it come steps, as many
as you like. Each works on one record:

| | |
|---|---|
| `.filter(level == "error")` | keeps a record when the [filter](#the-filter-language) is true for it |
| `.map(r => …)` | writes what the function gives |
| `.flatMap(r => …)` | writes each item of the list that it gives |
| Values | `1.5` `"text"` `` `${r.a} and ${r.b}` `` `true` `null` `[a, ...list]` `{name: a, short, ...object}` |
| Keys and items | `r.a.b` `r["odd name"]` `r.list[0]` `r.list.at(-1)` |
| Calculating | `+ - * / %`, and `+` for two texts |
| Comparing | `== != < <= > >=`, `"name" in r` |
| Choosing | `&&` `\|\|` `!` `c ? a : b`, and `a ?? b` when `a` is missing or `null` |
| Lists | `map flatMap reduce` with a function; `filter some every find` with a filter; `includes slice at concat join length` |
| Texts | `includes startsWith endsWith toLowerCase toUpperCase trim slice at split replaceAll padStart length` |
| Regular expressions | `/time(d)? out/i.test(r.msg)` |
| Objects | `Object.keys` `Object.values` `Object.entries` `Object.fromEntries` |
| Converting | `Number(x)` `String(x)` `JSON.parse(s)` `JSON.stringify(x)` |
| Numbers | `Math.floor ceil round trunc abs min max` |
| Types and formats | `Array.isArray(x)`, `is(x, "date-time")` and the others of the filter |
| The record | `$line` `$bytes`, and `$key`, its name in an object |
| Comments | `// to the end of the line` and `/* between */`; not inside of a filter |

**A filter inside of a query** looks at what it stands on: the record in a `filter` step,
what the step before gave after a `map`, and the item in `r.items.filter(price > 100)`.
The names of the functions around it can be used in it, as in
`r.items.filter(price > r.limit)`, and `$record` is the record of the file everywhere.
`filter`, `some`, `every` and `find` take no function:

```js
$.map(r => ({id: r.id, dear: r.items.filter(price > r.limit).map(i => i.sku)}))
```

The [queries reference](docs/superpowers/specs/2026-12-25-bigjson-queries-reference.md)
describes all of it, with examples.

**What differs from JavaScript.** Nothing fails half way: a key that is not there, a
calculation without a result or a method on the wrong type of value gives a value that is
*not there*, and the rest continues. Nothing is converted by itself: `"1" == 1` is false, and
`1 + "a"` is not there. A value that is not there equals nothing, not even another one.
`==` compares lists and objects by their content. Whole numbers are
exact up to 64 bits, and a number that is only handed on keeps its digits: `1.0` stays
`1.0`. A character is a whole one, so `"😀".length` is 1. Each record is worked on by itself:
no query can sort, count or add up over all of them.

A value that is not there is left out, is `null` in a list, and is an empty cell in a table.
`--missing null`, or any other JSON such as `--missing '"-"'`, writes that in its place.

A query always ends. The work on one record is limited to 10 million steps: about one for
each part of the query and each item that it goes over, and one for each KiB of text that it
reads. A record that needs more, whose outputs take more than 64 MiB, or that is itself
larger than 64 MiB, is left out. The closing sentence says how many there were, and which
was the first.

### Tables

- **CSV and TSV need columns**, so the query has to end in `{…}` with fixed names. An
  object inside gives columns such as `who.id`; a list stands in its cell as JSON.
- **Without a query** the columns are the fields of the records. They come from a sample of
  the file, so a field that few records have can be missing; bigjson says when it has not
  seen every record. Name the columns in a query to be sure.
- **Formulas.** Spreadsheets run a cell that begins with `=`, `+`, `-` or `@`, some also
  one with a tab or a carriage return before it, and a file can hold such a text on
  purpose. bigjson puts a `'` before it, in names of columns too, and never before a
  number. `--no-guard`, or `Write texts as they are`, turns this off.
- `--excel`, or `For Excel`, adds the mark that Excel needs to read letters such as `é`.

## Editing and saving

Double-click a value to change it, or press `Enter` on it. The menu `More` of a record has
the rest: edit it as JSON, rename a key, insert, duplicate and delete. `Bulk edit` sets,
removes or renames a field in all records that match the filter, or deletes them.
`--read-only` turns all of this off.

**Changes are pending until you save.** They are kept in memory, all tabs show them, and
your file is not touched. The bar below the records says how many there are. `Changes` lists
them, takes one back or shows its record; `Undo` and `Redo` go through all of them.
With pending changes, bigjson asks before it closes a file, reads it again, switches the
session or ends after Ctrl+C. It does not ask when the terminal is closed or the system
ends it. The changes are gone when bigjson has ended or crashed, also in a session.

**Save** (`Ctrl S`, `⌘ S` on a Mac) writes a new file beside yours, `.<name>.bigjson-….tmp`,
and gives it the name of your file in one step.

- **What it keeps:** every byte that you did not change, also odd spacing, broken records, line
  ends and the end of the file without one; the permission bits; a link that leads to the
  file. The owner stays only when root saves, and access lists and extended attributes are
  not kept.
- **It needs room** for a second copy of the file in the same folder for as long as it writes.
- **There is no backup** of the old file, and `Undo` is empty afterwards.
- **When bigjson is killed**, or the save fails or is stopped, your file is the old one or the
  new one, whole. A kill can leave the temporary file behind; the next save of that file
  deletes it.
- **A file that another program has changed** is never written over. bigjson says so, and you
  can export the pending changes as JSON. The same holds for a file that only grew, when you
  have changed its last record and that had no line end yet.

**When another program continues to write** to the file, such as a server to its log, bigjson
asks first if the file has grown since you opened it. What was written until the save ends is in the new file. Most programs keep the old
file open, so everything that they write after that goes into a file that nobody can open any
more, and is lost. bigjson looks for this right after the save and once more 10 seconds
later, and shows a warning. What comes later than that is not noticed.

**Save as** writes to another path, and the page continues in the new file. The old file stays
as it is. The dialog opens by itself, with the reason, when Save cannot do it: the file has a
second name (a hard link), is write-protected or in a folder that takes no new file, the disk
is full, or it is a copy that bigjson deletes, such as a dropped file or piped data. After
`Replace` to the question `Replace it?` the file that was there is gone. For piped data, bigjson
stops reading when you save it under a name, and deletes its copy: what is added after the
save has begun is lost.

**Exports** from the page have the pending changes in them, as they were when the export
began, also when you save meanwhile. An export stops when its file is closed or read again. `bigjson export` on the command line reads the file on
the disk and knows of no pending changes.

**Windows and macOS.** Nothing of this was run there yet, only compiled. Save is off on
Windows until somebody has run its tests there: use Save as, which has not been run there
either.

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
to go back to it. The panel `Stages` in the sidebar shows all of them, each below the one it
comes from; `T` goes there. In its menu you can rename a stage, edit its filter, which changes
everything below it, too, and delete it. The export writes the records of the stage on
the screen.

**The rest** of a stage, in the same menu, has the records that its filter did not
match. So you can put one kind of record after the other aside until nothing is left.
It is not the same as `not (…)`: a broken record has no `level`, so neither
`level == "error"` nor `not (level == "error")` finds it, and a filter cannot look into
a record above 64 MiB at all. The rest has both, so a stage and its rest are always all
records of the stage above.

`Copy as one filter` gives a stage, with all stages above it, as one filter that you
can use anywhere.

- Each file, and each list inside a JSON document, has stages of its own, at most
  500 of them, 20 below each other. A count that is not known yet shows `…` until you
  look at the stage.
- **Stages are kept in a [session](#sessions)**, with their names and the place in each,
  also after a crash. Without a session they are there until you close the file or
  bigjson ends.
- A session has room for the stages of 20 lists in each file, and for 64 MB in all. For
  stages that have no room bigjson shows a message, and they are gone when you close the
  file, leave the session or end bigjson.

## Sessions

A session is a named piece of work. It remembers the open files, their filters and
stages, the places you were at, the filter history and the indexes, so you can continue where you
stopped, also after a crash. Without one, bigjson remembers only recent files, recent
filters and the look of the page.

```sh
bigjson --session "api errors" events.jsonl     # makes it, or opens it and adds the file
bigjson --session "api errors"                  # continues where you stopped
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
- Closing a file removes it from the session. Your own files are never deleted.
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

Paths of files inside the project, the folder around `sessions`, are saved relative
to it, so the project can be moved or shared with its sessions. bigjson writes a
`.gitignore` into the folder, unless one is there. It leaves out `indexes`, `copies`
and `lock` of every session, because indexes and copies hold values from your files.
The state itself, `session.jsonl`, with its paths and filters, is not left out.

When somebody else made a session, bigjson opens only its files inside the project
by itself. It lists the others and asks first, and it builds all indexes anew.

## Indexes on fields

A filter reads the whole file. An index on the fields that it names saves that. It is
made only when you ask for it: press `I`, or `Index this field` in the card of a
field while a session is open, or take the offer in the status bar after a slow
filter. Indexes are kept in a session, and are offered for files, and for lists in a
JSON document, from 256 MiB on.
When indexes answered for at least half of the file, the status bar says `· index`. The
result is always the same as without.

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
  passes over records without the text already, so an index saves no computing time, only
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
| `design/` | The design system and every screen; how they stay up to date: [`design/README.md`](design/README.md) |
| `design/mockup/` | The first approved preview of the UI |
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

The design in `design/` is always that of the page. `npm test` compares its style
sheets, and this compares every screen:

```sh
npm run design
```

A change of the look, or of what a screen shows, changes the design in the same pull
request: `npm test -- test/design.test.ts -u` and `npm run design -- -u` write it
again. [`design/README.md`](design/README.md) has the rest.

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

## Documents

- [Design spec](docs/superpowers/specs/2026-12-23-bigjson-design.md)
- [Plans](docs/superpowers/plans/)

## License

[MIT](LICENSE)
