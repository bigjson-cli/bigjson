# bigjson phase 3, package p: task list

**Package:** "Package p: Bulk preview, exports and the profile in the server" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-p-outputs`.

**Goal:** what leaves the server besides rows is right with pending changes: previews, exports, queries, the list of changes as a file, the profile.

**Files:** `PROG/src/session/{bulk,query,export}.rs`, `PROG/src/files/profiles.rs`, `PROG/src/export.rs`, `PROG/src/export/command.rs`, `PROG/tests/{bulk,export,queries,export_command}.rs`. **Places outside of them:**

- `CORE/src/save/ordered/{work,tests}.rs`: the two points from the review of e. `CORE/src/save/ordered/preview.rs`: a place for long records.
- `CORE/src/overlay/changes/trial.rs`, new: what a bulk change would do to one record. It uses what is there: `bulk.rs`, `read.rs`, `laid.rs` and `single.rs` open one function each to it. `CORE/src/overlay/changes.rs`: `Entry::text`, the whole text of a change.
- `CORE/src/overlay.rs` and `overlay/changes/laid.rs`: `Laid::changed_alone` and `Laid::made_by_bulks`, with two functions in `bulk.rs`. `CORE/src/profile.rs`: `profile_of_table`. `CORE/src/pass.rs` and `pass/{board,chunk,new,state}.rs`: `Count::large`.
- `PROG/src/protocol/changes.rs` and `web/src/protocol/index.ts`: `BulkPreviewAnswer::too_large`. `web/src/demo/{passes,pending}.ts`: the same in the demo server.
- `CORE/src/container.rs`: `room_for`, for the memory of long texts.
- `PROG/src/files/pending.rs`: `PendingNow::bulk_rev`. `PROG/src/files/track.rs`: one accessor. `PROG/src/session/filter.rs`: `action_of` for this package, and `Filter::again`, which nobody calls any more, is gone. `PROG/src/session/changes.rs`: `shown` for this package. `PROG/tests/requests.rs`: two requests are no stubs any more.
- `exporting.toml`: two new texts.

## Decision left to the package

- **The profile does not wait for a second undo.** While one is taken, further steps are only noted, and one more is taken at its end. So a burst costs two at most.

## Further decisions

- **One state for all that leaves.** An export and its preview take the `Moment` once, when the request is worked on: with a filter from `Filter::again_at`, without one from `Files::moment`. The choice, the texts, the new records and the numbers of what was left out are of this moment.
- **`Taken` holds the moment.** The command gives it that of the file on the disk.
- **The columns of a table without a query are of the moment of its rows.** Without a change they come from the profile that everybody has. With changes a profile is taken over the moment of the rows, also for single changes, of which the shared one knows nothing. A sample does not see every record, so the fields of the records that were changed on their own, and of the new ones, are put behind those of the sample: of 20,000 changed records and 200 MiB at most. The last profile is kept with its `rev`, so a preview for each key and the export behind it cost one sample.
- **A bulk change names its field itself.** The name that a pending `set` or `rename` makes in the records is a column, wherever its records lie. When the export has none of these records, or a later change has taken the name out of them, the column can be empty. Only when the later one has the very same records the name goes. A bulk change of the records around a list names its field, too, when its set has the record of the list and its path goes through a list of that name.
- **The sample of a table belongs to the container.** It goes on when its preview has given up after 2 seconds, one at a time for each container, and stops when the file is closed. A step makes its result old. A file that grows is sampled anew after a tenth more, as for the fields that everybody sees.
- **What the filter could not test** is counted as the records look now: a record marked deleted is not among them, and one that has grown above the limit is.
- **An export that ends with `too_large`** says that a record has too many pending changes. No file stays.
- **The preview of a bulk change shows the first three of the set**, as the spec and decision 18 say, whether or not they have the field. Rows marked deleted or only kept are passed over; it looks at 1,000 rows at most and for 2 seconds, and says then what it has.
- **It uses the code of the change itself:** the same function works out the splices, and where the value stands is asked of it, too. So names that come twice, positions from the end and broken records mean the same in both.
- **A record above 64 MiB** has the same text before and after, because the change leaves it as it is.
- **It shares the place of the export preview** in `Typed`: a tab has one of the two at most, and the page has one dialog at a time.
- **`changes.export` writes what the program holds.** Of a value that was replaced it holds the first 400 characters, so `before` is cut there as in the list, and ends with `…`. The entry has `"beforeIsCut": true` then, because a value can end with `…` itself. All other texts are whole.
- **`tooLarge` in the answer of `bulk.preview`** says how many records of the set are above 64 MiB as they look now. The pass of the filter counts them while it tests, so nothing is read for it. It is missing while the count is not done, and for `delete`. The entry in the list of changes cannot say how many records have really changed: a bulk change is worked out only when somebody looks at a record.
- **A view without changes is written as before**, without rows. With rows an export of very short records took 15 to 20 % longer.
- **A profile is old from the moment in which a step is seen.** The state of the file has the `rev` of the last step with which a bulk change came or went. A page asks for a table as soon as it has its answer, before the thread of the step has come to the profile.
- **The profile of a list inside the file** is taken again when somebody has asked for it before. The others are taken when they are first asked for, as they look then.

## Tasks

### 1. Exports with pending changes (`export.rs`, `session/{export,query}.rs`)

- [x] `a_filter_and_the_text_are_of_one_state`: a filter that finds a record by its new value; the export writes the new value. Seen to fail first
- [x] `an_export_has_the_changes`, `an_export_keeps_the_state_it_began_with`, `an_export_never_writes_over_an_open_file`, `the_command_knows_no_changes`: inputs and results as in the plan
- [x] added: `a_preview_is_the_beginning_of_an_export_with_changes`, all formats, with a filter and without; `a_preview_leaves_out_what_is_broken_now`, `a_mended_record_is_exported`, `a_file_that_changes_under_an_export_with_changes`
- [x] added in `session/export.rs`, with stand-ins for a million changes in one record, which take minutes to make: `a_record_with_too_many_changes_ends_an_export`: `too_large`, its sentence, no file; `each_record_that_cannot_be_tested_is_counted_as_it_looks`
- [x] added: `what_cannot_be_tested_is_counted_as_it_looks`, `a_preview_does_not_look_at_deleted_records`
- [x] Commit `feat: export records with pending changes`

### 2. The preview of a bulk change (`session/bulk.rs`)

- [x] `a_preview_shows_the_first_three`, `a_preview_of_a_wrong_action`, `a_newer_preview_ends_the_older`, `the_preview_is_what_the_change_does`: as in the plan
- [x] added: `a_preview_looks_at_few_records`, `a_preview_while_it_counts`, `a_preview_ends_in_time`, `a_preview_ends_with_its_view`, `a_preview_of_a_large_record`, `a_preview_of_a_file_that_was_rewritten`, `a_preview_in_a_list_and_an_object`, `a_preview_without_a_filter`; in the core `a_change_can_be_tried`, `a_large_record_can_be_tried`
- [x] Commit `feat: show what a bulk change does`

### 3. The list of changes (`session/bulk.rs`)

- [x] `the_changes_leave_as_json`: as in the plan, with one change of each kind. 10,000 changes in `many_changes_leave_one_by_one`: to make 100,000 takes minutes in a debug build. Those were measured with the program
- [x] added: `the_list_of_a_file_without_changes`, `a_full_disk_is_told_in_words`, `an_entry_has_its_whole_text`
- [x] Commit `feat: export the list of changes`

### 4. The profile (`files/profiles.rs`)

- [x] `the_profile_follows_a_bulk_change`, `a_profile_is_of_one_state`: as in the plan
- [x] added: `the_profile_of_a_list_follows`, `a_table_has_the_columns_of_now`, `a_profile_is_old_from_the_answer_on`, `a_profile_that_fails_is_not_taken_for_ever`; that a profile stays whole with deleted records is in the first one
- [x] Commit `feat: take the profile again after a bulk change`

### 5. From the review of e

- [x] The case "items, not in the middle"; `checked_sub` with an error
- [x] Where the memory of long records with bulk changes comes from; `a_long_text_does_not_stay_with_its_thread`, `a_long_record_of_a_preview_has_a_place`
- [x] Commits `fix: refuse chunks whose numbers go down in an export`, `perf: hold few long records in previews, and give the memory of changed ones back`

### 6. From the review of p

- [x] `a_table_has_the_fields_of_single_changes`, `a_table_has_the_fields_of_changes_outside_of_the_sample`, `the_columns_and_the_rows_are_of_one_state`, `the_columns_of_a_table_are_of_its_moment`, `a_provisional_profile_is_for_previews`; in the core `a_table_knows_the_single_changes_outside_of_a_sample`, `single_changes_of_a_list_in_a_record`. Seen to fail first
- [x] `a_text_that_is_cut_is_marked`; `matches_above_the_limit_are_counted` and `a_preview_of_a_large_record` for `tooLarge`
- [x] For guards that no test noticed: a part of a list is deleted after an error (`a_full_disk_is_told_in_words`), `a_long_filter_leaves_whole`, `a_record_that_has_grown_is_tested_by_its_size_of_now`, `an_index_that_fails_ends_a_preview` and `nobody_waits_for_an_index_that_has_ended`, `a_number_that_is_known_late`, `a_record_with_too_many_changes_is_shown_by_its_beginning`
- [x] `a_preview_while_it_counts` took the first chunk that came to the gate for the first one of the file; `a_preview_in_a_list_and_an_object` did not wait for the index

### 7. From the second look at p

- [x] `a_table_has_the_field_of_a_bulk_change_outside_of_the_sample`; in the core `a_table_knows_the_bulk_changes_outside_of_a_sample`, `a_table_keeps_a_field_that_was_taken_out_in_one_chunk`
- [x] `a_sample_for_a_table_goes_on_without_its_preview`
- [x] `a_table_of_a_list_knows_the_bulk_changes_around_it`, `a_sample_during_which_the_index_ends`
- [x] For guards without a test: `so_much_is_read_beside_a_sample`, `a_new_record_above_the_limit_has_no_columns`, `a_profile_for_a_table_gets_old`, and a second filter in `a_record_that_has_grown_is_tested_by_its_size_of_now`. The wait of a preview for the index of a small file is gone: the first profile waits for it already

## End

- [x] The previews of the demo server and the program side by side, for j
- [x] Speed without changes, before and after; the peak of memory with one and two bulk changes, records of 1 KB and 15 MiB
- [x] Take each guard out once and see a test fail
- [x] The merge, all checks, one push, the report

## Measured

On 4 processors, with the release build, by a script that is not kept.

**An export without changes, before and after** (median, in turns):

| | 300,000 records of 940 bytes | 6,000,000 records of 23 bytes |
|---|---|---|
| all, JSONL | 367 and 360 ms | 420 and 410 ms |
| all, JSON | 408 and 412 ms | 667 and 668 ms |
| filter, JSONL | 383 and 375 ms | 612 and 603 ms |
| all, a query that needs the whole record | 342 and 343 ms | |
| filter, a query for one field | 260 and 263 ms | |

**The most memory of an export** in MB, the program included, and its time. A bulk change sets a field in every record. The query is `$.map(r => ({...r, z: 1}))`.

| | 300,000 records of 940 bytes | 20 records of 15 MB |
|---|---|---|
| no change, JSONL | 22 | 28 |
| no change, query | 50 | 192, and 187 before |
| one bulk change, JSONL | 51, 1.9 s | 108, 1.1 s |
| one bulk change, query | 55, 1.0 s | 197 to 207, 0.6 to 0.7 s |
| two bulk changes, JSONL | 58, 2.5 s | 152 to 157, 1.5 to 1.9 s |
| two bulk changes, query | 72, 1.7 s | 242 to 316, 0.9 s |

The last number is from two measurements: 242 to 251 MB here, and 254 to 316 MB in the review. It depends on how the threads take turns.

**Where the memory of long records comes from.** With an allocator that gives large pieces back at once, two bulk changes and a query need 158 MB. The rest is not in use: a bulk change reads the record and makes its new text in memory of its own, and the C library of Linux keeps freed pieces up to 32 MiB for each thread. More threads keep more. Such a text now asks for a piece above that size, as the places for long records do. Before, two bulk changes and a query took 284 to 391 MB. What is left are the outputs of the threads.

**The columns of a table** of 300,000 records of 940 bytes: without a change the first preview takes 110 ms and an export 265 ms, as before. After one change the next preview takes 129 ms, and each one after it 1 ms.

**When the sample takes longer than a preview waits**: 40,000 records of 7.5 KB with 660 values each, after one edit. The sample takes 3.1 s. The first preview ends after 2 s without a text, the second one has it after 1.1 s, and all others take 2 ms. The program has 25 MB before, 71 MB at most and 51 MB after it.

**The list of 100,000 changes** with 1,000 characters each: 111 MB in 0.3 s, and 1 MB more memory while it is written.

## The previews of the demo server and the program

112 actions on three records with odd names were compared. `tags[0]`, `tags[-1]`, `tags[]`, `.` and the name `"\ud800"` in a path give the same in both. Two things differ:

- **Half a surrogate pair as it is**, not as an escape, in a path, a value or a new name: the demo server takes it. The program cannot read the message and answers `bad_request`, with the words of the reader of JSON.
- **A value with a line end**: the demo server shows it as it was typed, `[1,⏎ 2]`. The program shows what will be put in, `[1,2]`.
