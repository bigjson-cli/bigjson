# bigjson phase 2, package 2b-2: Server beside the pass — Task list

**Goal:** the server answers `analyze`, passes the suggestions on, and three faults of phase 1 are gone: a late tab learns of a failed index, the profile follows a file that grows, and a zoomed container tells its size.

**Plan:** section "Package 2b-2" of [2026-12-23-bigjson-phase-2-filter.md](2026-12-23-bigjson-phase-2-filter.md). Branch `claude/p2-2b-2-server`. The tests in the tables exist under exactly these names; "added" marks those that the plan does not have. Where the input is left out, it is the one of the plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Files

All in `crates/bigjson/`.

| File | What changes | Task |
|---|---|---|
| `src/session/analyze.rs` | The answer to `analyze`, and the types of the core as those of the protocol | 1 |
| `src/server/work.rs` | A limit for reading conditions; the newest `analyze` of each tab | 1 |
| `src/server/program.rs` | The stack of the threads | 1 |
| `src/files/profiles.rs` | The profile for `analyze`; its answer is made once; it is taken again | 1, 2, 4 |
| `src/files/convert.rs` | Suggestions, and an answer that fits a message | 2 |
| `src/files/track.rs` | The failure that was told; the start of a new profile; `size`; the pace of the events | 3, 4, 5 |
| `src/files/hub.rs` | `tell_missed` | 3 |
| `tests/analyze.rs` (new), `tests/requests.rs`, `tests/watch.rs` | Tests | 1 to 5 |

`src/files/watch.rs` belongs to the package too, but needs no change.

## Task 1: `analyze`

- [x] `tests/analyze.rs`, as planned: `a_condition_has_its_tokens`, `positions_count_utf16_units`, `an_error_has_its_place`, `fields_of_the_file_are_offered`, `nothing_waits_for_the_profile`, `a_key_is_offered_in_an_object`, `the_deepest_condition_is_analysed`, `an_empty_text_is_no_error`, `a_text_that_is_too_long_is_refused`; in `src/session/analyze.rs`: `every_kind_is_passed_on`
- [x] `requests_of_later_phases_are_refused` loses its `analyze`

| Test (added) | Input | Result |
|---|---|---|
| `the_newest_text_wins` (`src/server/work.rs`) | three texts of one tab, the first one at work behind a gate | the first two are replaced; the third begins only when the thread of the first is free |
| `an_older_text_that_comes_late_is_replaced` (`src/server/work.rs`) | request 5, then request 4 of the same tab; request 1 of another tab | 4 is replaced, 5 and the other tab are not |
| `nothing_is_kept_of_a_text_that_is_done` (`src/server/work.rs`) | texts that end, are replaced, or are dropped while their job runs | no tab is known any more, but only when the job has ended |
| `few_conditions_are_read_at_once` (`src/server/work.rs`) | more tabs than the limit, their jobs behind a gate | only as many run as the limit says; the limit of the windows is untouched |
| `an_older_request_ends_with_cancelled` (`src/session/analyze.rs`) | no condition can be read for now; three requests of one tab | the first two end with `cancelled`, once each; the third is answered when there is room |
| `a_tab_that_goes_stops_waiting` (`src/session/analyze.rs`) | the same, and the tab is closed | the work ends without a message |
| `a_long_answer_is_cut` (`src/session/analyze.rs`) | 1 MiB of `(`; a profile with 300 names of 4 KB, which are longer in a message | the answer is far below the largest message; the error is there |
| `threads_have_the_stack_of_conditions` (`src/server/program.rs`) | 3 MiB of the stack are used on a thread that answers and on one that may block | both end |
| `many_texts_at_once` | 60 texts in a row, some with large regular expressions, and windows between them | each request ends once, with its answer or `cancelled`; the last one has its answer; the windows are answered |
| `a_container_that_is_not_there` | an unknown file; a path that leads nowhere | `not_open`; `container_gone` |

- [x] Commit: `feat: analyse the text of a filter`

## Task 2: suggestions

