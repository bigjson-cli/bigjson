# Tasks of package page (one filter syntax)

Plan: [2026-12-29-bigjson-one-filter-syntax.md](2026-12-29-bigjson-one-filter-syntax.md), section 7.

- [ ] A test runs every example of the README with the built program
- [ ] README: the filter once, in a table; the part on queries refers to it; the two surprises; what a filter cannot say
- [ ] Texts: the example in the query field, `--help`, the two surprises in the help dialog
- [ ] The query field in Chromium, both looks: colours, completion, the old form, several lines, the screen reader
- [ ] End-to-end tests: one filter in the bar and in `$.filter(…)`, the old form, completion inside of `$.filter(`

## Decisions left to the package

- Where the README examples are tested: `crates/bigjson/tests/readme.rs`, with the program itself, so that the command lines are run as a user writes them.
- The two surprises in the page: a note at the end of the dialog of the keyboard shortcuts, under no new group.
- The page of the launcher shows no query and stays as it is.
- `Expected a query such as $.map(r => r.id)` is a message of the Queries reference and holds: `map` takes a function.
