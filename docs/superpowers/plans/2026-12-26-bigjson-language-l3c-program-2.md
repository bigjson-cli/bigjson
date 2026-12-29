# Language package l3c, round 2: the task list

**Branch:** `claude/lang-l3c-program-2`, from `0fdd043`. The plan is
`2026-12-26-bigjson-language-packages.md`; this package moves texts and changes no word.

**Files of this round.** Core: `source.rs`, `error.rs`, `save/sink.rs`, `fields.rs`,
`fields/` but `test_support.rs`. Program: `server.rs`, `server/{program,work}.rs`,
`export/command.rs`, `files/{restore,switch}.rs`, `session/{export,saved,switch,tab}.rs`,
and the tests that name their sentences.

**Left out** (others have them): `profile/suggest.rs`, `save/target.rs`, `export.rs`,
`files/hub.rs`, `session/requests.rs`.

## Decisions left to the package

- A sentence that a `Failure` or a message said before (a missing file of a session, a
  warning of the folders) goes on as it is, through `Failure::repeated`. It takes a
  `String`, so it is for such sentences alone.
- The question before a switch still cuts the first sentence of the reason and puts the
  name of the session into the reason of a failed write, as before. The words that it puts
  there are messages.
- The printing functions of the terminal take any words until l7. What stays in
  `not-moved.txt` for `server/program.rs` and `export/command.rs` are uses of these doors
  and of the standard streams, with no words of ours.
- `files.not_open` goes, and `not_open` takes one of three values. This also changes one
  word at each call in files of other packages; it is a commit of its own.
- `sources.rs`, `saved_sessions/{content,entry,project}.rs`: no file of this round makes
  or passes a reason of theirs.

## Tasks

Each has two commits: first the texts move and the tests pass unchanged, then the tests
name the messages.

- [x] 0. Build the release program of the start commit, for the proof.
- [x] 1. Core: `source.rs`, `save/sink.rs`, `error.rs`, `fields*`
- [x] 2. `server.rs`
- [x] 3. `server/{program,work}.rs`
- [x] 4. `export/command.rs`
- [x] 5. `files/{restore,switch}.rs`
- [x] 6. `session/{export,saved,switch,tab}.rs`
- [x] 7. `not_open`
- [x] 8. `not-moved.txt`, `old.txt`
- [x] 9. The proof that no word changed
- [x] 10. Merge `origin/main`, all checks, one push

## Added by the coordinator

`save/target.rs` and `export.rs` became free and were added to this round. The demo's
`This value is too long` stays for l5b.

- [x] 11. `save/target.rs`
- [x] 12. `export.rs`
