# Phase 3, package j-save: task list

**Package:** the part "saving, leaving and exports in the real page" of "Package j: Joining" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-j-save`. Beside it run `j-same` (contract tests) and `j-edit` (editing).

**Goal:** what a person has changed gets into the file, whole, or the person is told why not.

## Decisions left to the package

- **Which tests of other packages are not repeated in the real page:** each step at which a save can fail, the places after a save against a model, many kills at random moments, what the server does with a switch, a close and an end during a save. `saving.rs`, `save_as.rs`, `save_seams.rs`, `switching.rs`, `quitting.rs` and `replace_kill.rs` hold them. The page gets one walk through each way.
- **How a test holds a save:** another process has a lease on the file, so the save waits when it opens the file for writing. That decides by state and not by time. Only Linux has leases, so these tests are left out elsewhere.
- **A dialog whose records are gone after a save closes,** as packages e and k have built it. New: it says why. An export that runs is no such dialog: it goes on.
- **The banner about late lines stays when its file is closed,** until somebody closes it: it is often told in the moment in which the file goes.

## Tasks

- [x] 1. `web/e2e/saving.spec.ts`: the table of the plan
- [x] 2. In the same file, what runs beside a save: a switch with yes and with no, a close, a reload of the page with yes and with no, a closed tab, `Stop`, the dialogs of a bulk change and of an export, an export with pending changes
- [x] 3. What the packages left
- [x] 4. Large files
- [x] 5. README
- [x] 6. Each new guard taken out once; `origin/main` merged; all checks; one push; the report

## Faults between two packages, mended

| Fault | Where |
|---|---|
| A save of any tab stopped the exports that ran in the page, and the file had only a part of the records. The server lets them go on (decision 26) | `web/src/bulk.ts` |
| The dialogs of an export and of a bulk change went away without a word when another tab saved | `web/src/bulk.ts`, `web/src/bulkedit.ts` |
| The banner about late lines named the new file after Save as, and went away with a closed file | `web/src/session.ts`, `web/src/banner.ts` |
| An export could take a file of bigjson's own as its target, such as the secret in the data folder | `session/export.rs` |
| After a save that changed no record id, the session kept only about where the page was | `web/src/session.ts` |

## Points that needed no code

- **Save as** answers `outside_root`, `cannot_replace`, `exists`, `locked` and `no_space` with the sentences of the catalogue, and what was typed stays: `each refusal leads to Save as`.
- **A full session:** a file that has no place in it was refused, and that was told, when it was opened. Save as changes nothing about it. A file that has a place keeps it.
- **Save with nothing pending:** the page sends no request.
- **A growing file whose last record has no line end** is refused as `changed` when that record has a change (spec, section 6). It is in the README.
- **After a reconnect** a tab counts as asked nothing, so it is asked once more. Nothing is lost by it.
- **"Switch, and lose both?"** for an export: it is stopped and leaves no file, so it is lost.
- **The filter of the bar inside a stage** is not kept in a session, with or without a save (phase 2z).

## Measured

`cargo xtask gen --dataset events --size 10GB`: 29,533,087 records, 14,823 of them broken. The release program and the page in Chromium on 4 processors and 16 GB.

| | Time | Most memory so far |
|---|---|---|
| The index of the lines | 0.8 s | 25 MiB |
| One change | 0.1 s | 25 MiB |
| Save with it | 13.5 s | 36 MiB |
| A filter that every record matches | 12.6 s | 36 MiB |
| A bulk change in all of them | 0.2 s | 39 MiB |
| The count after it | 77.9 s | 44 MiB |
| Save with it | 15.5 s | 113 MiB |

While the last one ran, the page went to another place in 0.5 s. Python read the last file: 29,533,087 lines, 14,823 of them broken, and all others have the new value. The files are deleted.
