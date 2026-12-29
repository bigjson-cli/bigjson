# bigjson phase 3, package r: task list

**Package:** "Package r: Rows" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-r-rows`.

**Goal:** windows, rows and opened values with pending changes, in both directions, with the new records at their places.

**Files:** `CORE/src/rows.rs`; in `CORE/src/rows/` the new files `place.rs` (new records, and where a question starts), `window.rs` (`rows`), `mark.rs` (what the changes did to a record), `search.rs` (`RowSearch`), `every.rs` (`every_row`, `matching_rows`), `text.rs` (`draw_row`, `read_row`); `CORE/src/doc.rs`, `CORE/src/doc/show.rs`; `CORE/tests/{usage_rows,rows_property,usage_doc}.rs`. **One place outside of them:** `CORE/src/pass.rs` gets one reading method inside the crate, `Filtered::over`, see "Where the plan and `main` differ".

## Decisions left to the package

- **How `draw` and `read_value` take a text that is no part of the file:** `doc/show.rs` works on a `Text`: a `ReadAt`, where the text starts and ends in it, the name for the row, and the id for errors. A record of the file is one with the bytes of the container. A record with changes is one with its `Current`, from 0 on, and a new record one with its own bytes. Both functions have one body.

## Further decisions

- **Places.** On the screen each record of the file is followed by the new ones that name it, and those that name none stand before all. `Place::Record` and `Place::Number` lead to a record of the file. `Place::Offset` at or before the start of the container leads to the first row, also a new one; behind the start of the last record to the last row, also a new one. In a container without records of the file each offset leads to the first row, in both directions, so that a second question the other way gives nothing twice.
- **`RowSearch`** takes an offset as `Filtered::search` does: what lies at or behind it, or at or before it. A number has to be led to a row by `rows` first (`Error::Fault`, as in the seam). The row to start from need not be listed.
- **`new_rows` is called once for each search**, in `RowSearch::new` and `matching_rows`, and not at all without new records. `new` has no cancel signal, so this part cannot be stopped.
- **A new row that is gone:** whoever names it gets `BadId`, from `rows` and from `RowSearch::new`. The caller starts again at the record that the id names (`RowPlace::File(Place::Record(after))`), or at the start of the container. A new row that is still there and is not listed any more is a good place: the search goes on from it.
- **New rows of a search wait for the records of the file before them.** As long as the pass has not come to a chunk, nobody knows whether a match lies before the next new row. Only those that directly follow the last row are given at once.
- **The mark of a row** comes from `Laid::now` with `Look::Beginning`. For a record above 1 MiB this can miss a change that lies further on; then the marks of its chunk are asked. A record whose end the index has not found has only the mark of what lies in its first MiB.
- **Exports** (`every_row`, `matching_rows`) take the marks chunk by chunk, because `now` for each record would work out each bulk change twice.
- **Only the beginning of a large record is known in a row.** `now` then leaves out the changes behind the first MiB of the file. When the changes before them have made the text shorter, the text ends where the file is no longer looked at, and never shows an old value.
- **Long records:** `now` reads a record of up to 64 MiB for a bulk change. So a place is taken before it, in one room for all rows of the program: at most 4 above 4 MiB, and one above 16 MiB. Its memory is not used, only its places. The room of the filters cannot be used, because the functions of the seam get no `Walk`.
- **`changed`** is what `Now` says. For doubled names the path names the last one, as everywhere.

## Where the plan and `main` differ

- `RowSearch::new` and `matching_rows` get a `Filtered` alone, and have to give marks and the texts of new records. `Filtered` keeps its container and its `Laid` to itself. One method that only the crate sees gives both. No public seam changes.

## Tasks

### 1. Windows (`usage_rows.rs`)

- [x] `new_records_stand_between_the_others`, `a_window_starts_at_a_new_record`, `a_window_ends_between_two_new_records`, `an_empty_container_can_have_new_records`, `a_search_gives_what_is_listed`: inputs and results as in the plan
- [x] added: `offsets_and_numbers_lead_to_rows`: each place, both directions
- [x] added: `a_new_row_waits_for_the_records_before_it`: a pass that has not come to a chunk; `Pending`, then the rows in order
- [x] added: `a_search_goes_on_after_an_error`: the changes cannot be read once; the next call gives the same rows
- [x] added: `a_change_far_inside_a_large_record_marks_it`: a change behind the first MiB; the mark in a window, a search and an export
- [x] added: `an_export_gets_the_rows_that_count`: `every_row` and `matching_rows` with deleted, kept, edited and new records
- [x] added in `src/rows`: `many_new_records_at_one_place`: 200 windows around 100,000; the new records looked at are counted
- [x] added in `src/rows`: `new_records_in_any_order_are_found`; `few_long_records_at_a_time`: 8 threads with records above 4 and above 16 MiB; the most at one time is counted
- [x] added: `a_search_finds_new_records_at_the_start`, `what_is_not_known_yet_is_pending`, `a_window_of_new_records_reads_nothing`, `a_window_ends_behind_a_large_record`, `a_large_record_is_marked_before_its_chunk_is_known`, `a_long_export_comes_in_parts`, `an_export_ends_with_its_pass`
- [x] Commit `feat: find rows with their changes`

### 2. Texts (`usage_rows.rs`)

- [x] `a_row_shows_the_text_of_now`, `a_new_name_of_a_member`, `a_deleted_row_shows_what_was_there`, `a_value_is_read_from_the_text_of_now`, `a_large_record_with_changes`, `too_many_places`: inputs and results as in the plan
- [x] added: `a_new_row_has_its_own_text`; `a_row_never_shows_an_old_value`: a large record whose first value gets short, with a change behind the first MiB; `a_member_that_goes_on_can_be_drawn`: its end is not known yet; `many_threads_draw_long_records`: the peak with 8 threads
- [x] Commit `feat: draw and open records with their changes`

### 3. Properties (`rows_property.rs`)

- [x] `windows_give_the_list_of_a_model`: any chain of windows, forward and backward, of any size, over lines, lists and objects, and the row that each fraction leads to
- [x] `searches_give_the_list_of_a_model`: the same for searches and exports, after random steps
- [x] Commit `test: compare windows with a model`

## End

- [x] The peak of the memory for large records with changes; the time of a window without changes before and after; `benches/index.rs`
- [x] Take each guard out once and see a test fail
- [x] All checks, the merge of `origin/main`, all checks again, one push, the report

## Measured

Linux, 4 virtual cores, 15 GiB, optimized build.

- **A window of 40 rows of 300 bytes, found and drawn**, from the memory of the system: 85 to 110 µs on the start commit, 71 to 96 µs now through the container, 68 to 92 µs through `rows` and `draw_row` without changes. The machine differs more from run to run than the two ways do. With one change elsewhere 92 µs, with a bulk change in each record 239 µs.
- **100,000 new records at one place, 200 windows of 40 rows:** 0.2 to 0.6 ms in all when they were put in one after the other, 22 ms when their numbers are in no order. 200 searches: 220 to 270 ms, nearly all of it in `new_rows`, which lists all of them.
- **Memory above what the open file takes**, one bulk change in each record, each row found, drawn and opened: 16 lines of 15 MiB: 16 MB with 1 thread, 46 MB with 4, 61 MB with 8. 12 lines of 60 MiB: 62, 68 and 67 MB. `every_row` over them: 16 and 61 MB. A record of 70 MiB with two single changes, drawn and opened: 2 MB.