- [x] `the_profile_is_passed_on` gets a suggestion with a field and one without

| Test (added, `src/files/convert.rs`) | Input | Result |
|---|---|---|
| `every_group_is_passed_on` | each `SuggestionGroup` of the core | the name of the protocol |
| `a_wide_profile_fits_a_message` | 1,000 fields with long names and values, 2,000 long suggestions in the first group and one in the last, 1,000 members with long names | the message is below `MESSAGE_MAX_BYTES`; `partly`; the first fields and suggestions are there, and that of the last group; no `members` |
| `a_usual_profile_is_not_cut` | 10,000 short fields and 40,000 short suggestions | all of them, not `partly` |

- [x] Commit: `feat: pass on the suggestions of the profile`

## Task 3: a failed index

- [x] `a_later_tab_learns_of_a_failed_index`, `a_closed_file_takes_its_failure_with_it` in `tests/requests.rs`, as planned
- [x] Commit, with task 5: `fix: tell tabs of a failed index and of the size of a container`

## Task 4: the profile of a file that grew

- [x] `the_profile_follows_a_growing_file`, `a_little_growth_keeps_the_profile` in `tests/watch.rs`, as planned. After the one line the second one adds many, so that a sample in between would be seen: the hook notes how many records it was given

| Test (added) | Input | Result |
|---|---|---|
| `a_tenth_is_enough` (`src/files/profiles.rs`) | sizes and numbers of records around both limits | taken again or not |
| `a_file_that_grows_during_its_profile` (`tests/watch.rs`) | the second profile is held at a gate while more lines are added | one more profile after it, never two at once (each test that counts calls checks this too) |

- [x] Commit: `fix: take the profile of a file again when it has grown`

## Task 5: the size, and a test that judged by time

- [x] `a_progress_event_tells_the_size` (`src/files/track.rs`), `a_zoomed_container_tells_its_size` (`tests/requests.rs`), as planned
- [x] `progress_is_not_too_frequent` moves to `src/files/track.rs` and checks the function that decides, with times given to it: in no second are there more than `PROGRESS_EVENTS_PER_SECOND` events, and they do not stop
- [x] Commit: with task 3, because both change the same file

## Task 6: end

- [x] The full checks; each new test seen to fail once; `cargo test -p bigjson` 20 times in a row on two cores; the time and the memory of the worst texts

Found by breaking the code by hand: `a_wide_profile_fits_a_message` and `a_file_that_grows_during_its_profile` did not notice their fault at first and were sharpened.

## Decisions left to the package

- **How the newest `analyze` is found.** By the `id` that the page gave the request, because the tasks of two requests can begin in the other order. The page counts its ids up. If one does not, its older request wins; nobody else is touched. The table lies in `Work` and holds a tab only while a request or a thread of it is at work.
- **An older one that is already at work** ends with `cancelled` at once too. Its thread cannot be stopped, so it keeps its place until it is done, and the newer text of that tab waits for it: one tab never has two texts at work.
- **How many at once.** Two for all tabs, in a limit of their own, `Work::conditions`. One text with 100 large regular expressions took 3 seconds. A flood of them from six tabs took 2.2 GB at most, and 1.2 GB with a limit of one, where a short text of another tab then waited 19 seconds instead of 10. Windows were answered within 2 ms all the time. `view.open` with a filter (2b-3) is to use the same limit.
- **The way to the container** takes no place that a window needs. The container of the file is there at once; one inside it goes through the limit of the records, at most one for each tab.
- **An answer that is too long** is cut and not refused, because then the error and its place would be lost: at most 100,000 tokens, and completions up to 4 MiB.
- **`Reads.more`** is not looked at: nothing in this package asks for the fields that a condition reads.
- **A profile that does not fit a message** loses its last fields (then `partly` is true), its members as a whole, as an object with too many has none, and the last suggestions of a group. Each of the three has a part of the message of its own.
- **The profile of a file that grew** is looked at when the new part is indexed, and again when a profile ends during which the file grew.
