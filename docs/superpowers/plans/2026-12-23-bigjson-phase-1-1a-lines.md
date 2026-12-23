# bigjson phase 1, package 1a: Bytes and lines: task list

Branch `claude/p1-1a-lines`. The section "Package 1a: Bytes and lines" of [the phase 1 plan](2026-12-23-bigjson-phase-1-viewer.md) is the source; this list adds the order, the files and the decisions. Every task goes: write the tests, see them fail, write the code, see them pass, run fmt, clippy and the tests of the workspace, commit.

Short names: `core` is `crates/bigjson-core`. "Small chunks" are chunks of 64 bytes.

## Task 1: Files and identities

Files: `core/src/source.rs`, `core/tests/usage_source.rs`.

- [x] Switch on `open_read_and_compare` and `refuse_what_cannot_be_read`.
- [x] Unit tests in `source.rs`:

| Test | Input | Result |
|---|---|---|
| `both_hashes_cover_a_short_file` | a file of 10 bytes | `head == tail`, the SHA-256 of the 10 bytes |
| `the_tail_is_the_last_64_kib` | 64 KiB of `a`, 64 KiB of `b` | `head` is the hash of the `a` part, `tail` of the `b` part |
| `a_read_past_the_end_is_short` | buffer of 10 at size − 3, and at the size | 3 bytes; 0 bytes |
| `appended_bytes_are_grown` | JSONL `{}\n`, `{}\n` appended | `Grown`, size 6 |
| `an_appended_document_has_changed` | the same as `FileKind::Json` | `Changed` |
| `an_empty_file_with_new_content_has_grown` | empty, then `1\n` | `Grown` |
| `a_new_start_that_is_refused_has_changed` | `1`, then `1` and three zero bytes | `Changed` |
| `only_the_time_changed` | modification time one hour back | `Changed` |
| `a_shorter_file_has_changed` | 6 bytes, cut to 3 | `Changed`; `is_intact` is `false` |
| `a_replaced_file_leaves_the_handle_intact` | another file renamed over the path | `Changed`; `is_intact` is `true`, the old bytes are read |
| `each_bad_start_has_its_name` | every row of the table at `first_record_offset`, and `EF BB BF 31` | the `found` text; 3 |
| `bytes_that_are_gone_are_changed` (added) | a read in a file that was cut after it was opened | `Error::Changed` |
| `a_folder_at_the_path_has_changed` (added) | the file is replaced by a folder | `Changed` |
| `a_new_byte_order_mark_has_changed` (added) | empty, then a byte-order mark and `1` | `Changed` |

- [x] Commit: `feat: read files and compare their identities`

## Task 2: Neighbours of a line without an index

Files: `core/src/jsonl.rs`, `core/src/jsonl/reader.rs`, `core/src/jsonl/test_sources.rs` (sources for tests), `core/tests/usage_jsonl.rs`.

- [x] Switch on `find_records_before_the_index_exists` and `an_empty_file_has_no_records`. The second one also calls `index`, so it passes at the end of task 3 and is switched on there.
- [x] Unit tests in `jsonl.rs`, with the bytes `a\r\n\nbb\nccc`:

| Test | Question | Result |
|---|---|---|
| `text_ends_before_the_line_end` | `Record(0)`, inclusive, 1 | `text_end` is 1 |
| `a_blank_line_is_a_record` | `Record(3)`, inclusive, 1 | start 3, empty text |
| `a_last_line_without_a_line_end_counts` | `Offset(5)`, forward | start 7, text 7 to 10, `End::End` |
| `an_offset_past_the_last_start_gives_the_last_line` | `Offset(9)` | start 7 |
| `an_offset_inside_a_line_is_no_record` | `Record(5)` | `Error::BadId` |
| `backward_is_in_file_order` | `Record(7)`, backward, not inclusive, 2 | starts 3 and 4, `End::More` |
| `a_long_line_ends_the_answer` | three lines of 3 MiB, 10 asked | 2 records, `End::More` |
| `cancel_stops_the_search_for_a_line_end` | 1 GiB without a newline, `cancel` set after 8 reads | `Error::Cancelled` after at most 8 more reads |
| `a_lone_carriage_return_at_the_end_is_text` (added) | `a\r` without `\n` | the text is 0 to 2 |
| `a_question_for_no_records` (added) | `count` 0 | no records, `End::More` |

