# bigjson phase 3, package `3-fix`: task list

**Package:** the first and the fourth point under "Held faults" in `docs/HANDOFF.md`, and the three tests of the last one. Branch `claude/p3-fix-moved-edit`.

**Goal:** an edit belongs to the member that was edited. When that member cannot be named any more, the edit rests and is told as resting. It never moves to another value.

## The cause

A text that a bulk change has brought is named by the number of the change, the place in its text and the object around it (`Part::of_bulk`), because the text can come back as a new member. When the old deletion is taken back, the bulk change puts its text into the other member of that object, and that one has the same name now. `Text::place` takes the newest name that is there, so the edit goes to the other member, although its own one still has its older name.

The fourth fault is of the same kind, but has another cause: a value keeps 32 names, so the name by which the text is somewhere else can be lost, and then `Text::place` takes the name of the first value.

## Decisions

- **What a text has taken the place of** tells one text of a bulk change from another. `Names` has beside the names where the text stands in which the value began (`Brought`), and that has the names of the value whose place it took and those of the object around it. Two of them can be one value unless each began at a value of its own and these are two (`Names::can_be`). So it holds for all that is inside of the text, too, and for what later bulk changes put into it. An object of the file is told by its name alone, so most texts keep nothing more.
- **A text that is a new member** goes on being the value that was edited, as before: `an_edit_stays_when_the_old_value_is_back` and `an_edit_stays_with_a_value_that_was_new` stay as they are.
- **Lost names.** An edit whose value has more names than are kept rests when only the first name is left and an earlier bulk change has a text of its own there as a new member.
- **The model** of the tests had the same rule, and so the same fault. It has the new one now, with all names, with a text for each of them, and without a limit.
- **The demo server** had a part of the fault: an edit inside of a text that a bulk change had brought. Its value now knows whose place the text took (`isSamePlace`).
- **What stays different in the demo**, as before this package, and moves nothing to a member that had nothing to do with it: `{"cost":1}`, a bulk change adds `price`, another one sets it, an edit, and the first is taken back: the edit rests in the demo and stays with `price` in the program. And `cost` renamed to `price`, set by a bulk change, edited, and the rename taken back: the edit is at `cost` in the demo, and at the new `price` in the program (`an_edit_stays_when_the_old_value_is_back`).
- **A hook for the tests**, `index_waits`, counts the requests that wait for the index: without it nobody can see that a request waits.

## Tasks

- [x] 1. The five steps as a test that fails; the cause
- [x] 2. The mend, in the core and in the model
- [x] 3. The fourth held fault
- [x] 4. 40,000 runs of 200 steps in the core, and 2,000 seeds of `web/contract/changes.test.ts`: no difference; the demo server mended
- [x] 5. The three tests
- [x] 6. The bench `overlay` before and after: the times differ by up to 30 % from run to run, so the instructions were counted, too: at most 1.8 % more in one part
- [x] 7. Each guard out once; merge `origin/main`; all checks; one push; the report
