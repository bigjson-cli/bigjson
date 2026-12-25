# Phase 2y, package b: Running a query — task list

Section "Package b" of [2026-12-25-bigjson-phase-2y-queries.md](2026-12-25-bigjson-phase-2y-queries.md); the authority is the [Queries reference](../specs/2026-12-25-bigjson-queries-reference.md). Start commit `b502e0c`.

**Files** (all in `crates/bigjson-core/`): `src/query.rs`, `src/query/{run,value,outputs}.rs`, new `src/query/run/`, new `tests/{queries,queries_property}.rs`, `benches/query.rs`.

## Decisions left to the package

- **The tree is run as it is.** Beside it stands what is prepared once, at the first run and not when a query is read, because the editor reads one at each key: the paths for the `Picker`, and for each chain that begins with the record how many of its links the picker has followed and where its value is. A chain is known by the place of its first link in the text, which no other chain has. So nothing of the tree is copied, and a chain costs one search in a short sorted list.
- **Which links the picker follows:** members and whole positions from the left, up to `length`, which can also be the length of a list or a text. A position can also mean a character of a text, which a picker does not find. So the value before the first position of a path is picked too, and when the path leads to nothing the links are followed one by one from there.
- **Steps are the units of one `Watch::limited`** for each record, so patterns, comparisons and everything else share one count. A node costs one, a link of a chain one, an item or a member one, a text or JSON one for each KiB begun of its whole length (the `Watch` alone stops at 4 MiB), a made text one for each 32 bytes begun. What is made of a member or an entry besides costs its own steps, so that a step never stands for more than about 100 bytes. A record can come to its limit a little earlier than by the words of the reference, 14.1, within the factor of 3 that it leaves open.
- **`json_text` is asked for no more than the steps that are left allow,** by a count of the package's own beside the `Watch`, which does not tell what is left. It does not know what a pattern or a comparison has used, so it is an upper bound. What was written is charged in full directly afterwards.
- **Made values are measured before their JSON is written.** They share their parts, and forty lists that each hold the one before twice kept the writer busy for eight seconds, without a look at the signal. So `String`, `JSON.stringify`, a template and `join` pay one step for each item and member that the text goes over, counted beforehand with each shared part looked at once, and an output of JSONL or JSON whose parts alone need more bytes than are left is refused at once. A row of a table has no such check, because its cells can be empty.
- **Levels.** `Value` has no place for its depth. Beside each value goes an upper bound: a made list is one deeper than its items, an item one less deep than its list. Only when the bound is above 1,000 the value is measured, each shared part once, and the bound becomes exact. So the limit holds while a value is made, and is never wrong.
- **The memory for heavy records** is one lock for the whole program, not for each query: two exports at the same time share the memory too. It counts all bytes that a record has made, also those that are gone.
- **Names cost what texts do** (after the review): before the names of made objects are compared, their bytes are counted, once for each comparison that sorting or looking for a name can need. Each KiB is a step.
- **Getting ready looks at the signal** before each pattern (after the review). What is begun and stopped is not kept.
- **The property tests** (`raw_and_made_values_are_one`, `equal_as_conditions_say`, `kinds_as_conditions_say`) need only what the crate gives to everybody, so they stand in `tests/queries_property.rs`, which the map names. `PROPTEST_CASES` sets the number of cases. The other tests of the parts stand in `src/query/run/`.
- **The limits** are tested in `src/query/run/tests.rs`, with a lock of their own where the lock matters. The memory is measured in a process of its own, which the test starts from its own program.

## Task 1: all cases

`tests/queries.rs`. Commit: `feat: run a query on a record`, with tasks 2 and 3.

| Test | Input | Result |
|---|---|---|
| `every_case_gives_its_result` | all cases without `error`, by `compile`, `Outputs`, `export_made` on the lines of the records, with 1 and with 3 threads; those of `is_all` through `export` | the bytes, `skipped`, `failed` |
| `the_generated_outputs_are_given` | `generated.json` | the bytes of Node |
| `a_member_of_an_object_has_its_key` (added) | an object container, `$key`, `$bytes`, `$line` | the name decoded, the size, the number |

## Task 2: the parts

`src/query/run/`, `tests/queries_property.rs`. The property tests are a commit of their own: `test: compare a query with conditions`.

