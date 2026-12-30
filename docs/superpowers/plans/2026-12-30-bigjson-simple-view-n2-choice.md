# bigjson simple view, package n2: task list

**Package:** "Package n2: The choice" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/n2-choice`.

**First step**, in new files alone:

- [x] 1. `chosen.ts`: the table of clicks of the design, with the preview as the second witness; files that come and go
- [x] 2. `tallies.ts`: which files are counted, in which order; what a file and all files say; counts that are kept
- [x] 3. `scope.ts`: what one search and one filter narrow

**Second step**, one more module of its own:

- [x] 4. `filelist.ts` with `styles/filelist.css`: the list on a host that the tests fake

**Third step**, after a word of the coordinator: session, files, state of the session, sidebar, title.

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

## What the third step does with these files

- `TALLY_FILES_MAX` moves from `tallies.ts` to `limits.ts`.
- `Scope` gets `filterDraft` of v4a. `CheckView` comes with the schema check, in a later release.
- `look` is called when the filter, the list of files, the choice, or `rev` or `reading` of a file is another one; `lost` when the connection goes.
