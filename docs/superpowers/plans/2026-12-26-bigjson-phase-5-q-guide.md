# bigjson phase 5, package q: task list

**Package:** "Package q: User documentation" of the plan of phase 5 (hardening), first half. Branch `claude/p5-q-guide`.

**Goal:** somebody who has never seen bigjson finds out what it does, and how, from `docs/guide/`, and every example there is run.

Files: new `docs/guide/{files,edit,export,sessions,remote,limits,performance,filter}.md`, new `xtask/src/guide.rs`, new `xtask/tests/guide.rs`, `xtask/src/main.rs`.

## Scope of this half

The simple view is being built (`2026-12-30-bigjson-simple-view.md`): the filter bar, the strip of suggestions, the view bar and the stages go. So this half writes what does not hang on them. A control that goes is not named; where one is needed stands a line `<!-- after v12: … -->`. Later, after a word of the coordinator: the rest of `filter.md`, `keyboard.md`, the README, the picture and the test `every_key_is_there`. No `schema.md`: the schema check comes in a later release and the guide does not mention it.

## Decisions

**Left to the package**

- **The picture** (Playwright, generated data, both themes, no real name): it belongs to the README, so it comes with the second half. Nothing is made now.

**Further ones**

- **How an example says what it does.** A fenced `sh` block is run, line by line, in a folder of its own for each guide file. A line is `bigjson …` or `cargo xtask gen …`; anything else is marked `sh not run: <reason>`, and the reason must be there. A `text` block directly behind it is what the command prints, standard error first and then standard output; `…` stands for any text within a line, and a line of `…` alone for any lines. `text exit: N` names another exit code than 0. A command that prints a link is a server: the page is asked for and the server is ended.
- **No shell.** The runner cuts a line into words itself (quotes, and `< file` for standard input), so the examples run the same on Linux, macOS and Windows. A pipe, a `$` outside of quotes and the like are refused.
- **Files that an example needs** are made by `cargo xtask gen` lines that stand in the guide, or are written from a block behind `<!-- file: name -->`.
- **A port in an example** (`--port 8080`) is replaced by a free one when the example runs.
- **The two languages** are `filter` and `query` blocks, one text each, and tables behind `<!-- run-table: filter on events.jsonl -->` or `query on …`, whose column `Example` is run row by row and must give at least one record.
- **Options.** Every long option of `--help` and of `export --help` stands in the guide, and every long option in the guide is one of them. Lines of `cargo`, `ssh`, `find` and `kubectl` alone are not looked at.
- **The program that is tried** is `bigjson` beside the test (`target/debug` under `cargo test --workspace`, which builds it), else `target/release/bigjson`; `--program` names another.
- **`--root <DIR>`** of `cargo xtask guide` checks another folder than the repository, so that each check has a test that sees it fail.

## Task 1: the runner and its tests

| Test (`xtask/tests/guide.rs`) | Input | Result |
|---|---|---|
| `every_example_runs` | the guide | no finding |
| `every_filter_and_query_compiles` | the guide | no finding |
| `every_option_is_there` | the guide | no finding |
| `every_link_leads_somewhere` | the guide and the README | no finding |
| `a_wrong_output_is_found`, `a_wrong_exit_code_is_found`, `a_block_that_is_not_run_needs_a_reason`, `a_command_that_is_not_bigjson_is_found` | a small guide with that fault in a folder of its own | the finding, with file and line |
| `a_filter_that_does_not_compile_is_found`, `a_row_that_matches_nothing_is_found` | the same | the finding |
| `a_missing_option_is_found`, `an_option_that_does_not_exist_is_found` | the same | the finding |
| `a_link_to_nothing_is_found` | the same, a file and a heading that are not there | two findings |

`every_key_is_there` waits for `keyboard.md`.

- [ ] Commits: `test: run the examples of the guide`

## Task 2: the guide files

- [ ] `docs: …` for each of `files.md`, `edit.md`, `export.md`, `sessions.md`, `remote.md`, `limits.md`, `performance.md`, and `filter.md` with the table of operators.
- [ ] A subagent without the plan does ten tasks with the guide. Its stumbles are mended and listed.

## Task 3: the package

- [ ] Merge `origin/main`, run all checks of the rules file, push.
