# bigjson phase 2x, package h: Field indexes in the server — Task list

**Goal:** the user indexes fields of a file in a session; filters use what is there at that moment, and stay right whatever happens to the file, the index and the session.

**Spec:** sections 8a, 12, 14a, 17 and 20 of the [design](../specs/2026-12-23-bigjson-design.md). Seams and rules: the [plan](2026-12-24-bigjson-phase-2x-sessions-and-indexes.md). Binding as well: the notes from [wave 2](2026-12-24-bigjson-phase-2x-notes-from-wave-2.md), [wave 3](2026-12-24-bigjson-phase-2x-notes-from-wave-3.md) and [wave 4](2026-12-24-bigjson-phase-2x-notes-from-wave-4.md).

Each task: write the tests, see them fail, write the code, see them pass, run the checks, commit. A rule that the code keeps already is broken once by hand. Tests marked "added" are not in the phase plan.

## Files (all in `crates/bigjson/`)

| File | What changes | Task |
|---|---|---|
| `src/files/indexes.rs` (new) | The indexes of an open file: what is wanted, the build, what filters are served, what the pages are told; the open `FieldIndexes` of all folders, and their room | 1 to 5 |
| `src/session/indexes.rs` (new) | `index.{list,create,stop,delete,rebuild}` | 1, 4 |
| `src/files.rs`, `src/files/{hub,track,passes,watch,restore,switch}.rs` | When a file gets its indexes and when they end; `OpenFile::indexes`; who is told | 1, 3, 4 |
| `src/session/filter.rs`, `src/session/requests.rs`, `src/session.rs` | `whole_chunk`, `unindexed`, the new requests | 1, 2 |
| `src/session/{saved,storage,switch}.rs` | Room that is given back | 3, 5 |
| `src/server/testing.rs` | The least size of a container, and the room, for tests | 1 |
| `tests/indexes.rs` (new), `tests/{filter,requests,sessions,storage,switching}.rs` | The tests | 1 to 5 |

## Task 1: building

| Test (`tests/indexes.rs`) | Input | Result |
|---|---|---|
| `a_field_is_indexed` | `index.create` with `level` | `building`, a growing `share`, `ready` with `bytes` and `builtAt`; at most 10 events a second, the last one is there |
| `an_index_is_there_after_a_new_start` | stop, start | `ready` at once; no chunk is read, as the `PassGate` tells |
| `half_an_index_goes_on` | stopped at a gate, a new start | it goes on, and reads the rest only |
| `what_is_refused` | no session; a small file; a container in a line; 17 fields; a path that starts with `[]`; `level ==`; no room | `no_session`; `index_refused` with a sentence each |
| `a_field_in_a_list_indexes_the_list` | `items[].price` | an entry `items` |
| `a_file_tells_its_indexes` | build, delete, rebuild | `files.updated` with `indexes`, once when a build ends and not for each piece; without the field; with it |
| `stopping_and_deleting` | `index.stop` and `index.delete` while it builds and after it | `stopped`, used; gone from the list, the state and the disk |
| `a_build_leaves_room_for_filters` | a build held at the gate, a filter with a window | the window is answered while the build runs; both end |
| `the_records_tell_their_size_and_time` (task 4 of the plan) | `index.list` for the file, for `orders`, for a small file, without a session | `bytes` and `builtAt` of each; 0 and `null` twice |
| `an_index_that_is_too_large_is_given_up` (added, `src/files/indexes.rs`) | one of two fields was given up by the build | `failed` with the sentence, not in the state; the other one is `ready`, and goes on |
| `an_index_needs_room` (added) | room for nothing, and for a part | refused at once, or `failed` with the sentence |
| `a_later_field_joins_the_build` (added) | a second field after three chunks | each of the other chunks is read once for both |
| `a_page_hears_when_its_records_are_saved` (added) | `session.create` with an open view | `index.updated` with the size of the record index |
| `a_folder_has_its_indexes_open_once`, `a_reader_can_be_taken_back`, `what_was_found_before_a_change_is_of_no_use`, `a_pass_that_nobody_wants_ends`, `a_folder_that_was_given_up_takes_nothing`, `a_field_needs_little_stack` (added, `src/files/indexes.rs`) | what cannot be seen from outside | as their names say |
| `two_builds_at_a_time` (added) | three files, a build in each, held at the gate | two have begun; the third follows |

