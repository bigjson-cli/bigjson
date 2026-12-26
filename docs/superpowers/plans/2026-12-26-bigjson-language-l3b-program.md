# Package l3b: task list

Plan: [language packages](2026-12-26-bigjson-language-packages.md), "Packages l3a, l3b, …: Moving".
Branch `claude/lang-l3b-program`, start `fedd5a5`. A move changes no word.

Before the first change: save the whole `--help` of `bigjson` and `bigjson export`, and every
text of the files that can be reached by calling the code, to compare at the end (outside of
the repository).

For each file: texts into the area, `cargo texts`, code, the tests pass unchanged,
`cargo not-moved`, commit; then the tests name the messages, commit.

- [x] `stages.rs` (area `stages`)
- [x] `browse/folder.rs`, `browse/paths.rs` (area `paths`)
- [x] `sources.rs` (area `paths`)
- [x] `browse/upload.rs`, `server/upload.rs`, `pipe.rs` (area `copies`)
- [x] `server/download.rs` (area `exporting`)
- [x] `server/http.rs`, `folders.rs` (area `terminal`)
- [x] `saved_sessions.rs`, `saved_sessions/{names,project,entry,content,locked}.rs` (area `sessions`)
- [x] `cli.rs` (area `terminal`), and the new test `every_help_text_is_in_the_catalogue`, seen to fail
- [x] Compare with the saved outputs; `moved.mjs`; `not-moved.txt` has none of the files
- [x] Merge `origin/main`, all checks, push once, report
