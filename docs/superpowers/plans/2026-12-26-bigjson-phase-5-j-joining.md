# bigjson phase 5, package j: task list

**Package:** "Package j: Joining part one" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-j-joining`, from `bf5894d`.

**Goal:** what exists can be relied on, and every acceptance point has a result as far as phases 0 to 2z go.

Files: new `web/e2e/accessibility.spec.ts`, new `docs/measurements/part-one.md`, `docs/measurements/*.md`. Files of the packages of part one only where a test shows a fault, each in a commit of its own, and never one that an open branch holds.

## Decisions

The section leaves no point to the package. These were open all the same:

- **Editing is not looked at.** It is package o's. A control of editing that stands in a state of these tests is looked at with the rest, because axe looks at the whole page. What axe finds there goes to o, in the report.
- **What axe is not sure of** (`incomplete`) is listed once by hand and stands in the report. A test holds only what axe is sure of.
- **One call of axe after another:** two at once fail.
- **A table of actions**, each with its section of the UI reference and its keys. An action that belongs to editing or to the schema check is not in it.
- **The focus is looked at after every step of that table**, in one helper, so that no step can leave it out.
- **The focus can be seen** when the element, or the box around it that shows it, looks different with the focus than without: the outline is compared, not a colour.
- **Numbers** are taken in a working copy of their own, so that the commit above the tables has no changed files.
- **Fuzzing:** `scan`, `cond`, `query` and `doc` have changed since the table was written, so there is an hour in all: 12 minutes for each target.

## Task 1: `web/e2e/accessibility.spec.ts`

- [x] `axe finds nothing`, both themes, each state of the plan, reduced motion
- [x] `everything has a key`, with `the focus is always somewhere` after each step
- [x] `the focus can be seen`, both themes
- [x] each test was seen to fail: a name taken away, a key taken away, a focus let go, an outline taken away
- [x] Commit `test: do everything by keyboard and look with axe`

## Task 2: tests that fail now and then

- [x] for each of the seven: the cause under load, then a mend by state, or the program when the fault is there
- [x] those in files of open branches go into the report: `records that fail are counted`, whose preview is ended by two real seconds, and the answer of a reload, which comes before the session knows the new places (`Files::replace`)

## Task 3: guards of `measure` and `large` without a test

- [x] take them out by hand; a test for each that can make a wrong number believed, leave a file behind, or leave a program running
- [x] the rest is named in the report

## Task 4: numbers

- [x] `cargo xtask measure`, `cargo xtask large` with the shipped program, 10 GB, one after the other
- [x] an hour of fuzzing
- [x] `docs/measurements/README.md`: the commands are built
- [x] `docs/measurements/part-one.md`: a line for each target and each acceptance point, and the acceptance of phase 2
- [x] Commit `docs: write down what part one has reached`

## End

- [x] join `main`, with the new look when it is there, and look with axe again
- [x] all checks, one push, report
