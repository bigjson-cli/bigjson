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
- **What the server did not answer at a border** is asked again when the user moves. Until then a row says so: see the mends.
- **After the last file the way back begins above the first one that was asked.** A source has looked both ways already, so each file is asked once.
- **A jump is a move:** files that have failed are tried again. While the user scrolls, the row of such a file stays until it answers, or the rows behind it would go away with each move.
- **`needs(part)` is new.** It says which files are on the screen, come next or are looked for. Whoever closes views must not close one of these, or it is opened again at once and another one closed for it, for ever. With many short files on the screen fewer are opened ahead, so that `UI_VIEWS_KEPT` holds, but always one.
- **At a border, too, only the next file is opened** while the files are counted.
- **While nothing is open yet**, the note says `Searching…`, as with one file. The gutter never becomes narrower at a border.

## Mends after the review

- **`Part.reading`** is a text that is another one whenever the records can be others: `rev` and `reading` of `Countable` together. What was found out about a file (nothing in it, a search that failed, a gap) counts for that text alone, and for the one at the time of the question, not of the answer.
- **A gap is a row.** `Source` has `failure(dir)`, why the records beyond could not be read, and `retry()`. The scroller does not ask for them, so one file alone is as before. `Joined` shows the rows that are there, then one row with the reason, then the next file, in both directions. Its words are those of the server, as for a value that cannot be opened.
- The row stays while it is asked again, once for each move. When the rest was read, it goes, but not while it is the first one on the screen: then the rest follows it.
- **A file whose first window fails has one row too**, `unread`, from whichever side one comes, and a jump into it ends there. Each way is tried once for each move. Its records take the place of the row when it can be read, and a file with nothing in it takes the row away. Only when the view has gone (`not_open`, a lost connection) there is no row: another view will come.
- **The row stands for the side from which one has met it**, until it leaves the screen. From above the first records take its place, from below the last ones, and then what stands below keeps its place: `JoinedHost.changed(hold)` names that row, and `Scroller.changed(hold)` holds it. So the end stays the end.
- **What stands behind a row stays drawn while it is asked again, and only the place waits**, for the row of a file and for those of gaps alike: `Source.waits(id, dir)`. The scroller asks it where the place leaves a row (`#walk`, the arrow keys), and on the way up for each row on the screen, as the place is above them already. Otherwise a whole file, or the rest of one, goes by unseen after one passing failure.
- **When the answer brings records**, a way down ends at the first of them, and on the way up what has come above the held row counts as walked.
- **A gap has a side too.** Met from outside, the other end of the file takes the place of its row.
- **A move asks again for all that has failed**, also where the rows are here: they can be old, when what was to renew them has failed.
- Whoever comes from below to a file whose end cannot be read sees that row, and from above the records that can be read. Once these are there, they are seen from below too.

## For the second half

- `Joined.changed` has to be called from `Windows.onFailure` too: a window that fails tells nobody else.
- `Joined.changed` has to be called after each change of a source, a part or a count, also when a search was stopped. Only then the host hears of it.
- `Cancel` stops the windows of all files that search, and calls `stopSeek` when the search waits for a view: there is no source then that says `stopped`. `Search on` calls `moved`.
- A view is closed only when `needs` says no: the one that was used longest ago, never that of the open editor.
- `End` in a document that is still being indexed waits, as `fraction` 1 does. The data view of one file goes to the last record that is known, and has to do so for the last file.
- `isCounting` is true only for a file whose count will come. `Tallies.of` says "counting, 0" for ever for files behind the first 500 and when a tally is refused: these are not counting, or the list waits for good.
- `Scroller.show` takes an id or a fraction. It needs a way to call `seekFile`, for when the file of the first row is taken out.
- When every view has gone, scrolling brings nothing back, and a jump does. The message needs `Try again`, with the words that exist.
