# bigjson phase 2y, package a1: task list

**Package:** "Package a1: Reading a query" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-a1-parser`.

**Goal:** a text becomes a tree or the one right error, and the tree says which columns a table has.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. All files are in `crates/bigjson-core/`. "Reference" is the Queries reference.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Decisions left to the package

- **What `Lexeme` holds:** its place in bytes and its kind: a comment, a word, a number, a text with its escapes read, a run of characters of a template (with whether it begins and ends the template), a pattern, a symbol as its text, or what cannot be read with its message. A word stands in the text and is not sorted into names, members and kept words: that follows from its place, and the reader of the grammar and the colours need different answers. `${` and the `}` that ends it are symbols.
- **What cannot be read** keeps the place of the mistake beside that of the token: for `"a\qb"` the token is the whole text and the mistake the two characters `\q`.
- **A template that is not closed** is one token to the end of the text, whatever stands in it. For the completion there is `tokens_before`: it leaves such a template cut into its parts, because the text before the cursor nearly always has an open one there, and it does not compile patterns.
- **What else `hint.rs` holds:** the words that the language knows, each once: methods and functions with their signature and the number of their arguments, the words that cannot be names, `$line`, `$key`, `$bytes`. The reader and the completion need the same lists.

## Decisions where the reference leaves a choice

- A keyword (`in`, `typeof`, the words of statements) ends no value, so a `/` behind it starts a pattern, as in JavaScript. Behind a `.` it is a name like any other.
- The words of a statement in place of a function, `$.map(function (r) …)`, give `"function" is not part of this language: a query has no statements`.
- The name in `Write r["user-agent"] for a name with a hyphen` goes on over all words that touch: `r.x-request-id` is `r["x-request-id"]`.
- `is(x, "kind")` wants quotes, as its message says: a template there is refused. In `r[…]` a template without `${}` is a name, as the phase plan says.
- In the brackets of a list, a call or an access, the end of the text gives `Expected a value after "["`, as in Conditions.
- `/a/.test` without a `(` is `Missing "("`; a pattern before anything else is `A regular expression can stand only in /…/.test(text)`.
- `...x` in a list of a table is no fixed list, whatever `x` is: rule 4 of section 12.1 does not name it.

Tasks 3 and 4 are committed in the other order: the error cases ask for the columns of tables, so they pass only when both are there.

## Task 1: tokens

Files: `src/query/lexer.rs`.

| Test | Input | Result |
|---|---|---|
| `a_text_becomes_tokens` | one example for each row of the reference, 2.1 | kinds and places |
| `a_slash_divides_after_a_value` | `a / b`, `(a) / 2`, `[1] / 2`, `/a/.test(b)`, `x => /a/.test(x)`, `` `${a}` / 2`` | division three times, pattern twice, division |
| `templates_hold_templates` | `` `a${`b${c}`}d` ``; a `}` in a text inside `${…}` | parts in the right order |
| `an_escape_is_read` | each one; `\u{1F600}`, `\u{110000}`, `\q`, `\8` | the character; the error, three times |
| `what_cannot_be_read_has_its_place` (added) | each of the first six rows of the reference, 11 | message and place, and the text behind it is read on |
| `the_text_before_the_cursor` (added) | an open template, a pattern, a text that is not closed | the parts of the template; no pattern compiled; the open text |
| `no_text_is_lost` (proptest) | random text | the tokens lie in order, do not overlap, and only white space lies between them; never a panic |

Commit: `feat: cut a query into tokens`

## Task 2: the tree

Files: `src/query.rs`, `src/query/{parser,tree,hint}.rs`. `compile`, `is_all` and `line_and_column` get their bodies here.

| Test | Input | Result |
|---|---|---|
| `operators_bind_as_in_javascript` | `a ?? (b && c)`, `!a == b`, `-a * b + c < d == e && f \|\| g`, `a ? b : c ? d : e` | the tree, written back with all parentheses |
| `names_are_found_from_the_inside` | `r => r.a.map(r => r.b.map((x, i) => [r, x, i]))` | `Name(1)`, `Name(2)`, `Name(3)` |
| `a_name_in_brackets_is_a_member` | `r["a"]`, `r['a']`, ``r[`a`]``, `r[x]`, `r?.["a"]`, `r?.a` | `Member` for all but `r[x]` |
| `every_method_and_function_is_read` (added) | each with its fewest and most arguments, one less, one more | its node; `"X" is written …` |
| `what_is_written_back_is_read_again` (proptest) | random trees, written with only the parentheses that they need | the same tree |
| `a_deep_query_fits_the_stack` | 200 and 201 levels, that of the step included, of `(`, `[`, `{a:`, `!`, `` `${ ``, `r.map(x => `, and of `? :` (added) | read, on a thread with `STACK_BYTES`; `This query is nested too deeply`, at the token |
| `a_long_chain_is_flat` | the longest text of each: `a+a+…`, `a&&…`, `a\|\|…`, `a??…`, `r.a.a…`, `r[0][0]…`, `r.trim().trim()…`, `$.map(…).map(…)…`, `` `${r}${r}…` `` | read, `columns` and `needs_whole_record` asked, dropped, on a thread with `STACK_BYTES`; the test waits with a limit, and the times stand in the report |
| `a_query_has_limits` | 256 KiB and one byte more; 16 and 17 patterns | read; the errors |
| `nothing_ends_the_reader` (proptest) | random text and sound queries with one character changed | an error or a tree; never a panic; a place inside the text |
| `a_text_without_a_query` (added) | blank, comments, `$`; `$.map`, `$line`, an open comment | `is_all` is true; false |
| `whole_records_are_told` (added) | each place of the reference, 14.3 | `needs_whole_record` |
| `the_number_of_a_record_is_told` (added) | `$line` in each step and inside of functions; `$bytes` | `needs_number` |

Commit: `feat: read a query`

## Task 3: errors

Files: `tests/queries_errors.rs`, `src/query/{parser,hint}.rs`.

| Test | Input | Result |
|---|---|---|
| `every_error_case_has_its_message_and_its_place` | all cases with `error`; `is_all` asked first, `columns` asked for tables | message, start and end |
| `every_other_case_is_read` | all other cases | they compile, or `is_all` says that they are no query |
| `every_generated_query_is_read` (added) | `generated.json` | the same |
| `a_place_has_a_line_and_a_column` | `\n`, `\r\n`, a character outside the first plane before it, the end of the text | line and column |
| `errors_that_no_case_shows` (added, in `parser.rs`) | the rows of the reference, 11, in places that the cases leave out | message and place |
| `a_hint_is_the_nearest_word` (added, in `hint.rs`) | the four rules of the Conditions reference, 12.3, case, a word of 100,000 letters | the hint |

Commit: `feat: tell what is wrong with a query`

## Task 4: columns

Files: `src/query/columns.rs`, `tests/queries_errors.rs`.

| Test | Input | Result |
|---|---|---|
| `the_text_tells_the_columns` | the examples of the reference, 12, and each of its five rules once kept and once broken | the names, or the message and its place |
| `the_columns_of_the_cases` | all cases with `columns` | the names |

Commit: `feat: tell the columns of a table from a query`