Commit: `feat: index fields of a file in a session`

## Task 2: filters

| Test (`tests/filter.rs`) | Input | Result |
|---|---|---|
| `an_index_changes_no_answer` | 30 conditions on a file with mixed types, before an index, while it is half built, and after | equal counts, `ticks`, windows from both ends and exports |
| `an_index_reads_nothing` | `level == "error"` with a complete index | `fromIndex` 1 except for the last chunk; the count of read chunks is 1 |
| `one_index_serves_while_another_is_built` | `level` ready, `ts` held at a gate; a filter on both | the right count; fewer records are read than the file has |
| `what_could_be_indexed` | filters on indexed and other fields, on `$line`, on 6 fields; without a session | `unindexed` with the right ones, at most 4; without a session too |
| `a_damaged_index_is_repaired` | a byte is changed on the disk | the right count; the index is built again, once |
| `a_condition_does_not_stay_with_a_thread` (added, `src/session/filter.rs`) | a filter that an index answers, with a few records left to read; closed | the condition is gone |

Commit: `feat: answer filters from the indexes on fields`

## Task 3: changes

| Test | Input | Result |
|---|---|---|
| `an_index_follows_a_growing_file` | 3 chunks are appended, under an open filter | the count is right at the end; the index grows; then the same after a new start |
| `a_changed_file_gets_new_indexes` | changed in place, then `file.reload` | the old index answers nothing any more; the new one is built without a request |
| `a_list_in_a_changed_document_is_indexed_again` | indexes on `orders` and on the list of its third record; then a longer first member and `file.reload` | the first one is built again, the second one is dropped |
| `another_kind_gets_none` | `file.reload` with `as` | the indexes are deleted; the list is empty; a field that is indexed after that gives the result of the pass |
| `a_switch_ends_the_builds` | `session.open` while it builds | no file of the old session is open or written any more; back in it, the build goes on |
| `a_session_from_a_session_builds_its_fields` | `create` with `current` from a session with a ready index and one that is being built, under an open filter | the old build ends and nothing is written to the old folder any more; the fields are built in the new one; the count is right before, during and after |
| `a_file_that_is_closed_takes_its_indexes_along` | `file.close` | the folder is gone, the room is free |

| `an_index_that_the_session_does_not_name_goes` (added) | the state of before a field was indexed | the other index is used; this one is gone, and its room is free |
| `an_index_waits_for_its_file`, `a_list_in_a_changed_file_is_read` (added) | a change in place without a reload; the same file again | the file is read; the indexes answer again |

The first four and the last three in `tests/indexes.rs`, the switching ones in `tests/switching.rs`, the closed file in `tests/storage.rs`.

Commit: `feat: keep indexes on fields right when files and sessions change`

## Task 4: rebuilding

| Test (`tests/indexes.rs`) | Input | Result |
|---|---|---|
| `rebuilding_reads_the_file_again` | lines and a field indexed; then, with bigjson running and after a new start, a change in the middle that moves line starts and changes values, with size and time put back; a filter; `index.rebuild` | before: a wrong count is possible and not judged; after: records, numbers, windows and counts are those of a new bigjson without a session; views answer `not_open` |
| `rebuilding_during_a_build` | held at a gate | one index at the end, and nothing of the old one |
| `a_folder_that_cannot_be_cleared` (Unix, as another user than root) | permission taken away | `write_failed`; the old state is read as before |
| `an_index_that_cannot_be_deleted_is_no_index` (added, needs root) | files of another user in a folder where everybody may make some | the same, though the first try looks well |
| `rebuilding_follows_no_link` (added, Unix) | links with the names of the files with which that is tried out | what they lead to is untouched |

Commit: `feat: rebuild the indexes of a file`

## Task 5: storage

| Test (`tests/storage.rs`) | Input | Result |
|---|---|---|
| `room_comes_back` (added) | an index in each of two sessions; `storage.clear` with `unused`, `session.delete`, a duplicate, `index.delete` | the room is what lies on the disk each time |

Commit: `feat: give back the room of deleted indexes`

## Decisions left to the package

