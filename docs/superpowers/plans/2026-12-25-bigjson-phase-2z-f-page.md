# bigjson phase 2z, package f: The chain, Next stage and the tree

**Goal:** the user sees where they are, and does everything with pointer or keyboard alone.

**Branch:** `claude/p2z-f-page`, from `4731564`. **Plan:** `2026-12-25-bigjson-phase-2z-stages.md`, "Package f".

## Decisions left to the package

**Which rows are open at first.** All. What the user closes stays closed as long as the page is
open, kept for each place (container). When another stage comes on screen, the rows above it are
opened, so that the shown one is always there to be seen.

**The narrow window** (the sidebar lies over the records, `NARROW` of `topbar.ts`):
- `T` opens the sidebar first.
- Showing or editing a stage from the tree closes the sidebar; the focus goes to the records, or,
  for an edit, to the filter.
- `Esc` in the tree closes the sidebar and gives the focus to the records.

**Other choices**
- A click or `Enter` on the last part of the chain shows the stage as `show` does: with an empty bar.
- The chain and the tree are drawn from `session.stages` and the place only; they keep nothing of
  their own but what is open and where the focus is.
- A menu or dialog of a stage closes when its stage is not there any more, its chain is another one,
  or another place is on screen.
- When a row with the focus goes away, the next row that stays takes it, else the one above.
- After "Edit" from the tree the focus is in the filter.

## Tasks

- [x] Task 1: the chain and Next stage (`test/stagebar.test.ts`), `feat: show the chain of stages`
- [x] Task 2: the tree (`test/stagespanel.test.ts`), `feat: show the stages as a tree`
- [x] Task 3: the records (`test/states.test.ts`, `test/rowactions.test.ts`), `feat: say when a stage is empty`
- [x] All checks of `web/`, contract and e2e, a screenshot, push once, report
