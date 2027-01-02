# The acceptance of Release 1

- Day: 2026-12-31
- Commit: a18cd9a67750
- Commit of the tables: cd79ba247279. The program has changed between the two: the search in a file that is one object, in keys and in one field, showing a file in its folder, how folders are watched, and the place of the scroll bar, among other things
- Machine: 4 cores, 15.7 GiB of memory, linux 6.18.44 x86_64
- State: `targets.md` and `large-file.md` were taken on cd79ba247279. The checks and the tests below are those of a18cd9a67750 and are not repeated here for the later commit. The runs of `fuzzing.md` are of earlier commits

This page is written by hand. A test stands here only when it was found in its file and seen to pass on the commit above. One of them, `axe finds nothing with several files in view, dark`, failed in one of three runs, see "The checks". All of it is Linux and Chromium. The names of files are short: `core/` is `crates/bigjson-core/`, `bigjson/` is `crates/bigjson/`, `text/` and `text-tools/` are `crates/bigjson-text/` and `crates/bigjson-text-tools/`.

## The checks

| Check | Result |
|---|---|
| Page: build, lint, type check | passed |
| Page: tests | 4,944 passed |
| Rust: format, clippy | passed |
| Rust: tests | 3,513 passed, 3 ignored |
| Rust: tests with the shipped program, the static one | 3,518 passed, 3 ignored |
| Text tools | 37 passed, 1 ignored |
| Tests of the npm packages | 50 passed |
| Contract | 78 passed, 1 skipped: the export of several files, for Release 2 |
| End to end in Chromium, three times | 215 passed and 1 failed, then 216 passed, then 216 passed. The one that failed is `axe finds nothing with several files in view, dark`. It asked whether the sidebar was open before the page had closed it for the narrow window, so it did not open it again. It is mended in the test: on e4e57dd54d12 all 28 tests of `web/e2e/accessibility.spec.ts` passed in each of five runs |
| Designed screens | 62 passed |
| Feature maps, `check.mjs`, and the tests of its tools | no error; 136 passed |
| The guide, `cargo xtask guide` | passed |

## Phase 5, hardening

| Point (design spec, section 19) | Proved by | Result |
|---|---|---|
| **1.** Each target of section 18 is measured, and the result is written down, met or not | `cargo xtask measure`, and 100 GB by hand: [targets.md](targets.md), commit cd79ba247279, the rows of the large export and of the two builds in second runs (the page says so) | Every target that has a row is met with 10 GB. With a file of 100 GB the highest peak while filtering is 67.8 MB of 300 |
| **2.** The large-file job passes on a 10 GB file | `cargo xtask large`: [large-file.md](large-file.md), commit cd79ba247279 | Passed, all steps, with editing and saving; the highest peak is 180 MB of 300 |
| **3.** Fuzzing runs for 1 hour per target without a crash | `cargo xtask fuzz --minutes 60`: [fuzzing.md](fuzzing.md) | Seven targets for an hour on 85f85c2219ef, no find. `changes` and `save` for an hour on 38dfa83cda12, no find; after that `changes` had one find, which is mended in 81f5b97c054e, and both ran for half an hour on that commit, no find. **These hours were not on the final commit** |
| **4.** Every action can be done by keyboard … | `everything has a key: the viewer and the filter`, `… files`, `… the files in view`, `… sessions and storage`, `… a count`, `… exports`, `… editing`, each of which also fails when a step leaves the focus nowhere; `the focus can be seen`, `the focus can be seen while editing`, in `web/e2e/accessibility.spec.ts`; `every shortcut`, `every shortcut of the group Edit` in `web/e2e/keys.spec.ts` | Met in Chromium. Firefox, Safari and a screen reader: the owner, below |
| … and contrast meets WCAG AA in both themes | `web/test/contrast.test.ts`; `axe finds nothing`, `… with several files in view`, `… while editing`, `… while saving`, `contrast, names and focus of the bar and the popup`, each in both themes, in `web/e2e/accessibility.spec.ts` | Met |

## The earlier phases, the language and the simple view

### Phase 0, foundations

| Point | Proved by | Beside it |
|---|---|---|
| 2. A protocol type that changes without its TypeScript is noticed | `typescript_types_are_up_to_date` in `bigjson/tests/protocol_typescript.rs` |  |
| 3. `cargo xtask gen` prints the numbers of the file that it writes | `the_numbers_of_events_are_those_of_the_file`, `the_numbers_of_orders_are_those_of_the_file` in `xtask/tests/command.rs` | The first run of phase 0 was with 1 GB; the tests use small files, and `large` compares 10 GB |
| 4. The page builds, and its demo shows records | `the build holds no demo code` in `web/test/shipped.test.ts`; `` `hello` answers with the open files `` in `web/test/transport.test.ts` | `npm run design` draws every designed screen with the demo |

