# Phase 3, package j-edit: task list

**Package:** the part "editing in the real page" of "Package j: Joining" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-j-edit`. Beside it run `j-same` (contract tests) and `j-save` (saving and leaving).

**Goal:** a person can edit in the real page on the real program, by keyboard and by pointer, and the four rules hold in a second tab.

## Decisions left to the package

- **Which tests of other packages are not repeated in the real page:** the refusals of each change, the order of answers and events, the random models, hostile names in each single place of the drawer and the dialogs: unit tests hold them. The real page gets one walk through each way, and what only the program can answer.
- **`Session.canEdit` stays.** All that changes records asks it. It says "not with `--read-only`, and not before the server has answered".

## Tasks

- [x] 1. Offer editing again: the constant, the variable, the field `editing` of `hello`; the texts. Pushed at once.
- [x] 2. `editing.spec.ts`: the table of the plan.
- [x] 3. The four rules in two tabs, each with a filter, and an edit while the other one counts.
- [x] 4. `bulk.spec.ts`: `a million records`, `the preview is what happens`.
- [x] 5. `keys.spec.ts`: each new key does what the dialog says.
- [x] 6. What the packages left: rows and places, editor and names, bulk, screen readers.
- [x] 7. Section 21 of the UI reference.
- [x] 8. The seams that nothing uses, after a look at what is on `main` then.
- [x] 9. Each guard taken out once. `origin/main` merged, all checks, one push, the report.

## Results

**Acceptance.** 2: `the four rules hold in a second tab` and `an edit while another tab counts`. 3: `a million records`: 30,859 of 1,000,000 records are set, undone, redone, found again and saved in the page; Node finds only these changed, and in them only this value. 5: `read-only has nothing to edit with`.

**What the packages left**

| Point | Result |
|---|---|
| After a rename the current line jumps to the first line of the record | Mended: the new name was looked for before its record was there |
| A draft before the first record stands above the screen after a jump | Mended. It came only when the answer about what stands above was late |
| The thumb among only new records | Left. The thumb shows bytes of the file, and new records have none there. It stands at the top, and at the end once the last record is on the screen |
| The list of the drawer while looks are slow | Left. With 6,000 changes the server lists them within 1 ms, and the drawer shows them after 14 ms. Until a newer list is there, the one before stays |
| Nothing offers an insert into an empty list | Mended: `Insert record` below the message |
| `Ctrl S` with an open JSON editor | It is said. Decision 52 commits a value in a field; a draft outlives a save (design, section 10), so a save does not apply it |
| A filter that does not match hides the open editor | Left: the text stays and comes back with the list, and now a save says that it is not in the file. UI reference, section 21 |
| `Enter` in the name field waits without a sign | Mended: `Rename` is off, and the field is `aria-busy` |
| An open menu is refused with "These records are not open" | Mended: "This menu is out of date. Open it again." |
| Only the first line of an error | Mended: a browser quotes the text with its line breaks, so the reason was cut off. The whole message on one line, 90 characters |
| The guard with `kind: 'compact'` | Taken out. `Windows.opened` gives the text of the record for each record that is here whole, so it changed nothing |
| Five labels without a test | Tests for them: the tooltips of `Edit` and `More` beside a line and of `Close` in the drawer, the heading of the drawer, the name of the menu `Bulk edit` |
| The dialog shows `tooLarge` | Built |
| A bulk rename onto a name that is there | The dialog says it |
| "Start from the fields" reads the shared profile | Left: decision 25, single edits do not start the profile. The dialog says that a rare field can be missing |
| `bulk.ts` looks for a slash in a sentence | Mended: too many downloads have the code `busy` |
| The dialogs have no description | Mended for all of them in `openDialog` |
| `Enter` on a record announces its line twice | Does not hold: in Chromium the region is emptied by `Enter`, and `Esc` says the line once, when the focus is back |
| `was_asked`, `knows_of`, `unsaved_names`, `saving_names` | Taken out: nothing used them after q |
