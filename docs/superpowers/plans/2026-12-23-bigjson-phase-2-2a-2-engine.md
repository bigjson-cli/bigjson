# bigjson phase 2, package 2a-2: Engine, speed and limits — Task list

**Goal:** a condition on two fields is tested at 300 MB a second or more on one core, also in records with many fields; a test can be stopped, tells which records it can skip, and has a limit for everything that a text of the user can make grow.

**Plan:** section "Package 2a-2" of [2026-12-23-bigjson-phase-2-filter.md](2026-12-23-bigjson-phase-2-filter.md) and its "Core: the engine". **Rules of the language:** the [Conditions reference](../specs/2026-12-23-bigjson-conditions-reference.md). No result changes.

## Files

All in `crates/bigjson-core/`.

| File | What changes | Task |
|---|---|---|
| `benches/cond.rs` (new), `Cargo.toml` | The benchmark | 1, 5 |
| `src/scan/names.rs` (new) | Finds a name among the names of one place | 2 |
| `src/scan/pick.rs` | Uses it; picks from the items of an array in one scan; can be stopped | 2, 3, 4 |
| `src/scan/machine.rs` | Tells whether a name was written with an escape; faster ways through short values | 2 |
| `src/scan/text.rs` | `is_name` | 2 |
| `src/scan.rs` | The crate's own entries to the above | 2, 3, 4 |
| `src/cond/outside.rs`, `src/cond/stand_in.rs` | The trait gets the signal, and items with their fields | 3, 4 |
| `src/cond/watch.rs` (new) | Counts work and asks the signal | 4 |
| `src/cond/{eval,fan,value}.rs` | One scan for `any`, `all` and `count`; stopping | 3, 4 |
| `src/cond/needs.rs` (new) | The texts that a matching record must hold | 5 |
| `src/cond/{lexer,pattern,facts}.rs` | Limits | 6 |
| `src/cond.rs` | `STACK_BYTES`, `Tested`, `test_within`, `cannot_match`, `Reads::more` | 4, 5, 6 |
| `src/cond/property_tests.rs`, `tests/{usage_cond,cond_property,scan_property}.rs` | Tests | 2 to 6 |

## Task 1: Measure

- [x] `benches/cond.rs`: records of its own making, one thread, bytes a second. A line of 40 short fields with a condition on 1, 2, 5 and 10 of them; 10 nested fields; a path of three levels; a record that is small, with `.a == 1`; `any(items[*], …)` and `any(items, …)` on an array of 5 items; a text search; a regular expression.
- [x] Write down the table before any change.
- [x] Commit.

## Task 2: Many names

- [x] `many_fields_are_shared_out_quickly` (`src/cond/property_tests.rs`): as it stands, without `#[ignore]`; passes.
- [x] `many_paths_are_made_quickly` (`src/scan/pick.rs`): `Picker::new` with 100,000 different names; within 3 seconds in a debug build.
- [x] `a_name_with_escapes_is_found` (`src/scan/pick.rs`): paths `a"b` and `é`; names `"a\"b"`, `"\u0061\"b"`, `"\u00e9"`; found each time, with few names and with many.
- [x] `a_name_that_is_not_utf8_matches_its_shown_form` (`src/scan/names.rs`): a name with the byte FF, the path with `�`; the same answer as a copy of the old `find`.
- [x] `names_of_equal_length_differ` (`src/scan/pick.rs`): paths `aaaa`, `aaab`, `baaa`; each finds its own value.
- [x] `picking_equals_a_plain_search` (`tests/scan_property.rs`): random objects of up to 3 levels with doubled names, random paths; the same values as a walk with `children`.
- [x] More: `finding_equals_comparing_each` (`src/scan/names.rs`, property): few and many names, any literal; the same as the old `find`. `a_name_is_not_the_text_of_an_escape` (`src/scan/pick.rs`): the path `\u0061`, written with a backslash of its own, is not the member `"\u0061"`, whose name is `a`. `positions_are_found_in_any_order` (`src/scan/pick.rs`). `a_value_that_is_left_out_is_whole_and_correct` (`src/scan/machine.rs`): the fast way over a short value gives the same tokens after it as the slow one.
- [x] Commit.

## Task 3: `any`, `all` and `count` in one scan

