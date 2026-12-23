# Lock files of the phase 0 plan

The code in the plan for phase 0 was compiled and tested on 2026-12-23 with
exactly the versions that these two files name:

| File | For | Copied by |
|---|---|---|
| `Cargo.lock` | the Rust workspace, 192 packages | part 1, Task 1 |
| `package-lock.json` | `web/`, the UI tools | part 4, Task 1 |

The parts copy them before the first build, so that a later run of the plan
uses the same versions and gives the same results. After phase 0 the lock files
in the repository root and in `web/` are the ones that count. These copies are
then only a record, and nothing reads them.
