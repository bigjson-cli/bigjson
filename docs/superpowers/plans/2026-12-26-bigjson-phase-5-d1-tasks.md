# bigjson phase 5, package d1: task list

**Package:** the part of the program in "Packages d1 and d2: Bounds of conditions and queries" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-d1-bounds`. The demo server belongs to d2.

**Goal:** no filter that a user can type takes more than about 120 MB for reading one regular expression, no function takes a gigabyte for one record, and the guess that guards the memory of filters is near the truth.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan.

## Decisions

- **Two views of one list in one tab.** The newest open view of a list does not count when the next one asks for room, because the page closes it then. Every older one counts. Two views with the same filter count once, wherever they are, because they share one compiled condition.
- **A filter that a newer one passed by is not opened.** Today the open filter, one that is being compiled and the next one can all be there in the end: three times the limit, for a client that closes nothing. The next filter is still let in while the one before is being compiled, because the user types on. But if it only fits without that one, that one is refused when it is compiled, with the sentence that is there. The page has stopped waiting for its answer. So two are open at most.
- **Kept results (point 38)** hold no condition: `ByCondition::condition` in `session/filter.rs` is a `Slot`, and `Slot::condition` in `files/conditions.rs` is a `Weak`. The condition goes with the last view, window or export. `a_closed_filter_keeps_no_condition` holds it, and `a_kept_result_counts` holds that a window that still has the condition counts.
- **`unique`** keeps one flat table of hash and place, 16 bytes for each place in it. The phase plan names a sorted list. It was built first and took 101 MB for 3,900,000 numbers, but it finds two equal items later than today and so costs more steps: `every_operation_costs_what_it_touches` failed, and a query near its limit could have been refused. The table finds them at the same item, for the same number of steps, with 167 MB.
- **`Number::to_json`** writes the digits into an array on the stack and makes one text, the result. Its signature stays.
- **The 256 KiB for plain regular expressions** stand in `cond/pattern.rs` beside `COMPILED_MAX_BYTES`, as decision 11 of the phase plan says.
- **No new text for a user:** both refusals use sentences that are there.

## Tasks

### 1. Long regular expressions (`cond/pattern.rs`)

- [x] `a_long_pattern_is_refused_before_it_is_read`, `a_long_list_of_words_is_taken`, `what_is_plain`, `the_place_of_a_long_pattern` (with a chain of stages and the highlights)
- [x] Measure the memory at both borders
- [x] Commit `fix: refuse a long regular expression before it is read`

### 2. The guess (`files/guess.rs`, `tests/memory.rs`)

- [x] `the_guess_is_near_the_real_memory`: records made of pieces such as `-1` and `/a`, repeated groups with a separator, optional characters, the flag `x` on a part, a long list of words, long paths of positions
- [x] Take out each rule, find those that no test notices; `each_rule_of_the_guess_is_held`
- [x] Commit `fix: guess the memory of repeated groups and long paths`

### 3. Old filters of a tab (`files/conditions.rs`)

- [x] `a_tab_cannot_hold_old_filters`, `a_kept_result_counts`
- [x] added: `a_filter_that_fits_is_not_passed_by`
- [x] One word in `session/filter.rs`, because `Room::place` can refuse now, and one line in its tests
- [x] Commit `fix: hold at most two of the largest filters of a list`

### 4. Fractions (`cond/number.rs`)

- [x] `a_fraction_is_written_as_before`, with the times before and after
- [x] Commit `perf: write a fraction with one allocation`

### 5. `unique` (`cond/value.rs`)

- [x] `unique_holds_little`, `unique_counts_each_item`
- [x] Memory and time for 3,900,000 numbers, before and after
- [x] added: `unique_is_as_before` (10,000 random arrays: the answer and the steps of `main`), `items_with_one_hash_are_compared`
- [x] Commit `perf: look for equal items in one small table`

### 6. Completions (`tests/queries_analysis.rs`)

- [x] `nothing_is_offered_where_nothing_fits`. The point was closed already (`0ba19e2`): `complete.rs` is unchanged, and the test fails without its two rules
- [x] Commit `test: hold that nothing is offered where nothing fits`

## Measured

Linux, 4 virtual cores, 15 GiB, normal release build.

| What | Before | After |
|---|---|---|
| `. is unique`, 3,900,000 numbers, a record of 34 MB: peak | 805 MB, 2.4 s | 167 MB, 1.3 s |
| The same with doubles above 2^53, 85 MB | 1,363 MB, 8.7 s | 242 MB, 6.8 s |
| 1,000,000 fractions written | 246 to 320 ms | 125 to 154 ms |
| A regular expression at the limit of 8 KiB, the worst found (`\W`, flag `i`) | | 102 MB, 0.16 s |
| One of 256 KiB of plain characters, the worst found (bars alone) | | 97 MB, 0.18 s |

## At the end

- [x] Break each guard once and see a test fail
- [x] All checks of "Global Constraints", contract and end-to-end tests
- [x] Push once, report

## After the first review

- [x] `unique` ends at once with the signal and when the units are used up: `unique_ends_with_the_signal`, `nothing_is_added_without_units`, `a_second_look_ends_with_the_units`, `a_table_that_grows_can_be_stopped`
- [x] Texts that are chosen for their hash are not looked for at the same places: `chosen_items_are_found_as_fast_as_others`. Where a hash is looked for depends on random keys. The counted steps do not: `items_with_one_hash_keep_their_order`, `unique_is_as_before`
- [x] An expression that is refused for its length is not guessed, and a class is measured in one go: `an_expression_that_is_too_long_is_not_guessed`, `a_long_class_is_measured_quickly`. For this `cond` exports `is_too_long`
