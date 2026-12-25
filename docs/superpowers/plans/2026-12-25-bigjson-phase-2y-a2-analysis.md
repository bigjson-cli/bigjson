# bigjson phase 2y, package a2: task list

**Package:** "Package a2: Analysis for the editor" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-a2-analysis`.

**Goal:** for any text and cursor the core says how it is coloured, what is wrong, what fits next and which columns a table has, and it makes the first query from the fields.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. All files are in `crates/bigjson-core/`. "Reference" is the Queries reference.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Decisions left to the package

- **How the text before the cursor is read:** `tokens_before` cuts it into tokens, and one walk over them finds for each token the bracket around it, the bracket that belongs to it and the function that it stands in. The place follows from the token before the typed part. What is known of a value is worked out backwards from the cursor, and only for what the offers need. No tree is made, so the parser is as it was.

## Where the reference leaves something open

- **`["a"]` is `.a`.** `r[0]` is none of the forms of 15.2, so nothing is known of it.
- **`reduce`** gets `(x, y) => ` as its offer, with two free names: `x => ` alone is an error there. The three steps get `x => ` too.
- **Behind `Math.`, `Object.`, `JSON.` and `Array.`** the functions of that name are offered, behind a pattern `test(s)`, and no method: every method would be an error.
- **Inside a text** the typed part begins behind the quote, and the offer brings the quote that ends it, and the `]` of an access. Offers come there for `x["`, for `is(x, "` and behind `==`, where only the values that are texts fit.
- **`===` and `!==`** are as `==` and `!=`.
- **The typed part filters values** by the rule of 15, not by "contains" of the Conditions reference.
- **No offer** where a value would be an argument too many, where the names of a function stand, and outside of a function.
- **Messages for the page** have at most 300 characters: the middle of a longer one is left out. Control characters in them are written as signs (`␀`). All cases of the reference are shorter and have none.

## Patterns

An analysis runs at each key, and 16 valid patterns can take 1.8 s and 183 MiB to compile. So the analysis remembers of each pattern whether it can be read, and what is wrong with it, not the compiled form. It compiles new ones one at a time, and gives the reader a text in which every known pattern is replaced by a cheap one of the same length that is as good or as bad.

## Task 1: the query from the fields

Files: `src/query/analysis.rs`, `src/query/analysis/first.rs`, `tests/queries_analysis.rs`.

| Test | Input | Result |
|---|---|---|
| `a_query_from_the_fields` | profiles with 1, 3 and 4 fields, `user-agent`, `__proto__`, a name with quotes and a line break, `items[].price`, `user.id`; none; 1,001; 1,000 with names of 200 bytes | the texts of the reference, 12.4; each compiles and gives the columns; the three errors |

Commit: `feat: make a query from the fields`

## Task 2: the analysis

Files: `src/query/analysis.rs`, `src/query/analysis/{reading,colours,structure,known,complete}.rs`, `tests/queries_analysis.rs`.

| Test | Input | Result |
|---|---|---|
| `every_place_has_its_offers` | each row of the reference, 15.1, with a profile of `events` | labels and `insert` in order; the text with the offer put in is what is meant |
| `what_is_put_in_is_what_is_meant`, `an_offer_says_what_it_is` (added) | offers taken in each form, quotes of both kinds, a cursor inside of the text; kinds and details, with a whole profile, without one, in an object | the text; label, kind, detail |
| `the_typed_part_filters` (added) | beginnings, parts behind `_`, `-` and a capital letter, other case, the whole name, more than 100 | the order; the whole name is left out; 100 |
| `a_word_fits_at_its_parts` (added, in `complete.rs`) | words with `_`, `-`, capital letters | where the typed part is found |
| `offers_follow_the_steps` | `$.map(r => ({a: r.user})).map(x => x.a.` | the fields of `user` |
| `items_of_a_list` | `$.flatMap(r => r.items.filter(i => i.qty > 1).map(i => i.` | the fields of `items[]` |
| `what_is_known_of_a_value` (added) | each form of the reference, 15.2, and forms beside it | members and methods |
| `a_name_that_is_no_word` | `r.us` with the field `user-agent` | `["user-agent"]` in place of `.us` |
| `an_offer_can_be_taken` (proptest) | random queries cut at every place, each offer put in | the text has no new error before the place; outside of a template it can be ended to a query |
| `a_long_text_fits_the_stack` | the longest text of `a+a+…`, of `r.a.a…`, and 256 KiB of `(`; long chains of steps and nested functions (added) | an answer, on a thread with `STACK_BYTES` |
| `an_unfinished_text_has_colours` | each case of the cases file, cut at every place; the few long ones at some places | tokens in order, never a panic; none for a text that is too long |
| `every_token_has_its_colour` (added) | each row of the reference, 2.2 | the kinds |
| `the_error_is_that_of_the_reader` | all cases, with and without a table | as `compile` and `columns`; `None` for a blank text |
| `patterns_are_as_the_reader_has_them` (added) | good, bad and too large ones, 17 of them, in an open template, with characters outside ASCII, each twice | as `compile` |
| `a_pattern_is_compiled_once`, `a_cheap_pattern_stands_for_a_known_one` (added, in `reading.rs`) | the same patterns again, one changed, a bad one before others, more than are remembered | how many are compiled; the text that the reader gets |
| `a_message_fits_the_page` (added) | a name of 256 KiB, a control character | at most 300 characters; a sign |
| `whole_records` | `r => r`, `{...r}`, `Object.keys(r)`, `r[x]`, `r == 1`, `{...r.a}`, `"a" in r` | `false`, `true` four times, `false`, `true` |

Commit: `feat: analyse a query for the editor`

## Task 3: what the review found

Files: those of task 2, `src/query/analysis/{work,tests}.rs`.

- **Work.** One analysis does work that grows with the text and the fields and not faster. `work.rs` counts steps in tests only. The budget for what is known of a value is 50,000 steps and 4 for each token and field, and long names cost more.
- **A text above `QUERY_MAX_BYTES`** is not looked at: the answer is the error and nothing else, as in the demo server.
- **Direction marks** are shown as U+FFFD in messages and labels, as the page shows them. What is put in stays as it is.
- **Signs:** an operator between two values has a value before it, a `!` has none, and behind a `.` only a name can stand. Otherwise nothing is offered.

| Test | Input | Result |
|---|---|---|
| `the_work_grows_with_the_text` | braces that close nothing, spreads of spreads and many of the record, long bodies and objects that are asked for often, names in many brackets and functions; 10,000 fields | steps in proportion to the text and the fields |
| `the_work_grows_with_the_names` | 10,000 names of 4 KB, all parts alike, and typed beginnings of them | the same |
| `the_memory_of_patterns_has_a_limit` | wrong flags and too many, 200 patterns of 8 KB | not remembered; at most 1 MiB |
| `members_come_before_methods` | a field that is a text and an object | the order |
| `signs_stand_for_what_turns_a_text` | direction marks in names, values and errors | signs in label and message, the characters in `insert` |
| `a_text_that_is_too_long_is_not_read` | 400,000 bytes, 256 KiB of white space and more | the error alone |

Commit: `fix: bound the work of an analysis and offer nothing where nothing fits`

## Task 4: what the second review found

- **A spent budget or depth** makes offers fewer and never wrong: what is not found out to its end is `Unsure`, which is not the same as nothing known. No member, no method and no value is offered from it.
- **Two accounts:** steps, which grow with the tokens and the number of fields, and letters of names, which cost little.
- **A profile** is no longer hashed by its whole names, and names that lack a letter of the typed part are passed over fast. So nothing is kept between calls and `analyze` stays as it is.
- **Cheap patterns** are comments, with the characters outside ASCII in them.

| Test | Input | Result |
|---|---|---|
| `a_spent_budget_offers_nothing_wrong` | a member that a later one hides, behind doubled spreads and behind 199 steps | the right member or nothing |
| `fewer_offers_are_no_other_ones` (proptest) | random chains of steps, with little budget and depth | each offer is one of those with all of the budget, with the same detail |
| `the_work_grows_with_the_text`, `the_work_grows_with_the_names` | a long member that is asked for often; names in many functions with names of 4 KB in the profile | steps in proportion to the text and the number of fields |
| `no_other_letter_is_ascii_in_lower_case` | every character | `İ` and the Kelvin sign alone |

Commit: `fix: offer nothing wrong when the budget of an analysis is spent`

## Task 5: what the third review found

- **A cheap pattern** takes only as many flags into its source as the limit of a pattern leaves room for. The others stay flags.
- **A text with a bad token**, such as a template that is never closed, is cut into tokens once less: that token is the error.

| Test | Input | Result |
|---|---|---|
| `a_pattern_near_its_limit_is_as_the_reader_has_it` | sources of `a` and of `é` with 8,192 bytes; 8,180 to 8,200 bytes with every set of flags | as `compile` and `columns` |
| `names_that_look_alike_are_told_apart` | names of one length with the same first and last letters, and one that is not there | the members of each; nothing known |

Commit: `fix: take a pattern near its limit as the reader does`
