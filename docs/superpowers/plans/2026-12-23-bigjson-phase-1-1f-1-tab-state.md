# Package 1f-1: What belongs to the tab — Task List

Part of [phase 1](2026-12-23-bigjson-phase-1-viewer.md), section "Package 1f-1". That section and "Seams" are binding; this list only orders the work. "Plan" below means that document. Every test named in the plan exists under exactly that name; tests marked **+** are added by this package.

All paths are below `web/`. Every task ends with `npm run check`, `npm run typecheck`, `npm test`, `npm run build` and a commit.

## Decisions left to the package

- **Size of a window:** always the largest that the server allows (`windowRecords` of `hello`, 200). One-line texts are at most 4 KiB, so an answer stays small, and one answer after a jump fills the screen and two more screens. A smaller first window would cause a second request with every jump.
- **When a view that is not on screen is closed on the server:** the four places that were on screen last keep their view and their cache. When a fifth is shown, the oldest view is closed. Reason: the server drops the index of a container inside a file when nobody holds it, so closing at once would index `orders` again after every step up and back. The `Place` itself (anchor, folds, current line, profile) lives as long as the file is open.
- **How topics are put together:** an action collects its topics and tells them once, at its end. A listener for several topics (`on('files place', …)`) then runs once for the action. `emit` from outside an action tells at once.

Further decisions:

- **Connecting again:** the first try starts at once after the loss, the next ones at least 1 second after the start of the one before. After 5 seconds without an answer to `hello` the state is `stopped`. While the page is `reconnecting`, new requests are refused with `disconnected`: they could reach another run, where the same numbers mean other files.
- **A search that waits for the index is given up for a newer one,** also when it asked for a fraction. The rule "is finished first" is for a search whose answer is on its way.
- **`Windows` gets one more, optional parameter:** the fraction where the place was, and the size of the file. It needs them to ask by fraction before anything was on screen, and while the end of the container is not known.
- **`view.hint`** is sent 200 ms after the top record changed last, not with every frame.
- **Breadcrumb labels:** a member has its name, an item `record N`, counted from 1 as in the gutter.
- **The notice for `bad_request`** is not shown. The client writes it to the console (spec, section 17).
- **Style sheets:** `layout.css` has what `buildLayout` makes (frame, bars, buttons). Rows belong to `data.css`, the rows of the sidebar to `panels.css`, everything that floats to `layers.css`.

## Task 1: small modules

Files: `src/{paths,format,folds,limits,dom}.ts`; `test/{paths,folds,format}.test.ts`, `test/limits.test.ts`.

- [x] `a path inside a record`: one case for each row of the table in "Seams"; `null` without `number` or `key`
- [x] `a path as text`: `user.email`, `items[0]`, `."user-agent"`, `."a\"b"`; **+** a keyword gets its dot (`.and`), no steps give `.`
- [x] `folds as in the preview`: the same calls on `FoldState` of `design/mockup/js/lines.js` and on ours give the same answers
- [x] `numbers from the file keep their digits`: `9007199254740993` gives `9,007,199,254,740,993`; **+** the other texts are those of `design/mockup/js/format.js`
- [x] `limits equal the Rust file`: the seven constants, times in milliseconds

## Task 2: the client

Files: `src/client.ts`, `src/backend.ts` (the interface); `test/client.test.ts`. Fake timers, a transport made by hand.

- [x] `hello comes first`, `answers find their request`, `an error with re rejects`, `an abort sends cancel`, `late records belong to their window`, `records that come before the answer is read are kept`, `a lost connection is tried again`, `another run stops the page`, `after five seconds it stops`, `another version reloads once`: input and result as in the plan
- [x] **+** `a stopped window is silent`: the returned function sends one `cancel`; no call comes after it
- [x] **+** `a request without a connection is refused`: while `reconnecting` and when `stopped`, the code is `disconnected` and nothing is sent

## Task 3: the socket and the start of the page

Files: `src/{socket,backend,boot,layout,app,main,dataview,panels}.ts`, `src/styles/*.css`, `src/demo/{backend,main}.ts`, `index.html`, `demo.html`; `test/{socket,layout}.test.ts`. Deleted: `src/demo/page.ts`, `src/demo/demo.css`, `test/page.test.ts`. `app.ts` and the stubs need `Session`, so they are written with task 6.

- [x] `the address is that of the page`, `an upload sends the name encoded`, `a failed upload has its reason`, `an upload can be stopped`: as in the plan, with a `WebSocket` and a `fetch` made by hand
- [x] **+** `the socket keeps the promises of a transport`: a request before `open` is kept; `send` after the end throws; `close` tells `closed` before it returns
- [x] `the token leaves the address bar`, `the theme of the system counts without a choice`, `the page has every element`, `the tag for the theme is there once`: as in the plan. The list of ids is read from `design/mockup/index.html`, without the parts of later phases

## Task 4: the demo server answers more

Files: `src/demo/indexing.ts`, `src/demo/server.ts`, `src/demo/handlers/{view,cancel,record,hint}.ts`; `test/{demo-indexing,demo-record}.test.ts`.

- [x] `indexing in steps`, `a number that is not indexed is pending`, `a document shows its indexed part only`, `without the option nothing changes`: as in the plan
- [x] `a record opens`, `a large record opens in parts`, `cancel stops a record`: as in the plan, on sample files made by the test
- [x] **+** `a copy has a limit`: `full` above 16 MiB gives `too_large` with the size and the limit

## Task 5: the window cache

Files: `src/windows.ts`; `test/windows.test.ts`, with a small helper `test/backend.ts` that counts requests and can hold or replace answers.

- [x] The thirteen tests of the plan, from `neighbours in file order` to `a search that waits is sent after a failure`
- [x] **+** `a search that waits for the index gives way`: a fraction behind the indexed part of a document, then another one: `cancel`, then the second
- [x] **+** `the server learns what is on screen`: `look` with three tops in a row causes one `view.hint`, with the last

## Task 6: files, places, the session

Files: `src/{files,session}.ts`, then `src/{app,dataview,panels}.ts`; `test/session.test.ts` (happy-dom).

- [x] The eighteen tests of the plan, from `the open files are there at the start` to `copying can fail`
- [x] **+** `a jump that waits for the index can be stopped`: `goTo` with a number behind the index sets `going`; `stopGoing` and the arrival of the record end it
- [x] **+** `one action tells once`: a listener for `files place` runs once for `activate`
- [x] **+** `the page starts on the demo server`: `startApp` shows the texts of the first window as text

## Task 7: after the review

Each test below was seen to fail with the code it guards broken.

- [x] `another run stops the page` and `a request without a connection is refused` reach the new connection, not the old one; also `a try without an answer ends with the five seconds`
- [x] **+** `a file that grew while it was indexed goes on`: the end is read again after every `done` that tells something new, also after the first one
- [x] `more records after the file grew` follows the added record
- [x] **+** `a member has its size after the index`: records with `bytes: null` are asked for again, as those without a number
- [x] **+** `a jump leaves the ends behind`, `records of a fetch that was replaced are dropped`, `an estimate that comes after the index is asked for again`, `a search that finds nothing looks the other way`, `the texts of forgotten records are freed`, `a lost connection ends the view`, `a view that is opened too late is closed again`, `an old connection is not read any more`
- [x] **+** `a fault of the page is logged, and not told to the user`: `bad_request` causes no notice, whatever the action

## At the end

- [x] `npm run dev`, `/demo.html` in Chromium: the skeleton with the one-line texts of `events-2026-12.jsonl`, in both themes, no message in the console
- [x] All checks of "Global Constraints" for `web/`; `git status --porcelain` prints nothing