### Phase 1, viewer

| Point | Proved by | Beside it |
|---|---|---|
| 1. The thumb goes to the end while indexing runs | `drags to the end while indexing` in `web/e2e/scroll.spec.ts`; `questions_are_answered_while_the_index_runs` in `core/src/jsonl/index_tests.rs` | 10 GB: `large-file.md`, "open and jump" |
| 2. Zoom into `orders` and back, the place is kept | `zooms in and back` in `web/e2e/zoom.spec.ts` |  |
| 3. A dropped file is opened in place | `opens a dropped file` in `web/e2e/open.spec.ts`; `downloads_is_searched` in `bigjson/tests/locate.rs` | A real drop: the owner |
| 4. The security tests | all of `bigjson/tests/security.rs`; all of `bigjson/tests/access.rs`; all of `bigjson/tests/upload.rs`; all of `web/e2e/safety.spec.ts` |  |

### Phase 2, filter

| Point | Proved by | Beside it |
|---|---|---|
| 1. Every case of the Conditions cases passes | `every_case_gives_its_result` in `core/tests/conditions.rs` |  |
| 2. While a count runs, scrolling stays within 30 ms | `scrolls while it counts` in `web/e2e/filter.spec.ts` | The time: `targets.md`, "The next 200 records while a count runs" |
| 3. One match at the end is found, with progress, and can be stopped | `finds one match at the end`, `stops a search and a count` in `web/e2e/filter.spec.ts`; `a_search_goes_on_until_it_finds_one`, `a_stopped_count_still_answers_windows` in `core/src/pass/tests.rs` | 10 GB: `large-file.md` |
| 4. Exported lines, or items and what is left out, equal the count | `the_lines_equal_the_count`, `items_and_left_out_equal_the_count` in `bigjson/tests/export.rs`; `exports lines`, `exports an array` in `web/e2e/export.spec.ts` |  |

### Phase 2x, sessions and field indexes

| Point | Proved by | Beside it |
|---|---|---|
| 1. A session opens again without indexing | `a_file_that_has_not_changed_opens_indexed` in `bigjson/tests/sessions.rs`; `a_session_from_open_files_opens_indexed` in `bigjson/tests/switching.rs`; `comes back to its place` in `web/e2e/sessions.spec.ts` | 10 GB: `targets.md`, "Opening a session" |
| 2. The same result with and without indexes | `columns_never_change_a_result` in `core/src/cond/columns/property_tests.rs`; `indexes_never_change_a_filter` in `core/src/fields/property_tests.rs`; `an_index_changes_no_answer` in `bigjson/tests/filter.rs`; `filters agree with an index` in `web/contract/contract.test.ts` |  |
| 3. An indexed filter on 10 GB takes less than a second | – | No test, because a speed is none: `targets.md`, "A filter that the index … answers", and `large-file.md` |
| 4. Sessions by keyboard, and a second tab follows | `manages sessions by keyboard`, `switches in two tabs` in `web/e2e/sessions.spec.ts` |  |
| 5. A session of somebody else opens nothing outside of its project | `a_session_of_somebody_else_opens_nothing_outside` in `bigjson/tests/sessions.rs`; `an_id_is_a_folder_name` in `bigjson/tests/security.rs`; `an_index_of_somebody_else_is_deleted` in `core/src/fields/tests.rs`; `opens nothing of a stranger` in `web/e2e/sessions.spec.ts` | The planned `the_root_holds_for_a_session` went with `--root` |
| 6. Killed at any moment, the session opens again | `every_step_can_crash` in `bigjson/src/saved_sessions/tests/folder.rs`; `a_torn_end_is_cut` in `core/src/fields/tests.rs`; `survives a kill` in `web/e2e/sessions.spec.ts` |  |

### Phase 2y, queries

