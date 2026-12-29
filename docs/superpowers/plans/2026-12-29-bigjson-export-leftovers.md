# bigjson: an export clears the leftovers of its own target

Approved by the owner on 2026-12-26; in no other plan. The spec says it already (section 11, "Save as and export"): "Before it writes, an export removes temporary files that an earlier, ended export or save left beside its own target, as Save does."

Files: `crates/bigjson-core/src/save.rs`, `crates/bigjson-core/tests/export_leftovers.rs`, this list. `save/target.rs` and `export.rs` of the program need no change.

## Decisions

- **Where.** In `into_file`, which every export onto a path goes through: `target::clear` between `Target::look_at` and `Target::begin`, as in `save_as`. Before the new file is made, because a leftover can fill the disk.
- **A refused export clears nothing.** `look_at` returns first when the target exists and may not be replaced, is a folder, or is no regular file. It does not try whether the folder takes a new file. On Linux and macOS a folder that takes none lets none be deleted either, so nothing goes there.
- **A cancelled or failed export** clears nothing more. One that ends while it writes deletes its own file as before, and has cleared when it began. One that ends before that, while it waits for its turn or its index, has not looked at the target, and the next one clears.
- **Streams.** Standard output, a pipe and a preview are written through `To::Stream`, which does not come to `into_file`.
- **Downloads** are files for the core: a new random name in the private folder for downloads. No earlier writer had that name, so nothing there can match. What a crash leaves there goes as before, by its age. A switch for this in `To` would change a seam and nothing that anybody sees.
- **What cannot be deleted stays**, and `clear` gives no error that could stop an export.

## Tasks

- [ ] The tests in `export_leftovers.rs`, seen to fail.
- [ ] The call in `into_file`, and the comment of `export`.
- [ ] Each guard taken out by hand once.
- [ ] By hand with the release program: `SIGKILL` in the middle of an export; the time beside 100,000 other files, before and after.
- [ ] All checks on the tree merged with `main`, one push, the report.
