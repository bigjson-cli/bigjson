# bigjson phase 2, package 2c: Suggestions (task list)

Plan: `2026-12-23-bigjson-phase-2-filter.md`, section "Package 2c". Branch `claude/p2-2c-suggestions`, from `d2b29752d072949e5a063146516308a4db5f481a`. All paths are in `crates/bigjson-core/`.

## Before the first change

The profile of a set of ordinary files is written down (a temporary example that is never committed), and `cargo bench --bench index` is run. Both are compared again at the end.

## Task 1: the conditions

Files: new `src/profile/suggest.rs`; `src/profile.rs`; `src/profile/fields.rs`.

Tests in `src/profile/suggest.rs`:

| Test | Input | Result |
|---|---|---|
| `rare_values_come_first` | 100 records with `level`: 90 `info`, 8 `warn`, 2 `error` | `level == "error"` 0.02, `level == "warn"` 0.08, `level == "info"` 0.9 |
| `thirteen_values_give_none` | 13 different values; 12 | nothing in `Values`; 4 conditions |
| `a_field_that_is_almost_everywhere_is_missed` | a field in 50%, in 99.6%, in 0.4% of 1,000 records | `missing(a)` 0.5; nothing; nothing |
| `another_type_is_an_outlier` | 9 numbers and 1 text; 9 numbers and 1 `null` | `a is string` 0.1; nothing in `Types` |
| `texts_that_do_not_fit_are_an_outlier` | 19 emails and 1 other text | `not (a is email)` 0.05 |
| `numbers_have_an_upper_end` | 1 to 100 | `a > 96` 0.04 |
| `ids_are_not_measured` | the same under `user_id`, `id`, `grid` | nothing, nothing, `grid > 96` |
| `nothing_and_empty` | `null`, `""`, `[]` | `a == null`, `b == ""`, `len(c) == 0` |
| `broken_and_large_records` | 200 records, 10 broken, one of 1 MB | `$valid == false` 0.05; `$bytes > N` whose share is at most 0.01 |
| `fields_in_arrays_get_none` | `items[].price` | nothing |
| `odd_names_are_quoted` | names `a b`, `and`, `x-y`, the empty name, a name with a quote | each text compiles, and `Reads.fields` of it is the path |
| `the_share_is_what_the_condition_finds` (property) | random files that are read whole, lines and documents | for every suggestion the share is that of `Condition::test` over the records, and above 0 |

Added tests:

| Test | Input | Result |
|---|---|---|
| `a_long_value_is_no_chip` | values of 60 and of 61 characters | only the first is in `Values` |
| `nothing_is_above_an_infinite_number` | `p95` is `1E+400` | no `>` condition |
| `a_condition_that_does_not_compile_is_left_out` | one candidate that does not compile, one that does | only the second is listed |
| `the_counts_of_zero_and_below_survive_thinning` (in `fields.rs`) | numbers beyond the budget | the counts of zero and of negative numbers are exact |
| `the_conditions_can_be_cancelled` (in `fields.rs`) | a cancelled signal when the fields are made | `Error::Cancelled` |

## Task 2: many names at the top

Files: `src/profile/fields.rs`; tests in `src/profile.rs`.

| Test | Input | Result |
|---|---|---|
| `ids_as_names_leave_room_for_nested_fields` | 20,000 lines `{"id<i>":1,"user":{"email":"a@example.com"},"items":[{"p":1}]}` | `user.email` and `items[].p` are listed; at most 10,000 fields; `partly` |
| `a_large_map_in_a_document_leaves_room_for_the_settings` | a document `{"settings":{"ui":{"theme":"dark"}},"packages":{…}}` with 12,000 packages that are objects | `ui.theme` is listed, counted from the member `settings`; `partly` |
| `a_wide_table_keeps_all_its_columns` (there already) | 10,000 columns | all listed, not `partly` |
| `nested_fields_that_come_late_get_their_places` (added) | 10,000 columns, then records with a nested field | the nested field is listed; 10,000 fields; `partly` |

## Task 3: what is left out is said

Files: `src/profile/fields.rs`, `src/profile.rs` (doc comments too).

| Test | Input | Result |
|---|---|---|
| `a_cut_list_says_so` | 1,001 names inside one field; 1,000 | `partly`; not |
| `thinned_numbers_say_so` | numbers beyond the budget of the profile; a few numbers | `estimated`; not |

## Decisions left to the package

**How the counts of zero, negative and large numbers survive the thinning.** Zero and negative numbers are counted for every number, in the field and not in the kept selection, so these two shares are always exact and the memory budget of the numbers is as before. The numbers above `p95` can only be counted once `p95` is known. While nothing was thrown away they are counted in the kept list, which is then all of them (numbers too long to be kept are remembered as values without their text, and counted too). After thinning, the share is the share of the kept numbers above `p95`, times the share of records that have a number in the field. A condition is made only if a kept number is above `p95`, so it is true for a sampled record.