| Point | Proved by | Beside it |
|---|---|---|
| 1. Every case passes, in the program and in the demo | `every_case_gives_its_result` in `core/tests/queries.rs`; `every_error_case_has_its_message_and_its_place`, `the_columns_of_the_cases` in `core/tests/queries_errors.rs`; `every other case gives its result`, `two cases differ from the program by difference 17`, `every error case has its message and its place` in `web/test/demo-queries.test.ts` | The demo gives another text in two cases, on purpose |
| 2. Outputs equal those of a JavaScript engine | `every case for JavaScript gives its result there` in `web/test/query-files.test.ts`; `the generated outputs are those of the engine` in `web/test/query-generated.test.ts`; `the_generated_outputs_are_given` in `core/tests/queries.rs`; `the generated outputs are given` in `web/test/demo-queries.test.ts`; `the program writes what JavaScript makes`, `new random queries agree` in `web/contract/queries.test.ts` |  |
| 3. With three fields at most one and a half times as long, and no more memory | `memory_stays_bounded` in `core/tests/usage_ordered.rs` | The time has no test: `targets.md`, "The export with three fields, by hand". The share is 0.861 at worst. The peak is higher than without a query, 20.8 MB against 14.4, and does not grow with the file |
| 4. The page and the command line write the same bytes | `the_page_and_the_command_write_the_same` in `bigjson/tests/export_command.rs` |  |
| 5. An independent reader reads CSV and TSV back | `a_table_comes_back`, `the_guard` in `core/tests/usage_table.rs`; `tables are read back` in `web/contract/queries.test.ts` |  |
| 6. `$.map(r => r)` gives as many lines as the count, less the broken records | `every_record_gives_a_line` in `bigjson/tests/export.rs` |  |

### One filter syntax

| Point | Proved by | Beside it |
|---|---|---|
| Every case of Conditions says the same in a query, in the program and in the demo | `every_case_says_the_same_in_a_query`, `every_case_has_the_same_colours_and_offers_in_a_query` in `core/tests/one_syntax.rs`; `says the same there, with its error at the same place`, `gives its result there, but for the differences of the demo` in `web/test/one-syntax.test.ts` |  |
| Random conditions give the same as a filter, in a query and as a method | `some_every_find_and_filter_say_what_any_all_and_count_say` in `core/tests/one_syntax.rs` |  |

### Phase 2z, stages (what is left in the program)

| Point | Proved by | Beside it |
|---|---|---|
| 1. The records of a stage equal those of the chain as one filter, with and without indexes | `a_chain_is_its_text`, `a_pass_finds_the_chain` in `core/tests/stages_property.rs`; `columns_never_change_a_chain` in `core/src/cond/chain/property_tests.rs`; `a chain has the same records`, `a chain is copied as the same text` in `web/contract/stages.test.ts` | `an index answers a stage` went with the bar |
| 2. A stage and its rest are the parent | `a_stage_and_its_rest_make_up_the_parent` in `core/tests/stages_property.rs`; `a stage and its rest make up the parent` in `web/contract/stages.test.ts` |  |
| 3. A tree of stages is there after a kill | `a_tree_survives_a_kill` in `bigjson/tests/stages.rs` | 10 GB with 50 stages: `large-file.md` |

### Phase 3, editing

| Point | Proved by | Beside it |
|---|---|---|
| 1. Every other byte stays | `every_other_byte_stays` in `core/tests/edits_property.rs`; `one_value_changes_and_every_other_byte_stays` in `core/tests/usage_replace.rs`; `a_saved_value_is_in_the_file`, `the_real_edits_are_written` in `bigjson/tests/saving.rs`; `one value, one difference`, `every kind of file is saved` in `web/e2e/saving.spec.ts` |  |
| 2. The four rules hold, also in a second tab | `one_edit_never_restarts_a_count`, `two_tabs_see_the_same_records` in `bigjson/tests/changed_views.rs`; `what_was_listed_stays`, `kept_ends`, `a_deleted_match_is_listed_and_not_counted`, `one_edit_reads_one_record`, `one_edit_after_a_large_one`, `a_bulk_change_reads_its_set` in `core/tests/pass_changes.rs`; `restore takes back its own delete` in `web/test/changes.test.ts`; `the four rules hold in a second tab` in `web/e2e/editing.spec.ts`; `an edit while another tab counts` in `web/e2e/bulk.spec.ts` |  |
| 3. A bulk change on 1,000,000 records is added, undone and saved | `a_million_records_change_at_once` in `bigjson/tests/changed_views.rs`; `a_million_records_are_saved` in `bigjson/tests/saving.rs`; `a million records` in `web/e2e/bulk.spec.ts` |  |
| 4. A failure before the rename changes nothing | `a_fault_at_any_step_changes_nothing`, `a_change_in_place_is_found`, `a_change_while_the_last_moment_waits` in `core/tests/usage_replace.rs`; `a_kill_at_any_step_leaves_the_old_or_the_new_file` in `core/tests/replace_kill.rs`; `every_fault_keeps_the_changes`, `a_change_while_a_step_is_prepared` in `bigjson/tests/saving.rs`; `a kill while saving` in `web/e2e/saving.spec.ts` | On Windows Save in place is off |

