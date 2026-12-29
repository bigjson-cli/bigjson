# bigjson language, package l4b, second part: task list

**Package:** "Packages l3a, l3b, l3c, l4a, l4b, l5a, l5b: Moving" of `2026-12-26-bigjson-language-packages.md`, the part of l4b for `web/index.html` and `web/src/{completion,dataview,dom,help,layers,layout,panels,render,scrollbar,scroller,stagespanel,lines,rowactions}.ts`. Branch `claude/lang-l4b-page-2`.

**Goal:** every text of these files comes from the catalogue, with the same words. No user sees a difference.

Each file takes two commits: first the texts and the code, with the tests unchanged and passing
(`refactor: take the texts of <file> from the catalogue`), then the tests, which name the message
(`test: name the texts of <file> by their message`). A file without a test that has its words takes one.

## Tasks

- [ ] `layout.ts` (area `layout`, new), with `index.html`: the title is the name `bigjson`, no message
- [ ] `completion.ts` (area `layout`)
- [ ] `dataview.ts`, `scroller.ts`, `scrollbar.ts` (area `records`)
- [ ] `render.ts` (area `records`)
- [ ] `help.ts`, `layers.ts`, `dom.ts`, `panels.ts` (area `help_dialog`)
- [ ] `stagespanel.ts` (area `stages`)
- [ ] `lines.ts`, `rowactions.ts`: only after the coordinator has written that pull request 182 is merged
- [ ] A proof that no word changed, kept outside the repository
- [ ] Merge `origin/main`, `cargo texts`, `cargo not-moved`, `moved.mjs`, all checks, one push

## Decisions left to the package

- The name of the product (`bigjson`, also as the wordmark) is no message.
- Names of keys are data, with a note; `keyLabel` of `dom.ts` stays. `Shift click`, `Alt click`
  and `⌥ click` name a click, as `help_dialog.double_click` does, and are messages.
- A button that opens a dialog has a message of its own beside the title of that dialog.
- Where a sentence stands around an element (`Back to …`, `Delete …?`, `or run: …`), the piece is
  a message as it is, listed for l6a. `labelOf` gives a plain string, so the words "the rest of …"
  pass through `data(shownLabel(…))`, as in `bulk.ts` and `stagebar.ts`: also for l6a.
