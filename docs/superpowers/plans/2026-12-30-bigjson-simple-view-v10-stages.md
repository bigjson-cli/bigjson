# Package v10: the stages go

The bar and the panel of the stages leave the page. Nothing that a session holds is lost.

## Tasks

- [x] The way to the stage that a session has shown, with the filter in the bar, becomes one filter: `Session.#join`
- [x] The note, once; a way that does not fit; a wrong filter in the bar; a stage that is gone
- [x] Every stage in `Recent`, under `Stages of before`: `filterstages.ts`
- [x] The bar, the panel, their keys, words, styles and tests go; no text of the page names a stage
- [x] A state that the release 0.2.0 has written, in `e2e/before.spec.ts`

## Decided

- **The stage waits in the place** (`TabPlace.joins`) until the first view is open. So a fault, a lost connection or a list that nobody looks at loses nothing, and the session names the stage until then.
- **When only the filter in the bar is wrong,** it becomes the draft, and the way alone is applied.
- **A stage that is gone** gives a list without a filter. The page says `The stages of this list are gone: the file has changed`: the one sentence besides the two notes that the page itself still says of stages.
- **The page asks `stages.get` for the way.** A message has not always room for the filters, so what the session told is only used to see whether the stage is there.
- **The page names no tree in `session.save`.** The program keeps them, with where each stage was left. The demo server does so now, too.
- **With more than 20 lists** those with a tree do not come first any more: the session keeps the place of a list that is not named when it has a tree.

## Left out

- Package v11 is not built: `stages.change` and `stages.updated` stay in the program.
- The group in `Recent` has no designed screen of its own: the demo has no session with stages.
