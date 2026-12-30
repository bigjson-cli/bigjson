# bigjson simple view, part v3a: task list

**Part:** the trees and the searches of "Package v3: The demo server" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v3-demo`. The tallies, the profile and the export of several files are part v3b.

- [x] 1. `fields come behind the values`: `demo/query.ts`, so that `web/contract/` is green again
- [x] 2. `the demo gives the trees of the program`: `demo/form.ts`, the cases of the reference
- [x] 3. `the demo searches as the program`: `demo/stages.ts`, the table of v1
- [x] 4. `analyze` with `tree`, the lane of it in `demo/server.ts`, `holds`, `filterView`
- [x] 5. `one change is taken back`: `change.undo` with `seq`
- [ ] 6. `web/contract/filters.test.ts`: 10,000 random filters and 200 random searches on both servers
- [x] 7. The fields of a session, as v2b keeps them: `demo/sessions.ts`
- [ ] 8. `claude/simple` and what the part takes from merged, all checks

## Decisions

- **The random filters** are made by `web/test/queries/filters.ts`, from the same parts as those of `tests/form.rs`, with a seed. The unit tests look whether every form is among them, and `web/contract/` asks both servers.
- **`FORM_NODES` and `COMPLETED_FIELDS`** are compared with the core in `test/limits.test.ts`.
- **What follows the core and not the plan's text of `form.ts`:** `exists(a) == true` is code without a look at the brackets, as `cond/form.rs` has it now, and an error that is none of the language is thrown on and not read as "no filter".
- **A search is looked for in pieces of 1,000 characters,** because the browser takes no expression of 256 KiB. The limit and its message are those of the program, which counts a `\\` before each sign that a regular expression reads.
- **`change.undo` with `seq`** takes back the last step only when that step has made this change, as `Step::UndoOf` of the plan. A step that reverted a change has made none.
- **The lanes of `analyze`:** a request with `tree` ends the older ones with `tree`, one without ends those without.
- **The view of a session** is looked at when the session is opened, where the program reads the state: `chosen` and `wanted` go when they do not fit the shown file and its filter.
- **`analyze` with `more`** is refused as "not yet" until v3b puts in the profile of several files.