- [x] Commit: `feat: find lines without an index`

## Task 3: The index

Files: `core/src/jsonl.rs`, `core/src/jsonl/index.rs`, `core/src/jsonl/index_tests.rs`, `core/src/jsonl/property_tests.rs`, `core/src/jsonl/test_sources.rs`, `core/tests/usage_jsonl.rs`.

- [x] Switch on `index_and_go_to_a_number` and `an_empty_file_has_no_records`.
- [x] Tests:

| Test | Input | Result |
|---|---|---|
| `every_lookup_equals_a_plain_split` (256 cases, small chunks, reads of 1 to 100 bytes) | up to 400 lines of 0 to 200 bytes, `\n` or `\r\n`, with and without a last line end and a byte-order mark | start, text and number by `Record`, `Offset` and `Number` equal those of a plain split |
| `the_order_of_chunks_does_not_matter` | the same, with a random `focus` | the same; `progress().records` is the number of lines |
| `numbers_before_the_index_are_estimates` | 1,000 lines of 10 bytes, two of ten chunks indexed | `Estimate` within 10%; up by one in one answer |
| `questions_are_answered_while_the_index_runs` | the index is blocked after one chunk; another thread asks `Extent::at(1.0)` | the last line, while `done` is `false` |
| `the_focus_goes_first` | ten chunks, `focus` in chunk 8, one thread | chunk 8 is read before chunk 1 |
| `cancel_keeps_what_is_there` | cancelled after three chunks, `index` again | only the other chunks are read |
| `two_callers_both_return` | two threads call `index` | both `Ok`, each chunk read once |
| `a_failed_read_is_reported_and_tried_again` (added) | one read fails, `index` again | `Error::Read`, then `Ok` with all lines |
| `a_line_longer_than_many_chunks_is_not_read_again` (added) | one long line over 100 indexed chunks | its end is found with reads in at most a few chunks |

- [x] Commit: `feat: index the lines of a file in parallel`

## Task 4: Growing

Files: `core/src/jsonl.rs`, `core/src/jsonl/index.rs`, `core/src/jsonl/index_tests.rs`, `core/src/jsonl/property_tests.rs`, `core/tests/usage_jsonl.rs`.

- [x] Switch on `go_on_when_the_file_grows`.
- [x] Tests:

| Test | Input | Result |
|---|---|---|
| `the_last_line_goes_on` | `1\n2`, grown to `1\n23\n4\n` | line 2 keeps its start, its text is `23`; 3 records |
| `new_lines_are_counted` | 100 lines indexed, 50 appended, `index` again | `records` goes from 100 to 150 |
| `a_running_index_goes_into_the_new_part` | `grow` while the index is blocked | `index` returns with all lines counted |
| `an_old_window_reads_the_old_source` | `bytes()` taken before `grow` | its size is the old one |
| `growing_equals_a_fresh_index` (added property) | the bytes cut at a random place, indexed, then grown | every lookup equals a plain split |

- [x] Commit: `feat: go on when a file of lines grows`

## Task 5: The cache

Files: `core/src/jsonl.rs`, `core/src/jsonl/cache.rs`, `core/src/jsonl/cache_tests.rs`.

- [x] Tests, with a smallest cached size of 1 KiB:

| Test | Input | Result |
|---|---|---|
| `a_saved_index_is_used` | index, drop, `Lines::new` with the same entry | `done` at once, nothing was read |
| `another_identity_is_not_used` | the same path, another `modified` | `done` is `false` |
| `a_damaged_file_is_deleted` | every byte changed in turn, and the file cut at 20 places | no wrong lookup, no panic; the damaged file is gone, a new index is built |
| `the_oldest_go_first` | a cap for three indexes, four saved | the one used longest ago is gone |
| `foreign_files_stay` | `note.txt` in the folder | it is still there |
| `an_unusable_folder_is_no_error` | the folder's path is a file | `index` returns `Ok` |
| `a_small_file_is_not_saved` (added) | 1 byte below the smallest cached size | the folder stays empty |
| `a_file_of_another_version_is_deleted` (added) | another version number, with the right checksum | `done` is `false`, the file is gone |
| `an_index_larger_than_the_cache_is_not_saved` (added) | a cap of 100 bytes | no file |
| `temporary_files_of_a_crash_are_deleted` (added) | two temporary files, one of them 61 minutes old | the old one is gone, the other one stays |
| `a_grown_file_is_saved_with_its_new_identity` (added) | index, grow, index, open again with the new identity | `done` at once |

