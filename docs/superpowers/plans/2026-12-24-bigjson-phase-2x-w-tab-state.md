# bigjson phase 2x, package w: task list

**Package:** "Package w: Tab state and demo server" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`. Branch `claude/p2x-w-tab-state`.

**Goal:** the class `Session` of the page knows the named session, restores and saves what it shows, and offers all actions for sessions, indexes and storage; the demo server answers them.

All paths are below `web/`. Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests of the plan exist under exactly its names; tests marked **+** are added here. Before each commit `npm run check`, `npm run typecheck`, `npm test` and `npm run build` pass.

## Task 1: the demo server

Files: new `src/demo/{sessions,fieldindexes}.ts`, `src/demo/handlers/{sessions,indexes,storage}.ts`; `src/demo/{server,indexing,evaluate,limits,main}.ts`, `src/demo/handlers/{file,hello,prefs,reload,view}.ts`; new `test/demo-sessions.test.ts`, `test/{limits,demo-filter,views}.test.ts`.

| Test (`test/demo-sessions.test.ts`) | Input | Result |
|---|---|---|
| `switching closes and opens the samples` | `session.open` of `march import` | the answer, then `files.updated` with `orders`, then `session.updated`, for two tabs |
| `the history is that of the session` | a filter in one session, then switch and back | not there; there |
| `an export makes it busy` | `exporting`, `session.open`; again with `force` | `busy`; it opens |
| `an index is built in steps` | `indexing` with a `Stepper`, `index.create` | `building` with a growing `share`, then `ready`; `index.stop` in between gives `stopped` |
| `an index changes no record` | the same filter before and after | equal windows and counts; `fromIndex` 1 |
| **+** `the three sessions of the UI reference` | `session.list` | `api errors`, `march import`, `old audit`; their files; `free`, `free`, `elsewhere` |
| **+** `what cannot be opened says why` | open `old audit`, an unknown id, a damaged one | `session_busy`, `not_found`, `session_damaged`; files and views stay |
| **+** `the same session again does nothing` | open the open one | the answer, no event |
| **+** `leaving closes everything` | `session: null` | `null`, no files, `hello` without `session` |
| **+** `a session from open files closes nothing` | `create` with `current` under a view | the view answers; the starred filters only; with `none` no file |
| **+** `names are checked` | `a/b`, blank, 65 characters, a taken name in other case, for create, rename, duplicate | `bad_name`, `exists` |
| **+** `a session is renamed, duplicated and deleted` | on the open one and on a closed one | `session.updated` for the first; the new id; `busy` for deleting the open one |
| **+** `what a tab shows is kept` | `session.save`, switch, back; without a session | the same view, without files that are not open; `no_session` |
| **+** `files that are not there can be mended` | a path that does not exist and a held one; `open`, `move`, `remove` | `missing` with the reason each time, one `files.updated` and one `session.updated` |
| **+** `a file belongs to the open session` | open and close a file, switch, back | there; not there |
| **+** `what cannot be indexed says why` | no session, a small file, a list in a line, 17 fields, no path | `refused`; `no_session` and `index_refused` |
| **+** `a field in a list indexes the list` | `items[].price` | an entry `items` |
| **+** `a view names what could be indexed` | filters on `level`, on five fields, on the raw text, on a small file | `unindexed`, at most 4 |
| **+** `rebuilding reads the file again` | `index.rebuild` in steps | views answer `not_open`; the field is built anew |
| **+** `a file tells what its indexes take` | build, delete | `files.updated` with `indexes`, once each; then without |
| **+** `storage follows from the sessions` | `storage.get`, `storage.clear` of each kind | sums; what was freed; 0 afterwards |

Commit: `feat: let the demo server keep sessions and indexes`

## Task 2: restoring

Files: new `src/savestate.ts`; `src/{session,files}.ts`; new `test/{saved-session,savestate}.test.ts`, `test/{files,marks,session}.test.ts`.

| Test (`test/saved-session.test.ts`) | Input | Result |
|---|---|---|
| `a session comes back` | two files, one zoomed with a filter and an anchor in the middle | the active file, its container, the filter in the input, the anchor on top; the first `view.window` asks from that anchor |
| `other files come back when they are activated` | the same | no `view.open` for the second file before that |
| `a record that is gone leads to its share` | an anchor that gets `bad_id` | the window at `fraction` |
| `a container that is gone leads to the file` | a container path that gets `container_gone` | the nearest one around it, as in phase 1 |
| `a filter that does not compile becomes a draft` | `filter` with a span | all records, the text in the input, `refused` set |
| `another tab that did not ask is told` | `session.updated` without a request | the topic `session` and the notice of UI reference 15 |
| `a lost connection keeps the place` | the connection comes back to the same `run` | the tab keeps what it shows; the session does not write over it |
| **+** `the events may come before the answer, or after it` | both orders | one `view.open`, with the filter |
| **+** `a session that is made from open files moves nothing` | `create` with `current`, in both tabs | no `view.open`; the places stay |
| **+** `a new name moves nothing` | `session.updated` with a view that another tab has saved | the place stays |
| **+** `a restored list has its name in the breadcrumb` | a list in a document | its name, from the profile of the document |
| **+** `the active file may be missing` | `active` names a file in `missing` | the first open file |
| **+** `a file that was mended comes back to its place` | `mendFiles` with `open` | its filter; the file on the screen stays |
| **+** `a refused switch leaves everything` | `busy`, `session_busy` | rejected with the code; the files stay, and one that is opened next is shown |
| **+** `a file that is opened again starts anew` | close a file of the session and open it | no filter, at the start |

Commit: `feat: restore what a session shows`

## Task 3: saving

Files: `src/{savestate,session,limits}.ts`; `test/{savestate,saved-session,limits}.test.ts`.

| Test | Input | Result |
|---|---|---|
| `a view of all places` (`test/savestate.test.ts`) | two files, 25 containers of one, filters, drafts | 20 places of that one, the newest first; no draft |
| `it comes back as it was` | `placesFor(viewOf(…))` | equal |
| `scrolling sends little` | 1,000 scroll steps in 20 seconds of a clock of the test | at most 5 messages, the last one after the end |
| `without a session nothing is sent` | the same | none |
| `a hidden page sends at once` | `visibilitychange` | one message |
| `a new session gets the view at once` | `createSession` with `current`, no other action | one message with all places, their filters and anchors; none from a second tab |
| `an old tab does not write` | a tab that is hidden, then `session.updated` | no message until it shows something new |
| **+** `what is on the screen is sent before a switch` | scroll, `openSession` | `session.save`, then `session.open` |
| **+** `a restored place is not sent back` | a session is opened, nothing is done | none |
| **+** `what could not be sent is sent later` | scroll, the connection is lost and comes back; also while a message is on its way | one message after that |
| **+** `a file that another tab closes is no doing of this one` | the file on the screen is closed elsewhere, and here | none; one |
| **+** `a file that grows in a tab that nobody uses is nothing new` | another share, the same top line | none |

Commit: `feat: save what a session shows`

## Task 4: actions and stubs

Files: `src/{session,files,layout,panels}.ts`, `index.html`, `demo.html`; new `src/{sessionspanel,indexpanel,storagepanel}.ts`, `src/styles/{sessions,indexes}.css`; the signature lines of `src/{help,sidebar,statusbar,topbar}.ts`; `test/{saved-session,layout,panels-page}.test.ts`.

- `every way leads to its place` (`test/layout.test.ts`): with stand-ins for the mounts, each handed-over function calls the right one, also when it was mounted later
- **+** `every action is one request`: each member of `SessionAdditions` and the fields that it sends; a refusal rejects with its code
- **+** `the indexes are those of the container on the screen`: `index.list` when a container is shown; `index.updated` of another container changes nothing on the screen; another file: `null` until its own are known
- **+** `rebuilding keeps the place`: the view opens anew at its anchor, with its filter
- **+** `the applied filter names what could be indexed`: `unindexed`; empty when the view names none
- `the page has every element`, `both pages link the eight style sheets, in the same order`: with the new ones

Commit: `feat: add the actions and elements for sessions and indexes`

## At the end

- [x] The demo page in Chromium, both themes, 1280 px and 380 px: a session opened through the class, no message in the console
- [x] The four checks in `web/`; `npm run contract`; `npm run e2e` with Chromium (`BIGJSON_CHROMIUM` names the one on the machine); `git status --porcelain` prints nothing

## Decisions left to the package

- **Places of files that are not active are created at once**, without a view. Otherwise a tab that saves would leave out the places of all files that were not looked at since the session was opened, and they would be lost. Their views are opened when the file is activated.
- **Markup of the new elements.** `#session-button` is a button with `aria-haspopup="menu"`, hidden until f fills it, between the wordmark and the divider. `#go-on` is a hidden `div` at the end of the empty screen. `#st-from-index` is a `span` and `#st-index-hint` a `button`, both hidden, at the end of `#st-filter`.