- **When a running pass takes a new reader:** at its next chunk after the set of indexed fields has changed: when a build has begun, when a field was deleted, when the indexes were opened, and when they are no longer of this file. A reader sees by itself what is built after it was made, so nothing more is needed when an index becomes `ready`. It is made on the thread of the pass, which has the stack for that.
- **Builds are joined.** A container has one build for all its fields. A field that is asked for later joins it: the pass begins anew with all of them, passes over what is there, and reads each of the other chunks once.

Further decisions:

- **What a filter keeps.** Its test has a place for the reader and not the reader itself. So whoever ends the indexes of a file takes all readers back at once, also those of kept results, and no `Passes::forget` is needed when a session is made from open files: the open filters go on.
- **One `FieldIndexes` for each folder and container.** All that are open are known in one place, also those that only a thread at its last chunk still holds. Opening one that is still held gives the same one. A session is left, and its lock given back, when none of its own is held any more.
- **A file that has changed on the disk and was not read again** gets no answer from its indexes, and nothing is built: they are about the file as it was. The open file itself remembers the change, so a container that is asked for later, and a session that is made from the open files, begin with it.
- **A change that nobody has noticed yet.** A build reads whatever is there and seals it for the file as it was opened. So when a build has ended, was stopped or was dropped, and has read chunks, the file is compared with the opened one before anything is `ready`. The same, or more at its end, is fine. Otherwise the field files of the container are deleted. What counts are the chunks that builds have begun to read, which only go up, and not those that are there: a deleted field or a damaged chunk would make room for new ones that nobody has compared. What remains, each time only when the file gets the same bytes and the same time again:
  - the program is killed between the change and the comparison;
  - a thread of a dropped pass ends its last chunk after the comparison;
  - there and back within one build: the file changes, chunks are read, and the old bytes and time are back before anybody looks. The comparison then says the same, `ready` is told, and the wrong count stays, also after `file.reload`. This is accepted as a limit.

  To close the first two, the library would have to compare the file before it seals each chunk. To close all three, it would also have to know more than bytes and time, such as the time of the last change of the state of the file (`ctime`), which cannot be set back.
- **A copy in the session that differs from the open file in anything but its time** gets no index of what is open: the build says at once that the file has to be reloaded. A copy that is only longer is refused, too.
- **A stopped index goes on after a new start.** The state of a session has the fields and not whether the user has stopped one.
- **An index that is too large** is shown as `failed` until the file is closed, and is not remembered.
- **An index on a container that has become too small** stays in the state, and is neither built nor listed: the list can be large in the next version of the file. As soon as that is found out, it gives its turn back and its files are deleted, because no page shows them.
- **Damage** is looked for when a filter has ended: then the indexes hold fewer chunks than before. It is repaired once for each container of an open file.
- **Whether old indexes can be deleted is tried out first,** with a file of its own in each folder. `IndexFolder::clear` gives a folder up also when it fails, so without this a refused `index.rebuild` would cost the indexes that are there.
- **What was found out belongs to one state.** Each answer about open indexes carries a number that changes when they are taken back, so a thread that has looked at the disk before a switch changes nothing after it.
- **An index that the session does not name** is deleted when the indexes of its container are opened. When the session names none for the file, all are deleted before the file is opened. When it names only those of other lists in the document, the rest go when somebody filters their list or asks for its indexes: the name of a folder does not say which list it is for. A crash can leave one between the making of its files and the writing of the state, and nobody else would give back its room.
- **A changed file: first the passes end, then the pages hear of it.** It was the other way round (`src/files/watch.rs`), so a filter that a page opened on hearing of the change could be ended without a last count. It failed in 5 of 100 runs of `a_changed_file_gets_new_indexes`, and in none of 100 since.
- **The names of a list** that is indexed are looked for after the answer to `index.create`: that can read much of a document.
- **The end of a build in line.** `index.updated` has a topic of its own for tabs that read slowly: a newer event takes the place of an older one, but one that says that nothing is being built any more gives way only to another such one.
- **The answer to `index.rebuild` comes before the old build has ended.** The answer goes out in the step in which the new file takes the place of the old one, so that no event about the new one comes before it. The old build then ends within the chunk it is at. `rebuilding_during_a_build` failed now and then because it opened its gate in between; it waits for the first chunk of the new build now.
- **An index of a list is `ready` after a new start only with all its chunks.** Only the last chunk of a file of lines is never kept.
- **A file that goes on growing:** its new chunks are indexed at once, but count only up to the size that was saved last, at most once a minute (design spec, "Lost growth"). Until then a filter reads them, although the index is `ready`.
- **`indexes` of a file** is what lies on the disk, with the part that serves all fields, as in `storage.get`.

