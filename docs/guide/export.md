# Export

An export writes records to a new file and leaves yours as it is. It writes the records as they are, or what a [query](#queries) makes of each. It takes the pending changes with it, and leaves out records that are marked deleted.

[Open files](files.md) · [filters](filter.md) · [edit and save](edit.md) · [limits](limits.md)

```sh
cargo xtask gen --records 1000 --out events.jsonl
cargo xtask gen --dataset orders --records 200 --out orders.json
```

## In the page

The button **⋮** (**More**) at the end of the bar above the records has **Export…**. With a search or a filter it says how many records are listed, such as **Export 28 records…**, and writes only those.

With [several files in view](files.md#one-some-or-all-files-at-once), **Export…** writes one of them: the file of the record at the top of the list, with the number of its records that are listed. View that file alone to be sure which one you export. A file on the command line has one file at a time too.

The dialog **Export records**, or **Export matching records** with a search or a filter, says which search and filter apply, and has:

| Part | What it does |
|---|---|
| The query field | An optional query, described [below](#queries). **Start from the fields** writes a first one, and the clock beside it has the queries that you used |
| **Format** | **JSONL, one record per line**, **JSON array**, **CSV, a table with commas** or **TSV, a table with tabs** |
| **Values that are not there** | **Leave them out** (in a table, an empty cell), **Write null**, or **Write this value** |
| **Write texts as they are** | Turns off the `'` that is put before texts that a spreadsheet would run as formulas |
| **For Excel** | Begins a table with the mark that Excel needs to read UTF-8 |
| **Preview** | The first outputs, before the export |
| **Write to** | A path on the computer where bigjson runs |

**Export** writes to that path. **Download** lets your browser save the file. bigjson asks before it replaces a file, and never replaces one that is open in it. **Cancel** stops an export that runs. The keys Ctrl Enter (⌘ Enter) export.

The dialog says how many records are left out: broken records, and records that a query did not finish.

bigjson writes no `.xlsx` file: take CSV for a spreadsheet. An ending that it does not know, such as `.xlsx`, gives JSONL.

## On the command line

`bigjson export` writes an export of one file and ends. It starts no page. The progress and the last sentence go to the terminal (standard error), so that standard output holds only the export.

```sh
bigjson export events.jsonl --filter 'level == "error"' --out errors.jsonl
```
```text
Exported 28 records
```

```sh
bigjson export errors.jsonl --query '$.map(r => r.status)'
```
```text
Exported 28 records
…
```

Without `--out`, the export goes to standard output. `--out` does not replace a file unless you add `--overwrite`.

```sh
bigjson export events.jsonl --out errors.jsonl
```
```text exit: 1
errors.jsonl exists. Add --overwrite to replace it.
```

```sh
bigjson export events.jsonl --filter 'level == "error"' --out errors.jsonl --overwrite
```
```text
Exported 28 records
```

The format comes from the ending of `--out` (`.jsonl`, `.ndjson`, `.json`, `.csv`, `.tsv`), and `--format` says it without that. `-o` is the short form of `--out`.

```sh
bigjson export events.jsonl --filter 'status >= 500' --format json -o failed.json
bigjson export events.jsonl --query '$.map(r => ({time: r.ts, user: r.user.id, ms: r.latency_ms}))' --out slow.csv
```

### Options

| Option | Meaning |
|---|---|
| `--filter <TEXT>` | Only the records that match this [filter](filter.md). One that begins with `-` is written `--filter=TEXT` |
| `--query <TEXT>`, `--query-file <PATH>` | A [query](#queries), or a file that holds one |
| `--format <jsonl\|json\|csv\|tsv>` | The format. Without it, the ending of `--out` decides, else `jsonl` |
| `--missing <omit\|JSON>` | What stands for a value that is not there. `omit`, the default, leaves it out; in a table the cell is empty |
| `--no-guard` | Do not put a `'` before texts in a table that begin with `=`, `+`, `-`, `@` or a tab |
| `--excel` | Begin a table with the mark that Excel needs to read UTF-8 |
| `--in <PATH>` | Export this list inside a JSON document, not its top, such as `data.orders` |
| `--out <PATH>`, `--overwrite` | Write to this file; replace it when it exists |
| `--as <json\|jsonl>` | Read the file as this format |
| `--no-cache` | Do not read or write the index cache |

Broken records are left out with a query, and from a JSON array or a table also without one. The last sentence says how many. To get them, export as `jsonl` with `--filter '$valid == false'` and no query. To count matching records, export them and read the last sentence.

A list inside a JSON document:

```sh
bigjson export orders.json --in orders --filter 'total > 500' --out large.jsonl
```

A query in a file:

<!-- file: ids.query -->
```
$.filter(level == "error").map(r => r.user.id ?? "unknown")
```

```sh
bigjson export events.jsonl --query-file ids.query
```

Piped data, with `-` as the file. bigjson copies it to the disk to its end first, so a program that never ends gives nothing. One line alone is read as a JSON document: for a log, give `--as jsonl`. The copy is deleted when the command ends.

```sh
bigjson export - --as jsonl --filter 'level == "warn"' < events.jsonl
```

A value that is not there:

```sh
bigjson export events.jsonl --filter '$line == 1' --query '$.map(r => ({trace: r.trace_id}))' --missing '"-"'
```
```text
Exported 1 record
{"trace":"-"}
```

### In a shell

```sh not run: a shell is needed for the pipes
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

### What can go wrong

| Exit code | When |
|---|---|
| 0 | The export is written. Also when the program that reads standard output stops early |
| 1 | The file cannot be read, or the export cannot be written. An export never replaces the file that it reads |
| 2 | A wrong option, or a filter or a query that cannot be read. The message gives the line and the column |

```sh
bigjson export events.jsonl --filter 'level =='
```
```text exit: 2
--filter: Expected a value after "==" (line 1, column 9)
```

Ctrl+C ends with exit code 1 and leaves no new file. With `--overwrite` the old file stays as it was.

## Queries

A query says what an export makes of each record. `$` stands for the records, and steps follow it. It never changes your data.

```js
$.filter(level == "error" and latency_ms > 500)
 .map(r => ({
   time: r.ts,
   who: { id: r.user.id, plan: r.user.plan ?? "unknown" },
   skus: (r.items ?? []).map(i => i.sku)
 }))
```

### The language

`$` stands for the records of the list after the search and the filter. Behind it come steps, as many
as you like. Each works on one record:

| | |
|---|---|
| `.filter(level == "error")` | keeps a record when the [filter](filter.md#the-filter-language) is true for it |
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

The [queries reference](../superpowers/specs/2026-12-25-bigjson-queries-reference.md)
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
  object that you write inside of it gives columns such as `who.id`; an object or a list that is taken from the record, as in `{who: r.user}`, stands in its cell as JSON.
- **Without a query** the columns are the fields of the records. They come from a sample of
  the file, so a field that few records have can be missing; bigjson says when it has not
  seen every record. Name the columns in a query to be sure.
- **Formulas.** Spreadsheets run a cell that begins with `=`, `+`, `-` or `@`, some also
  one with a tab or a carriage return before it, and a file can hold such a text on
  purpose. bigjson puts a `'` before it, in names of columns too, and never before a
  number. `--no-guard`, or `Write texts as they are`, turns this off.
- `--excel`, or `For Excel`, adds the mark that Excel needs to read letters such as `é`.

<!-- run-table: query on events.jsonl -->
| What | Example |
|---|---|
| One field | `$.map(r => r.ts)` |
| Other names | `$.map(r => ({time: r.ts, who: r.user.email}))` |
| Keep and shape | `$.filter(level == "error").map(r => r.error.code)` |
| One output for each item of a list | `$.flatMap(r => r.tags)` |
| Items with a calculation | `$.filter(exists(items)).flatMap(r => r.items.map(i => ({sku: i.sku, total: i.qty * i.price})))` |
| Add up | `$.map(r => r.items.reduce((sum, i) => sum + i.qty * i.price, 0))` |
| A text from fields | ``$.map(r => `${r.method} ${r.path}`)`` |
| Change an object | `$.map(r => ({...r.user, path: r.path.split("?")[0]}))` |
| Filter a list | `$.map(r => ({id: r.user.id, dear: r.items.filter(price > 100).map(i => i.sku)}))` |
| Choose one of two | `$.map(r => r.latency_ms > 500 ? "slow" : "fast")` |
| Where a record stands | `$.map(r => ({line: $line, ok: is(r.ts, "date-time")}))` |
