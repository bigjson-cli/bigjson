# Phase 5, package o (Accessibility of editing): task list

Plan: [phase 5](2026-12-26-bigjson-phase-5-hardening.md), "Package o", and the notes for o in the [notes for later packages](2026-12-27-bigjson-notes-for-later-packages.md). The schema check has no page yet, so its half waits: the dot of a violation, the reasons in rows, the bar, the drawer, `checks a schema by keyboard alone`.

## The section and the code

| The section asks for | On the start commit |
|---|---|
| `Record 41, edited` · `deleted` · `new` is said | Built by h and m of phase 3, as `changed`, `deleted`, `new record`, on every line and after every change by key. Nothing to do |
| The result of an undo is said | Only the number in the bar. The bar goes with the last change, so of the last undo nothing is said |
| The progress of a save is said at its begin and its end | Each percent is said, in the bar and in `Save as` |
| Colours of the bars, the edges and the struck text | The tokens are measured, but no test says that these parts use them |
| Fields of editing have an edge that is seen | They have; the list of the test does not know them |
| `edits a value by keyboard alone` | A long test in `editing.spec.ts` does most of it. Not in it: Save, and the focus after it |
| `a mistake in an edit is said` | The note is there with `role="alert"`; no test with the real page looks at the focus |
| `makes a bulk change by keyboard alone` | Not there |
| `↑` in a fresh field card goes to the last button but one | Holds. Also in every other list of buttons that has the focus itself |
| A key right after `Home` can be lost | Holds: `Home` asks the server, and its answer overrides what the next key has done |
| `#export-query` breaks two rules of axe | Holds: ARIA gives a field of several lines no role `combobox` |
| The button of the delete-session dialog is red on green | Not any more: `destructive` takes the place of `primary`, and a test holds it |
| The count line of a bulk dialog is not announced | Holds |
| `Bulk edit` is not reached while it is off | Holds. It stands in the filter bar, which the simple view replaces: left alone, and named in the report |

## Decisions

- **The query field is a plain field of several lines.** No role `combobox`, no `aria-expanded`, no `aria-multiline`; it keeps `aria-controls`, `aria-autocomplete` and `aria-activedescendant`, which ARIA allows there, and gets `aria-haspopup="listbox"`. The first completion is active as soon as the list opens, so a reader says it then. The field of the filter stays a `combobox`.
- **A key after `Home` waits.** While the target of a key (`Home`, `End`, `G`) is looked for and the rows are not dimmed yet, the keys of the records are kept and done in their order when it is there. Once the rows are dimmed, they do nothing, as before. Kept keys are dropped with a search that ends in any other way, and when the focus has left the records.
- **An undo says `Undo is done` or `Redo is done`**, and with the last change gone `Undo is done, nothing is pending`. The dictionary has no `Undone`. The number itself is said by the bar as before. With the focus on the records the current line is said behind it, so that its new state is heard.
- **Undos that come fast are one.** Nothing is said before the last one is answered and 200 ms have gone by; then the state tells what they led to. So a key that is held beyond the end, also on a slow connection, ends with the right sentence. It goes with the next change.
- **A save says its first sentence, `Writing a new copy… 0%`.** After it `aria-live="off"` holds until the save ends. The end is `Saved`, the dialog that says why not, or the number again.
- **The count of a bulk dialog** is a `status` that is busy while the count runs, so its end is said, and not each step.
- **State and colour:** a deleted record is struck through, a new one has the word `new`, a changed one has a bar where others have none; each bar has a word for readers. An old and a new value differ by the line through the old one, a wrong field by its note, an old preview by its dashed edge.

## Tasks

- [x] 1. `fix: reach the last button of a field card with ↑`: `layers.ts`. Test: `layers.test.ts`, and the card in `keys.spec.ts`.
- [x] 2. `fix: keep a key that comes right after Home`: `scroller.ts`, `dataview.ts`. Tests in `scroller.test.ts`: a key after `Home`, several in their order, one after another target, none when the rows are dimmed, none when the focus is gone; one in `keys.spec.ts`.
- [x] 3. `fix: give the query field roles that ARIA allows`: `completion.ts`, `queryfield.ts`; the tests that look for the old role; `LEFT_OUT` goes from `accessibility.spec.ts`.
- [x] 4. `feat: say the result of an undo to screen readers`: `pending.ts`, `help.ts`, `panels.ts`, `changes.ts` (`undo` and `redo` say whether they were done), `pending.toml`.
- [x] 5. `fix: say a save at its begin and its end alone`: `pending.ts`, `saveas.ts`.
- [x] 6. `fix: say the count of a bulk change when it is done`: `bulkedit.ts`.
- [x] 7. `test: hold the colours and shapes of editing`: `contrast.test.ts`.
- [x] 7a. `fix: outline the JSON editor that has the focus`: its edge alone changed its color, and with the colors of the system not even that.
- [x] 8. `test: look at each state of editing with axe`: `accessibility.spec.ts`.
- [x] 9. `test: edit, save and change in bulk by keyboard alone`: `accessibility.spec.ts`.
- [x] 10. `docs: take the designed screens again`: the outline of the JSON editor, the roles, and what is said. Each guard taken out once, all checks, one push, report.
- [x] 11. After the review: undos that come fast, an old sentence, the focus after a bulk change, the key for the menu after `Home`, and tests for four guards.