### Language

| Point | Proved by | Beside it |
|---|---|---|
| Every text is in the catalogue | `no_words_stand_outside_of_the_catalogue`, `each_known_way_round_is_seen` in `text-tools/tests/doors.rs`; `other words do not compile` in `web/test/doors.test.ts` | No list of exceptions is left: `old.txt` is empty and `not-moved.txt` is gone |
| Only words of the dictionary | `every_text_keeps_to_the_dictionary`, `each_word_not_to_use_is_held` in `text-tools/tests/words.rs` |  |
| The same sentence in demo and program | `every refusal has the same words`, `each sentence about a filter is equal` in `web/contract/contract.test.ts` |  |
| Capital letters, plurals, sizes, quotes | `the_outside_of_a_text` in `text-tools/tests/words.rs`; `numbers_are_written_as_in_the_page` in `text/tests/format.rs`; `a_session_has_one_size` in `bigjson/tests/sessions.rs` |  |

### Simple view

| Point | Proved by | Beside it |
|---|---|---|
| 11.1 Search and filter list what the command line lists | `search, filter and both equal the command line` in `web/e2e/simple-view.spec.ts` | 12 combinations on 100,000 records. The schema check is in Release 3 |
| 11.2 The first record stands 45px below the top bar | `the first record stands 45px below the top bar, 1280px wide`, `the first record stands 45px below the top bar, 700px wide`, `the first record stands 45px below the top bar, 390px wide` in `web/e2e/simple-view.spec.ts` |  |
| 11.3 Everything that the old bars did can be done, by mouse and keyboard | `every old control has a new place` in `web/e2e/filter.spec.ts`; `everything has a key: the viewer and the filter`, `everything has a key: exports`, `makes a bulk change by keyboard alone` in `web/e2e/accessibility.spec.ts` |  |
| 11.4 One, some and all files give what the command line gives, the counts add up, nothing typed is lost | `search and filter over three files equal the command line`, `one and some files list what the command line lists` in `web/e2e/joined-files.spec.ts`; `counts the matches of the files in view, as the command line does` in `web/e2e/list.spec.ts`; `chooses files, says the matches of each, and comes back` in `web/e2e/files-in-view.spec.ts`; `a search that waits for a key goes along, too`, `the draft of the popup is the same one, with its unfinished row`, `a file with an open editor keeps a view, so that a save can tell where its record is` in `web/test/files-in-view.test.ts` | "Nothing typed is lost" is proved by the tests of the page; over ten choices in a browser it is n8, in Release 3 |
| 11.5 Contrast, names and focus at 1280, 700 and 390px | `contrast, names and focus of the bar and the popup, dark, 1280px`, `contrast, names and focus of the bar and the popup, dark, 700px`, `contrast, names and focus of the bar and the popup, dark, 390px`, `contrast, names and focus of the bar and the popup, light, 1280px`, `contrast, names and focus of the bar and the popup, light, 700px`, `contrast, names and focus of the bar and the popup, light, 390px`, `axe finds nothing with several files in view, dark`, `axe finds nothing with several files in view, light` in `web/e2e/accessibility.spec.ts` |  |

### Filter popup

| Point | Proved by | Beside it |
|---|---|---|
| 13.1 A filter goes through the tree and back | `every tree of the cases`, `random filters through the tree and back` in `web/contract/trees.test.ts`; `what_the_tree_writes_is_the_same_filter`, `what_the_tree_writes_has_the_known_result` in `core/tests/form.rs` | 435 trees of the 506 cases, and 10,000 random filters |
| 13.2 The layout of Code changes white space only | `the layout moves white space only` in `web/test/filtertext.test.ts` | With the tokens of the demo |
| 13.3 Each rule for a value, from the box to the text and back | `a text is shown without quotes unless it would be read as something else`, `one function writes the right side`, `every right side that a filter has can be shown and typed again`, `whatever is typed is one value` in `web/test/filtervalue.test.ts` |  |
| 13.4 The filter of the design by keyboard alone, with the count of the command line | `builds the filter of the design by keyboard` in `web/e2e/popup.spec.ts` |  |
| 13.5 Every record in the help matches as the help says | `the help is right in the program` in `web/e2e/popup.spec.ts`; all of `web/test/filterhelp.test.ts` | 45 usages, 93 records |
| 13.6 Contrast, names and focus | – | As 11.5 |
| 13.7 The records do not move while the popup opens and closes | `the records do not move` in `web/e2e/simple-view.spec.ts` | The second line moves the list by its 34px, the popup and the menu by nothing |

