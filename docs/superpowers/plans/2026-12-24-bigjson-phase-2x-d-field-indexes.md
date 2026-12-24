# bigjson phase 2x, package d: task list

**Package:** "Package d: Field indexes on the disk" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`. Branch `claude/p2x-d-field-indexes`.

**Goal:** the indexes on fields of a container are built by a pass, lie in files that can be half written, damaged or old without doing harm, follow a file that grows, and answer a condition chunk by chunk.

All files are in `crates/bigjson-core/`. Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. A test of a rule that the code already keeps is tried once with the rule broken by hand.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Nothing in `web/` changes.

## Decisions

**Left to the package by the plan**

- **The exact bytes.** All numbers little-endian.
  - Head of a data file: `bigjsonx`, version (4), `CHUNK_BYTES` and `INDEX_STEP` (8 each), the random name (16), SHA-256 of the container path as in a record index (32), the number of names of the field (2; 0 for the records parts), each name as length (2) and bytes, the seal (32).
  - Head of a piece, 124 bytes: `bjx-part`, the chunk (8), start and end of its span (8 each), its reach (8, see below), its number of records (4), the number of the run (8), the size of the summary (4) and of the body (4), SHA-256 of the body (32), the seal (32) over all that and the summary. Summary and body follow.
  - List: `bigjsonl`, version (4), the size of the data file (8), when the index was complete (1, 8, 4), the number of pieces (8), for each piece the place in the file and the numbers of its head, the seal (32).
  - The three kinds of sealed content begin differently, so none can stand for another under the one seal of a data file.
- **Summaries do not lie in the list,** as planned.
- **Bodies that a thread keeps:** those of the chunk that it answers, and no others.

**Others**

- **The reach of a piece.** The plan asks `believes` for the end of the span. That is not enough: the last record of a chunk can go on behind it. When the saved state ends inside that record, or before its line end, and the growth behind is lost, the piece would be believed about a record that is another one now. So a piece also knows up to where it depends on the file: the end of its last record with its line end, or the end of its span if that is further on. `believes` is asked for that.
- **A final chunk,** told from the container alone: the file goes on behind its span, and its last record ends before the end that the file had before the chunk was read. The last chunk of a document ends with the file when no line end follows; it is known by its closing bracket. A chunk that a document tells of has fixed borders, also while the index still runs. The pass asks for it once, so it is kept then and not only when the index is complete.
- **A chunk that is not final** is answered as open-ended, so the pass asks for it again after growth, also when its span stays the same.
- **Pieces of this run that are not believed yet,** because the grown state is not saved, are not used and not counted, but a build does not write them a second time.
- **Two builds at a time.** Each takes the parts of a chunk that nobody works on, writes them, and only then waits for the others, holding nothing. So they cannot wait for each other, and a chunk is read twice only when the other build has failed.
- **The name of a field file** is the start of a hash of the field, so one field has one file.
- **The files of the records parts go with the last field.**
- **The room** counts data files and lists. It is taken before something is written. A list for which there is no room is not written: the old one, or the search from head to head, does. When a folder was cleared, its bytes leave the room as soon as `FieldIndexes` notices, at the latest when it is dropped.
- **Damage** is noticed when a part is read. The chunk then counts as not there, and the next build writes it again.
- **Another condition than that of the reader** is a fault when it reads other fields, instead of a wrong answer.
- **`build` without a saved identity** fails at once, as `stamp` would later.
- **An index that is given up** ends the whole build, also for the other fields: a pass has only one way to say something. What the others have stays, and the caller builds them again without that field.
- **`Room::freed`,** a public function beside those of the seam, allowed by the coordinator: package h gives back the room of files that no `FieldIndexes` has open.
- **`bytes` of an index** leaves out the records parts, which serve all fields. `IndexFolder::sizes` has them.

## Task 1: the bytes and the files

Files: `src/fields.rs`, new `src/fields/{format,part,room}.rs`, new `src/fields/{test_support,tests}.rs`.

The nine tests of the phase plan in `src/fields/tests.rs`, with its inputs and results: `pieces_come_back_in_any_order`, `a_torn_end_is_cut`, `a_piece_from_a_lost_growth_never_counts`, `a_piece_belongs_to_its_file`, `a_cleared_folder_gets_nothing_from_an_old_build`, `a_full_list_of_runs_starts_anew`, `one_changed_byte_costs_one_chunk`, `an_index_of_somebody_else_is_deleted`, `a_full_disk_ends_the_build`. They need builds and answers, so they pass with task 3. And:

| Test (added) | Input | Result |
|---|---|---|
| `the_bytes_on_the_disk_stay_the_same` | a data file, a piece and a list with fixed names and numbers | written-out hashes and lengths |
| `random_bytes_are_no_part` (proptest) | random bytes, sound ones with a change, cut or longer, as data file and as list | no panic, no memory above a small multiple of their size, only what was written comes back |
| `a_line_that_goes_on_in_a_lost_growth` | the saved state ends inside the last record of a chunk that is full, at its end, and between `\r` and `\n`; growth, lost, other growth | the piece is not used |
| `the_indexed_field` | `level`, `user.id`, `items[].price`, `a[0]`, `[]`, `.`, 64 and 65 names, 4,096 and 4,097 bytes | names at the start, or none |
| `links_are_not_followed` (Unix) | the folder of the container, a data file and a list as links | nothing outside is read or changed |
| `leftovers_are_deleted` | temporary files, a list without data, a note | only the note stays |
| `a_list_saves_the_search`, `a_damaged_list_is_not_used`, `a_list_names_only_what_is_there`, `a_list_that_leads_to_another_piece_is_not_believed` | a damaged head before the size in the list; each byte of a list changed; places outside of the file; places of two pieces exchanged under a sound seal | the others are found; the pieces are searched; refused; these two are not answered |
| `a_size_that_is_not_there_is_not_believed` | sizes and counts up to the largest number | refused before memory is taken |
| `a_piece_with_another_span_is_replaced`, `a_chunk_with_another_span_is_not_answered` | chunks of another size | written anew; not answered |
| `a_later_piece_that_does_not_count` | a later piece with an unknown number of a run | the earlier one counts |
| `a_head_with_another_number_is_not_believed` | a head that says 10 records, a body with 9 | not answered from it |
| `room_is_given_back`, `room_of_a_cleared_folder`, `sizes_are_short` | `Room::freed` from four threads, and more than is used; a folder cleared before and after its indexes were dropped | never below 0; given back once |
| `numbers_of_records_must_agree` | parts of one chunk with different numbers of records | the chunk is not answered from them, and the build mends it |

## Task 2: building

Files: `src/fields.rs`, new `src/fields/build.rs`, new `tests/usage_fields.rs`.

The eight tests of the phase plan. `an_index_as_large_as_the_file_is_given_up` and those with a gate need small chunks and stand in `src/fields/tests.rs`; the others in `tests/usage_fields.rs`. And:

| Test (added) | Input | Result |
|---|---|---|
| `two_builds_write_each_part_once` | two builds at once, on overlapping fields, four threads | each part of a chunk is once in its file |
| `a_chunk_that_somebody_works_on_is_not_read_twice`, `what_was_written_meanwhile_is_not_written_again` | three builds on one chunk at a gate, one of them stopped; one that comes late | each part once; `Cancelled` while it waits |
| `what_is_not_saved_yet_is_not_written_twice` | growth, three builds, then the state is saved | one piece for each chunk; counted after that only |
| `a_last_line_without_an_end_is_not_kept` | the last line begins some chunks before the end of the file | kept when it has its line end, and asked for again after growth |
| `a_document_that_is_still_read` | a build beside the index of a document | all chunks |
| `a_removed_index_does_not_come_back` | `remove` between two chunks, and just before a piece is written | no file |
| `a_build_needs_the_state_of_the_file`, `what_a_build_answers` | no identity, no field; the answer about a final and about the last chunk | errors; closed, open-ended |
| `a_cancelled_walk_writes_nothing` | the signal is set in the middle of a chunk | no piece |
| `a_file_that_grows_during_the_walk` | growth while the last chunk is read | it is asked again, and no piece holds half a line |
| `a_number_that_stops_counting` | the numbers of the runs go in the middle of a build | the next piece has a new number, and what is not believed is written anew |
| `broken_and_large_records_are_unknown` | broken, blank, not UTF-8, and one above 64 MiB | the answers of the pass |
| `the_time_of_completion` | built, opened again, grown | `built` stays, and moves |

## Task 3: answering

Files: `src/fields.rs`, new `src/fields/reader.rs`.

The six tests of the phase plan. And:

| Test (added) | Input | Result |
|---|---|---|
| `many_different_values` | 70,000 records in a chunk, each with another value, and with 300 | as the pass |
| `another_condition_is_a_fault` | the reader of `a == 1` with `b == 1` | `Error::Fault` |
| `an_answer_can_be_stopped` | the signal is set | `Cancelled` |

## Task 4: the property

`indexes_never_change_a_filter` in `src/fields/property_tests.rs`, as the phase plan says; `BIGJSON_FIELD_CASES` sets another number of cases. Added: `the_cases_are_hard_enough`, which counts that indexes answer, that summaries decide, and that each kind of change comes often. By hand, before the report: break each border one after the other and see a test fail; one run with 20,000 cases.

## Task 5: measure

`benches/fields.rs`, and its table in the report.

**Results.** 1 GiB of generated log lines (3,221,827, about 333 bytes each) in the memory of the system, on a cloud machine with 4 virtual cores (Intel Xeon, 2.1 GHz), Linux, release build. Each number is a median of 3; where there are two, the whole benchmark ran twice, and the machine was about a sixth slower the second time. "In passes" compares the build on 4 threads with a pass of `missing(<field>)`, which reads the field of each record.

| Building | 1 thread | 4 threads | In passes | Size | Of the file |
|---|---|---|---|---|---|
| `level` | 1.89 s | 0.58, 0.55 s | 1.24, 0.97 | 3 MB | 0.3% |
| `latency_ms` | 1.84 s | 0.73, 0.55 s | 1.61, 1.06 | 10 MB | 0.9% |
| `path` | 2.73 s | 0.65, 0.79 s | 1.13, 1.39 | 70 MB | 6.6% |
| `ts` | 2.46 s | 0.60, 0.68 s | 1.15, 1.17 | 94 MB | 8.8% |
| `user.id` | 2.71 s | 0.88, 0.70 s | 1.69, 1.41 | 98 MB | 9.1% |
| `trace_id` | 2.28 s | 0.63, 0.76 s | 1.05, 1.55 | 69 MB | 6.4% |
| all six at once | 5.47 s | 1.62, 1.54 s | 2.55, 2.06 | 344 MB | 32.0% |

| Filter, in ms | Pass, 4 threads | Index, 4 threads | Index, 1 thread |
|---|---|---|---|
| `level == "error"` | 109, 123 | 16.0, 17.2 | 45.3, 47.8 |
| `level != "info"` | 526, 683 | 17.5, 21.0 | 57.7, 62.3 |
| `level in ["warn","error"] and latency_ms > 1000` | 583, 710 | 34.4, 36.3 | 111.3, 133.9 |
| one day of `ts` | 661, 777 | 12.9, 13.5 | 38.2, 39.5 |
| five minutes of `ts` | 618, 652 | 8.2, 8.5 | 29.2, 30.3 |
| `latency_ms > 5000` | 525, 610 | 30.6, 38.1 | 105.5, 113.5 |
| `trace_id == "…"`, one record | 80, 89 | 7.3, 8.0 | 27.7, 29.4 |
| `user.id startswith "da28"` | 80, 87 | 108.8, 113.6 | 471.0, 425.3 |
| `path matches /orders.10\d\d$/` | 612, 676 | 258.7, 252.3 | 475.4, 481.8 |
| `level == "error" and msg contains "lock"` | 93, 109 | 85.4, 99.6 | 328.4, 351.4 |
| `level == "error" or msg contains "lock"` | 363, 358 | 329.4, 343.5 | 1,142.5, 1,212.6 |

| | |
|---|---|
| The records parts, once for all fields | 11 MB |
| Opening six indexes, without and with their lists | 20 ms, 0.4 ms |
| Writing the lists after a build, with everything on the disk | 275 ms |
| Highest memory, four fields built and a filter, 1 GiB and 4 GiB | 16 MB, 17 MB |

## Rules of the notes from wave 2, and the test that fails without each

| Rule | Test |
|---|---|
| The seal before `read` | `one_changed_byte_costs_one_chunk`, `a_piece_belongs_to_its_file`, `random_bytes_are_no_part` |
| The number of records before a summary is handed out | `numbers_of_records_must_agree` |
| One call for each record, unknown for broken and unread ones | `broken_and_large_records_are_unknown`, `an_index_on_a_list_or_an_object` |
| Nothing from a cancelled walk | `a_cancelled_walk_writes_nothing` |
| Validity and size as in the pass | `broken_and_large_records_are_unknown` |
| The last of doubled names, as written | `broken_and_large_records_are_unknown`, `an_index_on_a_list_or_an_object` |
| An exact first number | `pieces_come_back_in_any_order` and all others that ask for `$line` |
| The format version and the bytes | `the_bytes_on_the_disk_stay_the_same`, `an_index_of_somebody_else_is_deleted` |
| A plan with its condition | `another_condition_is_a_fault` |
| Threads with `STACK_BYTES` | documented at the module; a thread of `Passes::work` belongs to the caller |
| Names only | `the_indexed_field`, `a_build_needs_the_state_of_the_file` |
| Three sets of `div_ceil(64)` words, starts exact or none | `what_a_build_answers`; the pass itself refuses anything else |
| Unread records stay open | `broken_and_large_records_are_unknown` |
| The end of the file asked before the chunk is read | `a_file_that_grows_during_the_walk` |
| `stamp` asked for each piece | `a_number_that_stops_counting` |
| Nothing used before the grown state is saved | `what_is_not_saved_yet_is_not_written_twice` |
| Nothing written into a cleared folder | `a_cleared_folder_gets_nothing_from_an_old_build` |
| Summary and column of one chunk | `a_list_that_leads_to_another_piece_is_not_believed`, `a_chunk_with_another_span_is_not_answered` |

## After the review

**Decisions.** A summary has at most 4 MiB: a chunk has at most 2 million records, and 10 bits for each make 2.6 MB. A list has at most 64 MiB, which is enough for a million chunks; a larger one is neither written nor read, and the pieces are searched. Both sizes are read before a seal can be checked. Whether a file was read as lines or as a document cannot be told from a `Container`, so `FieldIndexes::open` says that the caller clears the folder first.

| Test (all added) | Input | Result |
|---|---|---|
| `damaged_sizes_are_not_read` | a summary said to have 1 GiB in a sparse data file of 3 GiB; a sparse list of 2 GiB beside one of 8 GiB | fewer than 64 KiB are asked for; the sound pieces are found |
| `a_summary_has_a_largest_size` | 4 MiB and a byte more | read back; refused |
| `leftovers_are_deleted` | also the room | that of what lies on the disk |
| `what_an_answer_says_about_the_end` | a document that is one value, a list, lines | open-ended; closed twice |
| `half_a_million_values` | 499,999 different values in one chunk | as the pass |
| `indexes_never_change_a_filter` | also several damaged bytes, two files exchanged, older copies put back | equal |
| `what_panics_at_its_end_ends_no_thread` (`src/pass/tests.rs`, of package b, allowed) | the thread waits until the hold is dropped | no failure in 12,000 runs under load, where it was 20 before |
