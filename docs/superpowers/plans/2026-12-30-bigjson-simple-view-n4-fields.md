# bigjson simple view, package n4: task list

**Package:** "Package n4: The fields of several files" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/n4-fields`.

- [x] 1. The core: `profile_of_lists`, a sample with a number of records, `tests/usage_profile_lists.rs`
- [x] 2. The program: common profiles in `files/profiles.rs`, with tests
- [x] 3. `profile.get` and `analyze` with `more`, when the messages are there
- [x] 4. The page and the demo: `commonfields.ts`, the session, `Suggested`, the field boxes, Code, the sidebar, `contract/common.test.ts`
- [x] 5. `claude/simple` merged, all checks

## Decisions

- **One way for one list and for many.** `profile_of_lists` goes through the code of `profile_over_within`, so one list gives the profile of today, and long records and pending changes count as there.
- **The seam gets two things more:** each list comes with its changes (`Laid`), and an error says at which list it came. Without the first, pending changes could not be seen; without the second, the program could not leave out a file that cannot be read.
- **When all lists together have no more records than a sample, all are read**, whatever their bytes are. The shares are then those of the records. Otherwise each list has its share by its bytes, and at least 20.
- **Fewer records of a list are fewer places, and fewer records at each**, in the relation of today: 200 places with 100 each. 20 records come from 7 places. Where the places give fewer than 20, because records are of very different sizes, the first ones that were not taken fill up.
- **A common profile is kept by the ids of its files in their order**, the last 8 of them for all tabs. It is taken when somebody asks, and stops when nobody waits any more.
- **It gets old as the profile of each of its files does:** after a bulk change, after growth, and when it was provisional and all indexes are there. The page hears of that through `profile.ready` of the file, as today; there is no new event. When an answer is old in the moment in which it is sent, the tab hears `profile.ready` behind it.
- **A file that is closed or cannot be read is left out.** Only when none is left, the request fails.
- **`analyze` takes the common profile that is there**, also an old one. Without one it offers the fields of `file`.

## Decisions about the page

- **The page asks once for a choice of files that has rested for 200 ms**, and the request before is stopped. News of one of the files ask again, and do not put each other off.
- **After another choice the fields of the one before stay**, with their number in the heading, until the new ones are there. Only the first choice says `Reading a sample…`.
- **`analyze` names the files in the order of the list**, also when another one than the first is on the screen: the common profile is kept by its files in their order.
- **A list inside of a file has its own fields.**
- **An index on a field is one of one file**, so the card of a field says nothing of it with several files in view.
- **The demo offers the fields as they are now** once a page has asked for the profile of the same files, as it does for one file. The program offers those of the last profile.
