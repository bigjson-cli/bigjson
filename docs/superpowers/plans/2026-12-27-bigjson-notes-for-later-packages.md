# Phases 3 to 5 and the language packages: notes for the briefs of later packages

Collected by the coordinator from the reports and reviews up to 2026-12-27. Each line is for the brief of the package it names, on top of that package's section in its plan. Check a line against the code before it goes into a brief: some were written while other packages were still open. "f1", "b2" and so on are packages of the phase in whose section they stand; those of another phase have its name before them.

## For every brief

- Start from the present `main`. Commit identity, commit messages, branches and texts by the rules in `docs/HANDOFF.md`.
- **Texts after l1.** A new text goes into `crates/bigjson-text/texts/<area>.toml`; run `cargo texts`; commit the TOML and what is written from it (Rust and TypeScript); use it through a strict door; run `cargo test -p bigjson-text-tools`. Values stand by name; `by = "count"` names the number that chooses between one and other. A string that is no text gets `// not a text: <reason>`. Never put words of ours through `data()`, `told()` or `Text::data()`.
- A word that the dictionary refuses goes to the coordinator, not into `old.txt`: `old.txt` is only for texts that existed before.
- A package that adds a crate to the core or the program runs `cargo metadata --manifest-path fuzz/Cargo.toml` and commits `fuzz/Cargo.lock`.
- A seam that spells words in a file (`#[error]`, markup) wins over "all texts in one place" only where the plan says so.
- Before each start, look at the table "Beside phases 3 and 4" of plan 5 and "Who goes first in a shared file" of plan 3.

## Phase 3

### e, exports and the profile in the core
- Keep what c1 of phase 5 built in `save/ordered*`: `long` in `Work` and in `how()`; `MAY_BE_LONG_BYTES` with its assertion; the `may_be_long` check in `make_walked`; `wait_if_full` before `hold_for` in `make_picked`; `own` declared after `held`; `Work::is_one_thread`; `stay_awake` in `run`; one room for each export.
- Each new wait goes through `Work::wait`. Never wait for the desk, for a turn or for room with a place in hand; the first chunk is the one exception. The border is `>= MAY_BE_LONG_BYTES` and names count (`record.bytes()`). `ask` can be asked twice for the same record. A piece holds bytes of an earlier record: fill all that was asked for, or fail.
- `profile_over(container, laid, cancel)` of the plan has a room of its own, so the profile would no longer share the room of the filters. Add a public function over the private `taken` that takes both `laid` and the `Walk`. The test `the_profile_shares_the_room_of_the_filters` catches it.
- `Filtered::tested` gives records as they look now: take the text from `Laid`. It gives `None` for a chunk that was not looked at yet.
- No loop around `Now::text` is needed any more.
- `edits` (b2) starts threads of its own: choose the number with that in mind.

### r, rows
- Call `new_rows` once for each search, not for each window. It can test on the caller's thread: 100,000 new records took 2.6 ms when tested already and 47 to 89 ms when not. So never under the hub, and mind the stack.
- A new row shown this way can vanish when the next edit comes before the pass has looked.
- No loop around `Now::text`.

### m, the JSON editor and Rename
- The data view puts `element()` into a row of its own, measures its height on change, brings it into sight and gives the focus back. m sets the first focus once the element is in the page (topic `frame`); in an empty list that is only after the next frame. On close call `session.view.focus()`. `Enter` on the editor's line focuses its text area. The stub does nothing until m.
- A save puts a **new** `Editor` object into the place. Never keep a reference over a save: always write to `session.place.editor`.
- `session.view.elementOf(line)` is there for the field of Rename. Closing a new field gives the focus back to `#viewport`.
- `.form-note` stands in `layers.css`.

