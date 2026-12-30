# Export

An export writes records to a new file and leaves yours as it is. It writes the records as they are, or what a [query](#queries) makes of each. It takes the pending changes with it, and leaves out records that are marked deleted.

[Open files](files.md) · [filters](filter.md) · [edit and save](edit.md) · [limits](limits.md)

```sh
cargo xtask gen --records 1000 --out events.jsonl
cargo xtask gen --dataset orders --records 200 --out orders.json
```

## In the page

The button **⋮** (**More**) at the end of the bar above the records has **Export…**. With a search or a filter it says how many records are listed, such as **Export 28 records…**, and writes only those.

The dialog **Export records**, or **Export matching records** with a search or a filter, says which search and filter apply, and has:

| Part | What it does |
|---|---|
| The query field | An optional query, described [below](#queries) |
| **Format** | **JSONL, one record per line**, **JSON array**, **CSV, a table with commas** or **TSV, a table with tabs** |
| **Values that are not there** | **Leave them out** (in a table, an empty cell), **Write null**, or **Write this value** |
| **Write texts as they are** | Turns off the `'` that is put before texts that a spreadsheet would run as formulas |
| **For Excel** | Begins a table with the mark that Excel needs to read UTF-8 |
| **Preview** | The first outputs, before the export |
| **Write to** | A path on the computer where bigjson runs |

**Export** writes to that path. **Download** lets your browser save the file. bigjson asks before it replaces a file, and never replaces one that is open in it. **Cancel** stops an export that runs. The keys Ctrl Enter (⌘ Enter) export.

The dialog says how many records are left out: broken records, and records that a query did not finish.

## On the command line

`bigjson export` writes an export and ends. It starts no page. The progress and the last sentence go to the terminal (standard error), so that standard output holds only the export.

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

```query
$.filter(level == "error" and latency_ms > 500)
 .map(r => ({time: r.ts, who: r.user.id ?? "unknown"}))
```

| Step | What it does |
|---|---|
| `.filter(f)` | Keeps a record when the [filter](filter.md) `f` is true for it. It has no `r =>` |
| `.map(r => x)` | One output for each record: what `x` gives |
| `.flatMap(r => list)` | One output for each item of the list |

Inside `map` and `flatMap`, the expression looks much like JavaScript: `r.user.id`, `r["odd name"]`, `r.tags[0]`, `+ - * / %`, `== != < <= > >=`, `&& || !`, `a ? b : c`, `a ?? b` (when `a` is not there or null), `{k: v, ...other}`, `[a, b]`, templates such as `` `${r.method} ${r.path}` ``, and `$line`, `$key`, `$bytes`. Comments `//` and `/* */` are allowed.

| What | Functions and methods |
|---|---|
| Lists | `map filter flatMap some every find includes slice at concat join reduce length`. `filter`, `some`, `every` and `find` take a filter, not a function |
| Texts | `includes startsWith endsWith toLowerCase toUpperCase trim slice split replaceAll padStart length`, `/re/.test(s)` |
| Objects | `Object.keys`, `Object.values`, `Object.entries`, `Object.fromEntries` |
| Others | `Number(x)`, `String(x)`, `JSON.parse(s)`, `JSON.stringify(x)`, `Array.isArray(x)`, `Math.floor ceil round trunc abs min max`, `is(x, "date-time")` |

It is not all of JavaScript. There are no statements, no loops and no `function`, so a query always ends. A query that can be read runs on every record: what cannot be answered is *not there*, never an error. Nothing is converted on its own: `"1" == 1` is false. There is no sorting, grouping or total over all records.

A table (CSV or TSV) needs a last step that gives `{…}` with fixed names, or for `flatMap` a list of such. Without a query it takes the fields of the records, from a sample, so a field that only few records have can be missing. An object inside becomes columns such as `user.id`.

Work on one record is limited. A record that takes too much is left out, and the export says how many and which is the first.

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