## Not in this release

| What | Release | Why |
|---|---|---|
| Phase 0, point 1: CI is green on three systems | 1, but not a test here | The workflow `CI` is off by the owner's word. The run of `release.yml` on five systems takes its place, before anything is published |
| Phase 1, point 5: the packed packages start on each platform | 1, but not a test here | Linux x64: `node npm/check.mjs`, on the final commit. The other four: `release.yml` |
| Phase 2z, point 4: stages by keyboard, and a second tab follows | 2 | The bar and the panel of the stages are gone from the page |
| Phase 3, point 5: `--read-only` | none | The option was taken out by the owner's word of 2026-12-30. `bigjson/tests/cli.rs` holds that it is refused |
| Phase 4, points 1 to 4: the schema check | 3 | |
| Simple view, 11.1 and 11.5 with the schema check; its section 7 for editing and exports of several files | 2, 3 | n5 to n8 |

## Points without a test

| Point | What is there |
|---|---|
| Phase 2x, 3: an indexed filter on 10 GB in less than a second | Two measured tables. A speed is never a test here |
| Phase 2y, 3: an export with three fields takes at most one and a half times as long | Measured by hand, three pairs: `targets.md`, "The export with three fields, by hand". 0.861 of the time at worst |
| Memory with a file of 100 GB | Measured by hand, one run: `targets.md`, "A file of 100 GB, by hand". 67.8 MB at most. The way to do it stands in [README.md](README.md) |

## For the owner: what only a person on a real computer can see

The most important first. Build it once with the two commands under "Install and start" in the [README](https://github.com/bigjson-cli/bigjson/blob/main/README.md), or take the files of the release run ([releasing.md](https://github.com/bigjson-cli/bigjson/blob/main/docs/releasing.md), step 8, point 2). `10g.jsonl` needs 10 GB of free disk, the bulk change with Save 10 GB more:

```sh
cargo xtask gen --dataset events --size 10GB --out target/gen/10g.jsonl
```

1. **Windows, 15 minutes.** `bigjson.exe` of the package `win32-x64`, with a file of yours: `bigjson.exe C:\path\file.jsonl`. The page opens. Search, filter, change a value. `Save` is off and says why; `Save as…` writes the file. Close with Ctrl+C, and open the new file: it has the change.
2. **A real file of 10 GB on the Mac, 15 minutes.** `target/release/bigjson --session big target/gen/10g.jsonl`. At once drag the thumb to the end: the last record is there while it is still indexing. Filter `level == "error"` and scroll while it counts. `More`, `Bulk edit`, `Set a field…`, `level` to `"fatal"`, then `Save`: the page goes on scrolling meanwhile. Ctrl+C, then `target/release/bigjson --session big`: the filter and the place are there at once.
3. **VoiceOver, 15 minutes** (⌘F5). Open a file, go down five records, expand one with `→`, search, filter with `F`, change a value with `Enter`, save. With two files: `All files`, and `↓` from the last record of one to the first of the next. Each step says where you are and what has happened. Note whether you miss a word after `Page Down`, `Space` and `End`: they say nothing now.
4. **Safari and Firefox, 5 minutes by hand, and an hour alone.** In Safari, `More` beside a line, `Copy record as JSON`: it ends with `Copied`. Then in `web/`:

   ```sh
   npx playwright install webkit firefox
   npm run e2e -- --trace off --project=webkit
   npm run e2e -- --trace off --project=firefox
   ```
5. **A drop from Downloads, 2 minutes.** Put a small `.jsonl` file there, start `bigjson` in another folder, drop the file on the page. The top bar shows the path in Downloads. Note whether macOS asks for a permission.
6. **A phone, 5 minutes**, in your own network, with a file that anybody may see: `target/release/bigjson --host 0.0.0.0 --no-open events.jsonl`, and open the link with the address of your computer. Swipe, tap a record, open the filter, zoom with two fingers. The link is not encrypted: end bigjson afterwards.
7. **The speed of a real disk, an hour alone:** `cargo xtask measure --size 10GB --program target/release/bigjson`. The rows of memory stay empty on a Mac.
8. **A table in Excel or Numbers, 3 minutes.** Export as CSV with `For Excel`: umlauts are right, and a cell that begins with `=` shows its text.

At the end: `rm -r target/gen`.
