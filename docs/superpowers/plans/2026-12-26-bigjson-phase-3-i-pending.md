# bigjson phase 3, package i: task list

**Package:** "Package i: The pending bar, the drawer, Save as and the questions" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-i-pending`.

**Goal:** the user sees what is pending, takes any of it back, saves, and is asked before something is lost.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. Each guard is taken out once by hand at the end, and a test has to fail.

Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`; after new texts also `cargo test -p bigjson-text-tools`.

## Decisions

- **The words of the questions beyond those of the plan** (left to the package) stand in `crates/bigjson-text/texts/pending.toml`. Several files: "Close 5 files?", "12 pending changes in 4 files will be lost", then a list with the names of the first three and "and 1 more". The names are a list and not a part of the sentence, so a name cannot turn its direction. What stays is said when nothing else in the dialog says it: "The file on disk stays as it is".
- **One question for everything.** What is asked about piped data, or about indexes that go with a file, stands in the same dialog as the pending changes, with the title and the button of that question.
- **The page asks first when it knows of changes, and else sends without `drop`.** On `busy` it asks the server for the list, and then the user, with the numbers of now. A yes hands on the `rev` of each file as it was when the dialog opened. That goes on until the server has done it or the user says no.
- **A number that nobody has told yet** (`rev` is 0) is asked for before the question. Otherwise the first yes would always be refused.
- **While a save of the file runs nothing is asked:** the server refuses with "Wait until the save is done".
- **Closing several files** shows another one before `busy` comes back. Who asks brings the file of before back to the screen, unless the user has gone elsewhere, so it is there after `Cancel`.
- **Switching:** the server's sentence is shown whenever changes are pending or a save runs. What the page knows of its files chooses only the title and the button; after a yes the title is "Switch anyway?", because only the sentence says what the next question is about. When it knows of none it asks each file once, so that a question about an export is never shown for changes. `busy` and `unsaved` come back to the dialog as often as the server sends them.
- **Rebuild** has one question: "Read `<name>` again?", with the sentences of today and the number of changes.
- **Why Save cannot do it** leads straight to Save as with the reason (`no_space`, `cannot_replace`, `locked`): one dialog, not two. `changed` and `write_failed` have a dialog of their own.
- **Save as stays open until it is done,** with its progress and `Stop`. Who closes it lets the save go on: the bar has its progress and `Stop`, too. A failure is told then as one of Save.
- **`Stop` before the save has begun** (it waits for the changes before it) stops it as soon as it begins.
- **`Stop` is there only for a save of this tab.** With one of another tab `Discard all` stays, and is off.
- **"Saved" is told only when something was written.** `changes.save` ends without a word when nothing is pending.
- **An entry of the drawer is kept by its `seq`,** so the place, the focus and a selection stay when others come.
- **Renamed keys and duplicates** are not in the table of the reference. "Record 5 · user.plan renamed" has the old and the new name below it; a duplicate is "New record after 5".
- **A file with pending changes has the dot of the reference,** section 8, in the sidebar: no other package has it.
- **The browser is not asked to ask** when bigjson has stopped: the changes are lost already.

## Where the plan's text and the code differ

- `askToDrop(files, loss, run)` became `dropChanges(session, files, { loss, ask, run })`: a second question needs the session, and the caller adds its own sentences. `askToDrop` is the question about changes alone. `Loss` has no `switch`: there the server's sentence is the question.
- The bar has `Stop`, not `Cancel`, while a save runs, as the dictionary says.
- "A bulk change deletes this record …" and the refusals of Save as are texts of other areas and come from the server.
- `web/test/session-files.test.ts` (package w) had two checks of the exact arguments of `closeAll`; they look at the files now, because each call carries `busy`.
- The word `discards` of the reference was not in the dictionary. The owner has allowed it, so it stands in `plain.txt`.

## Files

`web/src/{pending,saveas,banner,sidebar,sessionspanel,indexpanel,app}.ts`, `web/src/styles/pending.css`, `web/test/{pending,saveas,banner,sidebar,sessionspanel,indexpanel}.test.ts`; `crates/bigjson-text/texts/pending.toml` with what `cargo texts` writes. `openfiles.ts` needs nothing.

## Task 1: bar and drawer (`pending.test.ts`)