- [x] `items_are_picked_while_the_array_is_read` (`src/scan/pick.rs`): items of all types, doubled names, nested arrays; each item with its fields, as `children` and `pick` give them.
- [x] `equals_a_plain_evaluation` and `the_real_modules_answer_as_the_stand_in` stay green.
- [x] The benchmark shows the gain.
- [x] Commit.

## Task 4: Stopping

- [x] `a_test_can_be_stopped` (`src/cond/eval.rs`): `a[*] == b[*]` on two arrays of 200,000 different numbers; the signal is set from another thread after a counter in the test's own `Outside` says that pairs are being compared; `Error::Cancelled`. The wait has a limit of 20 seconds.
- [x] `a_test_says_whether_the_text_is_valid` (`tests/usage_cond.rs`): `a = 1` on `{"a":1}` and on `{"a":1`: `Some(true)`, `Some(false)`; `$bytes > 1` on both: `None` twice.
- [x] More: `a_test_can_be_stopped` does the same with calculations on fans, alone and under `any`, `all` and `count`. `pairs_count_as_work` (`src/cond/fan.rs`): with the signal set, at most 4,096 pairs are compared or calculated. `it_asks_after_so_much_work` (`src/cond/watch.rs`). `stop_a_test` (`tests/usage_cond.rs`): a signal that is set already. `a_scan_asks_once_for_each_chunk` (`src/scan/pick.rs`): a text of several chunks asks at each, also inside one long string. `a_text_of_several_pieces_is_read_as_one` (`src/scan/pick.rs`): the borders of the pieces change nothing.
- [x] Commit.

## Task 5: Records that can be skipped

- [x] `a_record_without_the_text_is_skipped`: `level == "error"` on `{"level":"warn"}`, `{"level":"error"}`, `{"level":"\u0065rror"}`: `true`, `false`, `false`.
- [x] `nothing_is_skipped_under_not`: `not (level == "error")`, `level != "error"`, `missing(level)`: `false` for every text.
- [x] `nothing_is_skipped_for_what_is_not_in_the_text`: `$key == "ab"` with that key, `lower(a) == "ab"` on `{"a":"AB"}`, `type(a) == "string"` on `{"a":"x"}`: `false`.
- [x] `both_sides_of_or_are_needed`: `a == "x" or b == "y"` on texts with `x`, with `y`, with neither: `false`, `false`, `true`.
- [x] `a_text_with_special_characters_is_not_a_reason`: `a == "x\"y"`, `a == "é"` on records with and without `\u`: never `true` for a record that matches.
- [x] `skipping_never_changes_a_result` (`tests/cond_property.rs`): random conditions and records, broken ones included: when `cannot_match` is true, `test` is not `True`.
- [x] More: `few_texts_are_looked_for` (`src/cond/needs.rs`): a long condition looks for few texts. `skipping_never_changes_a_result_of_any_condition` (`tests/cond_property.rs`): the same with the samples of the other property tests.
- [x] The benchmark gets a text that is in every record and one that is in none.
- [x] Commit.

## Task 6: Limits

- [x] `a_hundred_patterns_are_enough`: 100 and 101 conditions `a matches /x<i>/` with `or`: compiles; `regex`, "This filter has more than 100 regular expressions", the span of the 101st.
- [x] `the_list_of_fields_has_a_limit`: `any(a.a.a…, f0 or f1 or …)` with 200 steps and 5,000 names: `more` is true, less than 2 MiB held, compiled within 3 seconds.
- [x] `the_worst_nesting_fits_the_stack` (`tests/cond_property.rs`): each way to nest, 200 levels deep, compiled, analysed and tested on a thread with half of `STACK_BYTES`.
- [x] `tests/cond_property.rs` takes its stack from `cond::STACK_BYTES`.
- [x] Commit.

## Task 7: End

- [x] The table after the work; the full checks; each new test seen to fail once.

## After the review (branch `claude/p2-2a-2-limits`)

