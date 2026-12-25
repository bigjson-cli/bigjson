# bigjson phase 2x: what wave 4 leaves for the later packages

Written by the coordinator after the two reviews of e2 (pull request 67). Read it beside the plan and the notes from waves 2 and 3. Where a line says "binding", it is part of the package's brief. The task list of e2 ends with its own notes for h; they hold too.

## Seams, decided by the coordinator

- **`Files::keep_in` is private.** It lives in `crates/bigjson/src/files/switch.rs`, inside `pub(crate) fn make_from_open(&self, next: &Arc<Current>, history, force, cancel, answer)`. The plan's signature could not say which copy stands for which open file, and `None` had no caller. `Files::saved` and `File::{key, index_folder, identity}` are as in the plan.
- **Two files that the map does not have:** `crates/bigjson/src/files/switch.rs` and `crates/bigjson/src/session/switch.rs`. Package h may change both, as far as its tasks need.
- **`busy` has a fourth reason:** the state of the open session cannot be written. Without `force` the server refuses to switch, to leave and to create, and changes nothing. The sentence holds the words " cannot be saved: ", and the page knows the case by them and shows the sentence with "Switch anyway". Never reword it on one side only. With an export or a pipe at the same time, one sentence names both.
- **`session` in `session.save`** and **`changed` in `OpenSession`** are in the protocol. `changed` leaves out a file that was read again.

## h (field indexes in the server), binding

- **A fault under repair:** `fields::tests::a_file_that_grows_during_the_walk` never ended in 2 of 360 runs under load. The session on `claude/p2x-repair-1` looks for the cause in `crates/bigjson-core/src/fields/` and the pass. Until it is merged, give every wait of your own tests a limit, and report a build that does not end after growth; do not work around it.
- `keep_in` runs under the hub and the lock `steps`: open no `FieldIndexes` there and touch no disk. The place is `keep_indexes`, or just after it in `make_from_open`; by then the new state is on the disk and `index_folder()` is the new one. `Making::plan` carries `indexed` and `named` over with new keys, so the fields to build are in the new state.
- End the builds and readers of the old session, and call `Passes::forget`, before `self.leave(&left, &[])`: after it the old lock is free. In `switch_to`, wait for builds beside `is_being_indexed`. An `IndexFolder` does not hold the session's lock; only `Current` does. After 2 seconds a switch goes on, and the lock of the old session is kept until its index thread has ended.
- `index_folder()` has no identity until `keep_indexes` has run, so it cannot be stamped at once. Do not keep `index_folder()` across a reload or a create: ask again.
- `File::identity()` is not always that of the folder: for a copy that the session has for itself it is that of `StandIn`. When `has_other_content` is true, the folder has an identity and no index for the open file.
- Not every open file has a seat: standard input that still arrives, or a file the session has no room for, has none.
- `read_failed` from `session.open` can mean "still held here, try again".
- A file opened from the recent list while a session is open gets a new path inside the session; the page must use the path of the answer. Opening the same one again makes a second copy.
- Refused opens leave index folders that hold only an `identity` file; the "unused" clearing of storage takes them. Count them as what they are when the `Room` starts.

## j (joining), binding

- The banner "This file changed since the session was used" from `changed` (notes from wave 3).
- The spec does not yet say: the question for a state that cannot be saved (14a "Switching", step 2, and the table of errors), `read_failed` for a session that is still held, and that a copy in the cache is copied into the open session. Write the lines through a pull request on the spec.
- `session.create` with `current` can ask twice in a row for different reasons, with one `force` for both. If the state can be written when the question is asked and no longer when `force` arrives, the loss is told only by the event.
- The page knows the "cannot be saved" case by words in a message. A code of its own, such as `unsaved`, would be sturdier; it needs the owner's word, as it changes the protocol.

## Open, not given to a package

- `session: null` without a session does nothing. Spec 12 can be read as "no file is open afterwards".
- A `prefs.set` with `historyUse` that a tab sends during a switch can land in the history of the other session. A field `session` there, as in `session.save`, would cure it.
- A crash during a long copy in `session.create` with `current` leaves an empty named session. The spec builds a new session under `.new-…` until its state is on the disk; that needs a change in `saved_sessions/`, and Windows does not rename a folder with an open lock file.
- `storage.clear` with `copies` also deletes dropped copies that another running bigjson has open, as `--clear-cache` does. The spec protects only standard input.
- Tests that fail by time under load: `row elements are kept for a while` (`scroller.test.ts`), and once two of `filter.spec.ts` ("keeps the record on top", "finds one match at the end") straight after a release build.
