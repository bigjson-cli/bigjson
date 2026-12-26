# bigjson language, package l1: task list

**Package:** "Package l1: The catalogue" of `2026-12-26-bigjson-language-packages.md`. Branch `claude/lang-l1-catalogue`.

**Goal:** the catalogue, its generator, the type `Text`, the strict doors and the test for words outside of the catalogue are there, with the first texts in them. No user sees a difference.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. The files of the plan come with their tests; each of those tests is seen to fail with its guard broken by hand. Tests marked "added" are not in the plan.

Before each commit that touches Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`. Before each that touches `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.

## Decisions

- **The names of the messages in `banners.toml`** are those of the plan: `reload`, `changed`, `deleted`, `records_added_unknown`, `records_added`, `of_file`, `close`, `since_session`, `show_them`, `open_all`, `not_opened_title`, `made_by_another`, `connecting`, `stopped`, `start_with_session`, `start_again`, `object_empty`, `file_empty`, `list_empty`. Each says what has happened or what the button does, not how the words go, so it can stay when l6a changes the words.
- **What `panic!`s in the reader and in the generator** gets an inner function that gives a `Result<_, String>`. The tests give it a small catalogue as text, without a file.
- **Whether a list of files is out of date** is decided by a function over two maps, those that are wanted and those that are there. So a test changes a word without a write into the tree.
- **That written Rust compiles** is shown by `rustc`: the test puts `src/lib.rs`, `src/format.rs` and what the generator made of a small catalogue into the folder for tests under `target/`, compiles it and reads what it prints. No crate is needed for that.
- **The reader of the sources is mended in three places.** A pattern behind `return` or `case` is no division (its backtick swallowed the rest of `banner.ts`); an escape such as `\u{fffd}` is its sign and no word; only comments of types that clap makes are help.
- **`moved.mjs`** also looks at the old place of a file that moved, takes strings that came into another file off the list, reads past patterns, comments and characters, and says where a message without a pair is used.
- **`as Text` is a way round only where the file imports the `Text` of the catalogue:** the query language of the demo has a class with this name.
- **`START_COMMAND` in `banner.ts`** has the note `not a text`: it is a command. So `banner.ts` leaves the list.
- **What this package finds in a file of another package** gets no `not a text`: the file is not ours. It is counted in `not-moved.txt`, and the report names what is no text.

## Task 1: the crates and the generator

Files: `crates/bigjson-text/`, `crates/bigjson-text-tools/` (`Cargo.toml`, `src/lib.rs`, `tests/texts.rs`, `tests/support/mod.rs`), root `Cargo.toml`, `Cargo.lock`, `.cargo/config.toml`, `web/biome.json`, `web/src/text.ts`, `web/src/texts/`, `web/test/texts-values.test.ts`.

- [x] `the_written_texts_are_up_to_date`: passes; a changed word names the file on both sides; a file that no area has is named
- [x] `every_code_is_one_of_the_protocol`: a code that does not exist, a `code` on a `hint`: the id is named
- [x] `parts_are_read`: `a {x} b`, `{x:bytes}`, `{{x}}`, `{`, `{A}`, `{x:}`, the empty text
- [x] `kept_words_are_no_names`: `delete`, `use`, `switch`, `function`, `made`, `plural`, `a_b`, `A`, `1a`: only `a_b` is a name
- [x] `a_unit_can_have_a_kept_name`: `{n:match}` with 1 and 62 on both sides
- [x] `a_name_has_one_type`: `{n:record} of {n:plain}` is refused with both types
- [x] `the_launcher_gets_a_file_of_its_own`: `{system}` makes `npm/launcher/bin/texts.js` alone; `{n:record}` is refused
- [x] `an_unseen_character_is_refused`: U+202E, U+2068, a line break; the message names `apart`
- [x] `a_comment_does_not_end_early`: `*/` in a text
- [x] `two_forms_need_a_whole_number`: `{name}` alone and `{share:percent}` alone are refused; with `{share:percent}` before `{n:record}`, `n` chooses, and Rust compiles
- [x] Commit `feat: hold the texts of bigjson in one place`
- [x] `numbers_are_written_as_in_the_page`, `numbers are written as in the program`: the 183 values of `tests/values.json`
- [x] Commit `feat: write numbers in Rust as in the page`

## Task 2: the doors

Files: `crates/bigjson-text-tools/tests/doors.rs`, `tests/support/source.rs`, `web/src/doors.ts`, `web/test/doors.test.ts`, `crates/bigjson/Cargo.toml`, `crates/bigjson/src/failure.rs`, `crates/bigjson/src/server/program.rs`.

- [x] `a text of the catalogue goes through the doors`
- [x] `other words do not compile`: fourteen wrong uses
- [x] `words_are_told_from_code`: Rust and TypeScript, as in the plan
- [x] `no_words_stand_outside_of_the_catalogue`: the list; one string more in a listed file; a new file; one use fewer
- [x] `each_known_way_round_is_seen`: each attack of the plan in a file of its own is named
- [x] `the_list_never_grows`: more uses than listed, and a new file
- [x] `a_name_held_apart_is_clean_in_the_terminal`
- [x] Commit `feat: give texts doors that take nothing else`

## Task 3: the first move

Files: `web/src/banner.ts`, `crates/bigjson/src/browse/access.rs`, `crates/bigjson-core/src/{scan,error}.rs`, `crates/bigjson-core/Cargo.toml`, `crates/bigjson/src/{cli,server,failure}.rs`, `crates/bigjson/src/server/program.rs`, `crates/bigjson-text/not-moved.txt`.

- [x] The tests of these files pass as they are
- [x] `--help`, the port in use and "Nothing is piped" say letter by letter what the program of the start commit says
- [x] `cargo not-moved` makes the list after the move
- [x] Commit `refactor: take the first texts from the catalogue`

## Task 4: `moved.mjs`

Files: `crates/bigjson-text-tools/moved.mjs`, `crates/bigjson-text-tools/moved.test.mjs` (run by `node --test`).

- [x] In a small repository that the test makes: a text that moved; one whose last letter changed; a plural; two messages that were exchanged; a file that moved; an area under another name, in Rust and in the page; a message that no code uses
- [x] Commit `chore: show that a move changes no word`

## At the end

- [x] The rows of "What changes for s1 and s2" compile against this branch, tried in a scratch file
- [x] All checks, the contract tests and the end-to-end tests with Chromium
- [x] When `main` has moved: merge it, make `not-moved.txt` again, commit `chore: count the texts that have not moved`, all checks again

## After the first review

- [x] The code of a `Refusal` or `RequestError` is no text: `each_known_way_round_is_seen`, both directions
- [x] Markup gives one use for each text and each attribute with words: `markup_gives_one_use_for_each_text`
- [x] The values of a call stand by name, so other words never exchange two of them: `other_words_keep_the_order_of_the_values`. With several whole numbers, `by = "count"` names the one that chooses the form: `of_several_numbers_one_is_named`
- [x] A note frees a string also in a door, and the whole statement below it, but no old door: `a_note_frees_a_string_and_no_old_door`
- [x] One-letter words and the blank that does not break; strings in any value of `append`; help in every comment of a clap type
- [x] More names in the strict `h` that take a `Text`, or nothing
- [x] `cargo test` runs `moved.test.mjs` where Node is there (`tests/moved.rs`, `BIGJSON_REQUIRE_NODE`)
- [x] Names that break what is written are refused, with the file: `names_that_break_what_is_written_are_refused`
- [x] `not-moved.txt` is made again, because the check sees more
