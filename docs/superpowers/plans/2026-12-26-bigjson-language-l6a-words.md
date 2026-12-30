# Language package l6a: new words, every text follows the dictionary

**Branch:** `claude/lang-l6a-words`, from `d1113f8`. The plan is
`2026-12-26-bigjson-language-packages.md`. The table of all changed messages, before and
after, is `2026-12-30-bigjson-l6a-words.md`.

**Files:** `crates/bigjson-text/texts/`, `words.toml` (one entry and its rule), `plain.txt`,
`old.txt`, the written files, the queries cases with their copy in the core, `design/`, and
the tests that hold words. No code of the core, the program or the page.

## Decisions left to the package

**The words of messages that neither the research nor the UI reference gives.** Each stands in
the table. What holds for many of them:

- **Collapse and expand** (the owner, 2026-12-30). The group of the buttons 1, 2, 3 and All is
  `Expand levels`. `collapsed` and `expanded` take the places of `folded` and `unfolded` in
  `plain.txt`; no other word was added.
- **A kind that was wrong is mended, and the words stay,** when the text stands behind a colon
  or a `·`, or inside a sentence: the parts of the status bar, `the rest of …`, the reasons
  that clap puts behind `error:`.
- **Pieces that other pieces end** (`sidebar.files_stay`, `stages.gone_then_file_stays`,
  `sessions.not_opened`) have the full stop in the text around them, so that the piece can also
  stand alone.
- **An example at the end of a sentence** (`terminal.nothing_piped`) stands behind a colon in
  one sentence: a full stop would become a part of the command.
- **`on the disk`** everywhere, as in the examples of the research.
- **`files.too_large`** says "This is too large", and not "This record": it is also said of a
  value that was typed.
- **`stdin`**, the name of piped data in the list of files, stays: the page compares the name
  (`sessionspanel.ts`), and the design spec gives it. It is a term of its own, and the rule
  `pipe` passes over the area `copies` (decided after the review).

## Tasks

- [x] 1. The dictionary turns round: collapse, expand
- [x] 2. Area by area: the words, the written files, the tests that hold them
- [x] 3. The queries cases and their copy
- [x] 4. The designed screens and parts
- [x] 5. The table of all changed messages
- [x] 6. `origin/main`, all checks, one push
