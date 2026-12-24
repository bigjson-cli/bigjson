# bigjson phase 2x, package f: task list

**Package:** "Package f: Sessions and storage in the page" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`. Branch `claude/p2x-f-sessions-page`.

**Goal:** everything of UI reference 15 and 17, the keys of 18, and `Indexes…` in the menu of a file.

All paths are below `web/`. Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests of the plan exist under exactly its names; tests marked **+** are added here. Every panel is tested with the messages of an answer in one turn and each in a turn of its own (`inTurns`). Before each commit `npm run check`, `npm run typecheck`, `npm test` and `npm run build` pass.

## Task 1: button, menu, small dialogs

Files: `src/sessionspanel.ts`, `src/styles/sessions.css`; new `test/sessionspanel.test.ts`.

| Test | Input | Result |
|---|---|---|
| `the button names the session` | none; one; a name of 64 characters | `No session`; the name; the whole name in the tooltip |
| `the menu offers what fits` | with and without a session, with and without files | the entries of UI reference 15 |
| `a session is saved from what is open` | `Save as session…`, `Enter` | `createSession(name, 'current')` with the name of the active file |
| `a new session starts as chosen` | both choices; no open file | `current`, `none`; the choice is not shown |
| `a wrong name is told at once` | `bad_name`, `exists` | the sentence below the field; the dialog stays |
| `copies and a running pipe` | an answer that takes long; `busy` with a pipe | `Copying N files…`; the question, `force` |
| `an export asks first` | `busy` | the question; `Stop it and switch` sends `force` |
| `standard input asks first` | `busy` with a file that has `input`: arriving, ended, in the session and not | the texts of UI reference 15; `Switch` sends `force` |
| **+** `the new name shows at once, with what is being opened` | a switch whose answer is held back; refused; connection lost | the name and `Opening NAME…`; both gone and the old name back |
| **+** `leaving says what is saved` | `Leave the session` | `Left NAME. Everything in it is saved.` |
| **+** `what a switch refuses is told` | `session_busy`, `session_damaged`, lost connection | the toast; nothing stays disabled or pending |

## Task 2: the dialog `Sessions`

| Test | Input | Result |
|---|---|---|
| `the list says what each one is` | all four states | name, state, number of files, three names, size, last use |
| `the arrows move and enter opens` | `↓` `↑` `Home` `End` `Enter`, double-click | the selection; the session is opened |
| `a session elsewhere cannot be opened` | elsewhere, damaged, the open one | `Open` disabled, no request |
| `deleting says what goes` | a session; one with copies | the size; the sentence about copies of a pipe |
| `the focus goes to the next row` | delete; rename; duplicate | the next row; the changed row |
| `finding from eight on` | 7 and 8 sessions, a text | no field; the list filtered |
| `a name is text` | `<img onerror=…>` as a name and as a file name | text nodes only |
| **+** `another tab changes the list` | a switch of another tab while the dialog is open | the states are new, the rows are the same elements |
| **+** `a list that cannot be read says so` | an error, a lost connection and its return | the reason; then the list |

## Task 3: files that are not there, empty screen, closing

Files: `src/{sidebar,topbar,banner,openfiles,sessionspanel}.ts`; `test/{sidebar,topbar,banner}.test.ts`, new `test/missing.test.ts`.

| Test | Input | Result |
|---|---|---|
| `missing files stand below the open ones` | three of them with three reasons | the texts of UI reference 15; not `aria-current` |
| `a missing file can be found or taken out` | the menu | `mendFiles` with `move` and the picked path, with `open`, with `remove` |
| `files of somebody else wait for a word` | two that are held | the banner with the number; `Open them all` sends one request with both |
| `the empty screen goes on` | none, two, seven sessions | no list; two; five and `All sessions…` |
| `closing many files asks once` | `Close the others` and `Close N files`, 2 of 3 with indexes; with `stdin` among them | one question with the sum; the question of 2h with the sentence about the indexes |
| `several pipes are closed with one question` | two with `input`, `ended`, then one `arriving`, with another file | the texts of UI reference 15; one `closeAll` with all |
| `a stopped bigjson names the session` | connection lost: none; `a`, `my logs`, `x; rm -rf ~`, `$(x)`; `folder` | files; `--session=…`; no command; `--session-dir=…` |
| `the menu of a file leads to its indexes` | `Indexes…` for a file that is not active | active, the file itself on the screen, `openIndexes` |
| `the empty screen leads to all sessions` | `All sessions…` | `openSessions` |
| `closing asks only for indexes` | with and without indexes and session; a dropped copy | asks only with an index; the sentence about the copy |
| `the row tells of an index` | `buildingText` gives a text | in place of the records |
| **+** `an empty session says so` | a session without files; all files missing | `NAME has no files yet`; `None of the files of this session could be opened` |
| **+** `the field card offers the index` | `indexEntry` gives an element | below the conditions |
| **+** `mending shows nothing twice and leaves nothing pending` | pressed twice; refused; lost | one request; a toast; can be pressed again |

## Task 4: storage

Files: `src/storagepanel.ts`; new `test/storagepanel.test.ts`.

`the figures of all parts`, `clearing tells what it freed`, `copies are asked about`, `nothing to clear is disabled`, `waits for the sizes`; **+** `a refused clearing and a lost connection leave nothing disabled`, **+** `another tab changes what is there`.

## Task 5: keys

`Shift S` and `I` in `help.ts`, `test/help.test.ts`, and `LISTED` of `e2e/keys.spec.ts` with its two steps.

## Decisions left to the package

- **Last use:** `now` below a minute, then `N minute(s)`, `N hour(s)`, `N day(s)` below 7 days, `N week(s)` below 5 weeks, then the date as in the Open dialog (`12 Mar 2026`). No `ago`: the examples have none.
- **Rows below 480px:** the name and state on the first line, the file names on the second, the figures (files, size, last use) on a line of their own; in `Storage` the figures move below the name. `More` stays at the right.

## Further decisions

- **A copy** is a file whose `name` is not the last part of its `path`, or has `input`. No field of the protocol says it in another way. `Copying N files…` counts these.
- **The number of indexes** of one file is not in `OpenFile`. The question names it when `index.list` of a JSONL file answers; else it says `Its indexes`.
- **A file that changed since the session was used** has no field in the protocol: no banner.
- **A switch from anywhere** (menu, dialog, empty screen, storage) goes through one function of `sessionspanel.ts`, which asks, tells the failures and keeps the name that is being opened.