- [x] Commit: `feat: keep the index of a large file between runs`

## Task 6: The benchmark

Files: `core/benches/index.rs`, `core/Cargo.toml`, `Cargo.toml`, `Cargo.lock`.

- [x] `index_lines` with criterion 0.8.2: 256 MiB of 300-byte lines in the system's folder for temporary files, on a rayon pool of all cores but one, throughput in bytes.
- [x] Commit: `test: add a benchmark for the index`

## Task 7: Fixes from the review

Files: `core/src/jsonl.rs`, `core/src/jsonl/search.rs`, `core/src/jsonl/index.rs`, `core/src/jsonl/cache.rs`, `core/src/jsonl/index_tests.rs`, `core/src/jsonl/cache_tests.rs`.

- [x] Tests:

| Test | Input | Result |
|---|---|---|
| `a_number_in_a_file_that_was_changed_in_place_is_answered` | 100 indexed lines, overwritten without a newline, `Number(50)` on another thread | `Error::Changed` within 20 seconds, `progress` answers |
| `the_last_line_is_found_while_the_file_grows` | one thread calls `grow` and `index` 3,199 times, four ask for the last line by number | no error, no panic, right starts and numbers, no end before its start |
| `a_file_that_is_too_large_for_the_source_is_not_read` | a cache file with a right checksum, larger than any index of the file | it is deleted because of its length |
| `the_largest_index_is_not_too_large` | a file of newlines only, four chunk sizes | the saved index is used |
| `a_forged_start_of_the_first_line_is_noticed_at_once` | another start in the first chunk, right checksum, with and without a byte-order mark | `done` is `false`, the file is gone |
| `a_forged_start_is_noticed_when_it_is_used` | every wrong start in the second chunk at which no line starts | `Number` is pending, `Record` has no number; `done` is `false`, the file is gone, a new index is right |
| `a_forged_index_is_thrown_away_while_the_new_part_is_read` | the same, while `index` reads the new part of a grown file | the running `index` builds all of it anew |

- [x] One commit for each of the four points, with the prefix `fix:`.

## Decisions left to the package

- **Format of a cache file.** One binary file, all numbers little-endian: 8 bytes that name the format, a version number, the chunk size, the index step, the offset of the first record, the SHA-256 of the path, the identity; then for each chunk its number of line starts and the offset of every 64th of them, counted from the start of the chunk, in 4 bytes each; at the end the SHA-256 of everything before. A file with a wrong checksum, length, format or version is deleted. A sound file of another identity is not used, and the next complete index overwrites it. A file that is larger than any index of the indexed file can be is deleted without reading it. A wrong start of the first line is noticed when the file is read; any other start at which no line starts, when it is used. The index is then thrown away, `progress` is no longer done, and the caller calls `index` again. A forged number of lines with a right checksum is still believed: it gives wrong numbers and merged lines. That needs someone who can write to the user's cache folder.
- **Name of a cache file.** The SHA-256 of the canonical path in hexadecimal, then `.index`. So a file has one entry, and the cache only ever deletes names of this form.
- **"Used longest ago".** The modification time of the cache file. It is set when the index is saved and each time it is taken over. An index that is larger than the whole cache is not saved.
- **A long line over several chunks.** A record is counted in the chunk in which it starts; the other chunks that it covers count nothing. A chunk that covers the offsets `a` to `b` looks for newlines from `a − 1` to `b − 2`, so it finds exactly the lines that start in it and needs nothing from its neighbours. When a lookup meets a run of indexed chunks without a line start, it skips them without reading.
- **Size of one read.** 256 KiB, for the index and for lookups. The cancel signal is asked before each read.
- **Two processes that save an index of the same file.** Each writes a temporary file under a name of its own, with its process id in it, and renames it over the entry. The last one wins, and a reader sees a whole file or none. Temporary files that a crash left behind are deleted when they are an hour old.
- **Estimates next to exact numbers.** When the first records of an answer have exact numbers and the index has not reached the later ones, the later ones are estimates that count on from the exact ones.
