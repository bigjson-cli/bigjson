# write-files

A plan holds whole files in code blocks. This tool writes them exactly as the
plan has them, so nobody has to retype them. It needs Node 22 or later.

```sh
node docs/superpowers/plans/tools/write-files.mjs <plan.md> [--task <n>] [--step <m>] [--out <dir>] [--list]
```

Without `--task` it writes every file of the plan. A later block for the same
path wins. `--out` is the folder to write to (default: the current one).
`--list` writes nothing and shows which step writes which file.

Write the files of one step:

```sh
node docs/superpowers/plans/tools/write-files.mjs docs/superpowers/plans/<plan>.md --task 3 --step 1
```

Write the files of one task:

```sh
node docs/superpowers/plans/tools/write-files.mjs docs/superpowers/plans/<plan>.md --task 3
```

It refuses, with exit code 2, and writes nothing:

- a `File` line of another form, or without a code block right after it
- a code block that is not closed
- a path that is absolute, leaves the output folder, or names no file
- a file and a folder of the same name
- `--step` without `--task`, or an unknown option
- a task or step that the plan does not have, or has twice
- a selection that writes no file

Run the tests: `node --test "docs/superpowers/plans/tools/*.test.mjs"`
