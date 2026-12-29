# bigjson phase 3, package p: task list

**Package:** "Package p: Bulk preview, exports and the profile in the server" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-p-outputs`.

**Goal:** what leaves the server besides rows is right with pending changes: previews, exports, queries, the list of changes as a file, the profile.

**Files:** `PROG/src/session/{bulk,query,export}.rs`, `PROG/src/files/profiles.rs`, `PROG/src/export.rs`, `PROG/src/export/command.rs`, `PROG/tests/{bulk,export,queries,export_command}.rs`. **Places outside of them:** the two points from the review of e (`CORE/src/save/ordered/{work,tests}.rs`); in `CORE/src/overlay/changes.rs` and `changes/bulk.rs` one way in to what is there already (what a bulk change makes of one record, and the whole text of a change); `session/changes.rs` lets this package use what it writes for `change.list`; one new text in `exporting.toml`.

## Decision left to the package

- **The profile does not wait for a second undo.** While one is taken, further steps are only noted, and one more is taken at its end. So a burst costs two at most.

## Further decisions

- **One state for all that leaves.** An export and its preview take the `Moment` once, when the request is worked on: with a filter from `Filter::again_at`, without one from `Files::moment`. The choice, the texts, the new records and the numbers of what was left out are of this moment.
- **`Taken` holds the moment.** The command gives it that of the file on the disk.
- **A table without a query waits for the profile of now.** Its columns come from there, and after a bulk rename the old one would name a field that is gone.
- **What the filter could not test** is counted as the records look now: a record marked deleted is not among them, and one that has grown above the limit is.
- **An export that ends with `too_large`** says that a record has too many pending changes. No file stays.
- **The preview of a bulk change shows the first three of the set**, as the spec and decision 18 say, whether or not they have the field. Rows marked deleted or only kept are passed over; it looks at 1,000 rows at most and for 2 seconds, and says then what it has.
- **It uses the code of the change itself:** the same function works out the splices, and where the value stands is asked of it, too. So names that come twice, positions from the end and broken records mean the same in both.
- **A record above 64 MiB** has the same text before and after, because the change leaves it as it is.
- **It shares the place of the export preview** in `Typed`: a tab has one of the two at most, and the page has one dialog at a time.
- **`changes.export` writes what the program holds.** Of a value that was replaced it holds the first 400 characters, so `before` is cut there as in the list, and ends with `…`. All other texts are whole.
- **The profile of a list inside the file** is taken again when somebody has asked for it before. The others are taken when they are first asked for, as they look then.

## Tasks

### 1. Exports with pending changes (`export.rs`, `session/{export,query}.rs`)

- [ ] `a_filter_and_the_text_are_of_one_state`: a filter that finds a record by its new value; the export writes the new value. Seen to fail first
- [ ] `an_export_has_the_changes`, `an_export_keeps_the_state_it_began_with`, `an_export_never_writes_over_an_open_file`, `the_command_knows_no_changes`: inputs and results as in the plan
- [ ] added: `a_preview_is_the_start_of_the_export` with changes, all formats, with a filter and without
- [ ] added: `a_record_with_too_many_changes_ends_an_export`: `too_large`, its sentence, no file
- [ ] added: `what_cannot_be_tested_is_counted_as_it_looks`
- [ ] Commit `feat: export records with pending changes`

### 2. The preview of a bulk change (`session/bulk.rs`)

- [ ] `a_preview_shows_the_first_three`, `a_preview_of_a_wrong_action`, `a_newer_preview_ends_the_older`, `the_preview_is_what_the_change_does`: as in the plan
- [ ] added: `a_preview_while_it_counts`, `a_preview_ends_in_time`, `a_preview_of_a_large_record`, `a_preview_without_a_filter`
- [ ] Commit `feat: show what a bulk change does`

### 3. The list of changes (`session/bulk.rs`)

- [ ] `the_changes_leave_as_json`: as in the plan
- [ ] Commit `feat: export the list of changes`

### 4. The profile (`files/profiles.rs`)

- [ ] `the_profile_follows_a_bulk_change`, `a_profile_is_of_one_state`: as in the plan
- [ ] added: `a_whole_profile_stays_whole_with_deleted_records`, `a_table_has_the_columns_of_now`
- [ ] Commit `feat: take the profile again after a bulk change`

### 5. From the review of e

- [ ] The case "items, not in the middle"; `checked_sub` with an error
- [ ] Where 632 MB come from. Commit `test: …`, `fix: …`

## End

- [ ] The previews of the demo server and the program side by side, for j
- [ ] Speed without changes, before and after; the peak of memory with one and two bulk changes, records of 1 KB and 15 MiB
- [ ] Take each guard out once and see a test fail
- [ ] The merge, all checks, one push, the report
