# bigjson phase 3, package `3-fix`: task list

**Package:** the first and the fourth point under "Held faults" in `docs/HANDOFF.md`, and the three tests of the last one. Branch `claude/p3-fix-moved-edit`.

**Goal:** an edit belongs to the member that was edited. When that member cannot be named any more, the edit rests and is told as resting. It never moves to another value.

## The cause

A text that a bulk change has brought is named by the number of the change, the place in its text and the object around it (`Part::of_bulk`), because the text can come back as a new member. When the old deletion is taken back, the bulk change puts its text into the other member of that object, and that one has the same name now. `Text::place` takes the newest name that is there, so the edit goes to the other member, although its own one still has its older name.

The fourth fault is of the same kind, but has another cause: a value keeps 32 names, so the name by which the text is somewhere else can be lost, and then `Text::place` takes the name of the first value.

## Decisions

- **What a text has taken the place of** is a part of its name. Two texts of one bulk change in one object are two values when each has taken the place of a value of its own and these are not the same. This holds for all that is inside of the text, too, and for what later bulk changes put into it.
- **A text that is a new member** goes on being the value that was edited, as before: `an_edit_stays_when_the_old_value_is_back` and `an_edit_stays_with_a_value_that_was_new` stay as they are.
- **Lost names.** An edit whose value has more names than are kept rests when only the first name is left and an earlier bulk change has a text of its own there as a new member.
- **The model** of the tests had the same rule, and so the same fault. It learns the new one, with all names and without a limit.

## Tasks

- [x] 1. The five steps as a test that fails; the cause
- [x] 2. The mend, in the core and in the model
- [x] 3. The fourth held fault
- [ ] 4. 20,000 runs of 200 steps in the core; 2,000 seeds of `web/contract/changes.test.ts`; the demo server
- [ ] 5. The three tests
- [ ] 6. The bench `overlay` before and after
- [ ] 7. Each guard out once; merge `origin/main`; all checks; one push; the report
