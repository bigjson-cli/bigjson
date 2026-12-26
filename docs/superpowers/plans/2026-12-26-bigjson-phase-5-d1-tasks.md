# bigjson phase 5, package d1: task list

**Package:** the part of the program in "Packages d1 and d2: Bounds of conditions and queries" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-d1-bounds`. The demo server belongs to d2.

**Goal:** no filter that a user can type takes more than about 120 MB for reading one regular expression, no function takes a gigabyte for one record, and the guess that guards the memory of filters is near the truth.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan.

## Decisions

- **Two views of one list in one tab.** The newest open view of a list does not count when the next one asks for room, because the page closes it then. Every older one counts. Two views with the same filter count once, wherever they are, because they share one compiled condition.
- **A filter that a newer one passed by is not opened.** Today the open filter, one that is being compiled and the next one can all be there in the end: three times the limit, for a client that closes nothing. The next filter is still let in while the one before is being compiled, because the user types on. But if it only fits without that one, that one is refused when it is compiled, with the sentence that is there. The page has stopped waiting for its answer. So two are open at most.
- **Kept results (point 38)** hold no condition: `ByCondition::condition` in `session/filter.rs` is a `Slot`, and `Slot::condition` in `files/conditions.rs` is a `Weak`. The condition goes with the last view, window or export. `a_closed_filter_keeps_no_condition` holds it, and `a_kept_result_counts` holds that a window that still has the condition counts.
- **`unique`** keeps a sorted list of hash and place, 16 bytes for each item. It is sorted and looked at each time its length has doubled, so that two equal items at the beginning of a long array still end the search early.
- **`Number::to_json`** writes the digits into an array on the stack and makes one text, the result. Its signature stays.
- **The 256 KiB for plain regular expressions** stand in `cond/pattern.rs` beside `COMPILED_MAX_BYTES`, as decision 11 of the phase plan says.
- **No new text for a user:** both refusals use sentences that are there.

## Tasks

### 1. Long regular expressions (`cond/pattern.rs`)

- [ ] `a_long_pattern_is_refused_before_it_is_read`, `a_long_list_of_words_is_taken`, `what_is_plain`, `the_place_of_a_long_pattern` (with a chain of stages and the highlights)
- [ ] Measure the memory at both borders
- [ ] Commit `fix: refuse a long regular expression before it is read`

### 2. The guess (`files/guess.rs`, `tests/memory.rs`)

- [ ] `the_guess_is_near_the_real_memory`: records made of pieces such as `-1` and `/a`, repeated groups with a separator, optional characters, the flag `x` on a part, a long list of words, long paths of positions
- [ ] Take out each rule, find those that no test notices; `each_rule_of_the_guess_is_held`
- [ ] Commit `fix: guess the memory of repeated groups and long paths`

### 3. Old filters of a tab (`files/conditions.rs`)

- [ ] `a_tab_cannot_hold_old_filters`, `a_kept_result_counts`
- [ ] Commit `fix: hold at most two of the largest filters in a tab`

### 4. Fractions (`cond/number.rs`)

- [ ] `a_fraction_is_written_as_before`, with the times before and after
- [ ] Commit `perf: write a fraction with one allocation`

### 5. `unique` (`cond/value.rs`)

- [ ] `unique_holds_little`, `unique_counts_each_item`
- [ ] Memory and time for 3,900,000 numbers, before and after
- [ ] Commit `perf: look for equal items in a sorted list`

### 6. Completions (`tests/queries_analysis.rs`)

- [ ] `nothing_is_offered_where_nothing_fits`. The point may be closed already (`0ba19e2`)
- [ ] Commit `test: hold that nothing is offered where nothing fits`

## At the end

- [ ] Break each guard once and see a test fail
- [ ] All checks of "Global Constraints", contract and end-to-end tests
- [ ] Push once, report