Further decisions:

- **When a place is restored.** Only for files that came since the last word about a session, and in whose tab nothing was done since. So a session made from open files moves nothing, in no tab, and neither does a new name.
- **A file is held back** from the start of a request that opens, makes or mends until its `session.updated` is there. A tab that did not ask cannot know what comes; there the first view is replaced by the restored one.
- **`openSession` settles when the state of the page is whole**, that is after `session.updated`. The session that is open already, and leaving without one, ask nothing: the server would send no event.
- **"The user did something"** is a pointer press, a key, a turn of the wheel, or an action of `Session` that changes what is shown. It counts until another session comes.
- **What counts as new on the screen:** the file, the container, the filter, the top line. The share alone does not count: it changes when a file grows, in tabs that nobody uses.
- **The name of a restored list.** A session names a list in a document by an id. The page asks once more for `profile.get` of the document and takes the name from its members. For a record of lines the breadcrumb says `record`: nothing tells its number.
- **When another tab closes the file on the screen,** the next one is shown, and that is not saved: nobody did anything here.
- **A file that was never looked at** is left out of the view: it would come back the same way.
- **`#drawer`** is there again, as in the preview, empty and hidden, with its frame in `indexes.css`: g fills it, and may not change the layout.
- **More options of the demo:** `indexableFrom` lowers the 256 MiB for tests, `indexing` takes a `Stepper`, a `DemoSession` can be `open` at the start and have `held` files; `demo.html?session=api errors` and `?exporting=1`.
- **The demo:** `refused` is `session` before `inside` before `small`. `march import` has 96 MB of indexes that no file of it needs any more, so that there is something unused to clear.
