# bigjson simple view, package v12: task list

**Package:** "Package v12: Joining one" in [the plan](2026-12-30-bigjson-simple-view.md), its tests. Branch `claude/v12-joining`, from `8af19a0a`. The documents of v12 are written elsewhere. v11 is not in Release 1.

## Tests of one file

- [ ] 1. Contract, `web/contract/trees.test.ts`: `every tree of the cases`; `random filters through the tree and back` (10,000), with the records that they match. `random searches` stands in `filters.test.ts`
- [ ] 2. `web/e2e/simple-view.spec.ts`: `search, filter and both equal the command line`, 12 combinations on 100,000 records
- [ ] 3. There too: `the records do not move`, `follows a file that grows`, the first record 45px below the top bar in both looks and with a finger's size
- [ ] 4. There too: `every old control has a new place, by keyboard`. By mouse it stands in `filter.spec.ts`
- [ ] 5. `web/e2e/popup.spec.ts`: `builds the filter of the design by keyboard`, `the help is right in the program`, `is safe with names from a file`
- [ ] 6. `contrast, names and focus`: both looks, 1280, 700 and 390px: popup, menu, second line
- [ ] 7. `a session of 0.2.0 with stages`: what `before.spec.ts` leaves open

## The known points

- [ ] 8. Each is looked at, and mended with a test or left with a reason

## Tests of several files, when n2 to n4 stand

- [ ] 9. The same search and filter over three files, against the command line: the rows, the sums, the order
- [ ] 10. `Go to record` and a click on a file lead where they say

## The end

- [ ] 11. A fault put into the product for each new test, seen, and taken out
- [ ] 12. All checks on the merged tree, the report
