# bigjson phase 3, package v: task list

**Package:** "Package v: The demo server" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-v-demo`.

**Goal:** the page can do all of this phase without the program, and the demo server answers like it.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. Each guard is taken out once by hand at the end, and a test has to fail.

Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`; after new texts also `cargo test -p bigjson-text-tools`.

## Decisions

- **Texts or splices** (left to the package): both, each where it is simple. A record is worked out from its text in the file and its changes in the order of `seq`, whenever somebody asks for it. Meanwhile the splices are kept beside the text, because a container path has the names and positions of the file, and a value path those of now. A bulk change stays an action with its set.
- **One long list in a document** is too large to be a text. Its items are records of their own for the changes, and the record around it is worked out from them.
- **`rowsOf`** gives an object that is asked for one record at a time, and no array: a sample has 1.2 billion records. Nobody outside of `web/src/demo/` uses it.
- **`acted`** moves into `edits.ts`, with the other edits of a text.
- **A save that takes time** has an option of its own, `saving`, in the form of `indexing`: `delay` is there already and holds back any request.
- **`failSaveAt`** can be set again on the server, so that a second save goes through. Each step has one code, that of spec 17 which is nearest.
- **`changeOnDisk(file, what)`** also makes a file that has grown, or is gone.
- **A save with nothing pending** writes nothing, and still ends with `save.progress` and `done` in all tabs, because the page waits for it.
- **What the plans of f1, f2 and g1 leave open** and the demo has to decide stands in the report, with each answer.

## Files

`web/src/demo/{edits,overlay,layered,pending,saving}.ts`, `web/src/demo/handlers/{changes,save}.ts`; changes in `web/src/demo/{server,passes,containers,profile,evaluate,sessions,stages,fieldindexes,main,query}.ts` and `web/src/demo/handlers/{file,reload,record,view,indexes,profile,analyze,query,export,hint,cancel,sessions,fs}.ts`; `web/test/{demo-changes,demo-save}.test.ts`; the last test of `web/test/edit-hooks.test.ts` moves; `crates/bigjson-text/texts/{editing,saving}.toml` with what `cargo texts` writes.

## Task 1: edits of a text (`demo-changes`)

| Test | Input | Result |
|---|---|---|
| `the cases of edits` | `cases.json` | every one gives `after`, byte for byte; for `respace` also the style |
| `names are read as in the program` (added) | `"\ud800"` and `"\ud801"` in one object: set, remove, rename | they count as one doubled name |
| `a text that is no JSON says why` (added) | each fault | the reason of the program |

## Task 2: changes, views, steps (`demo-changes`)

| Test | Input | Result |
|---|---|---|
| `each request of changes` | set, rename, replace, insert, duplicate, delete, in a list, an object, a document, a zoomed list; each refusal | the answer, the events in their order, the entry of `change.list`, `pending`; the code and the sentence, and nothing has changed |
| `an edit shows from both sides` (added) | an item of a zoomed list, seen from the record around it, and the other way round | both edited |
| `a list inside a value that is replaced is gone` (added) | replace, delete, undo | `container_gone`; there again |
| `find gives the path in the file` (added) | after an insert before it, after a rename above it; a new value | the path of the file; `container_gone` |
| `counts after a change` | filters, stages, a rest, deleted, new, kept records; one tab and two | those of a view that is opened anew, plus `kept` |
| `one edit never restarts a count` (added) | an edit after the end of a count | one `view.count`, with `done` |
| `a bulk change needs the whole count` (added) | while counting, when done, after `cancel`, without a filter | `counting`; taken; `counting`; refused |
| `undo and redo walk the states` | the table of package b1, task 2, without the memory | the same |
| `limits are those of the program` | texts, a duplicate, the list, the bulk changes, the memory: at the limit and one above | the same codes |
| `drop is asked for` | close, reload, rebuild, switch, with and without the right `rev` | `busy`; done |
| `the demo forgets the changes of a file` | moved from `edit-hooks`; and `file.reload` | `forget` with its id |
| `the export has the changes` | all formats, a query; a change while it runs | the records as they look; those of the start |
| `the profile follows a bulk change` (added) | bulk, undo; a single set | `profile.ready` once each; none |
| `a preview shows the first three` (added) | each action; a wrong path, a wrong text | `before` and `after`; `change_refused` |
| `random changes give the records of a model` (added) | random steps of all kinds on lines and a document, a save, and more steps | each record, the counts and the windows both ways are those of a model that plays the list from its start; the saved records and their places |
| `the ids and the ways that are told` (added) | 1,000 touched records and one more; 1,000 changed places and one more | the list; `null`, and the empty path |

- [x] Commit `feat: let the demo server edit`

## Task 3: save (`demo-save`)

| Test | Input | Result |
|---|---|---|
| `a save moves the ids` | insert, delete, save; lines and a document; a zoomed list | new ids, anchors, `keep`; the text of the file; the views are gone |
| `a save fails where the test wants` | `failSaveAt`, each code | the changes stay, and a second save goes through |
| `a save takes its time` (added) | `saving` with steps: progress, every request that is refused, `cancel`, a closed tab | `saving`; `cancelled` and nothing has changed; the save goes on |
| `a file that changes on the disk` (added) | changed, grown, gone | `changed`; `busy` until `force`; `changed` |
| `save as moves the file` (added) | a new path; one that exists; its own; one that is open | the same id with the new path; `exists`; refused twice |
| `a session follows a save` (added) | a session with places, stages and an index | all on the new file |

- [x] Commit `feat: let the demo server save`

## At the end

- [x] Take each guard out once, see its test fail, put it back
- [x] Try the demo server on the samples in Chromium: the page has no controls for editing yet
- [x] Merge `origin/main`, all checks, one push, the report

## After the review

- [x] A view in a list that nobody has touched is followed through a save
- [x] A save of nothing does not look at the disk
- [x] Each question before a session is left is asked once; the export has its own sentence until package q writes the one for both
- [x] A new item that stands alone in its list can be deleted
- [x] A change of one record stays with its value, and a new member with its object; without it the change rests. The path is read again only in a bulk change
- [x] Undo without a look at the other new records; `failed` in all tabs after a fault behind the last step; `bad_request` for a wrong form; `changed` with two members of one name; the guards that had no test
- [x] The texts of package d for a file with several names and for its own path
- [x] After a save, and after a rebuild, a list of a document is `container_gone` until the index has come to it again, as in the program; `savedIndexing` slows only that
