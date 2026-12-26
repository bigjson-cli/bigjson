# bigjson phase 5, package a: task list

**Package:** "Package a: The shipped program" of the plan of phase 5 (hardening). Branch `claude/p5-a-allocator`.

**Goal:** the static Linux program is as fast as the normal one, but for long lines, which package c1 mends.

Files: `Cargo.toml`, `Cargo.lock`, `crates/bigjson/Cargo.toml`, `crates/bigjson/src/main.rs`, `crates/bigjson/src/server/program.rs`, new `crates/bigjson/tests/allocator.rs`.

## Decisions

**Left to the package**

- **If a row misses its goal, whether an option of `mimalloc` mends it.** The options are tried from outside first, with the `MIMALLOC_*` variables of the environment, in turns with the program as it is. One is built in only if it brings a missed row to its goal and makes no other row miss its own. Otherwise the defaults stay and the row is reported.
- **What came of it: two settings, and one exception to that rule.** With the defaults, 200 open files hold 450 to 490 MB of their own against 85 to 93 in the normal build. Without huge pages (`no_thp`) and with freed memory given back at once (`purge_delay` 0) they hold 102 to 110, and an export and the filters no more than the normal build. Each setting alone leaves 180 MB or more. The price: opening a file of 1 GB and its profile takes 0.25 s in place of 0.22, against 0.20 in the normal build, so that row now misses its goal by some hundredths of a second, once for each file. No other option that was tried kept both. Memory weighs more here, since the spec promises a ceiling for it.
- **A browser that bigjson starts keeps its huge pages** (the owner's decision after the review). `no_thp` switches them off for the process, and a started program inherits that. So they are on while the browser is started, with a safe function of `rustix`, in the static builds only. The program tries several openers one after the other, so they stay on until it has settled on one. On Linux bigjson starts no other program. A process that was itself started without huge pages gives them to the browser all the same: the allocator does not tell the two apart.
- **No option mends the speed of an export.** Its threads spend their time in the `memcpy` of musl, called by `table/json.rs`, and not in the allocator.

**Further ones**

- **Of the features of the crate only `no_thp` is on.** `secure` and `debug` cost time and are off by default; `override` would also take the place of `malloc` for C code, of which the program has none that matters.
- **The test asks the built program**, not the test program, because `cargo test` links the tests with the allocator of musl. It is compiled for musl only; elsewhere the file is empty.
- **The test looks at the plain call too:** without the variable, `--version` writes nothing to the error output. So the allocator does not speak to a user who has not asked.

## Task 1: the allocator

| Test (`tests/allocator.rs`, only for musl) | Input | Result |
|---|---|---|
| `the_static_program_has_an_allocator_of_its_own` | `MIMALLOC_SHOW_STATS=1 bigjson --version` | the line `allocated` has more than 0. Changed after the review: a line that starts with `mimalloc:` is also there when the library is only linked |
| `the_allocator_is_silent_unless_asked` (added) | `bigjson --version` without any `MIMALLOC_*` variable | the error output is empty |
| `the_allocator_asks_for_no_huge_pages` (added) | `MIMALLOC_VERBOSE=1 bigjson --version` | the option `allow_thp` is 0 |
| `a_browser_may_have_the_huge_pages_that_the_program_does_without` (added) | a script in place of `xdg-open`, started by the static program | it has `THP_enabled` 1, and then the program 0; skipped where the system has no such line |
| `freed_memory_goes_back_at_once` (added) | `MIMALLOC_PURGE_DELAY=-1 MIMALLOC_SHOW_STATS=1 bigjson --version`: the environment says "never" | the count of `purges` is not 0 |

- [ ] Write the tests and see the first one fail with the allocator of musl.
- [ ] Add the crate for musl only. See that `Cargo.lock` gains only what belongs to it, and that the normal build does not have it in its tree.
- [ ] Commits: `perf: give the static program an allocator that threads can share`, `test: see that the static program has its allocator`, `perf: keep the memory of the static program low`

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