- [x] Every operation on a text of the record counts its bytes as work before it begins, so the signal is asked at least once for each `CHUNK_BYTES`. `work_on_long_texts_asks_the_signal` and `many_fields_of_small_items_ask_the_signal` (`src/cond/eval.rs`) count the questions.
- [x] To clear and to write the entries of many paths counts as work in a scan. `doubled_names_with_many_paths_ask_the_signal` (`src/scan/pick.rs`): with the signal set, a short text is given up.
- [x] The paths of a condition are held as a tree while its fields are listed, and only listed fields are written out. `nested_paths_need_memory_as_the_text_is_long` (`tests/usage_cond.rs`): 190 nested `any` with long paths need less than 400 bytes for each byte of the text. `long_paths_are_not_written_out_for_each_name` (`src/cond/facts.rs`): names below a long path add no more than their own steps.
- [x] `Reads::more` says what a caller must do.

## After the second review (branch `claude/p2-2a-2-regex`)

- [x] A regular expression cannot be stopped with what is allowed. The crate `regex` 1.13.2 gives no way to end a search or to go on with one: `is_match_at` and its like only move the start, and a match can be as long as the text. `regex-automata` 0.4.19, which `regex` uses, can go through a text byte by byte, but to name it needs a new entry in the manifests. The code stays as it is.
- [x] The time of a search is measured for four limits of the compiled size. The limit stays; the owner decides.
- [x] The doc comment of `test_within` says what can be stopped and what cannot.
- [x] `nested_paths_need_memory_as_the_text_is_long` has the worst shape that is known, `any(., a + b + …)` with 33 names, again and again, and `compile` names its figure.

## Regular expressions that can be stopped (branch `claude/p2-2a-2-stop`)

The owner allowed `regex-automata` 0.4.19 as a direct dependency. It was in the lock file already, and no other version or feature of it is added.

- [x] `src/cond/search.rs`: `regex` gets a search that is short whatever happens. A long one is done in overlapping windows when a match has a greatest length, else with the lazy automaton of `regex-automata`, and with all states at once when that gives up. The signal is asked by the work, not by the bytes.
- [x] `the_fixed_expressions_equal_the_crate`, `every_way_to_search_equals_the_crate` (property): each way gives what `regex` gives.
- [x] `a_search_can_be_stopped`: expressions that need hours end when the signal is set. `a_search_counts_the_size_of_its_expression`.

**After its review**

- [x] An expression that can match in the middle of a character, as `(?-u:\B)` does, is only searched for with all states at once, which drops such matches. `Regex::is_match` overlooks some matches of these that `Regex::find` finds, and takes time for the square of the length. `a_match_in_a_character_is_none_at_any_length`, `a_long_text_is_searched_as_a_short_one` (`tests/usage_cond.rs`); the generated expressions have all half boundaries, and every way is forced by small pieces.
- [x] Pieces of a long text also end at an ASCII character that no match can hold, so that `regex` searches texts with `\w+` and the like. The search begins where a match can begin.
- [x] `every_way_to_search_can_be_stopped`: the signal is set at the third question of a running search. `a_match_is_found_after_the_lazy_automaton_gave_up`.
- [x] What decides how to search is made for the first search and not when a condition is compiled.

## Decisions left to the package

- **How names are looked up.** A hash of the engine's own in an open table that is at most half full. Its key is random for each `Picker`. The table holds only the names of the condition, so a file with chosen names cannot make it longer.
- **From how many names on.** More than 8 names at one place. Up to 8 are compared one after the other by their length and their last 8 bytes, which costs less than a hash.
- **One text or several.** Several, but few: `or` needs one from each side, at most 8 together; of the parts of an `and` the 2 with the fewest and longest texts are kept. A condition that would need more gets none, so `cannot_match` never costs more than a few searches.

**Other decisions**

- A member that no path names is left out at once when its value is a short text, a number or a word that is whole and correct. Everything else goes the old way, so each fault keeps its place and its reason.
- `any`, `all` and `count` read their array once, after the pass over the record that checks it. A list of the items is not kept in that first pass, because it could need more memory than the record.
- A path with `[*]`, as in `a[*] == "x"`, counts as a plain path in `cannot_match`: some value must be that text. Nothing is said about `any(…)`.
- Work is counted in one unit for pairs and for bytes, 4,096 of them for each question: a pair is one, and a byte is a part of one such that `CHUNK_BYTES` make 4,096.
- A single operation on one text cannot be stopped, except a regular expression: `lower`, `upper`, the decoding of a string. Their time grows with the length of the text only.
- When the signal is seen, every loop of the engine ends as if there were no more values, and the result is thrown away in one place.
