# bigjson language, package l4a: task list

**Package:** "Packages l3a, l3b, l3c, l4a, l4b, l5a, l5b: Moving" of `2026-12-26-bigjson-language-packages.md`, the part of l4a. Branch `claude/lang-l4a-page`.

**Goal:** every text of the thirteen page files of l4a comes from the catalogue, with the same words. No user sees a difference.

Each file takes two commits: first the texts and the code, with the tests unchanged and passing
(`refactor: take the texts of <file> from the catalogue`), then the tests, which name the message
(`test: name the texts of <file> by their message`). The second commit is left out where no test
holds a word of the file.

## Tasks

- [x] `common.toml` with the words that mean the same everywhere
- [x] `boot.ts`, `conditions.ts`, `marks.ts`, `viewbar.ts`: what is no text is marked
- [x] `backend.ts`, `drop.ts` (area `dropping`)
- [x] `queryfield.ts`, `filterbar.ts`, `stagebar.ts` (area `filter_bar`)
- [x] `statusbar.ts` (area `status_bar`)
- [x] `storagepanel.ts` (area `storage`)
- [x] `suggestbar.ts` (area `suggestions`)
- [x] `topbar.ts` (area `top_bar`)
- [x] A proof that no word changed, kept outside the repository
- [x] Merge `origin/main`, `cargo texts`, `cargo not-moved`, `moved.mjs`, all checks, one push

After the review: the two counts of the status bar and the count of files on the empty screen are
messages too. The generator writes a message that is one counted place alone without `format!`.
