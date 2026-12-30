# bigjson phase 5, package p2: small points of the page, task list

**Package:** the eleven points of the brief `5-p2`. Branch `claude/p5-p2-page`. For each point first a test that shows it, then the mend, one commit each. `editing.ts`, `pending.ts`, `help.ts` and the style sheets belong to package o.

## Decisions

- **1, the text of a refused value that was left.** The line of the rename dialog is there (`bulk_edit.same_name_goes`). The other half has its place in `leave` and `send` of `editing.ts`, which package o has. It is tried here, and goes to o as a note with its words and its test.
- **2, records that a bulk change leaves out.** The dialog says `tooLarge` already (`bulk_edit.too_large_stay`), with a test. The server does not count the records that only the change itself would lift above the limit (`BulkPreviewAnswer`): a note for the server, no code here.
- **3, Open files at 390 px.** The recent files stand above the list, and the date of a file goes. The breadcrumb scrolls to the current folder.
- **4, the card of a field** stays while its field is there, and its content is drawn again.
- **5, a change that comes too late.** The page does not do it by itself: nobody knows what became of the record. It says what happened. The code `not_open` stands for a file that is closed as well, so the page asks once whether the file is still open.
- **6, a save that somebody else stopped.** The program answers `not_open` when another session is opened, the demo `cancelled`, and both come when bigjson ends. The new file can be in its place by then, so the sentence says only that the file was closed before the save was done. Who stopped it here, or has said yes here, hears nothing.
- **7, a hidden sentence** is empty, so no reader says it. A renamed line keeps its place by its position in the record.
- **8, waiting changes** look into `#trusts` until nothing is there. The hint of the top record is compared with what the server was told.
- **9, the warning about late lines** stays over a reload already (`6270172`, `another program still writes` in `banner.test.ts`). No code.
- **10, a click beside a dialog**: the press that closed it does not move the focus.
- **11, `records that fail are counted`**: mended before (`65bbb97`). With the clock of the previews set to 0 the test passes, so none of it depends on time. No code.

## Tasks

- [x] 3. Open files at 390 px, and the breadcrumb
- [x] 4. The card of a field over a new profile; the listener for `files`
- [x] 5. A change of an old menu
- [x] 6. A save that was stopped elsewhere
- [x] 7. The hidden sentence; the view after a rename
- [x] 8. A waiting change and a reload; the top record after a jump
- [x] 10. The focus after a click beside a dialog
- [x] Each guard out once; the design; merge `origin/main`; all checks; one push; the report
