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

- [ ] `benches/cond.rs`: records of its own making, one thread, bytes a second. A line of 40 short fields with a condition on 1, 2, 5 and 10 of them; 10 nested fields; a path of three levels; a record that is small, with `.a == 1`; `any(items[*], …)` and `any(items, …)` on an array of 5 items; a text search; a regular expression.
- [ ] Write down the table before any change.
- [ ] Commit.

## Task 2: Many names

- [ ] `many_fields_are_shared_out_quickly` (`src/cond/property_tests.rs`): as it stands, without `#[ignore]`; passes.
- [ ] `many_paths_are_made_quickly` (`src/scan/pick.rs`): `Picker::new` with 100,000 different names; within 3 seconds in a debug build.
- [ ] `a_name_with_escapes_is_found` (`src/scan/pick.rs`): paths `a"b` and `é`; names `"a\"b"`, `"\u0061\"b"`, `"\u00e9"`; found each time, with few names and with many.
- [ ] `a_name_that_is_not_utf8_matches_its_shown_form` (`src/scan/names.rs`): a name with the byte FF, the path with `�`; the same answer as a copy of the old `find`.
- [ ] `names_of_equal_length_differ` (`src/scan/pick.rs`): paths `aaaa`, `aaab`, `baaa`; each finds its own value.
- [ ] `picking_equals_a_plain_search` (`tests/scan_property.rs`): random objects of up to 3 levels with doubled names, random paths; the same values as a walk with `children`.
- [ ] More: `finding_equals_comparing_each` (`src/scan/names.rs`, property): few and many names, any literal; the same as the old `find`. `a_name_is_not_the_text_of_an_escape` (`src/scan/pick.rs`): the path `\u0061`, written with a backslash of its own, is not the member `"\u0061"`, whose name is `a`.
- [ ] Commit.

## Task 3: `any`, `all` and `count` in one scan

- [ ] `items_are_picked_while_the_array_is_read` (`src/scan/pick.rs`): items of all types, doubled names, nested arrays; each item with its fields, as `children` and `pick` give them.
- [ ] `equals_a_plain_evaluation` and `the_real_modules_answer_as_the_stand_in` stay green.
- [ ] The benchmark shows the gain.
- [ ] Commit.

## Task 4: Stopping

- [ ] `a_test_can_be_stopped` (`src/cond/eval.rs`): `a[*] == b[*]` on two arrays of 200,000 different numbers; the signal is set from another thread after a counter in the test's own `Outside` says that pairs are being compared; `Error::Cancelled`. The wait has a limit of 20 seconds.
- [ ] `a_test_says_whether_the_text_is_valid` (`tests/usage_cond.rs`): `a = 1` on `{"a":1}` and on `{"a":1`: `Some(true)`, `Some(false)`; `$bytes > 1` on both: `None` twice.
- [ ] More: `a_signal_that_is_set_stops_every_test`: for each kind of long work (a calculation on fans, `any` on a fan, `is unique`, `contains`) the signal is asked while it runs. `a_scan_asks_once_for_each_chunk` (`src/scan/pick.rs`): a text of several chunks asks at each, also inside one long string, and gives the same result in pieces.
- [ ] Commit.

## Task 5: Records that can be skipped

- [ ] `a_record_without_the_text_is_skipped`: `level == "error"` on `{"level":"warn"}`, `{"level":"error"}`, `{"level":"\u0065rror"}`: `true`, `false`, `false`.
- [ ] `nothing_is_skipped_under_not`: `not (level == "error")`, `level != "error"`, `missing(level)`: `false` for every text.
- [ ] `nothing_is_skipped_for_what_is_not_in_the_text`: `$key == "ab"` with that key, `lower(a) == "ab"` on `{"a":"AB"}`, `type(a) == "string"` on `{"a":"x"}`: `false`.
- [ ] `both_sides_of_or_are_needed`: `a == "x" or b == "y"` on texts with `x`, with `y`, with neither: `false`, `false`, `true`.
- [ ] `a_text_with_special_characters_is_not_a_reason`: `a == "x\"y"`, `a == "é"` on records with and without `\u`: never `true` for a record that matches.
- [ ] `skipping_never_changes_a_result` (`tests/cond_property.rs`): random conditions and records, broken ones included: when `cannot_match` is true, `test` is not `True`.
- [ ] The benchmark gets a text that is in every record and one that is in none.
- [ ] Commit.

## Task 6: Limits

- [ ] `a_hundred_patterns_are_enough`: 100 and 101 conditions `a matches /x<i>/` with `or`: compiles; `regex`, "This filter has more than 100 regular expressions", the span of the 101st.
- [ ] `the_list_of_fields_has_a_limit`: `any(a.a.a…, f0 or f1 or …)` with 200 steps and 5,000 names: `more` is true, less than 2 MiB held, compiled within 3 seconds.
- [ ] `the_worst_nesting_fits_the_stack` (`tests/cond_property.rs`): each way to nest, 200 levels deep, compiled, analysed and tested on a thread with half of `STACK_BYTES`.
- [ ] `tests/cond_property.rs` takes its stack from `cond::STACK_BYTES`.
- [ ] Commit.

## Task 7: End

- [ ] The table after the work; the full checks; each new test seen to fail once.

## Decisions left to the package

- **How names are looked up.** A hash of the engine's own in an open table that is at most half full. Its key is random for each `Picker`. The table holds only the names of the condition, so a file with chosen names cannot make it longer.
- **From how many names on.** A few names are compared one after the other by their length and first bytes, which costs less than a hash. The benchmark decides the number.
- **One text or several.** Several, but few: `or` needs one from each side, and of the parts of an `and` the most telling ones are kept. A condition that would need more texts than that gets none, so `cannot_match` never costs more than a few searches.

**Other decisions**

- The second scan of a value that was found valid may trust it; the first scan checks everything, as before.
- Work is counted in one unit for pairs and for bytes, 4,096 of them for each question: a pair is one, and a byte is a part of one such that `CHUNK_BYTES` make 4,096.
- When the signal is seen, every loop of the engine ends as if there were no more values, and the result is thrown away in one place.
