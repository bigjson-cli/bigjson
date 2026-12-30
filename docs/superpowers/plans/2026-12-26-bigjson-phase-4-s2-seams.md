# Phase 4, package s2: Seams in Rust

**Goal:** the messages, the limits and the state of a session have what the phase needs, and a pass counts kinds.

**Files:** those of the map in the [plan](2026-12-26-bigjson-phase-4-schema.md). Beside them `check: None` in `crates/bigjson/src/files/switch.rs` if a place is written out there, and one line in `crates/bigjson-core/src/profile/fields.rs` for the constant that is there twice.

**Decisions left to the package:** none in the plan. Points found while reading the pass, the views and the sessions of phase 3, and what is done:

| Point | Decision |
|---|---|
| `Notes` holds the kinds of a whole chunk in the plan. A record that is marked deleted, one that is not tested to its end, and a text of an earlier moment must not leave theirs there | `Notes` is about one record. The pass clears it before each question, and adds it to the chunk when it knows that the record counts |
| A chunk that was counted is changed by a `Board`, which is dropped when a job fails | The sums of the kinds are in the `Board` and in `Checked`. A cancelled test leaves nothing behind, because its board goes with it |
| Which old texts are asked again | Those of the records that differ, at the moment at which the chunk was counted, and only when the chunk has kinds. A filter asks none |
| An old text has other kinds than those that were counted | The file has changed under the pass: `Error::Changed` |
| `Tally` is added and taken off in three places | The kinds stand in it, so nobody can forget them |
| Records that are not in the file keep their verdict while their text is the same. To keep the kinds of each beside it would take up to 4 KB for each of 100,000 | They have one sum. The old text of one that goes or changes is asked once more; it is still in memory |
| `whole_chunk` can answer a record that has kinds | It must not: such a record belongs to `open`. The words of the trait say so |
| The record of another kind of file | Its place loses the check, as it loses the stages |
| Which places are work of the user | Those with a tree or an own schema. Only for a tree the user is told that it had no room, as before: the plan has no sentence for a schema |

**Tasks**

- [ ] Task 1: the messages and the limits. Commit `feat: add the messages of the schema check`
- [ ] Task 2: a pass counts kinds. Commit `feat: let a test note kinds that a pass counts`
- [ ] Task 3: the session keeps a check. Commit `feat: keep the schema check of a list in the session`
- [ ] The seams of the server and the page, tried in a scratch copy; the plan corrected. Commit `docs: correct the seams of phase 4 after a trial on phase 3`
- [ ] The benches `cond` and `stages` before and after, all checks on the tree merged with `main`, push, report
