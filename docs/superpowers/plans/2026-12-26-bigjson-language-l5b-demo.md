# Language package l5b: the demo, the rest; the contract

**Branch:** `claude/lang-l5b-demo`, from `7b26d48`. The plan is
`2026-12-26-bigjson-language-packages.md`. A move, but where the demo says another sentence
than the program for the same event, it takes the message of the program.

**Files:** `web/src/demo/`: `fieldindexes`, `handlers/{export,file,fs,prefs,record,reload,sessions,stages,view}`,
`profile`, `queries/{analysis,pattern,run}`, `query`, `server`, `sessions`, `stages`; the
tests that name their sentences; `web/contract/{contract.test,servers}.ts`; `demo.toml`.

**Not touched:** `demo/{edits,overlay,pending}.ts`, `demo/handlers/changes.ts`,
`web/test/demo-changes.test.ts` (pull request 182).

## Decisions left to the package

- **Which sentences differ** was asked of both servers with the same requests, not only read
  from Appendix B. A pair that is not in the appendix is treated in the same way when both
  give the same code. Where the codes differ, nothing changes, and the report names it.
- **A request that cannot be read** (pairs 24 and 25, a preference that is not there, a
  wrong value in `view.window`): the envelope of the program, `terminal.message_unreadable`.
  Its reason is that of a library there. The demo gives what the library would say where
  that is one short text, else the name of the field, as `handlers/changes.ts` does.
- **Pair 20:** the reason is `sessions.no_format`, one of the program's without a value.
- **Pair 22 waits.** `An export is running.` stands twice in `web/test/demo-changes.test.ts`,
  which belongs to pull request 182 until that is merged. So the sentence stays in
  `demo/sessions.ts`, with its line in `not-moved.txt`; the report has the change to make.
- **A name that is taken:** the program names the one that was typed, the demo the one that
  is there. The demo takes the typed one, or the sentences would still differ.
- **A list with the last id of a stage** has a sentence of its own in the program, so it
  gets it in the demo.
- **A flag that neither server knows:** the demo names it, as the program does. The other
  differences at the head of `query.ts` are those of the language and stay.
- **A comparison of sentences** (`analysis.ts`, `record` and `item`) goes on by the message.
- `Refusal` and both `QueryError` go on to take a string: files of another package hand
  them words that are no texts.
- **`demo.toml`** gets what the program has no event for: a sample that is read as the other
  kind, a request without a handler, a fault of a handler.

## Tasks

- [ ] 0. Proof script: the raw answers of the start commit to a list of requests
- [ ] 1. `query.ts`
- [ ] 2. `queries/{analysis,pattern,run}.ts`, `profile.ts`
- [ ] 3. `stages.ts`, `handlers/stages.ts`
- [ ] 4. `fieldindexes.ts`
- [ ] 5. `sessions.ts`, `handlers/sessions.ts`
- [ ] 6. `server.ts`
- [ ] 7. `handlers/{export,file,fs,prefs,record,reload,view}.ts`
- [ ] 8. `only the demo says it`
- [ ] 9. The contract test compares sentences; `every refusal has the same words`
- [ ] 10. `not-moved.txt`, `old.txt`, `moved.mjs`, the proof, all checks, one push