### f2, views follow changes
- `follow_change` is called when the new state is set; `bulk_step` runs under the steps; its label is read as `BulkWhere` JSON. `Hub::views_of` exists. Keep `PassThreads::walk` (c2 of phase 5). `open_view` in `session/requests.rs` is f2's, the rest of that file is not.
- After `after_change`, ask `count()` once. If it is not done and the old one was, wait for the news before sending, or `done: false` goes out. The share is low right after a change. `is_settled` belongs to Discard all.
- `matched` can be above `checked` until the change was looked at: wait for done or for the first news. Join the steps of a burst: steps 1 ms apart starve a count.
- `view.count` should follow `changes.updated` at once.
- Drop old `Arc<Overlay>`s: one holds 48 MB for each million steps.
- `BulkPreviewAnswer` needs the number of records in the set that are too large (answer to question 12 of the plan: "the dialog says how many").
- A bulk change on an empty set gives seq 0; without a filter `bad_request`; a view of a list that is gone stays open (`container_gone`).
- f1 refuses `change.add` with `not_open` when the tab has no view of the file's present state; its review counted 0 of 4,880 edits lost. Keep that when views are derived.
- `touched_since` gives `None`, and `differs_from` names all records, for a zoomed list whose surrounding record is in the set of a pending bulk change: one edit there makes the whole list be tested again. Right, but slow.
- The core does not hold the 512 MiB for the texts of the whole list of changes: it took 600 changes of 1 MiB. The caller has to.
- `Holders` makes a room for long records at each call, in two places. `marks` over 20 lines of 60 MiB with a bulk change took 446 to 486 MB, above the goal of 250 (224 to 242 MB without one). One shared room is a change of 8 lines and gave 113 to 173 MB, but took 2.7 times as long. Decide it here, and measure.
- What the pass counts right after a bulk change over a set of `Filtered::freeze` was right in 2,000 random cases of a reviewer. The repository has no test of that kind: write one.

### p, bulk preview, exports and the profile in the server
- The preview uses the rules of `text_for_all` and `acted` in `bulk.rs`. `after` is the value at the **old** path, `null` when it is gone. A slow preview keeps Add off. `text_for_all` looks at the size before it builds: one record of 3 MB with a value of 1 MiB can become 1 TB.
- `export.rs`, `untested_members` has a new field since c1. It and the export preview still read long records outside the room.
- `--out /dev/stdout --overwrite` is resolved before the core sees it.
- Compare the previews of the page and the program for `tags[0]`, `.` and half a surrogate pair.

### g1, save in the server
- `done` must always come, in **all** tabs, also after a throw behind the rename, and for `save.as` too: else the page waits 5 s. A save with nothing pending ends with `done` in all tabs, and its views are gone. The demo does the same.
- `file_of` can fail after the rename.
- Reading after the rename happens inside `save` with the locks of `last_moment` held: seconds for several GB, and a cancel is not asked for.
- Every step, save and reload raises `rev` by at least 1; one step adds at most one entry. Test it. The new state after a save needs `goes_on_after`, or seq repeats. A saved file starts with 0 bytes of changes.
- Redo reads nothing: `Seen` has to be checked at Save. A resting change writes nothing.
- Send `file.changed` **before** the refusal `changed`: the dialog reads `canSaveAs` when it opens.
- Answer `container_gone`, not a long wait, for a list that is not indexed yet.
- `wanted` gives `None` for a byte inside a replaced span, so a record that was replaced whole loses its anchor. `may_grow` is false for a pass with `needs_last_record`.
- `is_late` sees size and time only. In 4 of 3,000 saves a late line came after the last look back: that is what the look after 10 s is for.
- `rebuild` deletes the indexes before it says busy when a step comes during the reading. A close behind a save can come after the tab is gone. `too_little_space(free, needed)`: test the whole sentence.
- The demo does not refuse Save on copies.

### g2, Save as, copies and sessions
- `save_as` knows the file's own path by device and inode, on Unix only. It never writes appended lines. It replaces a link itself. The bits of a target that exists win. The owner wants no further work on permissions.
- `save.as` has no `force`: on `busy` the dialog has no way on.
- Needs `session/requests.rs` and `server/testing.rs`, which the map does not give it.
- Decided by the owner (11 in the hand-off): Save as onto the own path is allowed when the file was deleted meanwhile. Today it is refused, and Save is too.

