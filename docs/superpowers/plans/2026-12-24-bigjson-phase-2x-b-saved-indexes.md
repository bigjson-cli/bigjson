# bigjson phase 2x, package b: task list

**Package:** "Package b: Saved record indexes, and whole chunks in the pass" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`. Branch `claude/p2x-b-saved-indexes`.

**Goal:** the record index of a file or of a container in a document is kept in a folder of a session, is trusted only when this user wrote it and it fits, and goes on after the file has grown. A pass lets its test do a whole chunk.

All files are in `crates/bigjson-core/`. Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. A test of a rule that the code already keeps is tried once with the rule broken by hand.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Nothing in `web/` changes.

## Decisions

**Left to the package by the plan**

- **The bytes of the index of a document.** All numbers little-endian: the format `bigjsond` and a version; `INDEX_STEP`; SHA-256 of the container path; the identity of the file, written as in the cache; whether it is a list or an object; the span and the number of records; how many marks of each of the three kinds follow; the starts of the records 64, 128 and so on; the other kept records as index and start; the large ones as number, start, name, start and end of the text. The seal comes last. The chunks are not saved: they follow from the marks.
- **How `FirstBytes` and `Lines::grow` share the handle.** By the `Arc`. `FirstBytes` holds a clone of the source and only limits it; `grow` then gets the source itself. So the file is opened once.
- **The 16 of the open records is 64.** Up to there reading one by one is faster than a walk, by up to ten times for short items of a list. Only large items of a list lose, about 0.6 ms for a chunk. The table is in task 5.

**Others**

- **One `IndexFolder` at a time.** Clones share what they know. Two folders made apart for one path do not, so the program makes one for each file and clones it. Nothing gets wrong by a second one, but numbers of runs can be lost, and then pieces are built again.
- **A cleared folder** answers as an empty one: `identity` gives `None`, `believes` gives `false`, and a write gives `Ok` without writing. `clear` on it clears the folder that came after it.
- **When `clear` fails,** the old folder is given up all the same, because its indexes are partly gone. The next `clear` tries again. The record indexes go first, because each counts by itself, then the file `identity`, and then the field indexes, which count for nothing without it.
- **Temporary files** have the name of the file and `.tmp`. One bigjson has a session open, and only one thread at a time replaces a file in a folder, so a crash leaves at most one for each file, and the next write takes its place. When a folder has that name, a random number stands before `.tmp`. It is always made new: a link with this name is never followed.
- **Links.** Nothing is read or written when the folder, or the folder around it, is a link.
- **Folders.** The folder and the one around it are made when they are missing, and no other. So a late write cannot bring back a session that was deleted.
- **When a growing file is saved.** The first complete index at once; after growth at most once in `SESSION_INDEX_SAVE_INTERVAL` since the last save by the same `Lines`. What waits then is written with the next growth after that time, or by `keep_in` with the same place, which always writes: that is what the program calls before it closes a file.
- **`record_index` tells when an index was saved,** so using one does not touch its time, unlike in the cache.
- **Containers that a pass finds on its way** (above `NESTED_INDEX_ABOVE_BYTES`) are saved at once when their path can be told. Otherwise the root would be there the next time and they would not.
- **`Containers` never writes the identity:** by the seam, `Lines` and the server do. The identity is in each index of a document, so none of another state is used.
- **Names.** No names lead to the file itself, when it is an object. `names_of` gives `None` for a name that is not UTF-8 or longer than `ONE_LINE_MAX_BYTES`, because such a name cannot be found again or does not belong in a state.
- **`Answered`** has exactly one bit for each record in all three sets, so `records.div_ceil(64)` words in each, also when none is set. Anything else is a fault. Starts are one for each record, or none when nothing matches.
- **Numbers of runs belong to one file.** `Lines` knows from which state its file has grown. When it saves into a folder that holds another state, all numbers there go, so no old field index is believed. `set_identity` itself keeps them, as the seam says: the caller must have an empty folder.
- **A start that is given** for an open record is compared with the record that is read. When `pick` finds no record, the chunk is walked, which tells a changed file from a wrong answer.
- **`from_index`** counts a chunk also when the test left records of it open.

## Task 1: the folder

Files: `src/saved.rs`, `src/source.rs`, `tests/usage_saved.rs`.

| Test (`tests/usage_saved.rs`) | Input | Result |
|---|---|---|
| `an_identity_comes_back` | sizes and times before and after 1970, with nanoseconds | equal, also through a new `IndexFolder` |
| `a_run_vouches_only_for_itself` | run 1: `set_identity(100)`, `stamp`, end. Run 2, a new `IndexFolder`: `stamp`, `set_identity(200)`. Run 3 | the number of run 1 is believed up to 100 and not up to 101, before and after run 2; that of run 2 up to 200; an unknown one never |
| `a_stamp_is_on_the_disk_first` | `stamp`, then a new `IndexFolder` at once; `stamp` without an identity; twice in one run | believed; an error; the same number |
| `a_full_list_of_runs_starts_anew` (added) | 1,025 runs with one number each | the first 1,024 are believed until the last one; then only that |
| `a_cleared_folder_is_a_new_one` | `clear`, then `set_identity`, `stamp` through an old clone and through the new one (a save is added in task 2) | only the new one writes |
| `clearing_waits_for_writers` | two threads in `while_current` at a gate; `clear` on a third; a later call through an old clone | both run at once; `clear` returns after them; `None`, and the closure was not called |
| `an_identity_of_somebody_else_is_none` | another secret; the seal of another file and of another session; every byte changed; cut at every length; a folder in its place; a link in its place | `None`, and nothing is deleted |
| `clearing_leaves_what_is_not_ours` | the folder with an index, field indexes and files `notes.txt` | only `notes.txt` stays |
| `a_link_is_never_written_through` (added, Unix) | the folder, the folder around it, and the temporary file as links | an error for the first two; what they lead to is as before, each time |
| `a_deleted_session_does_not_come_back` (added) | the folder two levels up is gone, then `set_identity` | an error, and nothing is there |
| `only_the_user_can_read_it` (added, Unix) | `set_identity` | bits `700` and `600` |

In `src/saved.rs`: `a_container_is_named_as_in_the_protocol` (added) | paths with names that need escapes | the hash of the JSON text that `serde_json` writes.

In `src/source.rs`: `the_first_bytes_are_the_file_before_it_grew` (added) | 10 bytes, the first 6; reads inside, across and behind the end; a source that has fewer bytes than were asked for | as a source of 6 bytes; `Changed`.

Commit: `feat: keep the state of a file and the numbers of runs in a session`

## Task 2: lines in a session

Files: `src/jsonl.rs`, `src/jsonl/{cache,cache_tests}.rs`, `src/saved.rs`, `tests/usage_saved.rs`.

| Test (`src/jsonl/cache_tests.rs`) | Input | Result |
|---|---|---|
| `a_session_keeps_small_files` | files of 1 MiB − 1 byte and of 1 MiB | not saved; saved, and `progress` is done at once the next time |
| `a_session_index_needs_the_seal` | one saved with another secret; one of the cache put into the folder | built again |
| `another_state_of_the_file_is_not_used` (added) | an index saved for another modification time | built again |
| `an_index_goes_on_after_growth` | save; append lines, once after a final newline and once after half a line; open with `FirstBytes` and the old identity, then `grow` | the records of a naive split; a `ReadAt` that counts sees no read of the old part, except its last line |
| `an_open_file_is_kept_from_now_on` | `keep_in` for a complete index, for one that is still built (a gate), and from one session folder into another | on the disk when it returns; on the disk when the index is done; in both folders, and only the new one is written later |
| `a_growing_file_is_saved_once_a_minute` | ten growths, with a clock of the test | one save, and one more after the clock went on by a minute; `keep_in` saves at once |
| `nothing_else_in_a_session_is_removed` (added) | old indexes of other containers and a note in the folder | all are there after a save |
| `the_cache_is_as_before` | all tests of phase 1 with `Kept::Cache` | unchanged. They run under their own names; this one compares the bytes of a cache file with fixed ones |

| Test (`tests/usage_saved.rs`) | Input | Result |
|---|---|---|
| `saving_grown_lines_tells_the_state` | `Kept::Session`, `grow`, index done | `identity()` is the new one; before that the old one |
| `a_cleared_folder_is_a_new_one` | also a save through an old clone and through the new one | only the new one writes |

Commit: `feat: keep the index of lines in a session`

## Task 3: containers of a document

Files: `src/doc.rs`, new `src/doc/{names,saved}.rs`, `src/doc/{locate,marks,pass,value}.rs`, `tests/{usage_saved,doc_property}.rs`.

| Test | Input | Result |
|---|---|---|
| `a_document_opens_with_its_index` (`tests/usage_saved.rs`) | `{"orders":[…]}` with 5 MiB; index root and `orders`; open again | both done at once; the same records, numbers and the same chunks |
| `a_record_index_tells_its_size_and_time` (`tests/usage_saved.rs`) | saved for the file and for `orders` | each its own; `None` for a third |
| `open_containers_are_kept_from_now_on` (added, `tests/usage_saved.rs`) | `keep_in` with a complete root, a complete `orders` and one that is not indexed yet | the first two on the disk when it returns, the third when its index is done |
| `a_document_that_breaks_is_not_saved` (`tests/usage_saved.rs`) | a syntax error at its end | no file |
| `a_large_list_is_saved_on_the_way` (added, `tests/doc_property.rs`) | `{"v":1,"list":[…],"last":[7]}` with a list above 64 MiB; only the root is indexed | the list is done at once the next time, and nothing is read for it |
| `a_list_is_found_by_its_names` (`tests/usage_saved.rs`) | `{"meta":{},"data":{"orders":[…]}}`; the names `data`, `orders`; a changed file with a longer `meta`; a name that is gone; a list as the root; a name that occurs twice | the path, before and after the change; `ContainerGone` twice; the last one, as a path says. `names_of` gives the names back, and `None` for `data`, `orders`, 3 |
| `saved_equals_new` (`tests/doc_property.rs`) | random documents, filled up to more than 1 MiB | every answer of `Container` is equal |
| `saved_equals_new_in_small_chunks` (added, `src/doc/saved.rs`) | random documents, chunks and reads of a few bytes, which only a test inside the crate can ask for | the same |
| `a_wrong_index_is_not_believed` (`src/doc/saved.rs`) | sound seal, but starts that go down, lie outside the container, or counts that do not fit | built again |

Commit: `feat: keep the indexes of a document in a session, and find its lists by name`

## Task 4: whole chunks

Files: `src/pass.rs`, `src/pass/{chunk,state,test_support,tests,property_tests}.rs`, `tests/usage_pass.rs`.

| Test (`src/pass/tests.rs`) | Input | Result |
|---|---|---|
| `a_whole_chunk_counts_like_its_records` | a test that answers every second chunk | `matched`, `checked`, `broken`, `too_large`, `density`, windows and `in_order` as without it |
| `open_records_are_tested`, `large_open_records_are_tested` | 3 open ones, 17, 64 and 65 open ones, all open; in the second test one of them above 16 MiB and one above 64 MiB | the same results; the `ReadAt` sees only their parts in the first case; only one record above 16 MiB is in memory at a time |
| `open_members_get_their_names` (added) | open records in an object container | `key` is that of a walk |
| `a_chunk_that_is_answered_wrongly_long_is_a_fault` | bitmaps that are too short, a bit behind the last record, a record in both | `Error::Fault` for this pass, and nothing else |
| `an_answered_chunk_is_asked_again_after_growth` | `is_open_ended`, and the last chunk | as `a_grown_file_is_tested_on` and `a_long_last_line_that_goes_on_is_tested_again` of phase 2 |
| `a_build_is_not_kept` | `is_kept` false, the hold is dropped | the pass is gone; two kept filters stay |
| `from_index_is_the_share_of_the_bytes` | every second chunk | the bytes of these chunks, divided by all |
| `an_answer_can_be_stopped` | `whole_chunk` that waits at a gate; `cancel` | as for a walk |
| `a_whole_chunk_that_fails_ends_the_pass` (added) | `whole_chunk` that gives `IndexRefused`, and one that panics | the pass fails with this error, and with `Fault`; nothing else |
| `whole_chunks_never_change_a_pass` (`src/pass/property_tests.rs`) | random files, lines and documents, and a test that answers a random part of the chunks, with random open records | everything that a pass answers is equal |

`tests/usage_pass.rs`: `answer_whole_chunks` (added) shows how a caller does it.

Commit: `feat: let a test do a whole chunk`

## Task 5: measure

- `cargo bench --bench pass` before and after, each run in turn: no line slower by more than 3 in 100.
- Up to how many open records reading one by one is faster than a walk, for lines and for items of a list.
- From `SourceFile::open` to `progress().done` for a file of 2 GiB with a saved index. Goal: under 20 ms.

The last two are measured with a program outside of the repository, because no package owns a benchmark for them.

**Results.** Linux, 4 virtual cores, release build, files in the memory of the system.

**The pass before and after.** `cargo bench --bench pass` strays by up to 30 in 100 between two runs of one program on this machine, so it cannot show 3 in 100. (Four runs of each version in turn, with 256 MiB: the best run after was between 0.76 and 1.20 times as fast as the best run before, 0.99 in the middle of the 96 lines, and 43 of them were below 0.97.) So both versions were built into one program, which ran the conditions of the benchmark with one version after the other. The number is the time after divided by the time before, in the middle of the pairs. One thread: 32 MiB, 45 pairs. Four threads: 128 MiB, 30 pairs, and 50 to 250 for the lines that then stood above 1.03 and for the two shortest.

| Condition | 1 thread | 1 thread, indexed | 4 threads | 4 threads, indexed |
|---|---|---|---|---|
| 1 field | 1.014 | 1.012 | 1.017 | 1.002 |
| 2 fields | 1.005 | 1.003 | 1.017 | 0.994 |
| 2 fields, 1% match | 1.001 | 0.994 | 1.021 | 1.022 |
| 2 fields, all match | 1.000 | 1.001 | 1.020 | 1.007 |
| 5 fields | 1.025 | 1.022 | 1.019 | 1.014 |
| 10 fields | 1.006 | 1.015 | 1.003 | 0.997 |
| text in none | 1.004 | 1.009 | 0.989 | 0.992 |
| text in all | 0.997 | 0.995 | 0.997 | 1.008 |
| search | 1.004 | 1.009 | 0.997 | 0.992 |
| search, all match | 1.016 | 1.014 | 0.997 | 0.979 |
| regex | 1.016 | 1.013 | 1.003 | 0.993 |
| `$line`, 2 fields | 1.015 | 1.013 | 1.023 | 1.002 |

The old version against itself gave 0.981 to 1.025. On the way this showed two small losses, 3 in 100 each, from calls that were made for each record. They are inlined now. So the pass is within 3 in 100 of the old one. It is not shown to be as fast: most values lie slightly above 1.

| From `SourceFile::open` to `progress().done`, 2 GiB, median of 21 | Saved index | Time |
|---|---|---|
| lines of 100 bytes, 21.6 million | 1.35 MB | 1.5 ms |
| lines of 1,000 bytes, 2.15 million | 0.14 MB | 0.2 ms |

A file of 2 GiB that has grown by 100 MiB is open, indexed to its end and saved again after 13 to 23 ms.

Open records of a chunk, one by one and in a walk, in microseconds for each chunk of 4 MiB:

| Records | 4 | 16 | 32 | 64 | 128 |
|---|---|---|---|---|---|
| lines of 100 bytes | 94, 1,037 | 540, 1,042 | 431, 1,067 | 468, 1,080 | 541, 990 |
| lines of 1,000 bytes | 104, 553 | 445, 567 | 474, 571 | 518, 582 | 556, 611 |
| lines of 10,000 bytes | 224, 534 | 453, 521 | 493, 527 | 585, 601 | 765, 714 |
| items of 100 bytes | 45, 4,249 | 161, 4,205 | 405, 4,505 | 685, 4,632 | 1,130, 4,342 |
| items of 1,000 bytes | 61, 1,279 | 330, 1,526 | 431, 1,201 | 1,127, 1,814 | 2,522, 1,865 |
| items of 10,000 bytes | 460, 1,190 | 1,718, 1,315 | 1,830, 1,402 | 1,954, 1,328 | 2,179, 1,574 |

## After the review

| Test (all added) | Input | Result |
|---|---|---|
| `a_chunk_that_is_answered_wrongly_long_is_a_fault` | also a record too many with one open record; a wrong start with one and with 80 open ones | `Error::Fault` |
| `an_identity_of_another_size_saves_nothing` (`src/jsonl/cache_tests.rs`, `src/doc/saved.rs`) | `keep_in` with the identity of a larger file | nothing on the disk |
| `whole_chunks_never_change_a_pass` | also up to 200 lines, and growth while chunks are being answered | equal |
| `runs_count_only_for_a_file_that_has_grown` (`src/jsonl/cache_tests.rs`) | growth, saved at once and before closing; another file of the same size and a larger one in a folder that was not cleared | the numbers of the runs stay; they go, that of this run too |
| `a_crash_while_clearing_leaves_nothing_that_counts` (`src/saved.rs`) | `clear` ends after each of its files | no record index is left once anything is gone, and no field index is believed without its numbers |
| `a_folder_in_the_place_of_a_temporary_file_stops_nothing` (`tests/usage_saved.rs`) | folders named `identity.tmp` and `<16 hex>.index.tmp` | everything is saved; the folders stay |
| `the_cache_keeps_large_files` (`src/jsonl/cache_tests.rs`) | `Lines::new` with `Kept::Cache`, 256 MiB and a byte less | saved and used; not saved |
