# Package 1h: npm packages and release workflow — task list

Nothing is published. `npm pack` is the limit; the public npm registry is never asked for the package names.

## Task 1: assembling

Files: `xtask/tests/npm.rs`, `xtask/src/npm.rs`, `xtask/src/npm/`, `xtask/Cargo.toml`, `npm/names.json`, `npm/launcher/`.

| Test | Input | Result |
|---|---|---|
| `six_packages_are_written` | five small text files as binaries | six folders; each `package.json` has the workspace version, licence `MIT`, the repository |
| `a_platform_package_holds_only_its_binary` | the same | `package.json`, `LICENSE`, binary; `os` and `cpu` of npm; bits 755 on Unix |
| `the_main_package_names_the_others` | the same | five `optionalDependencies` with the same version; `bin` `{"bigjson": "bin/bigjson.js"}`; `engines.node` `>=18`; no `scripts` |
| `the_names_come_from_one_file` | a names file with `@example/bigjson` and `@example` | the names follow; the command is still `bigjson` |
| `a_missing_binary_is_named` | four binaries | exit code 1, the platform in the message, nothing left in `<out>` |
| `one_platform_is_enough_to_try` | `--only linux-x64` | two folders; the main package names all five |
| `all_versions_are_the_same` | root `Cargo.toml`, `web/package.json`, `web/package-lock.json` | equal |
| `a_folder_of_something_else_is_not_replaced` | `<out>/bigjson/` holding a foreign file | exit code 1, the file is still there |
| `wrong_options_end_with_2` | an unknown platform for `--only` | exit code 2 |

## Task 2: the launcher

Files: `npm/launcher/bin/bigjson.js`, `npm/test/launcher.test.mjs`.

| Test | Input | Result |
|---|---|---|
| `passes arguments and output on` | `a "b c" --x` | the program gets the three arguments; its output is that of the launcher |
| `returns the exit code` | a program that ends with 3 | 3 |
| `passes signals on` (Unix) | an interrupt signal to the launcher | the program gets it; the launcher ends as the program does |
| `one Ctrl+C is one interrupt, also with everything redirected` (Linux) | Ctrl+C at a terminal, all three streams redirected | the program gets one interrupt |
| `ends by the signal that ended the program` (Unix) | a program that a signal ends | the launcher ends by the same signal |
| `names the platforms when none fits` | no platform package | exit code 1; the five platforms and the issues address |

## Task 3: the smoke test

Files: `npm/smoke.mjs`, `npm/registry.mjs`, `npm/test/registry.test.mjs`, `npm/test/smoke.test.mjs`.

| Test | Input | Result |
|---|---|---|
| `answers for its packages only` | one packed package | its document and tarball; 404 for every other name |
| `smoke runs both levels` (Unix) | packed packages with a script as binary | exit code 0 for `version` and `start` |
| `smoke fails on a wrong version` (Unix) | a script that prints another version | exit code 1 |
| `smoke fails on a package above 10 MB` (Unix) | a binary of random bytes above 10 MB | exit code 1 |

## Task 4: the workflow

File: `.github/workflows/release.yml` with the jobs `ui`, `build` (five), `assemble`, `smoke` (five), `publish`. No test can run it here: it is checked as YAML, and its shell steps are run by hand where the system allows. It is not started.

## Task 5: documents and checks

`README.md` (the row `npm/`), the steps under "Done when", all checks.

## Decisions left to the package

- **Main folder:** always `<out>/bigjson/`, also when the package name has a scope.
- **How the launcher waits:** it starts the program without blocking, with the same input and output, and listens for signals. When the program ends, the launcher takes over its exit code, or ends itself with the same signal.
- **Interrupt at a terminal:** Ctrl+C reaches the launcher and the program at once. When the launcher has a terminal (`/dev/tty` opens), and on Windows, the launcher does not send it again, because a second interrupt means "quit with unsaved changes" (spec, section 13).
- **`musl-tools`:** tried without. The result is in the pull request; it can only be confirmed by a run of the workflow.