| Test | Input | Result |
|---|---|---|
| `only_the_named_fields_are_read` | `r.a`, `r.a.b`, `r["c"][0]`, the same twice, in two steps, behind a `map` | the paths that the picker gets, each once |
| `a_side_that_is_not_needed_is_not_run` | `a && b`, `a \|\| b`, `a ?? b`, `c ? a : b` with a part that would break a limit | no `Failed`; and `Failed` when that part is needed |
| `every_output_is_shown` (added) | two `flatMap` with a `filter` between them; a record that is broken; an `each` that refuses | the outputs in their order, also one that is not there; `Broken`; the error of `each` |
| `a_position_can_be_one_of_a_text` (added) | `r.a[0]`, `r.a[0].length`, `r[1][0]` on texts, lists, objects and nothing | as the links followed one by one |
| `raw_and_made_values_are_one` (proptest) | a value as JSON of the record, through `JSON.parse`, built from literals; every method, function and operator | the same output, but for digits and escapes that were made |
| `equal_as_conditions_say` (proptest) | pairs of JSON values | `r.a == r.b` is `a == b` of `cond`, except when both are missing |
| `links_lead_to_the_same` (proptest, review) | values, up to three links | picked and read one by one: the same |
| `kinds_as_conditions_say` (proptest) | values, all 18 kinds | `is(r.a, "K")` is `a is K` |

## Task 3: limits

`src/query/run/`. The limits, the outputs and the run share their code from the first line, so they are one commit.

| Test | Input | Result |
|---|---|---|
| `each_limit_fails_the_record_only` | steps, output, depth, each below and above by a factor of 3; then a plain record | `Done`, `Failed`; the next one is done |
| `the_depth_is_that_of_the_value` (added) | 3,000 rounds that take a value apart and build it anew, never deeper than 4 | done |
| `what_was_made_is_taken_back` | `flatMap` whose 1,000th item breaks a limit | nothing of the record in `out` |
| `a_large_record_that_is_handed_on` | 63 MiB with `r => r`; one without a text | written; `Failed` |
| `all_outputs_of_a_record_share_the_limit` (added) | outputs of exactly 64 MiB together, one byte more, one output more, in all four formats | written; `Failed` twice |
| `a_text_costs_a_step_for_each_part_of_it` (added) | `String` of a list that doubles 20 and 25 times | `Done`, `Failed` |
| `long_names_cost_what_long_texts_do` (review) | `==`, `in`, `o[x]`, `...`, `Object.fromEntries` on names of 128 KiB | at least a step for each KiB and comparison |
| `members_that_are_not_there_are_gone_over_too` (review) | a deep value with 1,000 such members, measured and written | a step for each |
| `the_whole_length_of_a_text_is_counted` (review) | texts of 12 MiB compared; one with an escape; one that gets longer in capitals | the steps |
| `a_test_without_steps_is_no_answer` (review) | tests as the last step, with every number of steps that is too small | `Failed`, never left out |
| `no_record_pays_for_the_first_search`, `getting_ready_can_be_stopped` (review) | a pattern, 100 steps; the signal set | `Done`; `Cancelled`, and nothing kept |
| `outputs_and_texts_share_what_is_gone_over` (review) | blanks in outputs and in texts, just enough and one less | `Outputs`, `Failed` |
| `made_objects_are_equal_by_name`, `the_last_of_two_members_counts_everywhere`, `numbers_beyond_a_double` (review) | small values | their results |
| `every_operation_costs_what_it_touches` (second review) | each row of the table below, on values of 16 KiB | a round costs at least what the row says |
| `every_operation_ends_and_can_be_stopped` (second review) | the same on 256 KiB, in a loop without end | `Failed` at a small part of the limit; ended within a second of the signal |
| `work_asks_the_signal_often`, `looking_among_many_made_members_is_counted` (second review) | 1,024 steps after the signal; an object with 12,800 made members | `Cancelled`; a step for 64 members |
| `it_can_be_stopped` | a slow pattern on 20 MiB, two loops, a text of 30 MiB; the signal set after the start | `Cancelled` within a second |
| `memory_of_one_record` | the five forms of the plan, each in a process of its own | below 1.5 GiB; `Failed` but for the last one |
| `a_long_chain_runs` | 20,000 links of each kind, 2,000 steps | done, on `STACK_BYTES` |
| `one_heavy_record_at_a_time` | four threads and a gate | the others wait at 64 MiB; small ones go on; after the signal nobody waits |
| `deep_values_fit_the_stack` | 100,000 raw levels compared, spread, written; 1,000 made levels; 198 levels of the text around them | done, on `STACK_BYTES` |

