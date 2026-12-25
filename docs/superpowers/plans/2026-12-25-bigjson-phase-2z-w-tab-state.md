# bigjson phase 2z, package w: task list

**Package:** "Package w: Tab state and demo server" of `2026-12-25-bigjson-phase-2z-stages.md`. Branch `claude/p2z-w-tab-state`.

**Goal:** everything that can be done with stages can be done through `session.stages`, in every order of answers and events, and the demo server answers like the program.

**Files:** `web/src/stages.ts`, `web/src/demo/stages.ts`, `web/src/demo/handlers/stages.ts`, new `web/test/{stages,demo-stages,stages-session}.test.ts`. Nothing else.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`. Tests marked "added" are not in the phase plan.

## Decisions

- **How a tree that comes in the middle of an action is ordered against its answer** (left to the package). The server changes a tree and tells of it in one order, and there is one connection. So each tree is taken when it comes, whether it is an answer or an event, and the last one is the newest. No action keeps a tree over an `await`: after its answer it looks again whether its stage is still there, and whether the user is still where he was.
- **The newest way of the user wins.** `show`, `showRest`, `edit` and `next` go somewhere after an answer only when nothing newer was asked for and the list is still on the screen. The stage is made all the same.
- **Whose records are on the screen.** When a chain changes, the view that is there is of the old chain until it was opened again. Until then it has no count for the tree, `next` opens a view instead of keeping the records, and a click on the same stage tries again.
- **A stage that another tab deletes under the user:** what stood in the bar stays there as a draft and is not applied, because typed text is in no history. The unchanged filter of a stage that was being edited goes.
- **A list that is not on the screen** follows without a word. Without a view it only remembers the other stage.
- **Counts** are kept until `file.changed` for the file, until the tree is asked for again, or until a filter of the chain changes. That of the stage on the screen is the count of its view, when that has all records of the file.
- **The top** has a count when the list is indexed: its records.
- **A refused edit** (`filter`, `regex`, `stage_refused`) is told at the bar, any other failure as a notice.
- **A rest that was made before its counterpart** stands directly behind it all the same. The pair stands where the first of them was made.
- **The demo server** stores texts and names without the blanks around them. A stage beside another one with the same text refuses an edit to it, whether it is a rest or not, as the sentence says. `stages.text` compiles the copy before it answers.
- **More than 100 patterns** are refused by the demo server now, in a chain and in one filter, with the sentences of the program.

## Task 1: the tree without a server (`test/stages.test.ts`)

`a chain goes from the top down`, `a rest stands below its counterpart`, `a stage has a label` as in the phase plan; added: `what is below a stage`.

Commit: `feat: order and name the stages of a tree`

## Task 2: the demo server (`test/demo-stages.test.ts`)

- `a chain as text`: the table of the phase plan, and cases for what is easy to get wrong: tests on literals alone, a text search inside a value, a pattern as a value, blanks, texts and patterns with ` and ` and parentheses in them.
- `the text has the records of the chain`, `a chain is its links one by one` (added): all pairs of links on valid, broken and too large records.
- `a wrong link is named`, `patterns count in the whole chain`, `a chain has limits`, `the last link is marked` (added).
- The rules of the tree, the table of package b, task 1: `a stage gets an id of its own`, `a stage is there once`, `a stage and its rest have one filter`, `deleting takes all below`, `names are checked`, `the limits hold`, `a stage that is gone`, `a strange tree is made sound`, `random steps keep a sound tree`.
- The requests (added): `a second tab hears of a change`, `a stage that is there is no news`, `trees belong to a container`, `a closed file has no tree`, `a chain that is too long for one filter`.
- The session (added): `a tree comes back`, `a tab that is behind brings nothing back`, `a tree of another tab stays`, `the last stage stays deleted`.

Commit: `feat: let the demo server keep stages`

## Task 3: the actions (`test/stages-session.test.ts`)

The table of the phase plan, on the demo server with the real data view. Added: a chain that changes while a stage is being opened; what stood in the bar when the stage was deleted elsewhere; a list that is not on the screen; the newest way of the user; an edit that cannot be shown and is tried again; the names, and a change that fails.

Commits: `feat: make stages and go between them`, `feat: follow the stages of other tabs`
