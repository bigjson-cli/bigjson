# bigjson simple view, package v9: task list

**Package:** "Package v9: What was found, in the row" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v9-found`.

- [x] 1. The seam: `AppliedFilter.search`, optional, until v4c fills it
- [x] 2. The marks: letters folded as the program folds them, escapes read, names too; `marks.ts`, `render.ts`
- [x] 3. The place at the right of a cut row: `found.ts`, `render.ts`, `dataview.ts`, `data.css`
- [x] 4. The frame time of the scroller before and after
- [x] 5. What v9 takes from merged, all checks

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

## The frame time

Demo page in Chromium at 1600 x 1000, 41 rows, records of 1.2 KB, one turn of the wheel for each frame. Milliseconds of the page's script and layout for a frame; the median of 100 and of 35 frames, two or three runs. The page of before got the marks of a filter with the same word, because it has no search.

| | 10 new rows in a frame | 40 new rows, all of them |
|---|---|---|
| Nothing looked for, before | 15.6, 15.7 | 53.5, 51.1 |
| Nothing looked for, now | 16.0 | 51.2 |
| Filter, before | 15.3, 15.6, 16.1 | 55.6, 50.1, 53.6 |
| Filter, now | 15.9 | 51.9 |
| Search, now, each row cut before what was found | 16.7, 16.6 | 56.4, 54.7 |

Without a search nothing changed that can be measured. With one that shows its place at the right of every row, a frame takes about 1 ms more: the second layout, after the places were put in.

## Limits

- A row is sent without the blanks around the signs of JSON. A search with such a blank, `"a": 1`, finds the record in a file that is written so, and the row has no mark and nothing at its right.
- In an open record a place that goes over a name and its value has no mark: each is looked through alone.
- The arrow keys say the current line from its data (`lineText` in `scroller.ts`), without the place at the right. A reader that goes through the page hears it.