### q, quitting and leaving
- **On `main`, `force` says yes to everything. No release before q.**
- `reason_in` asks about pending changes alone, and `force` then also stops a running export: write one sentence for both (`editing.stop_save_and_switch` is ready).
- `session.open` and `session.create` are not in the order of each file: a switch while a step is being prepared loses the step without a question.
- While g1 reads after the rename, `delete_unfinished` answers `Nothing`. On Windows it cannot delete a file that is being written.
- `busy` has no code for each reason (point 15 of plan 5).

### j, joining
- Run against the **real program** what was only seen in the demo: the four must-fixes of w (a save must not throw away a zoomed list; a draft when another tab saves; a draft after a reconnect; a hidden file that another tab reloaded), and the gap with two tabs and records of equal length.
- Compare the demo with b1 on the shared cases, on a doubled name renamed on the screen, and on "rename b to c, a to b, revert the first".
- Known differences of the demo: the first indexing still gives the list; `file.reload` does not index again; `CURRENT_SPLICES_MAX` is not held; touched ids also name the neighbor of a new record.
- `stages.ts`, `#countOnScreen` compares with the records of the file: with a pending insert the count of a stage stays unknown.
- The page does not look at the 1 MiB limit before it sends; the program cuts the connection at 41 MiB.
- `editing.ts`, `add`: after a lost connection, before the view is open again, a value that another tab renamed meanwhile is still added as a new member. Untried mend: ask for the path also while there is no view.
- A user who types into a cut record and opens another file or filter before the server has told whether the value is there loses the text, with the sentence for a record that is gone. Seen only with the answer held back.
- No test fails without `asked: UNKNOWN` (`editing.ts`, `check`).
- Held faults of the page, see the hand-off: a reload overtakes a waiting change; the old top record after a jump by id.
- Browser steps for the group Edit in `keys.spec.ts` are open; `LISTED` has 40 entries, in order. Add the dialogs of the bulk changes, also in the narrow layout; at 320 px "JSONL" and "Open…" overlap.
- `axe`: `#export-query` in the export dialog has `aria-allowed-attr` and `aria-allowed-role`.
- UI reference: section 4 (one line may move sideways for a picked value, which stays outlined on a redraw), 7 ("≈" and the cut at 160 are not built), 10 (three new keys), 13 (the focus in a delete dialog is on Cancel), "Unfold fully", the field over the row, the menu key, the look of deleted rows, `Enter` on a picked value.
- Comments in the protocol: `whole` and `partly` of the profile, `failed`.
- Decided by the owner (12 and 13 in the hand-off): the rename dialog of the bulk changes says in one line that another member with the new name is removed; and when a refused value was left already, the page says that its text is lost, not only why it was refused. Bring the words to the coordinator.

## Phase 4

