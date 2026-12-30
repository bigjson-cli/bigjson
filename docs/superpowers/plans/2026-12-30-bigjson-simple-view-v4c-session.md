# bigjson simple view, part v4c: task list

**Part:** task 2 of "Package v4: Seams in the page, words" in [the plan](2026-12-30-bigjson-simple-view.md): the session holds a search beside the filter. Branch `claude/v4-session`. Files: `web/src/{session,files,savestate}.ts` and their tests.

- [x] 1. `#open`, `opening`, `waiting`, `#noteScreen` and `savestate.ts` take a `Wanted`, with the filter alone. Nothing changes on the screen, and the tests of today hold it
- [x] 2. `setSearch`: the pause, a new key, search and filter beside each other, a refused filter, `Show in context`, a lost connection, a reload, another file, a session
- [x] 3. `complete` and the draft each in a lane of its own
- [x] 4. `draftOf`, and what becomes of the draft when another filter is applied
- [x] 5. `filterView`
- [x] 6. The places in other files that read an empty `filter.text` as "a stage"
- [ ] 7. `claude/simple` and the parts merged, the fakes out, all checks

## Decisions

- **Any view that is opened has the search as it stands in the field.** So whoever applies a filter within the pause gets one view with both, and nobody loses the last keys.
- **A key makes the view that is on its way old at once,** not only when the pause is over: its rows never come. The filter that was on its way with it goes on with the next view, and whoever applied it hears how that one ends.
- **A refused filter keeps the search:** when a search came with the refused filter, it is opened with the filter of before.
- **`AppliedFilter` says which search its view has** (`search`, absent when there is none). `Place.search` is what stands in the field. Blanks alone are no search, but they stay in the field.
- **The links of the search come first,** then those of the stages, as decision 15 of the plan says.
- **The session keeps the search that is applied,** as it keeps the filter that is applied.
- **The pause of 300 ms is a constant of `session.ts`,** as its other times are: no limit of `limits.rs` has it.
- **`session.analyze` stays as it is, without the tree.** The plan names it as `DraftHost.analyze`. But the bar of today uses it until v8, and with one lane for both a key in the bar would end the check of the draft. `draftOf` gives the draft a request of its own, with the tree.
- **A draft asks only while its list is on the screen,** because the request names the list. An answer that was lost, to another list or with the connection, is asked for again when the list is shown.
- **Whether a draft is as the applied filter** the session looks at just before another filter takes its place: by the text, or by its words once the draft had them from the server. A draft with a row that is not finished is not as applied. When nobody knows the words, the draft stays.
- **Applying from the popup keeps the steps of the draft:** its text is the applied one then.

## Where an empty `filter.text` is read as "a stage"

With a search alone `place.filter` is there and its `text` is empty. These places are wrong then. They are not in the files of this part:

| Place | What is wrong with a search alone | Who has the file |
|---|---|---|
| `dataview.ts`, `tellNothing` | Without a stage: `Clear filter` does nothing, because it is the search that finds nothing. With a stage: it says that the stage is empty | v8, v10 |
| `rowactions.ts`, the entry `Show in context` | The hint says that it goes to the stage above. It ends the search | v8, v10 |
| `bulk.ts`, `viewLines` | The lines at the top of the dialog leave the search out. Without a stage and a filter there is no line at all | v8, v10 |
| `stages.ts`, `#countOnScreen` | The count of the search counts as that of the stage | v10 |
| `stages.ts`, `#leaveGone` | The search is not in `place.filter` until the next view is there. It opens at once, with the search | v10 |
| `stages.ts`, `edit` and `#goTo` | Both take the bar for empty. With a search the stage is still the right one: nothing to mend | v10 |
| `statusbar.ts`, `showHint` | The offer of an index is kept by stage and filter. Two searches count as one | v8 |
| `pending.ts`, the drawer of the changes | A link that is a search is shown as a filter. The plan says `Search: …` | v8, v10 |
