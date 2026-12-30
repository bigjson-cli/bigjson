# bigjson simple view, package n3: task list

**Package:** "Package n3: One list" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/n3-joined`.

**Now**, in files of its own:

- [x] 1. `rowkey.ts`: the name of a row, and the place behind a file that has gone
- [x] 2. `joined.ts` on a fake of `Source`: order, borders, files open ahead, the wait for the counts, files that cannot be read or opened, jumps, the thumb, a file that grows
- [x] 3. The same over `Windows` and the demo server
- [x] 4. The guards taken out one by one

**Second half**, on top of n2:

- [x] 5. `LineRef.file`, and `session.placeOf(line)`: the id of a line stays that of the record, for everybody outside of the scroller
- [x] 6. A module of its own (`onelist.ts`) for the views of the files in view: opens them, keeps `UI_VIEWS_KEPT`, tells the list of each change and each failure
- [x] 7. The data view shows several files as one list; `n3 LIST`
- [x] 7a. Editing in the list: every step goes to the file of its line (`LineRef.file`, `Session.placeOf`, `isShown`, `Changes.edited`). Changing all matches at once stays off (`canEditBulk`): n5. In Release 1 editing with several files in view is off as a whole, by `EDITS_SEVERAL_FILES` in `onelist.ts`, and the page says why; n5 turns it on
- [x] 8. The place stays when files are chosen, taken out, filtered, read again, saved
- [x] 9. The row under the mouse, the line between files, `Go to record`, `Try again`, a refresh that fails for good
- [x] 10. Frame time, the walk over 200 files, memory with 24 full views; `design/`; all checks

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

## The second half: how

- **The key of a row does not leave the data view.** The scroller and its lines have `file/record`. `lineAt`, `current` and all that others get have the id of the record and `file`; `elementOf`, `select`, `showLine`, `flash` and `update` take that back. So `Windows`, `Folds`, the requests and the changes stay as they are.
- **One file is shown as today**, by `Rows` without `Joined`, with ids that have no file. All tests of the scroller and the data view hold that.
- **`session.place` is that of the file of the first row, or of the one with the open editor.** Whoever acts on a line asks `session.placeOf(line)`. To go through: `rowactions` (165, 170, 293, 339, 343, 404, 442, 520), `recordeditor` (178 to 492), `editing` (78, 443 to 539), and in the session `toggleFold`, `showInFull`, `zoomIn`, `showInContext`, `copyValue`, `#refresh`. About the changes of several files (`pending`, `saveas`, `banner`) and exports (`bulk`, `bulkedit`) n5 and n6 decide.
- **The views.** Today four stay open (`OPEN_VIEWS`), and with another filter those of the other files are dropped (`#leaveOld`). For the files in view the new module decides both: a view goes only when `Joined.needs` says no and no editor is open there, and an old one is opened again when the list asks for it. The rows on the screen stay until the first new ones are here.
- **`Part`** comes from a place: `isEmpty` and `isCounting` from `tallies.of(id)`, `reading` from the change state and `readings`. A file whose count will not come is not counting.

## The second half: what came out

- **What cannot be read** has a row with its reason and `Try again`, one for each file. It asks for all of them again. There is no message over the whole list: the other files stay to be seen.
- **Rows that are old and cannot be read again** are told in a message with the name of the file. Only then: everything else has its row.
- **The same filter once more** is applied once more in each file in view that was replaced or changed.
- **The count in the search field and in the status bar** is that of the tally, for the files in view. `Cancel` stops the search for records, and not this count: the list at the side needs it, too.
- **The list stays where it was put until that is on the screen.** Before that `session.place` can be another file, whose view can open first.
- **Measured** with the real program, 200 files of 2,000 records, against one file with all 400,000: the work of the page in a frame while the wheel turns is 7 ms against 5.7 ms in the median, 10 ms against 8.5 ms in the 95th percentile. With the thumb dragged to 200 places the right file was there after 38 ms in the median, 77 ms at most, and the page had at most 7.3 MB. A view that was read whole takes 0.85 MB for 2,000 records of 230 bytes, so 24 of them about 20 MB. Not measured: 24 views of large records.

## After the last review

- **A file whose far end cannot be read** keeps the records that are here, and the row with the reason stands behind the last of them. Before, that row stood for the whole file when one came from below, and whoever went past it met the first records from above, with all between left out unsaid.
- **`Try again`** opens the view anew also when its file was replaced: the pass of the count has ended with the file of before.
- **The levels and `Collapse all`** are for all files in view. A file that comes into view later is as one that is opened anew.
- **`Export…`** is off with several files in view, as editing is: it would write the file of the first row, unsaid. n6 turns it on.
- **A number in `Go to record`** is one of the file of the first row, the other places are those of the whole list, and the hint says so. It is a search of the scroller, so scrolling ends it.
- **A reader** hears the file with its first line, and with the first line after one of another file.
- **What says "all" or "every", with several files in view:** `Wrap long lines`, `Colours` and unfolding a whole record act on every file as they are. The levels, `Collapse all`, `Search on` and `Cancel` do now. `Bulk edit` and `Export…` are off and say why.
- **Open:** once in some 24,000 random orders of faults a row with a reason stays for one more pass after the disk is mended. No record is missing then.
