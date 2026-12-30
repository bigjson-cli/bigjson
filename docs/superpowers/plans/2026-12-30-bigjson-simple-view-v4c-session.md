# bigjson simple view, part v4c: task list

**Part:** task 2 of "Package v4: Seams in the page, words" in [the plan](2026-12-30-bigjson-simple-view.md): the session holds a search beside the filter. Branch `claude/v4-session`. Files: `web/src/{session,files,savestate}.ts` and their tests.

- [ ] 1. `#open`, `opening`, `waiting`, `#noteScreen` and `savestate.ts` take a `Wanted`, with the filter alone. Nothing changes on the screen, and the tests of today hold it
- [ ] 2. `setSearch`: the pause, a new key, search and filter beside each other, a refused filter, `Show in context`, a lost connection, a reload, another file, a session
- [ ] 3. `complete` in a lane of its own; `analyze` asks for the tree
- [ ] 4. `draftOf`, and what becomes of the draft when another filter is applied
- [ ] 5. `filterView`
- [ ] 6. The places in other files that read an empty `filter.text` as "a stage"
- [ ] 7. `claude/simple` and the parts merged, the fakes out, all checks

## Decisions

- **Any view that is opened has the search as it stands in the field.** So whoever applies a filter within the pause gets one view with both, and nobody loses the last keys.
- **A key makes the view that is on its way old at once,** not only when the pause is over: its rows never come. The filter that was on its way with it goes on with the next view, and whoever applied it hears how that one ends.
- **A refused filter keeps the search:** when a search came with the refused filter, it is opened with the filter of before.
- **`AppliedFilter` says which search its view has** (`search`, absent when there is none). `Place.search` is what stands in the field. Blanks alone are no search, but they stay in the field.
- **The links of the search come first,** then those of the stages, as decision 15 of the plan says.
- **The session keeps the search that is applied,** as it keeps the filter that is applied.
- **The pause of 300 ms is a constant of `session.ts`,** as its other times are: no limit of `limits.rs` has it.
