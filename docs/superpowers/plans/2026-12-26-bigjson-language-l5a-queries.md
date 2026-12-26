# Language package l5a: the query language in the demo

Plan: `2026-12-26-bigjson-language-packages.md`. Branch `claude/lang-l5a-demo-queries`, from
`095add3`. A move: no word changes.

Messages used: those of the area `queries`. No message is added. A text without a message
in `queries` stays where it is and is named in the report.

## Tasks

- [ ] 0. Proof script: run the demo's query language at `095add3` and record code, message and span.
- [ ] 1. `lexer.ts`: move, then tests.
- [ ] 2. `pattern.ts` (`TOO_LARGE` only): move, then tests.
- [ ] 3. `parser.ts`: move, then tests.
- [ ] 4. `table.ts`: move, then tests.
- [ ] 5. `analysis.ts`: move, then tests.
- [ ] 6. `run.ts`: move, then tests.
- [ ] 7. `cargo not-moved`, `moved.mjs`, merge `origin/main`, all checks, proof, push, report.

## Not moved (no message in `queries`)

- `analysis.ts`: the labels and details of the completions, `Start from the fields` (their
  messages come with l3c's `complete.rs`).
- `pattern.ts`: not valid, look-around, back-references, the flag (l3c's `cond/pattern.rs`).
- `run.ts`: `This value is too long`, `The value must be JSON: text needs double quotes`
  (l3c's `export.rs`).
