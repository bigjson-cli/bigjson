# bigjson phase 2x: what wave 5 leaves for package j

Written by the coordinator after the three reviews of h (pull request 70) and the repair between the waves (pull request 69). Read it beside the plan and the notes from waves 2, 3 and 4. All of it is binding for j. The task list of h ends with its own notes; they hold too.

## The repair

`fields::tests::a_file_that_grows_during_the_walk` sometimes never ended. The fault was in the test: its hook called `Container::index` from inside a walk of the same container. The program cannot reach it. The rule, now in the doc of `Container::walk`: a walk's callback, and a `RecordTest`, never wait for the index of their container.

## Faults given to j to mend (each a commit of its own, test first)

1. **A log that stops growing stays slow.** After a file with field indexes has grown, the new chunks are answered from the index only once the grown state has been saved. `Lines::save` (`crates/bigjson-core/src/jsonl.rs`) returns when the last save is less than a minute old, and nothing comes back to it: only a later growth or leaving the session saves. Seen: 60 chunks appended within 5 seconds to an indexed file of 4, then 75 seconds idle: `ready`, `fromIndex` 0.0625, counts right; 0.98 after a new start. The spec's table ("The new full chunks are added. Until then the pass reads them") is met only in the letter. Mend: one save when the minute is over, in the server or the library, whichever is smaller; the test waits for a state, with the interval made short by a hook, not for a minute.
2. **`filter.spec.ts`, "keeps the record on top"** (about line 93 to 101) reads the top row without waiting for rows and failed once with `NaN`. Let it wait.
3. **The page against the real indexes:** the drawer's footer ("343 B of 50 GB used") stands still while a build runs; after Rebuild the filter on the screen is counted anew while the indexes are still being built, so it is as slow as without them, and is not counted again when they are ready. Mend both if small; else report.

## What the server does, for the tests and the README

- `index.updated` also comes when the record index was saved, with no field in it, and to the tab that asked even without a view on the container.
- An open file that is not in the session: `refused` is `session`, and `index.create` answers with a sentence of its own.
- A field of a list that is too small is `refused: "small"`; its name stays in the session's state, its files are deleted.
- A file that has changed on disk and was not reloaded gets no index and no answer from one. A session's copy that is another one than the open file says `failed`: "The copy in the session is another one. Reload the file first."
- A touch (same bytes, new time) counts as changed: the field indexes are built again after the reload.
- A stopped index goes on after a new start. A too large index is `failed` and not remembered.
- `fromIndex` is above 0 also when the index left every record open (it comes from `is_answered` in the library), for example `level == "info" and "lock"`.
- `startswith` on an indexed field is no faster than the pass. An index saves nothing for a rare literal text. Say both in the README.
- Numbers for the README (10 GB of `events`, 29.5 million records, 4 virtual cores at 2.1 GHz, 3 pass threads, one run each): `level != "info"` 9.0 s without and 152 ms with an index; five minutes of `ts` 10.4 s and 109 ms; building both 10.8 s; 35 MB resident at most. Filters without an index that test every record are 2 to 3 % slower than before the indexes came (314 against 323 ms on 400 MiB).

## Limits that stay, for the README or the owner

- If a file changes and has its old bytes and time back within one build, before anybody looks, the index keeps what was read in between, and a reload keeps it too. Closing it needs the library to compare the file before it seals each chunk.
- The same, when the program is killed between the change and the comparison.
- If a foreign index file cannot be deleted, it is believed when the old bytes and time come back.
- Index files of another list in the same document, which the session does not name, go only when somebody filters that list or asks for its indexes.

## Tests

- Three browsers: on the machines of the cloud sessions only Chromium has passed so far; WebKit is installed and its tests failed in the coordinator's runs. Find out why before you write new tests, and say for each browser what ran.
- Under load these were slow or failed by time: `profile::suggest::tests` (three tests over 60 s beside a stress run), `scroller.test.ts` "row elements are kept for a while".
- `an_index_that_cannot_be_deleted_is_no_index` checks nothing without root.
