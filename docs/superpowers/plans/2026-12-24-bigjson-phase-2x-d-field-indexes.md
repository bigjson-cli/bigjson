# bigjson phase 2x, package d: task list

**Package:** "Package d: Field indexes on the disk" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`. Branch `claude/p2x-d-field-indexes`.

**Goal:** the indexes on fields of a container are built by a pass, lie in files that can be half written, damaged or old without doing harm, follow a file that grows, and answer a condition chunk by chunk.

All files are in `crates/bigjson-core/`. Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. A test of a rule that the code already keeps is tried once with the rule broken by hand.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Nothing in `web/` changes.

## Decisions

**Left to the package by the plan**

- **The exact bytes.** All numbers little-endian.
  - Head of a data file: `bigjsonx`, version (4), `CHUNK_BYTES` and `INDEX_STEP` (8 each), the random name (16), SHA-256 of the container path as in a record index (32), the number of names of the field (2; 0 for the records parts), each name as length (2) and bytes, the seal (32).
  - Head of a piece, 156 bytes: `bjx-part`, the chunk (8), start and end of its span (8 each), its reach (8, see below), its number of records (4), the number of the run (8), the size of the summary (4) and of the body (4), SHA-256 of the body (32), padding of none, the seal (32) over all that and the summary. Summary and body follow.
  - List: `bigjsonl`, version (4), the size of the data file (8), when the index was complete (1, 8, 4), the number of pieces (8), for each piece the place in the file and the numbers of its head, the seal (32).
  - The three kinds of sealed content begin differently, so none can stand for another under the one seal of a data file.
- **Summaries do not lie in the list,** as planned.
- **Bodies that a thread keeps:** those of the chunk that it answers, and no others.

**Others**

- **The reach of a piece.** The plan asks `believes` for the end of the span. That is not enough: the last record of a chunk can go on behind it. When the saved state ends inside that record, or before its line end, and the growth behind is lost, the piece would be believed about a record that is another one now. So a piece also knows up to where it depends on the file: the end of its last record with its line end, or the end of its span if that is further on. `believes` is asked for that.
- **A final chunk,** told from the container alone: the file goes on behind its span, and its last record ends, with its line end, inside the file as it was before the chunk was read. The last chunk of a document ends with the file when no line end follows; it is known by its closing bracket. A chunk that a document tells of has fixed borders, also while the index still runs. The pass asks for it once, so it is kept then and not only when the index is complete.
- **A chunk that is not final** is answered as open-ended, so the pass asks for it again after growth, also when its span stays the same.
- **Pieces of this run that are not believed yet,** because the grown state is not saved, are not used and not counted, but a build does not write them a second time.
- **Two builds at a time.** Each takes the parts of a chunk that nobody works on, writes them, and only then waits for the others, holding nothing. So they cannot wait for each other, and a chunk is read twice only when the other build has failed.
- **The name of a field file** is the start of a hash of the field, so one field has one file.
- **The files of the records parts go with the last field.**
- **The room** counts data files and lists. It is taken before something is written. A list for which there is no room is not written: the old one, or the search from head to head, does. When a folder was cleared, its bytes leave the room as soon as `FieldIndexes` notices, at the latest when it is dropped.
- **Damage** is noticed when a part is read. The chunk then counts as not there, and the next build writes it again.
- **Another condition than that of the reader** is a fault when it reads other fields, instead of a wrong answer.
- **`build` without a saved identity** fails at once, as `stamp` would later.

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
| `numbers_of_records_must_agree` | parts of one chunk with different numbers of records | the chunk is not answered from them, and the build mends it |

## Task 2: building

Files: `src/fields.rs`, new `src/fields/build.rs`, new `tests/usage_fields.rs`.

The eight tests of the phase plan. `an_index_as_large_as_the_file_is_given_up` and those with a gate need small chunks and stand in `src/fields/tests.rs`; the others in `tests/usage_fields.rs`. And:

| Test (added) | Input | Result |
|---|---|---|
| `two_builds_write_each_part_once` | two builds at once, on overlapping fields, four threads | each part of a chunk is once in its file |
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
