# bigjson phase 1, package 1g: the panels — task list

Plan: `2026-12-23-bigjson-phase-1-viewer.md`, section "Package 1g". Every task is test-first: the test, seen failing, then the code, then a commit. Tests keep the names of the plan. All web checks pass before each commit.

## Decisions left to the package

- **Where the text of the server start comes from for several open files.** The command names all open files: the active one first, then the others in the order of the list. A path with other characters than letters, digits and `_ . / : \ -` is quoted. With no open file the command stands alone.

## Further decisions

- Panels keep the elements that they found when they were mounted. `mountPanels` ends the document and window listeners of an earlier mount (one test file mounts many pages).
- The row actions and the message `.nothing` are put into `#viewport` only when they are first needed, and put back if the data view has replaced the content.
- Whether a value is a non-empty array or object (for "Zoom in") is read from the kind of its line, and for a value in a closed record from the record's text.
- The demo's file tree is that of the preview, with the sample files of the server at their folders.

## Task 1: four demo handlers

Files: `web/src/demo/handlers/{prefs,fs,profile,reload}.ts`, `web/src/demo/profile.ts`, `web/test/demo-panels.test.ts`.

| Test | Input | Result |
|---|---|---|
| `preferences are kept while the server runs` | `prefs.set`, then `prefs.get` | the new value |
| `folders of the preview` | `fs.list` for `/var/log/shop`; an unknown path | holds `events-2026-12.jsonl`; `not_found` |
| `completion` | `/var/l` | `/var/log/` |
| `a dropped sample is found` | `fs.locate` with name, size and hashes of a sample; another name; no hashes | its path, `sure: true`; no match; `sure: false` |
| `the profile of a list` | `profile.get` of the events | `user.email` with format `email`, `whole: false`, `suggestions` empty |
| `the profile of an object` | `profile.get` of `orders.json` | member `orders` with 250,000 children |
| `reload ends the views` | `file.reload`, then a request on a view | `not_open` |
| `a better profile follows when the index is done` (added) | indexing in steps | `whole: false` first, then `profile.ready` |

## Task 2: layers

Files: `web/src/layers.ts`, `web/src/styles/layers.css`, `web/test/layers.test.ts`.

| Test | Input | Result |
|---|---|---|
| `one popover at a time` | open two | the first is closed |
| `escape gives the focus back` | open from a button, `Esc` | the button has the focus |
| `arrows go round in a menu` | `↓` on the last entry, `Home`, `End` | first, first, last |
| `notices wait for each other` | two notices at once | the second is shown 3.5 seconds after the first |

## Task 3: top bar, view bar, sidebar, empty screen

Files: `web/src/{topbar,viewbar,sidebar,panels}.ts`, `web/src/banner.ts` (only `START_COMMAND` and the message when nothing is shown), `web/src/styles/panels.css`, `web/test/{topbar,viewbar,sidebar}.test.ts`, `web/test/panels-page.ts` (a helper of the tests).

`topbar.test.ts`: `the tab title`, `no file is open`, `a narrow window`. `viewbar.test.ts`: `depth buttons`, `the breadcrumb has every level`. `sidebar.test.ts`: `a file row while indexing`, `closing by keyboard`, `reopen from the file's menu`, `the field list`, `finding a field`, `the field card`, `large numbers keep their digits`, `a member jumps`. Inputs and results are those of the plan.

## Task 4: status bar and Go to

Files: `web/src/statusbar.ts`, `web/test/statusbar.test.ts`.

Tests: `the count`, `the position`, `go to reads its input`, `waiting for the index`, as in the plan.

## Task 5: opening files

Files: `web/src/{openfiles,drop}.ts`, `web/test/{openfiles,drop}.test.ts`.

`openfiles.test.ts`: `folders, files, selection`, `a double click opens`, `a typed file selects it`, `all files`, `a folder on the command line`, `a file that does not open`, `completion while typing`, `recent files are listed`. `drop.test.ts`: `a sure match opens`, `several matches are offered`, `without hashes the user confirms`, `no match`, `a copy`, `a copy can be stopped`, `both hashes of a short file`, `what is not a file is ignored`. Inputs and results are those of the plan.

## Task 6: row actions, keys, banners

Files: `web/src/{rowactions,help,banner}.ts`, `web/test/{rowactions,help,banner}.test.ts`.

`rowactions.test.ts`: `copy value, path and record`, `no rows, no actions`, `zoom in`, `no control of a later phase`. `help.test.ts`: `the shortcuts dialog lists what works`, `global keys`. `banner.test.ts`: `the banner of a changed file`, `the server stopped`. Inputs and results are those of the plan.

## At the end

The four checks in `web/`, a look at the demo page in Chromium, a clean `git status`, push.
