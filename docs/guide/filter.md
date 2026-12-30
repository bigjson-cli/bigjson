# Filters

A filter is a test on one record. bigjson shows the records for which it is true. It reads fields by their path, such as `user.email`, compares them, and joins tests with `and`, `or` and `not`. It never changes your data, and it never fails on a record: a test that cannot be answered is false.

[Open files](files.md) · [export](export.md) · [keys](keyboard.md) · [limits](limits.md)

In the page there are two ways to narrow the records, and they work together: a record is listed when it passes both.

## Search

The field **Search the records**, above the records, finds a text anywhere in a record: in names, values and numbers, in any letter case. The key `/` goes there.

- The search starts shortly after you stop typing. Enter starts it at once and goes to the records. Esc empties the field, and when it is empty, goes to the records.
- The field counts what is found, such as `28 match · 2.8%`, or `so far` while bigjson still reads.
- What is found is marked. When a closed record is cut before the first place, the right of its line shows where it is. When the first place lies beyond the first 4 KiB of the record, the record is listed and the line shows nothing.
- An object has no records to search, so the field is off there.

The command line has no search. A filter such as `/timed/i` finds a text whatever its letters are.

## The filter in the page

The button **Filter**, or the key `F`, opens the filter in a popup. So does a click on a field in the sidebar, which adds a line for that field, and a click on the filter that stands above the records.

Nothing changes in the records until you choose **Apply**, or press Ctrl Enter (⌘ Enter on a Mac). Esc, the × of the popup or a click outside close it and keep what you typed. **Clear** removes the text, without applying that. The foot says how the text stands: `Applied`, `No filter`, `Not applied yet`, or what is wrong. **Apply** is off while something is wrong or missing.

The applied filter stands above the records. A click on it opens the popup, and the × beside it, **Remove the filter**, shows all records again. `Changes not applied` says that the popup holds another text.

The popup shows one filter in two ways. A change in one shows in the other, and bigjson remembers which one you used last.

- **Code** is a text field. Enter makes a new line, **Tidy up** lays the text out again, and it offers the completions of fields, operators and values as you type.
- **Tree** has one line for each test: a field, a comparison and a value. The switch at the left of the value says whether the right side is a value or another field. **and** and **or** say how the lines of a level join, **not** turns the result of the level around, **+ Filter** adds a line and **+ and/or level** a level of its own. A test that is not one field and one value, such as `any(items, price > 100 and qty >= 2)`, stands there as one line of text that you can edit. Tree can show a filter only when its text has no error.

In Tree you type the value without quotes: `error` becomes `"error"`. Numbers, `true`, `false`, `null` and dates are read as they look, and in a field that holds only text, `200` is a text.

Beside the text stand three lists:

| List | What a click does |
|---|---|
| **Suggested** | Adds a filter that fits your file, with `and`. The share says how many records of a sample it matches |
| **Recent** | Replaces the text with a filter that you used before. Shift click adds it with `and`. The star keeps one at the top, **Clear history** removes the others |
| **Syntax** | Adds an example of an operator or a function. Search the list, or point at a line to see what it matches and what it does not |

Ctrl Z and Ctrl Shift Z undo and redo what you did in the popup. They do not touch the pending changes of your file.

**Filter by this**, the button beside a value, and the filters in the card of a field apply at once. Shift click there adds to the applied filter.

The examples below run on these files:

```sh
cargo xtask gen --records 1000 --out events.jsonl
```

<!-- file: payloads.jsonl -->
```
{"payload":"{\"status\": 500}","code":"42"}
{"payload":"{\"status\": 200}","code":"x"}
```

On the command line a filter goes behind `--filter`:

```sh
bigjson export events.jsonl --filter 'level == "error" and latency_ms > 500' --out slow-errors.jsonl
```

## Paths and values

| Write | Meaning |
|---|---|
| `level`, `user.email` | a key of the record, and a key inside it |
| `."user-agent"` | a name that is not one word |
| `items[0]`, `items[-1]`, `items[*]` | the first item, the last one, every item |
| `$record.user` | the record, also inside `any`, `all`, `count` and `sum` |
| `"text"` or `'text'`, `42`, `true`, `false`, `null` | values |
| `2026-12-15`, `2026-12-15T08:30` | a moment in UTC, without quotes |
| `[500, 502]` | a list, after `in` |

Missing is not null: `missing(plan)` is true when there is no key `plan`, and `plan == null` when it holds `null`. Text never equals a number: `"5" == 5` is false.

## Comparisons and words

