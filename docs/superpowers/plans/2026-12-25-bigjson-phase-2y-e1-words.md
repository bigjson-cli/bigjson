# bigjson phase 2y, package e1: The words of `bigjson export` — Task list

**Goal:** the words of the command line are read, with their help and their errors. The command itself still says that it cannot do this yet; package e2 builds it.

**Spec:** section 11a, "On the command line", and section 13 of the [design](../specs/2026-12-23-bigjson-design.md). Seams and rules: "Command line" in the [plan](2026-12-25-bigjson-phase-2y-queries.md).

## Files (all in `crates/bigjson/`)

| File | What changes | Task |
|---|---|---|
| `src/cli.rs` | `Command`, `ExportOptions`, `ValueEnum for ExportFormat`, the last line of the help of `bigjson` | 1 |
| `src/main.rs` | Reads the words with `Command::try_from_words` | 2 |
| `tests/cli.rs` | The tests below. Those that are there stay as they are | 1, 2 |

## Task 1: the words

| Test (`tests/cli.rs`) | Input | Result |
|---|---|---|
| `export_is_a_command_only_as_the_first_word` | `export a.jsonl`; `./export`; `--no-open export` | `Export`; `Serve` with one file, twice |
| `the_options_of_an_export` | each option once, long and short; only a file; each format; `--format xml`, `--as csv` | its field; the defaults; the format; code 2, twice |
| `a_missing_value_can_be_negative` | `--missing -1`, `-0.5e-3`, `null`, `"-"` in JSON quotes, without it; `--missing` before `--excel`, `-o`, `-Infinity`, `--` and at the end, `--missing=-x` | the text; `omit`; code 2, and the message names `--missing` |
| `options_that_do_not_go_together` | `--query` with `--query-file`; `--overwrite` without `--out`; no file; two files; `--port 1` | each refused with code 2; the usage begins with `bigjson export` |
| `standard_input_is_a_dash` | `export -`, alone and between options | the file `-` |
| `all_options_of_the_server_are_as_before` | lines of the tests that are there, right and wrong, through `Command` | what `Options` reads itself, and the same errors |
| `the_help_tells_of_the_command` | `--help`, `export --help`, `export --version`, and the short forms | the last line of the first names `bigjson export`; the second lists each option; code 0 |
| `a_text_that_begins_with_a_dash_is_joined` (added) | `--filter=-n < 3`; `--filter "-n < 3"`, `--query '-$'`, `--in -x` | the text; code 2 with a tip that says how, three times |
| `a_file_name_need_not_be_text` (added, Unix) | a name that is no UTF-8 as the file, for `--out`, `--query-file` and `--filter` | the name as it is, three times; code 2 |
| `a_file_name_can_look_like_an_option` (added) | `export -- -a`, `-- --help`, `-- --filter` | the file |
| `an_option_of_an_export_is_given_once` (added) | `-o`, `--excel`, `--filter` twice | code 2 |

## Task 2: the program

| Test (`tests/cli.rs`) | Input | Result |
|---|---|---|
| `the_program_knows_the_command` (added) | the real program with `export --version`, `export --help`, `export` | code 0 and the text on standard output, twice; code 2, and the message only on the error output |

By hand, because e2 replaces it and may not edit this test file: `bigjson export a.jsonl` ends with code 1 and "This version of bigjson cannot do this yet." on the error output, with nothing on standard output.

- [ ] Commit: `feat: read the options of bigjson export`

## Decisions left to the package

- **The words of the help** say what an option does and what holds without it, in the order of the table in 11a.
- **A word behind `--missing` that begins with `-`** is its value only when a digit follows, because no other JSON begins with `-`. So `--missing --excel` is refused and does not take the option as the value. Whether the rest is JSON is checked by e2, which tells the place.
- **`--filter` and `--query`** take no word that begins with `-`, as the seam says. A filter such as `-n < 3` is given as `--filter=-n < 3`; the help says so.
