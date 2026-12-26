# bigjson phase 5, package a: task list

**Package:** "Package a: The shipped program" of the plan of phase 5 (hardening). Branch `claude/p5-a-allocator`.

**Goal:** the static Linux program is as fast as the normal one, but for long lines, which package c1 mends.

Files: `Cargo.toml`, `Cargo.lock`, `crates/bigjson/Cargo.toml`, `crates/bigjson/src/main.rs`, new `crates/bigjson/tests/allocator.rs`.

## Decisions

**Left to the package**

- **If a row misses its goal, whether an option of `mimalloc` mends it.** The options are tried from outside first, with the `MIMALLOC_*` variables of the environment, in turns with the program as it is. One is built in only if it brings a missed row to its goal and makes no other row miss its own. Otherwise the defaults stay and the row is reported.

**Further ones**

- **The default features of the crate stay as they are.** `secure` and `debug` cost time and are off by default; `override` would also take the place of `malloc` for C code, of which the program has none that matters.
- **The test asks the built program**, not the test program, because `cargo test` links the tests with the allocator of musl. It is compiled for musl only; elsewhere the file is empty.
- **The test looks at the plain call too:** without the variable, `--version` writes nothing to the error output. So the allocator does not speak to a user who has not asked.

## Task 1: the allocator

| Test (`tests/allocator.rs`, only for musl) | Input | Result |
|---|---|---|
| `the_static_program_has_an_allocator_of_its_own` | `MIMALLOC_VERBOSE=1 bigjson --version` | the error output has a line that starts with `mimalloc:` |
| `the_allocator_is_silent_unless_asked` (added) | `bigjson --version` without any `MIMALLOC_*` variable | the error output is empty |

- [ ] Write the tests and see the first one fail with the allocator of musl.
- [ ] Add the crate for musl only. See that `Cargo.lock` gains only what belongs to it, and that the normal build does not have it in its tree.
- [ ] Commits: `perf: give the static program an allocator that threads can share`, `test: see that the static program has its allocator`

## Task 2: measure

Shipped program against normal build, in turns, three runs each, one heavy job at a time, with a client outside of the repository that speaks the protocol. The static program without `mimalloc` is measured beside them, to see what the change gives.

- [ ] The three filters of fault 1 on 3 GB of `events`, 3 threads.
- [ ] An export with `$.map(r => ({...r, x: 1}))`.
- [ ] `profile.get`, on usual records and on long ones.
- [ ] A filter over lines of 15 to 60 MiB.
- [ ] Memory with 1, 10 and 200 open files.
- [ ] Goal: no row more than 15 in 100 slower than the normal build, no more than 40 MB above it. The long lines miss it until c1 is merged.

## Task 3: the package

- [ ] `cargo xtask npm --only linux-x64` and `npm/smoke.mjs`, levels `version` and `start`.
- [ ] The program is static, by the check with `readelf` of `release.yml`.
- [ ] Its compressed size is under 10 MB.

## End

- [ ] All checks of "Global Constraints", the tests for `x86_64-unknown-linux-musl` in release, the contract and the end-to-end tests in Chromium.
- [ ] Push once, report.