**How the 99th percentile of the sizes is kept.** All sizes are kept and sorted at the end: a sample has at most 20,000 records, 160 KB.

## Further decisions

- "More than 50 different values" counts the different numbers of the field, not its texts or other values.
- Every condition is compiled before it is listed; one that does not compile is dropped.
- A field is inside an array when its path has a step "every item"; the items field itself (`tags[]`) is one of these.
- The share of `path == value` for a number counts every value that a condition takes to be equal to it.

## End

Full checks of "Global Constraints", the comparison with the profiles written down at the start, `cargo bench --bench index`, `git status --porcelain` empty, push.

## Follow-ups after the review

Branch `claude/p2-2c-cap`, from `main` after the merge. Each fix is test-first, in its own commit.

### A list that fits a message

At most 1,000 suggestions, the groups taking turns so that each keeps its first ones; none for a path of more than 200 characters; conditions and fields together stay below 1 MiB. `partly` is not set by this.

| Test (in `suggest.rs`) | Input | Result |
|---|---|---|
| `a_wide_file_gives_a_list_that_fits_a_message` | 10,000 columns × 9 rows of mixed types; names of 200, of 650, and of 320 quotes | at most 1,000, below 1 MiB as JSON; not `partly` |
| `a_path_of_more_than_200_characters_gets_none` | names of 200 and of 201 characters | some; none |
| `long_conditions_stay_below_the_bytes` | 1,000 conditions of 4,000 characters | below 1 MiB |
| `every_group_keeps_its_places` | candidates in all eight groups, far more than 1,000 | 1,000; the six large groups get an equal part; the same twice |

### Numbers of wide tables

"More than 50 different values" is counted while the records are read, up to 51 for each field, so thinning does not change it. The other way, "the list of values was given up", is not used: the list is also given up for texts and for the memory of the values, which a wide table reaches long before 50.

After thinning, no kept number may lie above the kept 95th percentile. The condition then takes the largest kept number below the largest of all as its bound, so the record with the largest one passes it, and its share is the estimate for the largest of a selection of `m`: the numbers divided by `m + 1`.

| Test (in `suggest.rs`) | Input | Result |
|---|---|---|
| `thinning_takes_no_field_out_of_the_numbers` | 100 rows × 10,000 columns, and 1,000 × 4,000 | every column has `> x`, `== 0` and `< 0` |
| `an_estimated_bound_is_below_the_largest_number` | numbers beyond the budget, all above 0 | every column has `> x`, with `x` below its largest number |

### The percentile of the sizes

| Test (in `suggest.rs`) | Input | Result |
|---|---|---|
| `large_records_are_those_above_the_99th_percentile` | 200 records of 200 different sizes | `$bytes > N`, `N` the second largest size, share 0.005 |

### After the second review

No share of `path > x` is guessed. When the numbers were thinned and none that was kept lies above the kept 95th percentile, `x` is the next kept number below it, and the share is that of the kept numbers above `x`. This replaces the rule with `m + 1` above. Dropping the condition instead, as the exact rule does, was not chosen: it would take the group from columns of wide tables again, and the counted share is a plain estimate from a selection.

| Test | Input | Result |
|---|---|---|
| `a_share_above_a_repeated_maximum_is_counted` | three tables with a repeated largest number | each share within a factor of 1.5 of what the condition finds |
| `an_estimated_share_is_near_what_the_condition_finds` (property, `fields.rs`) | columns with repeated largest numbers, thinned | each share within `5 * sqrt(s * (1 - s) / m) + 1 / m` of the true `s`, `m` the kept numbers |
| `a_field_is_measured_from_51_different_numbers_on` | 50 and 51 different numbers, each three times, 1 in three spellings | no conditions on numbers; some |
| `escapes_and_what_stands_beside_the_texts_count_in_the_bytes` | 1,000 conditions on a name of quotes and backslashes | below 1 MiB as JSON |

Numbers written with more than 4 KiB are not among the kept ones. They are counted exactly and added to the estimate for the others, so `s` above is the true share among the others.

| Test | Input | Result |
|---|---|---|
| `numbers_too_long_to_be_kept_are_counted_above_an_estimated_end` | 12,000 records × 80 columns, every second number of one column with 4,200 digits, positive and negative | its share within a factor of 1.2 of what the condition finds |

**For the page.** A suggestion of the group `numbers` whose text starts with `<field> > ` is an estimate when that field has `numbers.estimated`, also when the profile is `whole`; the page must show `≈` for it. Its `x` need not be the field's `p95`. The share can be off by a few hundredths when each column keeps thousands of numbers, and by several times when a table has so many columns that each keeps about ten.
