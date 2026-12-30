# bigjson simple view, part v2b: task list

**Part:** "v2b: the session keeps the new fields", of "Package v2: Protocol and server" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v2-sessions`. The messages come from `v2a`.

- [x] 1. The state: `chosen`, `wanted` and `search` in `saved_sessions/content.rs`, read, written, and dropped when an older bigjson has changed the rest
- [x] 2. What a page sends, and the files that move: `session/saved.rs`, `files/restore.rs`, `files/switch.rs`
- [x] 3. `filterView` in `prefs.rs`
- [x] 4. The real older program against the states of this one, and back
- [ ] 5. All checks on the merged tree

## Decisions

- **What is no file of the session is not in view.** An older bigjson can close a file and keeps its name in `chosen`, which it does not know. So `chosen` is compared with the files when a state is read, and when files have no room in it. A name that is there twice goes too, so there are never more than 500.
- **A search or a filter that is longer than a filter can be** (1 MiB) is left out, when a state is read and when a page sends it: no view takes it, and the page would send it back for ever. The same rule holds today for a query and a check. Of `wanted` both go together: half of it would show other records.
- **A file that moves onto another file in view** is there once.
- **`bigjson new.jsonl` keeps `wanted`:** the choice is another one, and search and filter stay with every choice (package n2). As soon as the page has saved, the filter stands in the place of the new file too.
- **`stripFolded` stays in the settings** as long as the page of today uses it. The plan takes it away with this package, but `web/src/session.ts` reads and sets it until `v8`, and nothing visible may change before that. `filterView` stands beside it.
- **The test with the older program is not committed:** it needs a built program of `main`. What it did stands in the report. In its place stand tests with states as an older one leaves them.
