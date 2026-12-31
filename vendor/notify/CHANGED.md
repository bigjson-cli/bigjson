# What is changed here

This is `notify` 9.0.1 from crates.io (CC0-1.0), without its tests, its lock file, its readme and
its list of changes. One place differs, in `src/fsevent.rs`, `FsEventWatcher::run`: when
`FSEventStreamCreate` gives NULL, the context of the stream is not freed.

`notify` frees it there, because no stream was made. But when no file handle is free, macOS has
called `release` for it already, and the program crashes in the thread `watcher`.

When a later `notify` has this right, delete this folder, `[patch.crates-io]` and `exclude` in
`Cargo.toml`.
