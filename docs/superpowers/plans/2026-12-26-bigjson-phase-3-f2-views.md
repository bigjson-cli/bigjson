# bigjson phase 3, package f2: task list

**Package:** "Package f2: Views follow changes" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-f2-views`.

**Goal:** every view in every tab shows the records as they look now, with the right count, after every step; and bulk changes are taken.

**Files:** `PROG/src/files/{hub,passes,convert}.rs`, `PROG/src/session/{filter,windows,records}.rs`, a new `PROG/src/session/filter/follow.rs`, `open_view` in `PROG/src/session/requests.rs`, `PROG/tests/{changed_views,filter,windows}.rs`. **Places outside of them:** `PROG/src/files/watch.rs` (package g1, which waits for this one) gets the look at a last record without a line end; `CORE/src/overlay/changes/laid.rs` (package b2, merged) gets the shared room for long records, which the notes leave to this package; `PROG/src/session/chain.rs` tells the `where` of a filter; `PROG/src/files/track.rs` and `PROG/src/files.rs` get one accessor and one line of names; one line of `PROG/tests/changes.rs` waited for this package.

## Decisions left to the package

- **How a view that is being opened learns of a step in between:** not at all, until it is answered. Its pass is opened for one moment. In the step in which the view is answered it is compared with the state of the file. When that is newer, the view counts as applied at the newer one: it follows like every other view, and nothing is kept from before.

## Further decisions

- **A step only wakes the views.** `Hub::follow_change` runs under the hub, so it opens no pass there. It leaves a note, and wakes the task of the count. That task, or a window or a bulk change that comes first, takes the view to the newest state.
- **Steps are joined.** While a count runs, a view goes on to the newest state at most every 50 ms, and less often as long as its pass gets nothing done in that time, down to once a minute. A count that is done goes on at once. So 1,000 steps in a row leave the count its time. A window waits at most 2 seconds for the newest state.
- **Views with one filter go through the same states.** The passes share what two views with one filter have found at one `rev`, and with it what is kept. When each view left out other states, a record that one tab had listed could go without a word because of the pass of another tab (found by the random test). So the states to which one of them has come are stops for all the others: `Route` in `session/filter/follow.rs`.
- **One moment for each answer.** A window takes the state at its start, with its `rev`, and keeps it to its last part, also when a step comes in between. `rev` is read under the hub, so no answer names a state whose `changes.updated` was not told before.
- **What is told of a count.** After a step nothing is told until the pass has looked at what differs. A count that is `done` is only told when it is that of the newest state. After each state that a view has come to, one count is told, also with the same numbers, as in the demo server. When steps come without a pause for half a second, the tab gets what was counted a moment ago, as a count that is not done. A count that was stopped is told once more with `cancelled` when a step has changed it.
- **`kept` ends with Discard all.** `Applied` does not say which step it was, so it is read off the state: no change is left, there is something to undo and nothing to do again. Reverting the only change looks the same and ends it, too.
- **Changes over one container are shared.** All views of a container at one `rev` have one `Laid`: it lists the new records, and 250 tabs must not each have that list.
- **A row that is gone.** A window that starts at a new record that is not there any more starts at the record that its id names, without it when going forward, and at the start of the container when the id names none.
- **Bulk changes.** Without a filter `bad_request`, as in the demo server. A count that was done before the last step is waited for; every other one that is not done gives `counting`.
- **An export over a save.** `replace_saved` ends the views and their windows and leaves the exports, their passes and the index that they wait for. `Files::let_go_of_saved` follows it, in the place of `let_go_of_file`.
- **A file of lines whose last line has no end.** When it grows and a change needs that line, the file counts as changed. The growth is taken in while no step is made, or a step could be about a line that has just gone on.
- **Long records in `marks`:** one room for all, see "Measured".

## The order of the locks

`in_one_step`, `steps`, `trees_turn`, the turn of a view to follow, the hub, and behind it what is only held for a moment: the pass and the count of a view, `now`, the disk of a file, the passes. Written into `files/hub.rs`.

## Task 1: windows, counts

- [ ] `tests/changed_views.rs`: `each_kind_is_seen`, `two_tabs_see_the_same_records`, `a_window_that_waits_goes_on`, `one_edit_never_restarts_a_count`, `one_edit_after_a_bulk_change`, `a_stage_and_its_rest_follow`, `an_index_still_answers`, `growth_with_changes`: inputs and results as in the plan
- [ ] `tests/windows.rs`: `a_rewritten_file_says_changed`
- [ ] added: `windows_equal_those_of_a_new_view`: random steps of three tabs with filters, lists and stages; each window is compared with that of a view that is opened anew at the same `rev`, and with a model
- [ ] added: `a_window_starts_at_a_new_record`, `a_row_that_is_gone_leads_to_its_neighbour`, `a_place_leads_to_a_row_with_a_filter`: ids, fractions and numbers, both directions
- [ ] added: `what_is_kept_ends_with_discard`, `a_step_while_a_view_is_opened`, `a_stopped_count_is_put_right`, `a_record_is_opened_as_it_looks_now`
- [ ] Commit `feat: keep views right after a change`

## Task 2: bulk changes

- [ ] `a_bulk_change_needs_the_whole_count`, `a_view_that_is_behind_cannot_bulk`, `a_million_records_change_at_once`, `hostile_views`: as in the plan
- [ ] added: `a_bulk_change_says_where`, `a_bulk_change_that_cannot_be_read`, `bulk_changes_count_what_a_model_counts`: random bulk changes, each count and window against a model
- [ ] added: `a_burst_of_steps_starves_no_count`: 1,000 steps, 1 ms apart, while a count runs; the count goes on, and the old states are gone afterwards
- [ ] added: `nothing_hangs`: many tabs with steps, windows, openings and closings at once
- [ ] Commit `feat: take bulk changes`

## Task 3: an export and a save

- [ ] `an_export_goes_on_over_a_save`; `an_export_ends_with_its_file` stays
- [ ] Commit `feat: let an export outlive a save`

## Task 4: long records

- [ ] One room in `laid.rs`; measured with and without it
- [ ] Commit `perf: hold few long records while changes are looked at`

## End

- [ ] Take each guard out once and see a test fail
- [ ] The events, their order and numbers beside those of the demo server
- [ ] After r is merged: the merge of `origin/main`, all checks, one push, the report