<!-- run-table: filter on events.jsonl -->
| Operator | Meaning | Example |
|---|---|---|
| `==`, `=` | equals | `level == "error"` |
| `!=` | differs, or is missing | `level != "info"` |
| `<` | less than | `latency_ms < 10` |
| `<=` | at most | `latency_ms <= 10` |
| `>` | more than | `latency_ms > 500` |
| `>=` | at least | `latency_ms >= 500` |
| `in` | one of a list | `status in [500, 503]` |
| `not in` | none of a list | `status not in [200, 201]` |
| `contains` | a text holds a text, or a list holds a value | `tags contains "eu"` |
| `icontains` | the same for text, in any letter case | `msg icontains "TIMED"` |
| `startswith` | a text begins with it | `path startswith "/v1/"` |
| `endswith` | a text ends with it | `user.email endswith "@example.com"` |
| `matches` | a text fits a regular expression | `msg matches /time(d)? ?out/i` |
| `is` | a type or a format | `latency_ms is string` |
| `is not` | not that type or format | `user.email is not email` |
| `and`, `&&` | both | `level == "warn" && status == 200` |
| `or`, `\|\|` | one of them | `level == "error" or level == "warn"` |
| `not`, `!` | the opposite | `not (level == "info")` |
| `+` | plus | `bytes + latency_ms > 10000` |
| `-` | minus | `bytes - latency_ms < 100` |
| `*` | times | `bytes * 2 > 20000` |
| `/` | divided by | `bytes / 1000 > 10` |
| `%` | remainder | `bytes % 2 == 0` |
| `"…"` | a text anywhere in the record | `"deadlock"` |
| `/…/` | a regular expression anywhere in the record | `/pool\|deadlock/` |
| `[*]` | some item passes | `items[*].price > 300` |

The types and formats after `is`: `string`, `number`, `integer`, `boolean`, `null`, `array`, `object`, `email`, `uuid`, `date-time`, `date`, `ipv4`, `url`, `json`, `int`, `numeric`, `empty`, `unique`.

Regular expressions follow the rules of the Rust library: there is no look-around and no back-reference. `/i` ignores the letter case.

A date is compared with a text that holds a date or a time:

```filter
ts >= 2026-12-01T00:30 and ts < 2026-12-01T00:40
```

## Functions

<!-- run-table: filter on events.jsonl -->
| Function | Meaning | Example |
|---|---|---|
| `exists(path)` | the field is there, also when it is `null` | `exists(error.code)` |
| `missing(path)` | the field is not there | `missing(user.id)` |
| `len(x)` | characters of a text, items of a list, keys of an object | `len(tags) > 2` |
| `type(x)` | the name of the type | `type(user.plan) == "null"` |
| `lower(x)` | in small letters | `lower(method) == "post"` |
| `upper(x)` | in capital letters | `upper(level) == "WARN"` |
| `any(list, f)` | some item passes `f` | `any(items, price > 300)` |
| `all(list, f)` | every item passes `f`, also when there is none | `all(items, price < 30)` |
| `count(list, f)` | how many items pass `f` | `count(items, qty > 1) >= 2` |
| `sum(list, x)` | the items added up | `sum(items, price * qty) > 1000` |
| `number(x)` | the number that a text holds | `number(latency_ms) > 100` |
| `text(x)` | the value as text | `text(status) startswith "5"` |

Inside `any`, `all`, `count` and `sum`, a path starts at the item and `.` is the item. An object is as good as a list: they go over its values.

`json(x)` reads a text that holds JSON:

```sh
bigjson export payloads.jsonl --filter 'json(payload).status == 500'
```
```text
Exported 1 record
{"payload":"{\"status\": 500}","code":"42"}
```

## Names that begin with `$`

<!-- run-table: filter on events.jsonl -->
| Name | Meaning | Example |
|---|---|---|
| `$line` | the number of the record in its list, from 1 | `$line <= 3` |
| `$bytes` | the size of the record | `$bytes > 500` |
| `$valid` | false for a broken record | `$valid == false` |
| `$raw` | the text of the record as it is written | `$raw contains "trace_id"` |
| `$index` | the number of an item, from 0, inside `any`, `all`, `count`, `sum` | `any(tags, $index == 1 and . == "eu")` |
| `$name` | the name of a key, in the same places | `any(user, $name == "plan")` |
| `$record` | the record, in the same places | `any(items, price > $record.latency_ms)` |

`$key` is the name of a record when the list is an object:

```sh
cargo xtask gen --dataset orders --records 20 --out orders.json
bigjson export orders.json --in meta --filter '$key == "currency"'
```
```text
Exported 1 record
"USD"
```

## Broken records

A broken record has no fields, so no test on a field matches it, not even `missing`. Tests on `$valid`, `$line`, `$bytes`, `$raw` and text searches work on it. To see the broken records, use `$valid == false`.