- **The seams are tried again in code on the `main` that has phase 3** before s2 starts ("After phase 3" of the plan). s1 is merged; its reference wins over the plan.
- `limits.rs` needs a constant for the steps of a `regex` format: 1,000,000 (the plan's list lacks it).
- Nesting counts a `$ref` as one level. `"type": []` and an empty `enum` differ. Whole addresses are resolved with `..`. a2 quotes with `cond::quoted`, not with `FieldPath`.
- `SchemaError::Outside` still has back quotes in the plan's seam. The units character, item and key are needed in the catalogue.
- The word "pattern" is free in the area `schema`, not in `schema_reasons`; the reason reads "does not match the regular expression PATTERN". Some approved sentences use words that `plain.txt` lacks: bring them to the owner before the text is written.
- `Job` has the earlier moments in its history, and `Job::read` gives the text at any of them. The label of a drawer panel is a `Text`. The drawer of the changes shows no line for a bulk change made on a check.
- Section 9 of the spec still names the crate `jsonschema` as the engine: the owner chose an engine of our own, with the crate in tests only.

## Phase 5

### l, workflows
- `musl-tools` in both Linux jobs, before Test; `large` needs `musl-gcc`; `large --size 300MB` takes about 10 s.
- `--locked` for `fuzz` in `ci.yml`. `BIGJSON_REQUIRE_PROGRAM` and `BIGJSON_REQUIRE_NODE` are set in no workflow.
- The npm launcher passes `SIGHUP` on, so `nohup` through it still ends (l, p or q).

### j, joining part one
- Run `measure` and `large` again, now that e and c2 are merged, and write the tables anew. `docs/measurements/README.md` still says that `measure`, `large` and `fuzz` are not built. The commit above a table is that of the checkout, not of the program.
- List the *incomplete* findings of axe once by hand. Two `findings()` at once fail: one after another.
- Take out by hand the guards that no test noticed (point 46 of the plan; b: 20 of 35 in `measure` and `large`).

### m, speed and memory of editing, saving, checking
- New steps go into `Job::all`, new rows into `GROUPS`. `stop` sends one interrupt, and with pending changes the program asks a second time. Never `std::process::exit`: it leaves the program running.
- A repeated filter is answered from memory: change a constant for each run. The time of a request starts before it is sent. An export answers only when it is done.
- "At most twice as long as a copy": one changed value 1.0 to 1.1 times, a bulk change in nearly every record 1.7 to 2.7 times.

### n, fuzzing, second half
- Inputs of up to 4,096 bytes never reach the border of a piece (64 KiB): the size of a piece has to be smaller in tests.
- `fuzz/src/conditions.rs` compares three sentences. `query_run` makes a false find at the limit of steps. A guard for Windows is missing.

### o, accessibility of editing and checking
- New faded rules go into `FADED`, new edges of fields into the list of `contrast.test.ts`.
- A row that is chosen with `--accent-soft` turns faint text into muted. The button of the delete-session dialog is red on green in the dark theme.
- The button "Bulk edit", when off, is not reached by the keyboard, and its reason is only a tooltip. The count line is not announced.

### p, points of phases 3 and 4
- **Answered by the owner, still to build:** a CSV cell that begins with a tab or a carriage return also gets a `'` (question 13).
- **Approved by the owner, still to build:** an export clears the leftovers of its own target (see the hand-off).
- `session.updated` when a file was read again (`tell_session` in `files/restore.rs`), so that every tab drops its note.
- The core index should report the chunks that it drops (`Part` notes `drop_piece` and `drop_chunk`, `look_for_lost_chunks` asks): today growth hides a loss. A deleted `.data` file while bigjson runs leaves the index failed until the next start.
- `run_export_with` needs `#[doc(hidden)]`. `line_numbers_wait_for_the_index` proves nothing on 1 or 2 cores. A faulty document in one line from standard input is taken as JSONL, code 0. A `.json` of blanks alone says "file changed". `--in o` that breaks off gives code 2, 1 or 0 by the case.
- A session with a query above 256 KiB cannot save its view: leave the query out when the state is read. Starred entries: the check of their sum is unguarded.
- Three goals of tests that depend on the speed of the machine: `records that fail are counted` (web) has 2 seconds for a preview.
- The breadcrumb in the toolbar is 20.8 px high (target size). A long path in the Open dialog hides the current folder. A click outside a dialog leaves the focus on the page.
- **Windows:** `may_be_written` should ask `is_held` first (error 5 becomes "Another program has this file open"); `has_name` looks at the size alone; a file with two names is replaced without a word; each piece counts 64 MiB against the commit limit (about 1.3 GB with 15 threads). **macOS:** HFS+ has whole seconds; leftovers of files with accented names are not recognized.

### q, user documentation
- README and spec section 11a name exit codes of before i2. The guide says: code 1 for a document that breaks off; `nohup` works on Linux; one line from a pipe is a document.
- Release notes: a running export of an **older** bigjson can lose its temporary file to a save of the new one.

### r, release checks
- `bin/texts.js` belongs into the packed file.

### z, joining
- UI reference 13 and 18 ("No session" against "Session: none", the arrows in Sessions).

## Language packages

### l3c, round 2
- **Free now:** `CORE/src/source.rs`, `CORE/src/save/{sink,target}.rs`, `CORE/src/{fields.rs,fields/}`, `IndexRefused` in `CORE/src/error.rs`, `PROG/src/session/tab.rs`. `save/target.rs` goes after the package "an export clears the leftovers of its own target".
- **Later, by owner:** `profile/suggest.rs` (e); `export.rs`, `export/command.rs`, `session/export.rs` (p); `server.rs`, `files/switch.rs`, `server/program.rs`, `session/{saved,switch}.rs` (q); `files/hub.rs`, `session/requests.rs` (f2, g2); `server/work.rs` (g1); `files/restore.rs` (g2).
- `files.not_open` becomes an enum of three, and `delete` goes. Five tests spell moved sentences: `tests/filter.rs`, `tests/requests.rs`, `e2e/{filter,queries,safety}.spec.ts`. `fields/part.rs` has the sentence of `indexes.folder_taken`; `server/work.rs` spells `filters.too_long`.
- The reasons in `sources.rs`, `content.rs`, `entry.rs` and `project.rs` become a `Text`.
- `moved.mjs` prints "nowhere" for the launcher and does not know raw strings without `#`. The launcher's tests are `node --test npm/test/*.test.mjs`.

### l4b
- Round 1 (`client`, `files`, `format`, `paths`, `session`, `stages`) and round 3 (`bulk`, `indexpanel`, `openfiles`, `sessionspanel`, `sidebar`) can start: w, h, i and k are merged. Round 2 still needs m.
- `text()` stands in `layout.ts`; the areas `help_dialog`, `index_panel` and `records` exist. Point the old literals at `help_dialog.unfold_record` and `help_dialog.add_with_and`. `rowactions` can use `filter_bar.click_to_use`. The line in `index.html`, `lastUsed`, `keyLabel` and `top_bar.session_state` are still open.

### l5b
- The demo's own forms of "This file is not open.", "This view is not open." and "A list inside a record cannot be indexed." differ from those of the program. `This value is too long` also stands in `PROG/src/export.rs`, which goes with l3c.

### l6a
- New texts of phases 3 and 5 whose words are the authors' own, for the table that the owner reads: `editing.draft_lost`, `editing.records_not_open`, `editing.still_counting`, `editing.stop_save_and_switch`, `saving.still_growing`, `saving.has_names`, `saving.only_read`, `saving.not_writable`, `saving.closed_folder`, `saving.not_regular`, `saving.own_name`, `saving.target_is_open`, `records.unfold_fully`, `help_dialog.{unfold_record,next_value,add_with_and,apply_value,leave_value,apply_record,leave_record}`, and the 15 of `reader`.
- The words `folded` and `unfolded`: owner decision 5 in the hand-off. The titles "There are pending changes" and "A file is being saved" do not ask anything.
- Old words left in built texts: Collapse and Expand all, broken lines, element, Conditions, pattern, piped, Go on, "This was cancelled", "Clear the copies", "too large to test".
- 28 of 33 messages of the filter stand in no Rust or contract test: a field `message` in the condition cases would close it. Joined pieces (`dropping.found`, `filter_bar.editing`) are sentences in parts.
- Removals that l2 proposes for `plain.txt`: p, toggle, sidebar, outliers, could.

### l6d, l6b, l7
- l6d: the UI reference says other words than the page for the keys of the editor and for 'Add a filter with "and"'. The table of codes in Appendix C of the language research names the old exit codes.
- l6b: separators for counts change `no_room_for_stages` on purpose. It owns the comparisons of sentences in the demo.
- l6b: `files.too_large` says "This is too large: 1.0 MB. The limit is 1.0 MB." just above a limit: show exact bytes when both sizes look the same.
- l6b: `quitting.piped_in_no_session` behind `sessions.input_open` gives "Piped data is still arriving, and the piped data is in no session": "…, and it is in no session" needs a part of its own.
- l7: `filters.pattern_too_large` and `queries.pattern_too_large` are an allowed pair; `indexes.not_in_a_session` is never reached; `no_words_stand_outside_of_the_catalogue` misses a single short word.

## After Release 1

Found by the reviews of Release 1 and left as they are: small, rare, or part of Release 2 and 3. Nobody starts with one of them before Release 1 is out.

### Before editing with several files in view is switched on (Release 2)
- `placeNow` in `web/src/rowactions.ts` has no test that it asks the file of the row.
- `EDITS_SEVERAL_FILES` in `web/src/onelist.ts` and `canExport` in `session.ts` are the two switches. No map tells of saving and editing yet.
- After a bulk change of all records of a file whose count is done, its row can say nothing until the file is counted again.
- Going back to a step with hundreds of rows sends hundreds of small requests when one of them is wrong.

### Files, sessions and the list
- Which file is shown first differs: without a session the first one, with `--session` and from the dialog the last one. Files that are opened later stand behind the others.
- A held session: some seconds after its only open file is closed, the program can write the old filter to the state when the page has not saved the new one. Only a page that is loaded anew shows it (`bring_together`).
- A file that `Find it…` brings back after a view was saved stays out of view. A missing file that was in view is gone from `chosen` when it comes back.
- Notes that name a file say the same for two files with one name in two folders.
- `Indexes…` of another file leaves the list of the file that you were in.
- The page says "somebody else made this session" for a link that leads out in one place, also when an older bigjson has sealed the path.
- With two tabs the one that saves last wins.
- An object's own filter is lost at the next start while the lists have a search or a filter: section 7 of the simple view's design.
- The banner of a file in view without rows stays when it is read again elsewhere with the same size.
- A reload can lose a filter without a word: that of a list that nobody looked at in this run, and that of a list that was opened anew before it was found.
- When `container.named` fails, the popup gives no reason. `files.bad_id` could say "This record or value is no longer there": the owner's to decide.
- A document above 64 MiB that has the same key twice: a reload shows the other list without a message (`locate::Search::member_and_start`).
- One list alone that cannot be opened has no `Try again`.
- With several files no row names its file, only the status bar does.
- A file that comes back keeps its banner. A failed save of a deleted file says that the file changed. The drawer offers `Save as session…` though a session is open.
- Closing 500 files on a dead disk takes 25 seconds; more than 512 late looks there can fill the pool of threads.

### Search, filter and counts
- `cond::analyze` hears no signal while it builds regular expressions: after about 100 heavy ones the next text waits for 8 seconds.
- `suggestions.not_listed` can never show, because both limits are 1,000.
- With several files `Stop` in the status bar does not end the counts of the files.
- Of two passes that are taken back, the one with little counted can stay: sort by what is counted first, then by `rev`.
- `status_bar.go_hint_in_files_unread` is never seen: the hint says "up to 0" at first (`total()` in `web/src/statusbar.ts`).
- A search for `"a": 1` finds the record and marks nothing in its row, because the page gets rows without blanks.
- In 1 of 24,000 random orders of faults a row with a reason stays one pass too long.
- A jump can lose its target when the list ends just below it and an unread row stands at the top: 2 of 450 random runs.
- 5,000 fields in one file block the page for 0.3 to 4.7 seconds. The list of 500 files with 1,000 fields each takes 12 seconds and 2.2 GB.
- The limit of 50 fields does not hold after `$record.`. `$index`, `$name` and `$key` are not in the help.
- The demo suggests `is number` where the program says `is integer`, takes `\` before a real tab, and has no `Did you mean` for some words above U+FFFF.
- Memory with 24 open views of large records is not measured.

### The page
- A key that is typed in the last 300 ms before a reload is lost.
- `Zoom into a list` names an object with 2 keys "2 items" (`itemsZoomIn` in `web/src/searchbar.ts`).
- The page says "The limit is 16.8 MB" where the guides say 16 MiB.
- U+202E in a value can push the mark of a match partly out of a window of 390 px.
- `dropping.found` and `filter_bar.editing` are sentences in pieces, and some messages have no singular.
- Nobody has tried a real screen reader, an iPhone or an Android phone. `touch-action: pan-x pinch-zoom` in Safari is not proven.

### Programs around it
- `input-saveas.png` belongs to no watched step in the lock of the pictures; the name of a node's text could be watched.
- `hardening.yml` looks for 25 GB of free disk while the `large` job wants 35.
- `cargo xtask guide` compares the names of keys, not what they do.
- The locks of the feature maps do not watch style sheets.
- No test holds `isNews` in the note about a session, `#zoomedFrom = null` in `#takeWanted`, the call of `with_one_patience` in `leave` (`files/switch.rs`), that `add_missing` takes the real path, and the guard of `is_late` for a pass that failed.
- An export counts as running only when its own task has taken the view, unlike a step.
- `outside_root` in the protocol is sent by nobody since `--root` is gone.
