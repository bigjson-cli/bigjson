# bigjson phase 2x: what wave 3 leaves for the later packages

Written by the coordinator after the reviews of d, e1, f and g (pull requests 62 to 65). Read it beside the plan and the notes from wave 2. Where a line says "binding", it is part of the package's brief.

## Additions to seams, decided by the coordinator

1. **`Room::freed(&self, bytes: u64)`** (done by d). For index files that no `FieldIndexes` has open. It saturates at zero. h calls it with `sizes().1` asked before deleting, and never for a folder that a live `FieldIndexes`, a build, a reader or a kept filter result still holds: those give their room back themselves.
2. **`changed` in `OpenSession`** (e2 adds it; j builds the banner). Optional `changed: string[]`, paths as in `OpenFile`, left out when empty: the open files that were another file than the saved state when the session opened them. The server knows it as `Since::Changed` in `Moved::since` (`src/files/restore.rs`); all three ways pass `Files::keep_later(current, file, moved)`, which is the place to note it in `Current`. After a crash during a search, and after `duplicate`, it is unknown and the path is left out. Rust protocol, `cargo protocol-types`, the protocol test, `tests/typescript/usage.ts`, the page's `session.ts` (kept in the state, with a test) and the demo. The banner "This file changed since the session was used" (UI reference 15) is j's, in `banner.ts`.
3. **`session` in `session.save`**: as the notes from wave 2 say, still e2's.

## e2 (switching, storage), binding

- **`web/src/session.ts`, `#takeIndexes`:** it emits `indexes` only for the place on the screen, so an `index.updated` for another file changes `place.indexes` without a topic and a file row stays at an old "indexing … 40%". Mend: `this.emit(place === this.#place ? 'indexes' : 'index');`. Do not always emit `indexes`: `saved-session.test.ts` "the indexes are those of the container on the screen" forbids it. The sidebar already redraws on `index` and `indexes`. Also: when the view of a place is dropped (more than 4 places), set `place.indexes = null` in `#drop`, so that a row does not stay at `building`.
- **`Files::add`** holds one session throughout, but does not check under the hub that it is still the open one. A switch needs that check just before `hub.add_file`.
- **`Current`** has a private `mending` lock that a switch must take too. `Current::write_when_due` ends with its `Current`. `Files::let_go` is the end of a session: it saves what grew, writes, and gives the lock back. `Files::restore` sets the session and opens its files and tells nobody.
- **At the end, write the state before the indexes.** `let_go` saves the indexes of all grown files before it writes the state; on a slow disk the 10 seconds of the end can go to indexes that can be built again. Write the state first, then `save_growth`.
- **A late `keep_from_now` can write into a newer file's folder.** A write has taken the waiting file F1; a `file.reload` then clears the folder for F2; F1's `keep_from_now` asks `current.folder_of(key)`, gets F2's folder and writes F1's identity there. Before keeping, check that the file is still the one in the hub, or remember the folder that `match_with_folder` gave. Harmless for record indexes, wrong for field indexes, so it must be mended before h.
- **An "unsure" search says nothing.** When the old state is unknown and the search takes over 10 seconds, the old id stays and no sentence is said; say one as for the lists that were not found in time.
- **The project rule exists twice:** `project_around` in `session/saved.rs` and `Place::new` in `saved_sessions/project.rs`. Make it one function.
- `Access::{allow_copies, forget_copies}` take several folders. `SavedSessions` is made in `prepare` and dropped there: keep it in `App`. Remove the `expect(dead_code)` lines as things come into use. Hooks for tests: `clock`, `handles`, `written_gate`, `no_deleting`, `find_gate`; helpers in `tests/support/session.rs`.
- `session.save` replaces only the places of the files that it names. The demo drops those of open files that are not named: make the demo do as the server does.
- Orphaned index folders (two tabs open one new file at once; a file closed before `remember`) are left for the "unused" clearing of storage.
- From the page (f): a `busy` answer to `session.create` with `current` is asked about in the same dialog and sent again with `force`; with `none` likewise. The page counts on `busy` coming before anything is closed.

