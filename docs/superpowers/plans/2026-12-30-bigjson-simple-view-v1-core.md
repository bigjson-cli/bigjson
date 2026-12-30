# bigjson simple view, package v1: task list

**Package:** "Package v1: Tree and search in the core" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v1-core`.

- [x] 1. The tree: `cond/form.rs`, `cond::form`, `tests/form.rs`, `"tree"` in the cases (both copies) and in the reference, all limits of the plan
- [x] 2. The search: `Link::is_search`, `Tree::Seen`, `tests/search.rs`, the makers of `Link` in the program, the tests, the bench and `fuzz/`
- [x] 3. Fields behind a comparison: `complete.rs`, its tests, section 13 of the reference
- [x] 4. `origin/main` merged when it has 4-s2 and 5-p1, the benches `cond` and `stages` before and after, all checks

## The seams against the start commit

Each was looked at on `d43abfb`:

- `cond.rs`, `cond/{chain,tree,program,facts,eval}.rs`, `cond/columns/plan.rs`: every place of the diffs is where the plan has it. 4-s2 and 5-p1 touch none of them.
- `limits.rs`: nothing of the plan is there yet. The new section stands before "UI, section 15".
- `Link` is made in one place more than the map names: `cond/pattern.rs`, `cond/chain/{tests,property_tests}.rs` (tests), `benches/stages.rs`, `tests/{stages_property,usage_stages}.rs`, and in the program `session/{chain,stages}.rs` and `tests/stages.rs`. In `fuzz/` it is `conditions.rs` alone.

## Decisions

- **`form` and `analyze` do not share the tokens.** `form` reads a text by itself, as in the trial, so `Analysis` and its other users stay as they are. The report has what that costs with large regular expressions.
- **The shape of a tree in the cases** is a text that both programs can write in a few lines: `and[…]` and `or[…]` for a level, `{field op value, value}` for a row with the kind before each value, `<…>` for code, and `not ` before any of them. Section 17.2 of the reference has it.
- **What reads the escapes of a record for the search is a function of its own.** `scan::decode_string` of the seam is made for one valid string: it takes the quotes off a record that is a text, drops a `\u` without four digits, and cuts a character behind a `\` into bytes. The new one does what the demo of the plan does: each escape of JSON is read, a `\` before another character goes, and a `\u` that is none stays.
- **`is_rest` is not looked at for a search**, as in the seam and in the demo.
- **The 50 fields** are a constant too: `COMPLETED_FIELDS_MAX`.
- **Which type a comparison looks for:** that of the field at its left, where whole and other numbers are one type; text behind `contains` and its like; for a `$` name its own. All other fields come behind those. The field at the left is not offered against itself.
- **Which fields:** those that can be named without a beginning at that place. When the left side begins at a name or at `$record`, the fields from there come too, behind the others of the same rank.
- **A comparison with something of which nothing is known**, such as `json(p).a == `, offers all fields in the order of the profile.
- **`an_index_does_not_answer_a_search` stands in `tests/stages_property.rs`**, where a file with indexes is at hand, and not in `tests/search.rs`.

## What waits for v3

The program offers fields behind a comparison and the demo does not yet: the plan gives the demo to v3 (`fields come behind the values`). Until then three tests of `web/contract/` fail, which compare the offers of both: `an analysis is equal`, `the offers in a condition are equal, in the filter bar and in a query`, `a document whose top is an object is equal`. On the commit before `feat: offer fields behind a comparison` all 57 pass.
