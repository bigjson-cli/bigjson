# bigjson phase 3, package f2: task list

**Package:** "Package f2: Views follow changes" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-f2-views`.

**Goal:** every view in every tab shows the records as they look now, with the right count, after every step; and bulk changes are taken.

**Files:** `PROG/src/files/{hub,passes,convert}.rs`, `PROG/src/session/{filter,windows,records}.rs`, a new `PROG/src/session/filter/follow.rs`, `open_view` in `PROG/src/session/requests.rs`, `PROG/tests/{changed_views,filter,windows}.rs`. **Places outside of them:** `PROG/src/files/watch.rs` (package g1, which waits for this one) gets the look at a last record without a line end; `CORE/src/overlay/changes/laid.rs` (package b2, merged) gets the shared room for long records, which the notes leave to this package; `CORE/src/{overlay,pass}.rs`, `CORE/src/pass/new.rs` and `CORE/src/rows/` get what task 5 names; `PROG/src/session/chain.rs` tells the `where` of a filter; `PROG/src/files/track.rs` and `PROG/src/files.rs` get one accessor and one line of names; one line of `PROG/tests/changes.rs` waited for this package.

## Decisions left to the package

- **How a view that is being opened learns of a step in between:** not at all, until it is answered. Its pass is opened for one moment. In the step in which the view is answered it is compared with the state of the file. When that is newer, the view counts as applied at the newer one: it follows like every other view, and nothing is kept from before.

## Further decisions

- **A step only wakes the views.** `Hub::follow_change` runs under the hub, so it opens no pass there. It leaves a note, and wakes the task of the count. That task, or a window or a bulk change that comes first, takes the view to the newest state.
- **Steps are joined.** While a count runs, a view goes on to the newest state at most every 50 ms, and less often as long as its pass gets nothing done in that time, down to once a minute, also when the steps come slowly and a chunk takes longer than the time between them. A count that is done goes on at once, and so does a view when nobody needs the count any more. So 1,000 steps in a row leave the count its time. A window waits at most 2 seconds for the newest state.
- **Views with one filter go through the same states.** The passes share what two views with one filter have found at one `rev`, and with it what is kept. When each view left out other states, a record that one tab had listed could go without a word because of the pass of another tab (found by the random test). So the states to which one of them has come are stops for all the others: `Route` in `session/filter/follow.rs`.
- **One moment for each answer.** A window takes the state at its start, with its `rev`, and keeps it to its last part, also when a step comes in between. `rev` is read under the hub, so no answer names a state whose `changes.updated` was not told before.
- **What is told of a count.** After a step nothing is told until the pass has looked at what differs. A count that is `done` is only told when it is that of the newest state. After each state that a view has come to, one count is told, also with the same numbers, as in the demo server. When steps come without a pause for half a second, or the look at one step takes longer than that, the tab gets what was counted a moment ago, as a count that is not done. A count that was stopped is told once more with `cancelled` when a step has changed it.
- **`kept` ends with Discard all.** `Applied` does not say which step it was, so it is read off the state: no change is left, there is something to undo and nothing to do again. Reverting the only change looks the same and ends it, too.
- **Changes over one container are shared.** All views of a container at one `rev` have one `Laid`: it lists the new records, and 250 tabs must not each have that list.
- **A row that is gone.** A window that starts at a new record that is not there any more starts at the record that its id names, without it when going forward, and at the start of the container when the id names none.
- **Bulk changes.** Without a filter `bad_request`, as in the demo server. A count that was done before the last step is waited for; every other one that is not done gives `counting`.
- **An export over a save.** `replace_saved` ends the views and their windows and leaves the exports, their passes and the index that they wait for. `Files::let_go_of_saved` follows it, in the place of `let_go_of_file`.
- **A file of lines whose last line has no end.** When it grows and a change needs that line, the file counts as changed. The growth is taken in while no step is made, or a step could be about a line that has just gone on.
- **A container with nothing but new records.** There each place in the file is the same one. So the place of the thumb is one among the new records.
- **A new record behind the index.** When the index has not come to the record that it follows, the window waits. It is not taken for one that is gone.
- **A count reads nothing** (`Laid::is_known`): it is asked for under the hub, and the record around a list can be on a disk that hangs. Until a thread of the pass has read that record, `total` is missing.
- **`Laid::inserted` gives a `Result` and takes a stop signal** (seam of package b2, as the review of package r asks): when the record around a list cannot be read, a window says so and does not come without its new records.
- **Long records in `marks`:** one room for all, see "Measured".

## The order of the locks

`in_one_step`, `steps`, `trees_turn`, the turn of a view to follow, the hub, and behind it what is only held for a moment: the pass and the count of a view, `now`, the disk of a file, the passes. Written into `files/hub.rs`.

## Task 1: windows, counts

- [x] `tests/changed_views.rs`: `each_kind_is_seen`, `two_tabs_see_the_same_records`, `a_window_that_waits_goes_on`, `one_edit_never_restarts_a_count`, `one_edit_after_a_bulk_change`, `a_stage_and_its_rest_follow`, `an_index_still_answers`, `growth_with_changes`: inputs and results as in the plan
- [x] `tests/windows.rs`: `a_rewritten_file_says_changed`
- [x] added: `windows_equal_those_of_a_new_view`: random steps of three tabs with filters, lists and stages; each window is compared with that of a view that is opened anew at the same `rev`, and with a model
- [x] added: `a_window_starts_at_a_new_record`: ids, fractions and numbers, both directions, with a filter and without; `a_row_that_is_gone_leads_to_its_neighbour`, `long_ways_fit_into_a_window`
- [x] added: `what_is_kept_ends_with_discard`, `a_step_while_a_view_is_opened`, `a_stopped_count_is_put_right`, `a_record_is_opened_as_it_looks_now`
- [x] Commit `feat: keep views right after a change`

## Task 2: bulk changes

- [x] `a_bulk_change_needs_the_whole_count`, `a_view_that_is_behind_cannot_bulk`, `a_million_records_change_at_once`, `hostile_views`: as in the plan
- [x] added: `a_bulk_change_says_where`, also of a bulk change that cannot be read or is too large; `bulk_changes_count_what_a_model_counts`: random bulk changes, each count and window against a model
- [x] added: `a_burst_of_steps_starves_no_count`: 1,000 steps, 1 ms apart, while a count runs; the count goes on. `a_count_is_told_between_steps`, and beside the filter itself `a_page_hears_something_between_steps`
- [x] added: `nothing_hangs`: many tabs with steps, windows, openings and closings at once
- [x] Commit `feat: take bulk changes`

## Task 3: an export and a save

- [x] `an_export_goes_on_over_a_save`; `an_export_ends_with_its_file` stays
- [x] Commit `feat: let an export outlive a save`

## Task 4: long records

- [x] One room in `laid.rs`; measured with and without it
- [x] Commit `perf: hold few long records while changes are looked at`

## Task 5: what the review of package r left

- [x] `an_export_ends_when_the_file_is_another_one`: the three errors of `rows/{mark,every}.rs`; `a_row_never_shows_an_old_value` and `a_row_of_a_large_record_has_its_size`: the size of a row with too many changes is that in the file. Commit `test: hold the errors of an export, and give a row its size in the file`
- [x] `new_records_that_cannot_be_read_are_an_error`, `a_pass_needs_the_new_records`. Commit `fix: tell when new records cannot be read`
- [x] `the_thumb_goes_through_new_records`, `a_new_record_ahead_of_the_index_is_not_gone`. Commit `fix: lead the thumb and a new record to the right rows`

## Task 6: what the review of this package found

- [x] `a_count_reads_nothing`
- [x] `a_fault_before_the_first_count_is_told`: the reason of a filter that fails at once
- [x] `a_long_look_at_a_step_does_not_leave_the_old_count`
- [x] Guards without a test: `a_bulk_change_that_waits_can_be_stopped`, `a_state_is_known_only_when_it_is_told`, `a_window_waits_for_the_newest_state_only_for_a_moment`, `a_last_line_does_not_go_on_during_a_step`, `an_export_goes_on_over_a_save`; `one_edit_never_restarts_a_count` sees each count
- [x] `no_step_is_late_after_a_count_was_stopped`, `a_stopped_count_holds_no_step_up`, `a_count_gets_more_time_until_it_gets_on`
- [x] `the_index_of_the_old_file_ends_with_the_save`

## End

- [x] Take each guard out once and see a test fail
- [x] The events, their order and numbers beside those of the demo server
- [ ] After r is merged: the merge of `origin/main`, all checks, one push, the report

## Measured

On 4 processors, with a release build unless it says something else.

- **A bulk change over 1,000,000 records:** the counts of 4 views that are open are done after 5.5 to 7.8 seconds, about 1.3 seconds for each view. No memory stays behind for it.
- **One edit in a file with 1,000,000 records:** each view reads one block of 512 KB, and two of them when a bulk change is there. The step itself reads 0.8 MB, and 5.5 MB with a bulk change on the record.
- **A thousand steps, one each millisecond, while a count runs:** the count gets to its end while they go on.
- **A bulk change over 20 records of 60 MB** (debug build): the old count stands for 0.5 seconds and not for 12.
- **An edit every 0.6 seconds while a slow count runs** (debug build): it is done after 32 seconds, and was not after 90. Without edits it takes 18.
- **A window after an edit, when the count was stopped** (debug build): 15 ms in place of 806.
- **Long records in `marks`** (one bulk change, only the marks; peak of memory, then time). One room for all of them is what stays, since the time is lost only with records of some 10 MB:

| Records | Threads | Each thread on its own | One room |
|---|---|---|---|
| 20 of 60 MB | 4 | 254 MB, 0.69 s | 147 MB, 2.38 s |
| 20 of 60 MB | 15 | 932 MB, 0.71 s | 189 MB, 2.40 s |
| 80 of 14 MB | 4 | 237 MB | 136 MB, the same time |
| 300 of 3 MB | 4 | 84 MB | 81 MB, the same time |

- **The whole pass over the 20 records of 60 MB:** 389 MB before and 262 to 285 MB after with 4 threads, 921 MB before and 334 to 364 MB after with 15, where it takes 2.6 to 2.9 seconds in place of 1.5. A pass without any change needs 147 to 193 MB.
- **Guards:** 35, and 15 more after the review, were taken out one by one, and each time a test failed.

## Beside the demo server

18 steps with their answers, events, counts and windows were compared, by a test that is not kept. All were the same but for these:

- A new record that never matched is listed as `kept` by the demo server and not by the program.
- A window that starts at a new record that is gone: `bad_id` there, the neighbour here.
- Reverting the only change ends `kept` here and not there.
- A step that touches nothing in the list of a view: one more count here, none there.
- After a large change the demo server tells a count that is not done at once. The program tells the first one when it has looked at something.
- The words of `bad_request` for a bulk change without a filter.
