# Package 1f-2: The data view — Task List

Part of [phase 1](2026-12-23-bigjson-phase-1-viewer.md), section "Package 1f-2". That section and "Seams" are binding; this list only orders the work. "Plan" below means that document. Every test named in the plan exists under exactly that name; tests marked **+** are added by this package.

All paths are below `web/`. Every task ends with `npm run check`, `npm run typecheck`, `npm test`, `npm run build` and a commit.

## Decisions left to the package

- **Row elements kept for reuse:** at most 400, as in the preview. When there are more, all that are not on screen are dropped. An element belongs to one line object: when the lines of a record are built again, its rows are drawn again.
- **Measured heights:** only with Wrap; without it every line is 22 px. A height is kept with its line object, not with the element, so it outlives the element. All heights are dropped when the width of the view, the width of the gutter, or Wrap changes; the heights of one record when its lines are built again.
- **A record that is still being opened:** its first line is already the open bracket, with a `waiting` line `reading…` below. When the text comes, the bracket stays and the members take the place of the waiting line. If rows of the record are above the screen, the first whole line on screen that is not a waiting line keeps its place, so the new lines grow upwards, out of the view.

Further decisions:

- **Tokens carry a linked place, not a path.** A path is built only when somebody asks for it. So 100,000 nested lists cost no more than 100,000 numbers.
- **Below 500 levels** a list or object is not unfolded but offered for zooming (kind `lazy`). Its lines would be far outside the view, and keys of that length for every line would stop the page.
- **A stub opens only by hand,** never because of the depth: it is remembered with `showInFull`, and unfolded with `setOpen`.
- **A large list in an object container** (kind `lazy`) is one whose text was cut and is larger than `openWhole`, or whose end is not known. Its number of items comes from `members` of the profile; until that is there, no number is shown.
- **The error row** is one more line of the last record. In a container without records it stands alone.
- **Notes at the edges** (`searching…`, `reading the file…`) appear after 150 ms of waiting, like the dimming, so that an ordinary request does not flash.
- **While a document is indexed,** a place behind the indexed part leads to the last indexed record, also for `End` and the bottom of the scrollbar. A record number behind it waits, with `session.going`.

## Task 1: tokens

Files: `src/jsontext.ts`; `test/jsontext.test.ts`.

- [x] `tokens cover the text`, `a text that was cut`, `numbers stay as they are written`, `a name that occurs twice`, `deep nesting`: as in the plan
- [x] **+** `text that is not JSON`: stray brackets, quotes, control characters and other blanks give no exception; the tokens, joined, are the text

## Task 2: lines

Files: `src/lines.ts`; `test/lines.test.ts`.

- [x] `the lines of the preview`, `repeated names have their own keys`, `a large list is lazy`, `an outline shows stubs`, `a stub opens or zooms`, `a text that is too large to show`, `an outline that was cut`, `a text that is on its way`, `a broken record`, `a document that ends with an error`, `long texts`, `the length of a closed record`: as in the plan
- [x] **+** `an opened stub shows its members`: the text of the stub stands in place of it, with the paths of the record
- [x] **+** `a text that cannot be read`: `Opened` with `failed` gives the record's line and one line with the message
- [x] **+** `a line is found again`: the same key, the nearest line around it, the first line
- [x] **+** `very deep records open in part`: 100,000 nested lists, all levels open: no exception, a `lazy` line at level 500

## Task 3: rows

Files: `src/render.ts`, `src/styles/data.css`; `test/render.test.ts` (happy-dom).

- [x] `text stays text`, `no style attribute in the markup`, `every value of a closed record has its path`, `an estimated number has its mark`, `a record without a number`: as in the plan
- [x] **+** `each action has its mark`: `data-act` for each kind of line that has one

## Task 4: the scroller

Files: `src/scroller.ts`, `src/dataview.ts` (what the scroller reads: lines, neighbours, places); `test/scroller.test.ts` (happy-dom, the demo server, heights given by the test).

- [x] The thirteen tests of the plan, from `down and up again` to `a jump is cancelled by the wheel`
- [x] **+** `an opened text does not move the rows`: a text that comes late for a record above the screen
- [x] **+** `an empty container`, `a view that cannot be opened`: `nothing` is `empty`, `failed`
- [x] **+** `another depth keeps the top line`; `the place in a large record comes back`: its text is read again first; `a jump before the view is open`; `wheel units`
- [x] **+** `a note says that records are waited for`, `a jump that fails leaves the rows`, `a first window that fails`, `a lost connection keeps the rows`, `a document that is an error from the start`
- [x] **+** `a record that is gone`: the cache starts anew by fraction; the view follows

## Task 5: the scrollbar

Files: `src/scrollbar.ts`; `test/scrollbar.test.ts`.

- [x] The seven tests of the plan, from `the thumb shows the place in bytes` to `the track pages`

## Task 6: keys, pointer, joining

Files: `src/dataview.ts`; `test/scroller.test.ts`. One test of 1f-1, `the page starts on the demo server` in `test/session.test.ts`, checks the stub that this package replaces; it is adapted to rows.

- [x] The twelve tests of the plan, from `up and down` to `the button of the error row`
- [x] **+** `lines and elements find each other`: `lineAt`, `elementOf`; `right on a stub`; `keys of an element in the view are its own`; `a long text is shown in full`; `a broken record that was cut opens and closes`

## Task 7: a look at the page

- [x] `demo.html` in Chromium, with `delay` and `indexing`: `clickstream-2026.jsonl` scrolls, jumps and drags to its end; `orders.json` zooms into `orders` and back; Wrap, Colours, both themes
- [x] The same page with a sample file made for the look: repeated names, HTML in names and values, broken lines, a record of 5 MB with stubs, 150,000 numbers in one list, 3,000 levels
- [x] Each test was seen to fail with the code that it guards broken

## Task 8: after the review

Each test below was seen to fail before its fix, or with the code that it guards broken.

- [x] **+** `a long run of blanks is read in one go`: 1 MiB of blanks in a broken line and in the error row
- [x] **+** `a text that comes after a small scroll up does not move the rows`: the rows after a value are held only when it begins above the view; one that begins on screen grows downwards
- [x] **+** `fast presses go on from line to line`, `a current line just below the view is off screen`: a key sees what the key before it did, also before the next frame
- [x] **+** `the end of the indexed part can be asked for again`: only the moves of one drag are not asked twice
- [x] **+** `the lines of records that are gone are freed`, `lines are kept for a number of records`, `lines are kept up to a total`: at most 1,000 records or 200,000 lines, and always the newest 100 records
- [x] **+** `a stub that could not be read is tried again`; the same for a record that is a long text
- [x] **+** `row elements are kept for a while`, `a button gives the focus to the view`, `nobody waits for the text of a record that was closed again`, `a place that is not shown any more draws nothing`
- [x] `down and up again` is one test with exactly that name
- [x] **+** `a line is found fast in a large and deep record`: only the keys of lines on the path are built
