# Language package l3c, round 1: the task list

**Branch:** `claude/lang-l3c-program`, from `20526e4`. The plan is
`2026-12-26-bigjson-language-packages.md`; this package moves texts and changes no word.

**Files of this round.** Core: `cond/{complete,number,pattern,value}.rs`,
`query/analysis/complete.rs`, `saved.rs`. Program: `failure.rs`, `files.rs`, `prefs.rs`,
`files/{conditions,indexes}.rs`, `session/{chain,message,stages}.rs`. Launcher:
`npm/launcher/bin/`, `npm/test/{launcher,smoke}.test.mjs`, `xtask/src/npm/assemble.rs`,
`xtask/tests/npm.rs`, and the tests of these files.

**Left for round 2** (other sessions have them): `source.rs`, `error.rs`, `fields*`,
`profile/suggest.rs`, `save/{sink,target}.rs`, `export.rs`, `server.rs`,
`export/command.rs`, `files/{hub,restore,switch}.rs`, `server/{program,work}.rs`,
`session/{export,requests,saved,switch,tab}.rs`, `npm/launcher/README.md`.

Each task is one file or one group. Each has two commits: first the texts move and the
tests pass unchanged, then the tests name the messages.

- [x] 0. Build the release program of the start commit, for the proof.
- [x] 1. `failure.rs`
- [x] 2. `files.rs`, `files/conditions.rs`
- [x] 3. `files/indexes.rs`
- [x] 4. `prefs.rs`
- [x] 5. `session/{chain,message,stages}.rs`
- [x] 6. `cond/pattern.rs`, with the callers that pass its sentences on
- [x] 7. `cond/complete.rs`
- [x] 8. `query/analysis/complete.rs`
- [x] 9. `saved.rs`
- [x] 10. The launcher: `launcher.toml`, `texts.js`, `assemble.rs`, the test
      `the package has the texts of its launcher`
- [x] 11. `not-moved.txt`, `old.txt`, `moved.mjs`
- [x] 12. The proof that no word changed: the core's strings and the program's answers
- [ ] 13. Merge `origin/main`, all checks, one push