| Test | Input | Result |
|---|---|---|
| `the bar says what is pending` | 0, 1, 2, 12,000 | hidden; "1 pending change"; "2 pending changes"; the number formatted |
| `the buttons know what is possible` | nothing to undo; saving here, and in another tab; read-only | off; off, with `Stop` in place of `Discard all` for a save of this tab; no bar |
| `discard asks` | the button; `Cancel`; another file comes to the screen meanwhile | the text of the reference; nothing; nothing is discarded. `Discard all` can be undone |
| `the drawer names each change` | every row of the table "Changes drawer", renames, duplicates, unknown numbers, stages | title, before, after, filter; newest first |
| `a change leads to its record` | click, `Enter`; one in another list; one that is gone; two in a row | the record is current; the list opens; the sentence; only the last one tells |
| `older ones` | 1,001 changes | "Show older" |
| `another tab adds one` | while the drawer is open, scrolled | the list grows, the place and the focus stay |
| `names in the drawer are text` | markup, U+202E, a line break | text, cleaned |
| `one change is taken back` (added) | `Revert` by keyboard, the last one | it is gone; the focus goes to the next one, then to `Close` |
| `the focus stays when a button goes` (added) | `Undo` of the last step, a save that begins | never on a button that is off or hidden |
| `the drawer follows the file` (added) | another file, none; `leave` before `show` | its changes; closed; no fault |

- [x] Commit `feat: show, review and take back pending changes`

## Task 2: Save (`pending.test.ts`, `saveas.test.ts`, `banner.test.ts`)

| Test | Input | Result |
|---|---|---|
| `a save shows its progress` | the demo server with `saving` | "Writing a new copy… N%"; `Stop`; the notification "Saved" |
| `each failure has its dialog` | each row of spec 17 for Save | the sentence and the buttons of that row; Save as opens with the reason |
| `a file that grows` | `busy` | the sentence, `Cancel`, `Save anyway` |
| `save as` | a path; one that exists; its own; an empty one | the file with its new name; "Replace it?"; the sentences |
| `piped data and copies` | `⌘S` on `stdin`, on a dropped file | Save as with the reason |
| `a save while a value is typed` | `commit` gives `true` late; `false` | the save is asked for after it; not at all |
| `another program still writes` | `isLate` | the banner with the name as text, `Close`; gone after the next save or reload |
| `save as that runs` (added) | progress, `Stop`, closing the dialog, a failure after that | in the dialog; stopped; it goes on; told |
| `nothing to save` (added) | `⌘S` without a change, with `--read-only` | no request, no notification |

- [x] Commit `feat: save and save as`

## Task 3: questions before a loss (`saveas.test.ts`, `banner.test.ts`, `sidebar.test.ts`, `indexpanel.test.ts`, `sessionspanel.test.ts`)

| Test | Input | Result |
|---|---|---|
| `closing asks` | one file; three of five; `stdin` with changes; indexes and changes | one question each, with the words of the plan |
| `reload, reopen and rebuild ask` | each | "Read `<name>` again?", the same text, "Discard changes and reload" |
| `a change of another tab in between` | the dialog is open, `rev` goes up, then yes | `busy`; the question again with the new number |
| `a change that this tab has not heard of` (added) | the event is on its way | sent without `drop`, then asked |
| `closing several files brings the one of before back` (added) | `busy` for the file that was on the screen, `Cancel` | it is on the screen |
| `switching asks once` | the server's sentence; a second `busy` after yes; `unsaved`; changes and an export that runs | the dialog that exists; the question again with the new sentence; its own title; one question after the other, and nothing is lost before the last yes |
| `a file that is being saved is not dropped with the others` (added) | several files, a save that fails while the dialog is open | its changes stay, and are asked about |
| `leaving the page` | with and without changes, after bigjson has stopped | the browser is asked to ask, or not |
| `a changed file with changes` | the banner | that they cannot be applied, `Export pending changes`, `Reload`, which asks |
| `a file that is gone` | the banner | `Save as…` |
| `a file with changes has a dot` (added) | a change, undo | there; gone |

- [x] Commit `feat: ask before pending changes are lost`

## At the end

- [x] Take each guard out once, see its test fail, put it back
- [x] By hand in Chromium on `demo.html`: bar, drawer, Save as, the questions; both themes, a narrow window
- [x] Merge `origin/main` (it had not moved), all checks, one push, the report
