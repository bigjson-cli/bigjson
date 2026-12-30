# bigjson simple view, package n3: task list

**Package:** "Package n3: One list" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/n3-joined`.

**Now**, in files of its own:

- [x] 1. `rowkey.ts`: the name of a row, and the place behind a file that has gone
- [x] 2. `joined.ts` on a fake of `Source`: order, borders, files open ahead, the wait for the counts, files that cannot be read or opened, jumps, the thumb, a file that grows
- [x] 3. The same over `Windows` and the demo server
- [x] 4. The guards taken out one by one

**After a word of the coordinator:** `dataview`, `scroller`, `lines`, `statusbar`, `banner`, `session`, `files`, `data.css`, with the rest of the tests of the package.

## Decisions

- **The class of the seam keeps its names and its fields.** What is different inside:
- **A new search takes its place before the old one is stopped.** `Windows.stopSeek` tells its listeners at once. The scroller would find no search then, and drop the new one as failed.
- **A search that the user has stopped is not one that has failed.** Its edge is forgotten when the source says `stopped`. Otherwise the file would be passed over after `Search on`. While one source is stopped, no other file is opened or searched ahead.
- **Where a source says `end`, that record is the edge for the way back.** So turning at a border needs no request, and the rows below it do not go away for a moment.
- **An answer that comes at once is used at once**, and nobody is called for it: the scroller asks in the middle of a frame.
- **Nothing found in a file** is remembered, with its size and whether it is being counted. An open source is asked again after a change. A view that was closed since is not opened again only to look: with forty files without a match and 24 views that went on for ever.
- **What the server did not answer at a border** is asked again when the user moves. A window that fails there tells no source.
- **After the last file the way back begins above the first one that was asked.** A source has looked both ways already, so each file is asked once.
- **A jump is a move:** files that have failed are tried again. While the user scrolls, such a file stays passed over until it answers, or the rows behind it would go away with each move.
- **`needs(part)` is new.** It says which files are on the screen, come next or are looked for. Whoever closes views must not close one of these, or it is opened again at once and another one closed for it, for ever. With many short files on the screen fewer are opened ahead, so that `UI_VIEWS_KEPT` holds, but always one.
- **At a border, too, only the next file is opened** while the files are counted.
- **While nothing is open yet**, the note says `Searching…`, as with one file. The gutter never becomes narrower at a border.

## For the second half

- `Joined.changed` has to be called after each change of a source, a part or a count, also when a search was stopped. Only then the host hears of it.
- `Cancel` stops the windows of all files that search, and calls `stopSeek` when the search waits for a view: there is no source then that says `stopped`. `Search on` calls `moved`.
- A view is closed only when `needs` says no: the one that was used longest ago, never that of the open editor.
- `End` in a document that is still being indexed waits, as `fraction` 1 does. The data view of one file goes to the last record that is known, and has to do so for the last file.