## Measured

On a cloud machine with 4 virtual cores (Intel Xeon, 2.1 GHz; three threads work for the passes), Linux, release build, a file of 10 GB from `cargo xtask gen --dataset events` (29,533,087 records), deleted afterwards. Times of filters are `elapsed` of `view.count`, one run each.

| | |
|---|---|
| Building `level` and `ts` together | 10.8 s |
| Highest resident memory during the build | 35 MB (27 MB before) |
| Size of `level`, of `ts`, of all with the records parts | 30 MB, 923 MB, 1,079 MB |
| Both indexes `ready` after a new start | with the first answer, 8 ms after the connection |

| Filter | Without an index | With | With, nothing in the memory of the system |
|---|---|---|---|
| `level != "info"`, 2,540,762 matches | 9.0 s | 152 ms | 199 ms |
| `ts >= 2026-12-15T10:00 and ts < 2026-12-15T10:05`, 116 matches | 10.4 s | 109 ms | 187 ms |

**Filters without an index are as fast as before.** Five filters on 1 GB, without a session, the median of five runs each, the start commit against this branch: 132 and 132 ms (`level == "error"`), 748 and 736, 742 and 748, 119 and 121, 160 and 160. The first version was up to six times slower: a value that lets go of the condition when it is dropped was made and dropped for each record. `a_thread_keeps_a_condition_through_a_walk` (`src/session/filter.rs`) fails with that.

The review measured filters that test every record on another machine: 400 MiB of events, two series of 24 rounds in turn. Medians in ms:

| Filter | Start commit | First version (35bfd33) | With one question less for each record (2466781) |
|---|---|---|---|
| `latency_ms > 900` | 314 | 326 | 323 |
| `level != "info"` | 295 | 307 | 301 |
| `level == "info" and "lock"` | 288 | 301 | 297 |

So 2 to 3% remain, and are accepted. Selective filters are equal.

## Tests that say nothing on some machines

`an_index_that_cannot_be_deleted_is_no_index` needs root, because only root can give a file to another user. Elsewhere it prints `This test needs root` and passes.

## How the rules were tried

29 rules were broken by hand, one at a time, in a copy of the repository, among them: two builds at a time, readers that are taken back, one open index for a folder, the room that comes back in each of three ways, the pause of a changed file, the wait for builds at a switch, damage that is repaired once, the order of what is refused, and the clearing for another kind. 26 were seen by a test at once. For two more, tests were added: the pause (`a_list_in_a_changed_file_is_read`) and the wait for the index of a document (`a_list_in_a_changed_document_is_indexed_again`, by a gate). A link in the place of a probe is guarded twice, and seen when both guards are gone.

After the review, 16 more. 13 were seen by a test. Three are guarded twice, so no test fails when only one guard is broken: that a container which is asked for later knows of the change on the disk, that a session made from the open files does, and that growth wakes the builds. The first two are also caught by the comparison at the end of a build, the third by the end of the index of the records. The tests of the first two failed before the comparison was there.

After the second pass, two more, both seen: that a file which has grown is still the same, and that the reads of a build are counted.

In Chromium, on the release program with the file above and a second one of 400 MiB. This was before the mend of the speed that "Measured" names, so counts without an index took longer than they do now. A slow count offered `Index 2 fields`; that asked for a session, and both fields were built after it, with their progress in the drawer. `Stop` left both at 3%; `Go on` went on; with the other file on the screen, the row of the first one said `indexing level 4%`. After that `level != "info" and path matches …` took 0.7 s, with `· index` and its tooltip. The storage dialog said 375 MB, as the disk did. `Delete` and `Rebuild all…` did what they say. No error in the console.

## For package j

- **The amount in the drawer's footer** ("343 B of 50 GB used") is asked for when a build begins or ends, so it stands still while one runs.
- **After a rebuild, the filter on the screen is counted anew while the indexes are still being built,** so it takes as long as without them.
- `index.updated` comes after the answer to `index.create`, `stop` and `delete` to the tab that has asked, also when it has no view on the container.
- A file that is open but not in the session is refused with a sentence of its own; `refused` says `session` for it.
