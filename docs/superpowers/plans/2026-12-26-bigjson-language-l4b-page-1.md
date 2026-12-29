# bigjson language, package l4b, first part: task list

**Package:** "Packages l3a, l3b, l3c, l4a, l4b, l5a, l5b: Moving" of `2026-12-26-bigjson-language-packages.md`, the part of l4b for `web/src/{client,files,format,paths,session,stages,bulk,openfiles}.ts`. Branch `claude/lang-l4b-page-1`.

**Goal:** every text of these files comes from the catalogue, with the same words. No user sees a difference.

Each file takes two commits: first the texts and the code, with the tests unchanged and passing
(`refactor: take the texts of <file> from the catalogue`), then the tests, which name the message
(`test: name the texts of <file> by their message`).

## Tasks

- [ ] `client.ts`: the `message` of `RequestError` is a `Text`, and the sentence of an event goes through `told` there alone; in files of others only what the compiler asks for
- [ ] `files.ts` (area `records`), `paths.ts` (no text)
- [ ] `session.ts` (areas `records`, `filter_bar`, `status_bar`)
- [ ] `stages.ts` (area `stages`)
- [ ] `bulk.ts` (area `export_dialog`, new)
- [ ] `openfiles.ts` (area `sidebar`, new, one block at the end of the file)
- [ ] `format.ts` stays as it is
- [ ] A proof that no word changed, kept outside the repository
- [ ] Merge `origin/main`, `cargo texts`, `cargo not-moved`, `moved.mjs`, all checks, one push

No decision is left to this package by the plan but the names of the messages.