## h (field indexes in the server), binding

- **Another kind: clear first.** A document root and the lines of a file have the same container path `[]`, and a field index does not record the kind. When a file is read as the other kind, call `IndexFolder::clear` and open what it gives, before `FieldIndexes::open`. Without it `[{"a":1},{"a":2}]`, indexed as a document and read as lines, answers `a == 1` with 1 of 2 where the pass gives 0 of 1. Test the order.
- **One `FieldIndexes` for each container and folder at a time.** After a pass was dropped or has failed, a thread may still write one more chunk. Open a new one for the same folder only when the old one is gone, or after `clear`.
- **A kept filter result holds its reader, and so the `FieldIndexes`.** Call `Passes::forget` for the containers before counting on it being dropped. The room of a cleared folder is given back at the next call on it or when the last holder goes; do not also call `Room::freed` for it.
- The identity must be saved before `build`, or it fails with `Write`. `index_folder()` is `None` without a session, and when old indexes cannot be deleted. `stamp` fails for a changed file until the state is written, up to a second later: ask `index_folder()` again then, it can be another folder. A reload gives another `File`, and another folder when the content or the kind changed.
- `IndexRefused` for a too large index ends the whole pass, also for the other fields. The refused field is then missing from `list`; build the others again.
- There is no signal for damage: it shows as fewer `chunks` after a filter has met it, while `built` stays set. "Built again, once in a run" has to come from that. After growth `chunks` rises when the state is saved.
- The `Count` of a build pass is no record count: chunks without work say 0 records. Show `share`.
- `bytes` leaves out the records parts; `sizes()` has them. `built` stays `None` for a container without chunks. `list` is sorted by name; a reader does not see fields that are added later.
- `index.stop` names no field: the page's Stop stops all builds of the container.
- The page (g) shows "Nothing is known about the indexes yet." while `indexes` is null; it offers only `profile.fields` paths; it keys the offer by file, container and filter text; the tooltip names the fields with `share > 0` that the filter reads.
- A plain search over a column's texts before the general evaluator would make `startswith` and `contains` on an indexed field as fast as the pass (109 against 80 ms measured). It belongs to package a's code; h may do it if it is small, else it stays open.

## j (joining), binding

- Build the banner "This file changed since the session was used" from `changed` (see above).
- `web/e2e/keys.spec.ts`: the `I` step runs without a session. With a session the drawer puts the focus into the field input, and a second `I` is typed there; `Esc` closes. Do not move the step into a session as it is.
- The page has no source for: the number of pipe copies of a session (Delete counts `stdin` among the three names in `first`), the number of copies in storage ("Delete the copies (SIZE)?"), the number of indexes of a JSON document ("Its indexes (SIZE)"). A copy is recognised as a file with `input`, or whose name is not the last part of its path; on Linux a name with a backslash reads as a copy. If the protocol gets fields for these, the texts of UI reference 15 and 17 can be met exactly.
- Not looked at by anybody: Firefox and WebKit, a screen reader, the native datalist of the drawer, Windows and macOS (only clippy ran for those targets).
- From wave 2, still open: `filter.spec.ts:93-101` and its estimated number.

## Open, not given to a package

- The drawer closes on a session switch and the focus can fall to the body.
- `mentions()` in the page reads a filter's text by itself; only the tooltip and the order of offered names depend on it.
- Performance of d on 1 GiB of log lines, two runs: building one field took 0.97 to 1.69 passes against a goal of 1.5 (`latency_ms` 1.61 and `user.id` 1.69 in the first run, `trace_id` 1.55 in the second); `level != "info"` took 17.5 and 21.0 ms against 20. The reviewer puts both down to the machine and to a fixed cost for each chunk. The other goals were met.
