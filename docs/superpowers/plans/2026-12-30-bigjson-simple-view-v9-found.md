# bigjson simple view, package v9: task list

**Package:** "Package v9: What was found, in the row" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v9-found`.

- [ ] 1. The seam: `AppliedFilter.search`, optional, until v4c fills it
- [ ] 2. The marks: letters folded as the program folds them, escapes read, names too; `marks.ts`, `render.ts`
- [ ] 3. The place at the right of a cut row: `found.ts`, `render.ts`, `dataview.ts`, `data.css`
- [ ] 4. The frame time of the scroller before and after
- [ ] 5. What v9 takes from merged, all checks

## Decisions

- **The rows read the search that was applied**, `place.filter.search`, not what stands in the field.
- **The mark of the server for the search is not used.** It is a plain text in lower case, which is not how the search finds: `é` would not mark `\u00e9`, and `i` would mark `İ`. The page looks for the search by itself, letter by letter and with the escapes read, and leaves that one highlight out.
- **No pattern and no worker.** A search is a plain text, so the page finds it in time that grows with the text alone, in the turns of the plain texts. `markworker.ts` stays as it is.
- **A closed row is searched as a whole**, as the program does it: `"level":"error"` is marked across the name, the colon and the value. In an open record each name and each value is searched alone.
- **Texts are shown as they are written in the file**, also at the right: the escape has the mark.
- **What is cut** is known when the row is drawn if the place is behind the letters that are drawn. Otherwise the place is measured after the frame, all rows at once, so there is one layout for a frame and none for a row that was measured before. Under the fade at the end of a row nothing counts as seen.
- **Every closed row can say it**: a list or an object, a long text, a broken record, and a list that is only a line to go into.
- **A broken record** shows both, what was found and its reason; the reason has less room then.
- **The first letters of the place always have room**: first the end of the value goes, then the path.
