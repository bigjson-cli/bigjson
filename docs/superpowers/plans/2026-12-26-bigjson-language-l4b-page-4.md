# bigjson language, package l4b, fourth part: task list

**Package:** the rest of the second part of l4b, after pull request 182: `web/src/{lines,rowactions}.ts`,
with the three texts that `web/src/render.ts` passed through `data` and `told` for `lines.ts`.
Branch `claude/lang-l4b-page-4`.

**Goal:** every text of these files comes from the catalogue, with the same words. One sentence that
was untrue in two places is mended, in a commit of its own.

## Tasks

- [x] `lines.ts` with `render.ts` (area `records`): the move, tests unchanged, then the tests
- [x] `rowactions.ts` (area `records`): the move, tests unchanged, then the tests
- [x] `editing.valueGone`: the name field of a key, and `Rename key…` of a menu that is out of date
- [x] The whole page compared before and after; all checks; one push

## What was decided

- `Line.reason` is a `Text`. What the server sends as a reason passes `told` where `lines.ts` takes
  it. `Line.text` of a waiting line and of the last line of an outline is the message, and
  `render.ts` uses the same message.
- `editing.valueGone` stays where it is true. The name field says it when the record is here whole
  and the member is not in it, and `record_editor.name_lost` otherwise: of a record that is cut
  nobody can tell without a new request. `Rename key…` of an old menu says
  `record_editor.menu_outdated`: no text was typed, and the record need not have changed.
