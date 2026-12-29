# bigjson phase 3, package "answers": task list

**Package:** what the owner decided on 2026-12-29 about editing: the points 1, 2, 3, 4, 5, 8 and 9 under "Decisions of the owner" in `docs/HANDOFF.md`. Branch `claude/p3-answers`. The fields stand in sections 10 and 12 of the design spec.

**Goal:** a rename on the screen renames the member that was clicked; the drawer says which changes Save leaves out; a draft of a new record outlives the record beside it; no edit reaches another record that has the same id since a reload or a save.

Work is test-first. Each guard is taken out once by hand, and a test has to fail.

## Decisions

- **One member** (point 1). A rename with `nth` belongs to the value of the member that it found, as every other change does, so undo, redo and revert need nothing more: made again, it renames the member of that value and no other. The name that the object has already is looked for among all members, also those of the old name.
- **An empty `path`** renames the record that `id` names, and only that one, with `nth` or without: the id says it, and the page cannot know how many members of a large object have the name. An `nth` beside it that is not the place of this record contradicts the id, and gives the error of a path that is not there.
- **A change rests** (point 2) when its value or its record is not there in the state of now: the list or record around it is gone or marked deleted, the value went with a text that took its place, or the new record is gone. It is found out when the list is asked for, from the same places by which a change is made again. So undo and redo need nothing for it, and nothing is kept.
- **A bulk change rests** when its list is gone, or when no record of its set is there any more.
- **A rename that does nothing because its name is taken again** has its value, so it is not marked: the sentence would be untrue. It goes into the report.
- **An error while it is looked for** marks nothing: the list has to come also when the file cannot be read.
- **`rev`** (point 8). The page keeps with each record of a window the `rev` of the answer that brought it, and with the entries of the list that of theirs. It takes the number when the user begins: when a menu, a field, an editor or the drawer is opened on it, and not when the request goes out.
- **The program** compares it with `first_rev`, once more in the moment in which no other step can be made. Without the field all is as before.
- **The nearest place** (point 3) is that of the record above that is still there, by what the server says of the places that a view keeps, else the start of the list. The page asks the server to keep up to 100 records above. When none of them is left, the place is the start when nothing else stood above, and else that of the record beside the top of the screen. The same holds when the record beside is a new one that another tab takes back: it is gone before the save.
- **An open editor over a save** gets the number of the new state from the page: one more than the last one of the old state. A save makes one step, and the answer has no number. So g1 has to begin the new state with exactly that one, as `goes_on_after` does.
- **A member in the first of two objects with one name** cannot be named by a path. There the menu opens the record as JSON, as `Enter` does.

## What was built otherwise than planned

- Tasks 1 and 2 share the places by which a change is made again, so they are one commit: `feat: rename one of several members, and say which changes rest`.
- The shared cases are histories, `crates/bigjson-core/tests/edits/histories.json`, written by the core. For them the demo had to learn that a rename rests while its name is taken, and that a bulk change names a value by its object.
- `draft_lost` stands without its full stop: one sentence alone has none (style guide, rule 10), and the test of the texts asks for it.

## Tasks

- [x] 1. Core: `nth` in `NewChange::Rename`; tests in `usage_overlay.rs`
- [x] 2. Core: which changes rest
- [x] 3. The plain model of an object as a list of members, at least 100,000 histories
- [x] 4. Protocol and program: `nth`, `rests`, `rev`; `cargo protocol-types`; tests in `session/changes.rs` and `tests/changes.rs`
- [x] 5. Texts: `draft_lost`, `no_room`, the line in `pending`, `folded` and `unfolded`
- [x] 6. Demo: the same three fields, by shared cases
- [x] 7. Page: `nth` and `rev`, the mark in the drawer, the draft of a new record
- [x] 8. Two tabs, records of equal length, a save and a reload in between, at least 1,000 random histories
- [x] 9. Each guard out once; merge `origin/main`; all checks; one push; the report
