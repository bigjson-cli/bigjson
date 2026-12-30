# bigjson phase 3, package j-same: task list

**Package:** task 1 of "Package j: Joining" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-j-same`. The page in Chromium (tasks 2 to 4) belongs to two other packages.

**Goal:** the demo server says the same as the program about every change, step, save and refusal.

The design and its references decide who is wrong. Where they are silent, the program is right. For each point a request goes to both servers first, and then the one that is wrong is mended, or a line below says why the difference stays.

## Decisions

- **The program reads the bytes of the demo.** The test writes each sample as the demo lays it out, so ids, places and sizes can be compared, too. The items of long lists are of one size there: the blanks with which the demo fills up shorter ones belong to no record of it.
- **What is compared.** Answers, codes, sentences, `changes.updated`, counts, windows from both ends, `change.list`, and after a save the anchors, the bytes and the ids. Of a `bad_request` only the words before the colon: those behind it are of a library.
- **`touched` after a bulk change** may name more in one server. The test looks that no record is missing that looks different.
- **Seeds.** 20 with 200 steps in the usual run, in four groups. `BIGJSON_RANDOM=n` runs `n` times as many, and `BIGJSON_RANDOM_FROM=n` begins so many rounds later, to share them between processes.
- **A saved file.** The same random steps, twelve at a time, with three saves, the second one with Save as. Over all of them the records, the ids and the numbers have to go on alike.
- **`changes.export`** makes no file in the demo, as an export makes none. What is in it the tests of the program say.
- **`servers.ts`** stays as it is.

## Files

`web/contract/changes.test.ts` (new); `web/src/demo/`: `shapes.ts` (new), and changes in most others; `crates/bigjson-core/src/overlay/`, `crates/bigjson/src/session/{changes,requests,windows}.rs`; their tests.

## The rows (`web/contract/changes.test.ts`)

- [x] `each request goes round`, and `each step is told to all views` and `a message with a wrong form is refused before anything else` (added)
- [x] `200 random steps`: 20 seeds in each run, 2,000 once by hand
- [x] `a saved file is the same`: 20 seeds in each run, 160 once by hand
- [x] `what leaves the server`
- [x] `what would be lost is asked for`

## What was wrong

In the program:

| Fault | By |
|---|---|
| A new value on one line was spaced anew. It stays as typed (section 10, "Spacing of a raw edit"). | design |
| The spacing of an object on one line was taken from what stands behind it. | design |
| A list whose record or value a change has taken away went on, with all records marked deleted. It closes with `container_gone`. | section 10, "Nested containers" |
| A new record at the start of a list took over its spacing only when the index had come to the first record. The step waits for it now, and so does `container.find`, which said `bad_id`. | design |
| A new record at the start did not see a bulk change of the first record, and took the spacing of the file. | design, "Spacing of a raw edit" |

**Not mended, seed 458 of the 2,000:** an edit moves to another member. In `{"n":1,"o":{}}` delete `n`, rename the member `o` to `n` in its list, set `n` in all records to `null`, set or rename `["n"]` in the record, and take the deletion back. The last edit was made in `o`. The program gives it to `n`, the demo leaves it at `o`. An edit has to stay where it was made (`a_change_stays_with_a_value_that_a_bulk_change_brought`), so the demo is right. It is of the kind of "An edit can still move to another value" in `docs/HANDOFF.md`, and waits with it.

In the demo:

| Point | Fault |
|---|---|
| Messages | the form was not looked at first; look-around, back-references and flags in a pattern; `ß` and `SS`; `session.mend`; which place a `bad_id` names; the order of the checks |
| Changes | `set` made a member; `changed`, `touched`, `kept`, `before`; windows from a record that is gone; counts after a step without effect; the spacing of single values and of lists; which new record comes back first |
| Changes, found by the 2,000 seeds | a count missed what had changed in a list while it was gone; a name that a bulk change has brought was free; a member whose name comes back was not marked; the comma of a member that a bulk change has brought |
| Saving | events and their order; paths; bigjson's own folder; `exists`; places of a session that are not there; twice to four times the time with each save; empty lists and files; the numbers of changes and new records after a save; the line end at the end |
| Leaving | a yes went on after the switch, and for another session; a yes to stopping a save was none to its changes |
| Exports | paths were not looked at |
| Stages | no limit for the number of lists |

## What stays different

| Difference | Reason |
|---|---|
| Words behind "The message cannot be read:" | those of a library |
| `not_open` for a change of a tab without a view | the program cannot know what such a tab has seen; a page always has a view |
| `changed` when items of one list go and others come | the program works out one difference, the demo adds up its steps: it can name the list for the item |
| `touched` after a bulk change | see "Decisions" |
| `records: null` and `index.progress` after a save of a document | the demo has an option for it, `savedIndexing` |
| `save.progress` that come close together are one | only the program has a queue for a slow tab |
| How large the file gets, in the first `save.progress` with a bulk change | the program estimates it |
| What is in a broken record | the program lists it up to the fault; no page asks for it |
| Save on a copy, `is_in_own_folder` for Save, `view.open` in the moment of the swap, `save.late` | the demo has no copies and no disk, and swaps in one go |
| A second Apply after a connection that broke makes a second record | in both servers: nothing in a request says that it is the same one |
| A count that is not done is told at once by the demo | the program tells the first one when it has looked at something |
