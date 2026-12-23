# Package 1c: Formats and field profile — Task list

The section "Package 1c" of [the phase 1 plan](2026-12-23-bigjson-phase-1-viewer.md) says what to build. This file says in which order and how. Every test named there keeps its name; tests marked "added" are not in the plan.

## Files

| File | Holds |
|---|---|
| `crates/bigjson-core/src/formats.rs` | `Format::matches`, `day_exists`, their unit tests |
| `crates/bigjson-core/src/profile.rs` | The public types, `profile`, the unit tests of task 3 |
| `crates/bigjson-core/src/profile/sample.rs` | Which records are read |
| `crates/bigjson-core/src/profile/fields.rs` | The tree of fields and what is counted in it |
| `crates/bigjson-core/src/profile/number.rs` | Numbers as written: whole or not, equal, in order |
| `crates/bigjson-core/src/profile/members.rs` | The members of an object container |
| `crates/bigjson-core/tests/profile_sample.rs` | The tests of task 2 |

## Tasks

Each task: switch on or write the tests, see them fail, write the code, see them pass, run the checks, commit.

### Task 1: formats

- [x] Switch on `test_a_text` and `test_a_day` (`tests/usage_formats.rs`).
- [x] Unit tests in `formats.rs`:

| Test | Input | Result |
|---|---|---|
| `only_ascii_digits_count` | `١٢٣` for `int` and `numeric` | `false` |
| `a_date_must_exist` | `2028-02-29`, `2026-02-29`, `2026-02-30` | `true`, `false`, `false` |
| `a_zone_has_limits` | `2026-12-15T08:30:00+23:59`, `…+24:00`, `…08:30:60Z` | `true`, `false`, `true` |
| `an_address_has_no_leading_zeros` | `0.0.0.0`, `01.2.3.4`, `1.2.3.4.`, `256.1.1.1` | `true`, then three times `false` |
| `space_is_that_of_javascript` | `a\u{FEFF}@example.com`, `a\u{0085}@example.com` | `false`, `true` |

### Task 2: the sample

- [x] `tests/profile_sample.rs`:

| Test | Input | Result |
|---|---|---|
| `a_small_container_is_read_whole` | 20,000 records below 64 MiB | `sampled` 20,000, `whole` `true` |
| `one_record_more_is_sampled` | 20,001 records of 100 bytes | `sampled` at most 20,000, `whole` `false` |
| `a_large_file_needs_no_index` | lines above 64 MiB, `index` never called | `Ok`, `provisional` `false`, `progress().bytes` is 0 |
| `a_document_that_is_not_indexed_is_provisional` | a document above 64 MiB whose index is blocked by its `ReadAt` | `provisional` `true`, only records from the start |
| `places_do_not_overlap` | 1,000 records of 100 KiB | no record is counted twice; no place has more than 1 MiB |
| `the_sample_can_be_cancelled` | `cancel` is set before the call | `Error::Cancelled` |

- [x] Added: `a_place_ends_after_a_mebibyte` (places wider than 1 MiB: no record 1 MiB or more after the first of its place), `a_long_line_is_looked_for_once` (a few very long lines: the file is not read again for each place), `a_broken_document_is_not_provisional` (a large document with a syntax error, indexed: `provisional` is `false`).

### Task 3: fields, values, members

- [x] Switch on `profile_a_list` and `profile_an_object` (`tests/usage_profile.rs`).
- [x] Unit tests in `profile.rs`, each with one JSONL text:

| Test | Input | Result |
|---|---|---|
| `broken_records_count_only_in_sampled` | 3 good lines and 1 broken one | `sampled` 4, `presence` of a common field 1 |
| `shares_inside_an_array_are_of_the_objects` | `{"items":[{"a":1},{"b":1}]}` | `items[].a` has `presence` 0.5; `items[]` is not listed |
| `whole_and_fraction_numbers_are_one_type` | `1` and `1.5`; `1` and `1.0` | one type `Number` with share 1; `Integer` |
| `numbers_keep_their_text` | `9007199254740993` and `1.0` | `maximum` is `9007199254740993`, `minimum` is `1.0` |
| `too_many_values_list_none` | 51 different texts; 50 different texts | `values` is empty; it has 12 entries |
| `a_format_needs_nine_of_ten` | 9 emails and 1 other text; 8 and 2 | `Some((Email, 0.9))`; `None` |
| `a_thousand_members_are_listed` | an object with 1,000 members, and one with 1,001 | `Some` with 1,000 entries; `None` |

- [x] Added: the last of two equal names counts; a hostile record (very many names, very deep nesting, very long names) gives a bounded profile; the items of an array of values have a share that can be above 1; a member that is larger than a tested record still has its number of children; a very long member name is cut as in the row of its record; a field with very many numbers keeps its smallest and largest.

## Fixes after the review

Each with a test that failed first, and its own commit.

- [x] A random selection of numbers instead of every second one: `numbers_that_alternate_keep_both_their_parts`.
- [x] A limit for the fields inside one field, and the limits in the docs: `a_map_keyed_by_id_leaves_room_for_other_fields`.
- [x] One walk over each record, which can be cancelled: `a_deep_record_is_walked_once`, `a_cancel_inside_a_large_record_stops`.
- [x] A share inside an array is of the objects directly around the field: `a_share_inside_an_array_is_of_the_objects_directly_around`, `a_share_outside_arrays_is_of_the_records`.
- [x] Memory counted as it is held, and given back: `the_numbers_stay_within_their_budget`, `a_field_that_lists_no_values_gives_its_budget_back`.

## Fixes after the second review

- [x] The record has no limit of its own for names, and a new field takes the place of a deeper one when all are taken: `a_large_map_does_not_hide_the_field_behind_it`, `a_map_of_objects_keyed_by_id_does_not_hide_a_later_field`, `a_wide_table_keeps_all_its_columns`.
- [x] The numbers of the largest fields are thinned first: `a_small_field_stays_exact_beside_a_huge_one`.
- [x] The check of a record can be cancelled: `a_cancel_while_a_large_record_is_checked_stops`.

## Decisions left to the package

**The data structure that keeps the first-seen order.** A tree of field nodes in one vector. Each node holds the list of its children in the order in which they were made, and one hash map finds a child by its parent and name. The fields are written out by walking the tree without recursion.

**How much memory a field with many different values may use before it lists none.** A field keeps at most 50 different values, each of at most 4 KiB of text, so one field takes at most about 200 KiB. All fields together share about 32 MiB, counted as what the lists, the maps and the texts hold, and a field that lists none gives its share back; when that is used up, a field that needs more lists no values. Only a hostile file reaches this.

**Further limits, so that no file makes the profile allocate without bound.** At most 10,000 fields are listed. When there are more, a field takes the place of a deeper one, and no field as deep as a dropped one is added after that. At most 1,000 fields with a name directly inside one field are listed, so that an object keyed by ids does not use up all of them; the record itself has no such limit. Paths deeper than 64 steps, or whose names take more than 4 KiB together, are not listed. The numbers kept for the statistics take about 32 MiB; beyond that the fields that hold the most keep a pseudo-random selection, the same for the same file, and smallest and largest stay exact. All of these limits are in the doc comments of the public types. A number written with more than 4 KiB counts for the type only. A member name of an object container above 4 KiB is cut as in the row of its record.

**Which objects a share inside an array is of.** The objects directly around the field, as in the approved preview. So `items[].meta.name` is a share of the `meta` objects. Outside arrays a share is of the records.

**When a sample is `whole` beyond the small container.** Also when the index is complete and every record that it found was read.
