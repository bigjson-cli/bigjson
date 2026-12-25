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
| `an_index_that_is_too_large_is_given_up` (added) | a field that takes more than half of its chunks, asked for with another one | `failed` with the sentence, not in the state; the other one is `ready` |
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

The first four in `tests/indexes.rs`, the next two in `tests/switching.rs`, the last one in `tests/storage.rs`.

Commit: `feat: keep indexes on fields right when files and sessions change`

## Task 4: rebuilding

| Test (`tests/indexes.rs`) | Input | Result |
|---|---|---|
| `rebuilding_reads_the_file_again` | lines and a field indexed; then, with bigjson running and after a new start, a change in the middle that moves line starts and changes values, with size and time put back; a filter; `index.rebuild` | before: a wrong count is possible and not judged; after: records, numbers, windows and counts are those of a new bigjson without a session; views answer `not_open` |
| `rebuilding_during_a_build` | held at a gate | one index at the end, and nothing of the old one |
| `a_folder_that_cannot_be_cleared` (Unix, as another user than root) | permission taken away | `write_failed`; the old state is read as before |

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
- **A file that has changed on the disk and was not read again** gets no answer from its indexes, and nothing is built: they are about the file as it was.
- **A stopped index goes on after a new start.** The state of a session has the fields and not whether the user has stopped one.
- **An index that is too large** is shown as `failed` until the file is closed, and is not remembered.
- **An index on a container that has become too small** stays in the state, and is neither built nor listed.
- **Damage** is looked for when a filter has ended: then the indexes hold fewer chunks than before. It is repaired once for each container of an open file.
- **`indexes` of a file** is what lies on the disk, with the part that serves all fields, as in `storage.get`.
