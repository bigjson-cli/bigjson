# Phase 3, package j-edit: task list

**Package:** the part "editing in the real page" of "Package j: Joining" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-j-edit`. Beside it run `j-same` (contract tests) and `j-save` (saving and leaving).

**Goal:** a person can edit in the real page on the real program, by keyboard and by pointer, and the four rules hold in a second tab.

## Decisions left to the package

- **Which tests of other packages are not repeated in the real page:** the refusals of each change, the order of answers and events, the random models, hostile names in each single place of the drawer and the dialogs: unit tests hold them. The real page gets one walk through each way, and what only the program can answer.
- **`Session.canEdit` stays.** All that changes records asks it. It says "not with `--read-only`, and not before the server has answered".

## Tasks

- [ ] 1. Offer editing again: the constant, the variable, the field `editing` of `hello`; the texts. Pushed at once.
- [ ] 2. `editing.spec.ts`: the table of the plan.
- [ ] 3. The four rules in two tabs, each with a filter, and an edit while the other one counts.
- [ ] 4. `bulk.spec.ts`: `a million records`, `the preview is what happens`.
- [ ] 5. `keys.spec.ts`: each new key does what the dialog says.
- [ ] 6. What the packages left: rows and places, editor and names, bulk, screen readers.
- [ ] 7. Section 21 of the UI reference.
- [ ] 8. The seams that nothing uses, after a look at what is on `main` then.
- [ ] 9. Each guard taken out once. `origin/main` merged, all checks, one push, the report.

## Results

