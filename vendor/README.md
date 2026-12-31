# Code of others with a change of ours

## `notify` 9.0.1

From crates.io (CC0-1.0), without its tests, its lock file, its readme and its list of changes.
`Cargo.toml` names none of its test files. One place of the code differs, in `src/fsevent.rs`,
`FsEventWatcher::run`: when `FSEventStreamCreate` gives NULL, the context of the stream is not
freed.

`notify` frees it there, because no stream was made. But when no file handle is free, macOS has
called `release` for it already, and to free it again crashes the program. Where macOS has not
called it, a few bytes are lost.

`crates/bigjson/tests/mac_watch.rs` runs into this case on purpose, on macOS only.

When a later `notify` has this right, delete this folder, and in the `Cargo.toml` of the
repository `[patch.crates-io]` and `exclude`.
