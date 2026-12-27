# bigjson phase 3, package w: task list

**Package:** "Package w: Tab state" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-w-tabs`.

**Goal:** everything that can be done with changes can be done through `session.changes`, in every order of answers and events; the rows on the screen follow without a jump.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. Each guard is taken out once by hand at the end, and a test has to fail.

Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.

## Decisions

- **How many windows `refresh(…, null)` asks for again at once** (left to the package): one, from the record at the top of the screen on, when the view looks at its rows the next time. So a view that is not on the screen asks for nothing until it is shown. What lies beside the window is asked for as after a jump.
- **What is known of a change decides how much of the cache stays.** When every touched record is in the cache, nothing new can stand between the others: what lies above the first touched one stays. When one is not there, or any may be touched, everything beside the window goes: a new record can be anywhere, and nobody reads a place out of an id.
- **An answer that is older than the request was sent for** is taken: a server that breaks its promise must not make the page ask for ever. Every other older answer is dropped and asked for again, so each new question needs a new event.
- **`Pending.rev` comes from events and from `change.list`**, never from windows. After a save or a reload it stays as it is, because nobody tells the new one; it is only compared with.
- **`moveTo` hangs on the event `done`**, in the same turn. The answer to `save` does the same when it comes first, and the second of the two finds nothing left to do.
- **After a save or a reload an answer to a question from before says nothing.** Nobody tells the state that follows, so its number cannot tell; the page counts these moments itself.
- **A view that is unknown to the server while a save runs** is left as it is: the end of the save tells where its records are. When the save fails, the view is opened again.
- **An answer to `save.as` has no anchors**, so it waits for the event, with a limit.
- **`drop`** is what the user was asked about. `close`, `closeAll` and `reload` take it with a function `busy`: with it `busy` goes back to the caller, without it the sentence is told as every other. So no caller had to change. `rebuildIndexes` rejects already, and takes only the number.
- **`keep` of `view.hint`** carries what was folded by hand, the current line, the record of the editor, and for the file itself the records in which other lists lie. It goes with the next hint, and at once when a save begins.
- **A list inside a record that has no view at a save** follows its record when the way to it has only names. With a number in the way it can be another item now, so it is left, and the file shows the list above.
- **A draft whose record is gone** after a save is dropped with a sentence, also that of a new record behind it; one at the start of the list stays.

- **While the ids of a file may be old, no change is sent.** After a lost connection the page asks for the list of changes and compares `rev`, and a view that is shown again, or whose file was told, is asked about with `view.hint`. A change that the user makes meanwhile waits for the answer, and is refused when the file is another one. What stays open: between a reload in another tab and the moment this tab hears of it, a change can still go out; only the server could refuse that one.
- **An editor on a new record that is taken back** ends with the sentence. Whether the record is there, `record.get` tells, asked only when an event names it or any record.

## Where the plan's text and the code differ

- The leftover "`show in context after typing the same text`" is done by package k of phase 5 (`text that was typed back stays`, `test/session.test.ts`). ~~Test: `show in context after typing the same text`.~~
- "A bulk change deletes this record. Revert it in Changes" is two sentences, so the second has its full stop, too (the same rule).
- "Pending changes are lost." is one sentence, so it stands without its full stop (style guide, rule 10).

## Task 1: windows of another `rev`

Files: `web/src/windows.ts`, `web/test/windows.test.ts`.

| Test | Input | Result |
|---|---|---|
| `a touched record is asked for again` | `refresh(5, ['0'])` | one window for the part that holds it; the row stays until the new one is there |
| `any record` | `refresh(5, null)`; several places | the part on the screen; the others only when they are shown |
| `an answer of an older state is dropped` | an answer with `rev` 4 after `refresh(5)` | not shown; asked again once |
| `an answer of a newer state` | `rev` 6 before its event | shown; the later event asks for nothing twice |
| `a pending window of an older state` | `view.records` with an older `rev` | dropped, asked again |
| `new and deleted rows keep the place` | a record is inserted above the top line; the pinned line | the pinned line stays at its height |
| `what is open stays open` | folds, openings in parts, of a record that is not touched, and of one that is | kept; asked again |
| `a server that stays behind` (added) | each answer is older than what the page knows | taken; no question without end |
| `a new record that is gone` (added) | the top record was new and is taken back | the place is found by its share |
| `what lies above a touched record stays`, `a touched record far above the screen does not move the place`, `a new record is found where nobody knew of it` (added) | which part is read again | as decided above |
| `a view of a file with changes asks no more than another one`, `a text that was faster than its event is asked for once` (added) | an answer before its event | one question |
| `nothing matched, and now something does`, `nothing is certain of the way that was tried before a change` (added) | a filter without a match, then a change | it is looked for again |
| `a file that grows meanwhile`, `an index that ends meanwhile` (added) | `index.progress` while the part is read again | all of it is there |
| `a stopped search stays stopped` (added) | the user has stopped the search, then a change | the rows that are there, no more |

- [x] Commit `feat: show records again after a change`

## Task 2: the actions

Files: `web/src/{changes,session,files}.ts`, `crates/bigjson-text/texts/editing.toml` with what `cargo texts` writes, `web/test/{changes,session,files,edit-hooks}.test.ts`.

The table of the plan, as it stands, and:

| Test | Input | Result |
|---|---|---|
| `a close that would lose changes` (added) | `busy`; with `drop`; several files | back to the caller, once for all; closed; without a caller the sentence |
| `a reload that would lose changes` (added) | the same, and `index.rebuild` | the same |
| `a record is found by its id` (added) | in this list, in another one, gone, hidden by the filter | current, at the top; the list opens; `false` |
| `a zoom into a record with changes` (added) | `zoomIn` on a touched and an untouched record | `container.find` only for the first |

- [x] Committed together with task 3

## Task 3: save

Files: the same.

The table of the plan, as it stands, and:

| Test | Input | Result |
|---|---|---|
| `the server learns what to keep` (added) | folds, the current line, the editor | `keep`, once for each change of it; at once when a save begins |

- [x] Commit `feat: make changes from the page, and stay in place after a save`: the two tasks share the class, so neither passed its checks alone

## Task 4: random orders

`web/test/changes-random.test.ts`, as `stages-random.test.ts`: two tabs, random steps, answers and events delayed in every order: at the end both show what a new tab shows. The server is a model in the test: the demo server learns to edit in package v.

- [x] Commit `test: mix the changes of two tabs at random`

## After the review

- [x] `a list in a document waits until the file is indexed again` (`changes`)
- [x] `the server knows of its record at once` (`changes`)
- [x] `a save that nobody told of`, `another tab has only changed something`, `it is lost once more before the answer`, `the server does not say what is pending` (`changes`)
- [x] `while it was hidden`, `and one that nobody has touched`, `restore does not take an entry of the new file` (`changes`)
- [x] `numbers in the breadcrumb of a document do not outlive a save` (`files`)
- [x] `it was new, and is taken back` and its neighbours (`changes`); `goToRecord` leaves no current line that is not there
- [x] `a view that nobody looks at does not gather what has changed` (`windows`)
- [x] Seven guards that had no test

## After the second look

- [x] `undo does not overtake a change that waits` (`changes`)
- [x] `a change while this tab reads the file again`: `file.reload`, `index.rebuild` (`changes`)
- [x] `the list was never loaded` (`changes`). Nothing is loaded for it. After a save, or a reload, each pending change has made a step of its own, so as many steps as changes, or fewer, tell that there was none
- [x] `an answer that a second jump drops has brought nothing` (`windows`)
- [x] `and the list gets a new view` (`changes`)
- [x] `the breadcrumb of … that has moved`, `of two questions … says that it is another file`, `the record of the editor is looked for` (`changes`)
- [x] A look at `hello` that could never tell anything is gone; no limit of time decides over the random orders

## At the end

- [x] Take each guard out once, see its test fail, put it back
- [ ] Merge `origin/main`, all checks, one push, the report
