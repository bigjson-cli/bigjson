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

- [x] The size: `the_bytes_of_the_matches`, `every_record_is_the_whole_file`, the property tests of the
  pass and of its changes; the time of a bulk change and of one filter, before and after
- [x] Commit `feat: know the size of the matches`
- [x] The tally: `tests/tally.rs` with the tests of the plan but `a_schema_for_each_file`
- [x] Commit `feat: count many files with one request`
- [x] 500 files of 1,000 records in less than 1 s; each guard taken out once; all checks

## After the review

| Test | Result |
|---|---|
| `memory` | `many_small_files`: a tally that is done holds no pass. `the_limit_holds_over_many_files` (core): what is kept of 200 files stays inside the limit, though nobody asks for the bytes. `the_sum_of_the_bytes_is_always_right` (core): the running sum is that of the passes after 1,500 random steps |

`State::clean` went through all passes under their lock each time one was opened or left. With the results
of 500 files that held up the windows of the user. Now it looks only at the container concerned and at those
that are closed, and at all of them when the sum of the bytes is over the limit.

The guards of the tally have tests of their own: `nothing_is_told_of_a_closed_file`,
`a_file_that_is_read_again_does_not_fail`, `a_step_is_told_once`, `a_changed_file_goes_first`.

**Heavy filters.** A view that changes twice before its tally follows was refused for lack of room: the
filter of the tally still had some. What only the tally of the same tab still has does not count for its
views any more (`a_tally_is_no_view`). So for a moment a tab can have three heavy conditions, and not two.
