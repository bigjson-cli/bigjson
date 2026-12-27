# bigjson phase 5, package c2: task list

**Package:** task 3 of "Packages c1 and c2: Long records" of `2026-12-26-bigjson-phase-5-hardening.md`, and c2's half of task 4. Branch `claude/p5-c2-profile`. Tasks 1 and 2 were built by c1.

**Goal:** the field list of a file with long records is there in seconds, and a profile and the filters beside it together hold no more long records than the filters alone.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. The plan names the task lists `…-<letter>-<word>.md`; this one is `…-c2-tasks.md`, as that of c1 is.

Files: core `src/profile.rs`, `src/profile/{fields,sample,members}.rs`, `benches/profile.rs`, new `tests/profile/`; server `src/files/profiles.rs`, and one method in `src/files/passes.rs`.

## Decisions

**Left to the package.** The two points of the phase plan are about threads that wait. c1 has answered both in `container.rs`, and the profile waits there as everybody does:

- **How a waiting thread is woken:** by the `Condvar` of the room, with its limit of 20 ms for the signal; for `alone` by polling. Nothing is added.
- **Whether a thread that finds no place takes another chunk first:** the profile has no other work. It waits, and holds nothing meanwhile but what it has counted.

**Further ones**

- **What counts as a value of a record:** everything inside of it that is not a name: texts, numbers, words, lists and objects, also those that are left out because their name comes again. The record itself does not count. So a list of exactly 100,000 numbers is looked at whole.
- **What is seen of a value that is open where the limit is reached:** that it is there, its type, and that it is not empty.
- **`partly` and `whole` change only for a valid record.** A broken one gives no field, however long it is.
- **The profile is `awake` in the sense of the room only among long records:** from the first long one to the first that is not, or to the end of the sample. Measured: new memory for each record took 0.6 s of 6. Usual files never keep anything awake, and neither do the counting of members and the writing of conditions, which come after the sample.
- **A profile without passes has a room of its own** (`profile`, `profile_over`), so there is one way through the code and not two.
- **The text is read in pieces of 4 MiB**, after each of which the signal is asked. `read_into` of the passes reads 1 MiB at a time; `tests/profile_sample.rs`, which is not this package's, knows a record by one read of its whole length.
- **The check of a record is that of the filters** (`scan::validate_within`), not a walk of the profile's own.
- **Three walks do not become one.** A record without a repeated name could be counted in the walk that makes its fields. But near the limit of 10,000 fields a field that is made and dropped again would by then have been counted, and the budgets of values and numbers would differ. Two walks stay, and they do less: a name is compared with the next fields of its object before it is looked up, and where a field was last seen stands in a list and not in a map for each object.
- **A long text with a blank near its start is not decoded.** With escapes in it, the decoded text of a record of 60 MiB took 60 MiB more, outside of the room, only to see that it is no address and no date.
- **`members.rs` belongs to this package too.** The map names `sample` and `fields`, the table "Beside phases 3 and 4" the whole folder. A member that is one number of up to 64 MiB is read there, and that needs a place like any other long record.
- **`files/passes.rs` gets one method, `walk`.** The server's `Passes` are private there, and f2 of phase 3 owns the file. The coordinator agreed.
- **No new text for a user.**

## Tasks

### 1. The profile of usual files, as it is on `main`

- [ ] `usual_files_have_the_same_profile`: the fixtures of the generator and 2,000 generated records, as lines, as a list and as an object, equal to what `main` gives, byte for byte as JSON. The expected files are written by the code of `e178eff`
- [ ] Once, by hand: old and new code side by side over random records and over generated files

### 2. 100,000 values (`profile/fields.rs`, `profile.rs`)

- [ ] `values_behind_the_limit_are_not_counted`: a record of exactly 100,000 values; one more: `whole` and not `partly`; the other way round
- [ ] `a_record_behind_the_limit_is_still_checked`: a record that breaks after 200,000 values: `broken` is 1, and no field is made of it
- [ ] `the_last_of_equal_names_counts_within_the_limit`: a name twice, the second behind the limit: the first one counts
- [ ] added: `what_is_open_at_the_limit_is_there`, `a_name_at_the_limit_makes_no_field`, `values_that_are_left_out_count_too`, `a_profile_that_has_not_seen_all_values_is_not_whole`
- [ ] Commit `fix: look at 100,000 values of a record in a profile`

### 3. A place among the long records (`profile.rs`, `profile/members.rs`, `files/profiles.rs`)

- [ ] `the_profile_counts_among_the_long_ones`: a profile at a gate with a record of 20 MiB, a pass with 3 threads over records of 5 and 20 MiB: 4 in all, one above 16 MiB; opened, both end
- [ ] `a_profile_can_be_stopped_while_it_waits`: `cancel` while all places are taken: `Cancelled`, and no place is lost
- [ ] added: `a_place_is_given_back_before_the_next_record`, `a_record_that_ends_early_is_not_read_as_an_old_one`, `a_long_number_of_a_member_has_a_place`, `the_memory_of_a_profile_is_that_of_the_room`, `a_profile_does_not_keep_the_memory_of_others`
- [ ] added, in the server: `the_profile_shares_the_room_of_the_filters`
- [ ] Commit `perf: give a profile its place among the long records`

### 4. Fewer walks

- [ ] See whether the three walks over a record can be two, and keep it only if the profile stays the same and it is faster
- [ ] added: `a_name_with_an_escape_is_another_one`, `a_long_text_with_blanks_is_not_decoded`, `a_long_text_can_have_a_format`, `no_format_allows_a_blank`
- [ ] Commit `perf: take the profile of long records with less work and memory`

### 5. Measure

- [ ] `benches/profile.rs`: `events`, records of 1 MiB, of 15 MiB
- [ ] Shipped and normal program, old and new, in turns: a filter over lines of 15.5 MiB and of 15 to 60 MiB, about 1 GB each, with the profile beside it until both have ended: peak and time; the profile of fault 2
- [ ] The core with 3, 7 and 15 threads and the profile beside them
- [ ] `benches/pass.rs`: nothing slower by more than 3 in 100

## End

- [ ] The property tests of the pass and of the field indexes once with 100,000 cases
- [ ] Take each guard out once and see a test fail
- [ ] All checks, with contract and end to end in Chromium; push once; report
