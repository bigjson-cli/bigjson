# bigjson simple view, package v7: task list

**Package:** "Package v7: Suggested, Recent, Syntax" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v7-lists`.

- [x] 1. The data of the help: `filterhelp.ts` as `SYNTAX` of `design/parts/SimpleView.html`; `every line of the help is right`
- [x] 2. `filterlists.ts`: the tabs, `suggested adds with and`, `recent replaces`, `an error stops adding`, `a thousand suggestions`
- [x] 3. The help: `the search of the help`, `the groups`, `the card`
- [x] 4. `lists.css`: `the lists have one height`
- [ ] 5. Merge, all checks, report

## Decisions

- **The tabs belong to `filterLists`.** The seam does not say who draws them and `PopupPart` cannot switch a list, so `filterLists` is the whole right side and mounts `filterHelp` itself under `Syntax`.
- **The list that was used last** stays while the page is open. The first time it is `Suggested`. It is no setting: the plan has none.
- **`shareWriter`, `totalOf` and the groups** are a second time in `filterlists.ts`, because v8 deletes `suggestbar.ts`, which has them now.
- **Recent** has the applied filter first, then the starred ones, then the rest. `Stages of before` is v10's.
- **The card** is in the host of the help, so that a press on it is one inside of the popup.
- **The usage and the records are shown as they are written,** without colours of the language: the page reads no filter by itself.
