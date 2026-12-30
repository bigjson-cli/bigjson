# bigjson simple view, part v3a: task list

**Part:** the trees and the searches of "Package v3: The demo server" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v3-demo`. The tallies, the profile and the export of several files are part v3b.

- [x] 1. `fields come behind the values`: `demo/query.ts`, so that `web/contract/` is green again
- [x] 2. `the demo gives the trees of the program`: `demo/form.ts`, the cases of the reference
- [ ] 3. `the demo searches as the program`: `demo/stages.ts`, the table of v1
- [ ] 4. `analyze` with `tree`, the lane of it in `demo/server.ts`, `holds`, `filterView`
- [ ] 5. `one change is taken back`: `change.undo` with `seq`
- [ ] 6. `web/contract/filters.test.ts`: 10,000 random filters and 200 random searches on both servers
- [ ] 7. The fields of a session, as v2b keeps them: `demo/sessions.ts`
- [ ] 8. `claude/simple` and what the part takes from merged, all checks

## Decisions

- **The random filters** are made by `web/test/queries/filters.ts`, from the same parts as those of `tests/form.rs`, with a seed. The unit tests look whether every form is among them, and `web/contract/` asks both servers.
- **`FORM_NODES` and `COMPLETED_FIELDS`** are compared with the core in `test/limits.test.ts`.
- **What follows the core and not the plan's text of `form.ts`:** `exists(a) == true` is code without a look at the brackets, as `cond/form.rs` has it now, and an error that is none of the language is thrown on and not read as "no filter".
