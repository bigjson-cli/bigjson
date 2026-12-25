# bigjson phase 2y, package c: task list

**Package:** "Package c: Forms of an output" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-c-forms`.

**Goal:** a value becomes the bytes of a line, an item or a row, exactly as the Queries reference says in its sections 4, 5, 10, 12 and 13.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. All files are in `crates/bigjson-core/`: `src/table.rs`, new `src/table/{json,cell}.rs`, new `tests/usage_table.rs`.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Decisions left to the package

- **How a cell is looked up:** the columns stay a flat list. For each name of its path a column also keeps the place that this name has in its object: the text of the query names the members of a fixed object, so they always stand in the order of the columns. The member at that place is looked at first. Only when it has another name are all members searched. So a row with 10,000 columns takes 10,000 looks and not 50 million.
- **Whether `Form` keeps the paths in another form:** yes, as above, made once in `Form::new`. The cell for a value that is not there is made there too, with its quotes.
- **The buffer for JSON inside a cell:** none. Each cell is written plain to the end of `out`. When it holds a sign that the format must change, the cell is widened where it stands, from its end to its start. Texts go the same way, so there is one place that knows quotes and escapes.
- **A path leads through made objects only.** The columns of a query come from literals (reference, 12.1, rule 3), so nothing else can stand there. A path that meets another value leads to nothing: the cell is that of a value that is not there.
- **What is gone over without a byte written:** a member that is left out and white space of the file give no byte, so the limit of the text never ends them, and made values share their parts: a million times the same object with a million members that are not there would run for hours. A limit holds this: 1 GiB (`table::IDLE_MAX`), white space counted by the byte and a member as 8 bytes. Beyond it the output is `TooLarge`. No output without shared parts comes near it. `Form::write` and `json_text` begin with a new allowance at each call; `Form::write_within` and `json_text_within`, inside of the crate, take that of the caller, so that package b holds one for each record: a record can give a million outputs.

## Task 1: an output as JSON

Files: `src/table.rs`, new `src/table/json.rs`, new `tests/usage_table.rs`.

| Test (`tests/usage_table.rs`) | Input | Result |
|---|---|---|
| `a_value_is_written_compact` | each kind of `Value`; raw JSON with white space, escapes, `1.0`, a doubled name, a blank inside a text; a part of a text that `JSON.parse` has read | the bytes; what is raw stays, without white space outside of texts |
| `a_made_text_has_the_escapes_of_javascript` | U+0000 to U+001F, `"`, `\`, `/`, U+007F, U+2028, `😀`, in a value and in a name | as `JSON.stringify` in Node |
| `what_is_not_there` | the three settings; at the top, in an object, in a list, two levels deep, in a list of a cell | the table of the reference, 13; `LeftOut` and nothing appended only at the top under `Omit` |
| `a_missing_value_must_be_json` | `null`, ` {"a": 1.0} `, `1.0`, `nul`, empty, `1 2` | compact with its digits; `None` for the last three |
| `the_frames` | JSONL and JSON, with and without the mark | the table under "Forms"; the mark is for tables only |
| `an_output_is_appended_within_its_limit` (added) | `out` with bytes in it; `most` as large as the output, and one byte less | `Yes` behind what was there; `TooLarge` and `out` as before |
| `a_deep_value_fits_the_stack` | 1,000 made lists around each other; raw JSON with 100,000 levels | written, on a thread with `STACK_BYTES` |

| Test (`src/table/json.rs`) | Input | Result |
|---|---|---|
| `json_text_leaves_the_setting_alone` | `{a: undefined, b: [undefined]}` with a `Form` that writes `0`; `undefined` | `{"b":[null]}`; `None` |
| `a_shared_value_does_not_explode` | 60 lists, each with the one before twice; every form and `json_text`, `most` 1 MiB | `TooLarge` in under a second; `out` as before, never above its limit |
| `what_gives_no_byte_has_a_limit_too` (added) | an object whose members are not there, and white space, each shared by a list, with a small limit | `TooLarge`; `Yes` when the limit is not reached |
| `outputs_can_share_what_they_go_over` (added after the review) | two outputs with one allowance that is enough for one, in every form and for `json_text_within`; the same with `write` and `json_text` | the second is `TooLarge` and taken away; both are written |

Commit: `feat: write an output as JSON`; after the review `fix: let the outputs of a record share what they go over`

## Task 2: an output as a row

Files: `src/table.rs`, new `src/table/cell.rs`, `tests/usage_table.rs`.

| Test (`tests/usage_table.rs`) | Input | Result |
|---|---|---|
| `every_row_of_the_cells` | the table of the reference, 12.2, for CSV and TSV; raw and made values | the bytes |
| `the_guard` | `=1`, `+1`, `-1`, `@a`, `a=1`, ` =1`, empty as texts; `-1` as a number; a name `=x`; a cell that is not there under "Write this value" with `"-"`; each with and without the guard | a `'` for the first four and the name, and never without the guard; `-` stays `-` with it |
| `quotes_of_a_cell` | `,` `"` `\r` `\n` `\t` `\` alone and together, in cells and in names; with the guard | the bytes for both formats |
| `one_column_and_an_empty_cell` | one column and two, CSV and TSV; an empty name | `""` only for one column in CSV |
| `the_frames` | also CSV and TSV, with and without the mark | the table under "Forms" |
| `a_cell_is_found_by_its_path` (added) | columns inside each other, a name with a dot, members in another order than the columns, one that is no object | the cell of each path |
| `a_row_stays_within_its_limit` (added) | rows whose quotes, commas or guard go one byte beyond `most` | `TooLarge` and `out` as before; `Yes` with one byte more |
| `a_table_comes_back` (proptest) | the guard off; random texts with all special signs, numbers, truth values, up to 5 columns | an independent reader in the test gives the texts of the cells back |

Commit: `feat: write an output as a row of a table`

## Task 3: speed

The time for 1,000,000 rows of three cells on one thread, measured with a program that is not committed. Goal: under 200 ms. The benchmark files belong to packages d1 and b.
