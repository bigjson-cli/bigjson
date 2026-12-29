# bigjson: an export clears the leftovers of its own target

Approved by the owner on 2026-12-26; in no other plan. The spec says it already (section 11, "Save as and export"): "Before it writes, an export removes temporary files that an earlier, ended export or save left beside its own target, as Save does."

Files: `crates/bigjson-core/src/save.rs`, since the review also `save/target.rs` and `source.rs` there, `crates/bigjson-core/tests/export_leftovers.rs`, this list. `export.rs` of the program needs no change.

## Decisions

- **Where.** In `into_file`, which every export onto a path goes through: `target::clear` between `Target::look_at` and `Target::begin`, as in `save_as`. Before the new file is made, because a leftover can fill the disk.
- **A refused export clears nothing.** `look_at` returns first when the target exists and may not be replaced, is a folder, or is no regular file. It does not try whether the folder takes a new file. On Linux and macOS a folder that takes none lets none be deleted either, so nothing goes there.
- **A cancelled or failed export** clears nothing more. One that ends while it writes deletes its own file as before, and has cleared when it began. One that ends before that, while it waits for its turn or its index, has not looked at the target, and the next one clears.
- **Streams.** Standard output, a pipe and a preview are written through `To::Stream`, which does not come to `into_file`.
- **Downloads** are files for the core: a new random name in the private folder for downloads. No earlier writer had that name, so nothing there can match. What a crash leaves there goes as before, by its age. A switch for this in `To` would change a seam and nothing that anybody sees.
- **What cannot be deleted stays**, and `clear` gives no error that could stop an export.
- **A leftover that somebody reads stays** (after the review). To open `.a.jsonl.bigjson-….tmp` and write it onto `a.jsonl` is how somebody rescues what a crash has left. On Linux and macOS `SourceFile::open` takes a shared lock of a file with such a name, so `clear`, also that of Save and Save as, does not get its own. On Windows `clear` leaves every file that is open, and a lock would stop its writer.

## Tasks

- [x] The tests in `export_leftovers.rs`, seen to fail.
- [x] The call in `into_file`, and the comment of `export`.
- [x] Each guard taken out by hand once.
- [x] By hand with the release program: `SIGKILL` in the middle of an export; the time beside 100,000 other files, before and after.
- [x] All checks on the tree merged with `main`, one push, the report.
- [x] After the review: a leftover that is read stays, with its tests; the checks and a push again.
