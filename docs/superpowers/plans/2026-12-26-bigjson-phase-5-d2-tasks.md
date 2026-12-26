# bigjson phase 5, package d2: task list

**Package:** the demo server's part of "Packages d1 and d2: Bounds of conditions and queries" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-d2-demo`. The program's part was d1's and is on `main`.

**Goal:** the demo server refuses a long regular expression of a condition by the same rule as the program (decision 11), with the same sentence, code and span.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit.

## Decisions

- **The sentence** is the one that the demo has for queries, `TOO_LARGE` of `demo/queries/pattern.ts`. The catalogue has no entry for it yet (the errors of the core are not moved), so none is made and no text is typed.
- **The code** of the refusal is `regex`, as in the program, where every refusal of an expression is one.
- **The 256 KiB for plain expressions** stand in `demo/query.ts`, as they stand in `cond/pattern.rs` and not in `limits.rs`.
- **Where the check is:** where the demo reads a `/x/`, before its flags are judged.

## Tasks

### 1. The constant (`demo/limits.ts`, `test/limits.test.ts`)

- [x] A line for `CONDITION_PATTERN_MAX_BYTES`, then the constant
- [x] Commit `fix: add the limit of a long regular expression to the demo`

### 2. The rule (`demo/query.ts`, `test/demo-filter.test.ts`)

- [x] `a_long_pattern_is_refused_before_it_is_read`, `a_long_list_of_words_is_taken`, `what_is_plain`, `the_place_of_a_long_pattern` with the inputs of `cond/pattern.rs`
- [x] A chain of stages, the highlights and the marks of the page, one of each; `\/` counts two bytes
- [x] A session or history that holds such a filter opens, and the filter says why it is refused
- [x] Commit `fix: refuse a long regular expression in the demo before it is read`

## At the end

- [x] Take each guard out once and see a test fail
- [ ] All checks, merge of `origin/main`, checks again, push once, report
