# bigjson phase 5, package n: task list

**Package:** "Package n: Fuzzing, second half" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-n-fuzz`, from `d1113f83`.

**Goal:** what writes to a user's file is fuzzed against a simple model, and so is the reader of schemas.

Work is test-first. The program is not changed: what the fuzzer finds is reported, not mended.

## The section and the code

- `Schema::read` and `Schema::check` are there, and the inference. The server and the page do not check yet; the target needs neither.
- `the five shared formats agree with Conditions`: a condition says `$ is email`, a schema `{"format": "email"}`. Both can be asked from outside of the crate.
- `changes` was to make its changes on `serde_json` values. Such a value keeps one of two members with one name, and no spaces. The rules of section 10 are about doubled names and about every other byte. So the model has values of its own, with their texts and the white space between them.
- A frozen set comes from a pass. `Frozen::from_positions`, which is hidden from the documentation, makes one without threads.
- The size of a piece is a number inside of the crate, private to its tests. The target puts a container of its own around the one of the program, with pieces of a few bytes: `Container` is a public trait, and all that lies over the file asks for pieces through it. The core is not touched. One input in some has a record that is longer than 64 KiB, for the reads that have that size.
- A save waits for the clock of the file system and flushes. `SaveWatch::wait` can be answered at once, and in `/dev/shm` a flush costs nothing.
- `cargo xtask fuzz` knows its targets by a table in `xtask/src/fuzz.rs`, which is thereby a file of this package.

## Decisions

- **The model plays the list from its start** whenever a change is taken back. A change names its value by where it was born: in the file, or in the text of a change. A value that takes the place of another one stays that one.
- **Which value an edit belongs to** when an earlier change is taken back: the one with its newest name, since the text of a bulk change goes on being the value that was edited, and never one that is another value (section 10, "A change whose target is gone"). Until package `3-fix` was merged, a second model knew the fault of the program.
- **The steps** take their names from four names and their values from a few values, and most reverts are of old steps. At most 40 steps.
- **White space** is compared wherever the spec fixes it: around values that no change of their object or list has moved, the line end of a new line, the separator of a new item, and the spacing that an added member takes from the one before it. The spacing inside of a new text is the business of `raw_edit`. Not compared, since the spec does not say it: the space before a member that is added behind the first one, and which separator a deleted item takes along.

## Tasks

- [x] 1. The model and its player: `fuzz/src/{model,play,pieces}.rs`
- [x] 2. `changes`: sees the known fault
- [x] 3. `save`
- [x] 4. `raw_edit`
- [x] 5. `schema`
- [x] 6. `query_run` at the limit of steps (a false find, in the notes for n)
- [x] 7. Seeds, dictionaries, regressions, `the_oracles_can_fail`, the table of `xtask`
- [x] 8. See each find a fault that is put in by hand
- [x] 9. The hours, and `docs/measurements/fuzzing.md`
- [x] 10. Each guard out once; merge `origin/main`; all checks; one push; the report
- [x] 11. After the mend of `3-fix`: the strict model alone, its inputs in the regressions, and an hour each for `changes` and `save`
- [x] 12. After the review: the spacing around new texts, the kind of a violation, and the four targets in `.github/workflows/hardening.yml`
