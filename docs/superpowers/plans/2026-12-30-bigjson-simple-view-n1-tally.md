# Package n1: Counts of many files — task list

Start: `53d47cb` (`claude/simple`). Branch: `claude/n1-tally`. The plan is
[the simple view](2026-12-30-bigjson-simple-view.md), section "Package n1", with its two seams. The
messages come from `claude/v2-messages`.

## Decisions

1. **The size of a record** goes from its start to the start of the next one in its chunk; that of the
   last one of a chunk to the end of its text. All three ways in which a chunk is found out say the same:
   the walk, the answer of an index, and a change.
2. **The walk adds a size when the next record comes**, and remembers only whether the one before counts.
   The trial asked the collected matches for each record of the file.
3. **A tally reads its filter once.** It has one room for its condition, in a `List` that no view has, and
   the filters of its files share the condition. So 500 files take one room, a wrong filter is the error
   of the request, and the room goes with the tally.
4. **A tally listens as long as its tab has it.** It is woken by what its tab is told of files, changes and
   the disk, and then compares the state of each of its files with the one that it has counted. It holds
   no pass meanwhile, only the pending changes of that state.
5. **A step tests only what differs**, as in a view: the count goes on from the kept result of the state
   before, when it is still there, and otherwise from that of a view with the same filter. Only without
   both the whole file is counted.
6. **No event of the old tally comes behind the answer to the new one**: both take the same lock. The
   numbers are given when the request is read, so that the newest request wins whatever its filter takes.
7. **Events of a tally that wait for a slow tab are joined to one**, as those of `changes.updated`.
8. **A closed file leaves the tally without a word.** One that is closed when the tally is asked for is
   `failed`. A file that is read again or saved is counted anew.
9. **A schema check is refused as "not yet"**: it comes in a later release. The place where a check would
   open its condition is `open` in `session/tally.rs`, beside `ViewSpec::Filter`.

## Tasks

- [ ] The size: `the_bytes_of_the_matches`, `every_record_is_the_whole_file`, the property tests of the
  pass and of its changes; the time of a bulk change and of one filter, before and after
- [ ] Commit `feat: know the size of the matches`
- [ ] The tally: `tests/tally.rs` with the tests of the plan but `a_schema_for_each_file`
- [ ] Commit `feat: count many files with one request`
- [ ] 500 files of 1,000 records in less than 1 s; each guard taken out once; all checks
