# bigjson simple view, package n2: task list

**Package:** "Package n2: The choice" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/n2-choice`.

**First step**, in new files alone:

- [x] 1. `chosen.ts`: the table of clicks of the design, with the preview as the second witness; files that come and go
- [x] 2. `tallies.ts`: which files are counted, in which order; what a file and all files say; counts that are kept
- [x] 3. `scope.ts`: what one search and one filter narrow

**Second step**, one more module of its own:

- [x] 4. `filelist.ts` with `styles/filelist.css`: the list on a host that the tests fake

**Third step:** the page.

- [x] 5. One search, one filter and one draft for all files in view: `Scope` in `files.ts` and `session.ts`
- [x] 6. The choice in the session, and what a session keeps: `savestate.ts`, decision 42
- [x] 7. The list in `sidebar.ts`, the counts of every file, the title, the popup that stays open
- [x] 8. The browser tests with the real program, `contract`, the screens of `design/`

## Decisions

- **Where the preview and the seam differ,** the design decides, and where it is silent, the preview:
  - *From one file alone to another one, then again on it:* back to the one before. The preview stays. The design says "back to the files before", and the words have `Back to the {count:number} file before`.
  - *`All files` when all are in view and nothing was before:* the last clicked file alone, as in the preview. The seam did nothing.
  - *A click with `Shift` that adds nothing* keeps the way back, as in the preview. The seam dropped it.
  - *A click with `Shift`* leaves the start of the range where it is, as in the preview. The files that come into view are the same either way.
  - *A refused click on the last box* is the last click too, as in the preview: `touched` notes it, because `toggle` gives `null`.
- **A file that becomes one object** while it is in view with others leaves the view: it cannot be joined.
- **A count is known** when it is done and is of the change state and the reading of the file as the page knows them. Before that a row says `…`, with what was found so far for `isCounting` of n3.
- **A tally names only what is not known.** A file that the running tally has already is not asked for again: the tally follows it.
- **A tally starts anew** when a file has come into view that waits behind files out of view.
- **The first 500 files** in the order of counting are asked for, and no others, also when those are done: decision 34.
- **Counts of the last 20 filters are kept.** While somebody types a search, each pause makes another one.
- **A place sees its scope through `InScope`,** so `place.filter`, `place.draft` and the others stay as they are for all who read them. The fields without an index are of each file: they are not in the scope.

- **The list of files is mounted by nobody yet,** and no page links its style sheet. Both come with `sidebar.ts`.
- **What the rows of today have and the preview does not show stays:** the mark of pending changes, the bar of an index, the button that closes, files of the session that are missing, `Close 3 files` below a search. The kind of a file goes from the row, as in the design: the title has it.
- **The path of a file** is the tooltip of its name; the rest of the row has the hint of the click.
- **The `+` that opens files** stands at the right end of the heading row, beside `All files` or `File`, as a control of its own (coordinator).
- **A box that is off** (one object) stays in reach of the keys, with its reason.

- **An open view of a whole file shows what is applied.** When one file applies another search or filter, the others let go of their views. The file on the screen, and one with an open editor, are opened again: only a view is told where the record of an editor is after a save. So nothing has to compare the view of a file with the filter.
- **What is on its way goes along** when another file is shown, or when its file is closed: a filter, a search that waits for the next key, and `Show in context`.
- **A file that is one object has a search and a filter of its own** (coordinator), like a list inside of a file. Those of the lists stay for the lists, and `Show all records` there is about the object alone. A state has room for one filter of the file on the screen, and the program takes the one of `wanted` for it. So the object's own filter is kept while another file is on the screen, or while the lists have no search and no filter; else the lists keep theirs.
- **When the file on the screen is missing** and the state is of an older bigjson, the file that is shown instead has its own filter and its stage. That of the missing one goes into the history.
- **A new file that is opened when nothing is open** begins without a search and a filter.
- **Only the file on the screen joins its stage** with the filter after an older session. The stages of the others stay in the tree, and `Recent` has them.
- **Zooming into a list** leaves its file alone in view, and the way back brings the files back. A choice made meanwhile is the newer one. As soon as several files are in view, each of them is whole.
- **The title counts the lists in view.** With an object among the open files, `All 3 files` stands for three of four.
- **The counts are asked for only when a search or a filter is applied,** and not before the way to a stage is joined: until then the filter is a part.

## What is left

- The records of several files as one list, `No record matches in these 2 files`, `Look in all files`, and the record in the status bar: n3. Until then the records are those of the file that was clicked last.
- The screen `SimpleFiles` of `design/` stays drawn until then.
- The schema check: `CheckView` in `Scope`, and what the rows say of it.
