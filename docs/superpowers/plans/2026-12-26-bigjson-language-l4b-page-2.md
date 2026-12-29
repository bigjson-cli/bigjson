# bigjson language, package l4b, second part: task list

**Package:** "Packages l3a, l3b, l3c, l4a, l4b, l5a, l5b: Moving" of `2026-12-26-bigjson-language-packages.md`, the part of l4b for `web/index.html` and `web/src/{completion,dataview,dom,help,layers,layout,panels,render,scrollbar,scroller,stagespanel,lines,rowactions}.ts`. Branch `claude/lang-l4b-page-2`.

**Goal:** every text of these files comes from the catalogue, with the same words. No user sees a difference.

Each file takes two commits: first the texts and the code, with the tests unchanged and passing
(`refactor: take the texts of <file> from the catalogue`), then the tests, which name the message
(`test: name the texts of <file> by their message`). A file without a test that has its words takes one.

## Tasks

- [x] `layout.ts` (area `layout`, new), with `index.html`: the title is the name `bigjson`, no message
- [x] `completion.ts` (area `layout`)
- [x] `dataview.ts`, `scroller.ts`, `scrollbar.ts` (area `records`)
- [x] `render.ts` (area `records`)
- [x] `help.ts`, `layers.ts`, `dom.ts`, `panels.ts` (area `help_dialog`)
- [x] `stagespanel.ts` (area `stages`)
- [ ] `lines.ts`, `rowactions.ts`: only after the coordinator has written that pull request 182 is merged
- [x] A proof that no word changed, kept outside the repository
- [x] Merge `origin/main`, `cargo texts`, `cargo not-moved`, `moved.mjs`, all checks, one push

## Decisions left to the package

- The name of the product (`bigjson`, also as the wordmark) is no message.
- Names of keys are data, with a note; `keyLabel` of `dom.ts` stays. `Shift click`, `Alt click`
  and `⌥ click` name a click, as `help_dialog.double_click` does, and are messages.
- A button that opens a dialog has a message of its own beside the title of that dialog.
- Where a sentence stands around an element (`Back to …`, `Delete …?`, `or run: …`), the piece is
  a message as it is, listed for l6a. `labelOf` gives a plain string, so the words "the rest of …"
  pass through `data(shownLabel(…))`, as in `bulk.ts` and `stagebar.ts`: also for l6a.

`scroller.ts` and `scrollbar.ts` went in the commits of `dataview.ts`, and `layers.ts`, `dom.ts`
and `panels.ts` in those of `help.ts`. `layout.ts` keeps one line in `not-moved.txt`: its
`innerHTML` is itself an old door, and the plan keeps it. That is for l7.

Joined pieces that stay joined, for l6a: `records.back_to` and the name of a stage,
`stages.delete_before` with the name and `?`, `layout.or_run` with the command,
`stages.gone_then_file_stays`, and `filter_bar.rest_of` or the words of `labelOf`, which pass
through `data` in `stagespanel.ts`, `bulk.ts` and `stagebar.ts`.

For l6a, pieces of a sentence and no whole texts: `stages.count_not_known` (behind a comma, so of
the kind `part`), `stages.delete_before`, `stages.below_one` and `stages.below_many`. `Rename…`
and `Open files` stand in several messages and change together.

For l7: at `panels.ts:42` `told(message)` carries sentences of the page itself too, because
`session.notice` is typed `string`.