## Task 4: speed

`benches/query.rs`, commit `perf: measure what a query costs`. The records of `events` have no list of orders, so the example of 11a asks their tags in its place. The five queries of the plan on 400 MiB of `events` through `export_made`, against `export` without a query, on 1, 3 and all threads. Goal on 3 threads and more: the first query takes at most one and a half times as long as `export`.

## What each operation costs

Besides one step for the part of the query itself. KiB, items and 32 bytes are counted as begun. "Text" is a text in the hands of the query; one of the record costs `decoded` first. The list `OPERATIONS` in `src/query/run/tests.rs` has a row for each line, and two tests run all of them.

| Operation | Charged | Where |
|---|---|---|
| a text of the record that is looked into | each KiB; with an escape in it also 32 bytes made | `read::decoded` |
| a number of the record that is looked into | each KiB of its digits | `read::number` |
| `[i]`, `.name`, `length` on JSON | each KiB, each eighth child | `read::passed_over` |
| `[i]` on a made list, `length` of one | nothing | `read::item`, `read::length` |
| `.name`, `[x]` on a made object | each 64th member, and the name for each other one of its length | `read::member` |
| `[i]`, `at`, `length`, `slice` on a text | each KiB up to the place, or of all of it; what is made | `read::item`, `texts::method` |
| `"k" in o` | each member; the names as above | `read::has_member` |
| `==`, `!=` | JSON: each KiB of both, and each piece that `cond` compares; made: each item and member, the names once for each comparison of sorting them; texts of one length: each KiB. Values of two kinds: nothing | `compare::as_val`, `equal_so_far` |
| `<` and the like | as `==`, for two numbers and two texts only | `compare::order` |
| `+` of texts, a template, `join` | 32 bytes made; `join` each item | `compare::calculate`, `eval::template`, `lists::join` |
| `includes` of a list | each item, and what `==` with it costs | `lists::includes` |
| `includes`, `startsWith`, `endsWith` of a text | each KiB of the text; `includes` also of what it looks for, and nothing when that is longer | `texts::method` |
| `split`, `replaceAll` | the same, each part, and what is made | `texts::split`, `replace_all` |
| `trim`, case, `padStart` | each KiB, and 32 bytes made; `padStart` before it makes them | `texts` |
| `/…/.test` | each KiB, and the units of the search | `eval::matches` |
| `map filter flatMap some every find reduce slice concat at(-1) ...` on a list | each item gone over; the KiB of JSON; copies of made texts | `read::each_item`, `add_items`, `count_items` |
| `...`, `Object.keys values entries` | each KiB, two for each member, names that are decoded; `entries` two more for each entry; the names once for each comparison that finds a doubled one | `read::members`, `calls::of_object` |
| `Object.fromEntries` | each entry, its name and its value; the names as above | `calls::from_entries` |
| `JSON.parse` | each KiB, and 32 bytes when the text is not of the record | `calls::parse` |
| `JSON.stringify`, `String` of a list or an object | each item and member in the text, also those that are not there; each KiB of JSON in it; 32 bytes made | `work::json` |
| `Number` of a text | each KiB | `calls::to_number` |
| `is` with a format, `json`, `integer` | each KiB, and the units of `cond` | `compare::is_of_kind` |
| `is` with `unique` | each KiB, each item, and the units of `cond`; a made list as `JSON.stringify` first | the same |
| `is` with `empty` | the blanks before the first item; a made object each member | `compare::is_empty_kind` |
| `is` with a type, `Array.isArray`, `!`, `&&` | nothing; a number its digits | `compare`, `read::is_empty` |
| `flatMap` as a step | each item of its list | `read::add_items` |
| an output | no steps: at most 64 MiB, and 1 GiB gone over without a byte | `outputs`, `table` |

The signal is asked after 1,024 steps at the latest. Below that is one operation on one text, which nothing stops.

`[i]`, `.name` and `length` count each eighth child and not each one: a query may look up a price among 10,000 for each of 1,000 items, which is quick, and would otherwise be at the limit.
