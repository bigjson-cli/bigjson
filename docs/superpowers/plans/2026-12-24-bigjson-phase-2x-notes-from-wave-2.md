# bigjson phase 2x: what wave 2 leaves for the later packages

Collected by the coordinator from the reports and the Opus reviews of the packages a, b, c and w (pull requests 57 to 60). It adds to the plan `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md` and changes none of its seams, but for the one amendment below. Each package reads the parts that carry its letter. "Ran" findings behind these notes are in the task lists of the four packages, under "After the review".

## One amendment of a seam, done by package e2

`session.save` does not say which session it means, so a tab that has not yet heard of a switch by another tab can write its view into the new session (seen with the demo server: the new session's stored view became empty). Package e2, which runs alone in its wave, also does this:

- `SessionSave` gets an optional field `session`, the id of the session that the tab means; it is left out when the tab knows none. Rust protocol, `cargo protocol-types`, a protocol test in both directions, `tests/typescript/usage.ts`.
- The page sends it (`web/src/session.ts`, with a test in `web/test/saved-session.test.ts`), and the demo server honours it.
- The server ignores a `session.save` whose `session` is not the open one, and answers it as before.

Also binding from now on:

- `session.updated` ALWAYS follows the answer of `session.open`, `session.create` and `session.mend`, for `mend` also when `missing` did not change. Opening the session that is open already sends no event.
- On `session.create` too, `files.updated` comes BEFORE `session.updated`, always, also when the list has not changed.
- The order of `refused` for a field index is `inside`, then `small`, then `session`.

## d (field indexes on the disk)
From a: crate-private accessors `Records::{starts, sizes, valid, broken}`. `read()` of Column/Records/Summary checks the form only: check the seal/checksum BEFORE a condition runs on a column. Summary and column must be from the same chunk; a summary does not know its number of records.
From b: all three sets of `Answered` need exactly `records.div_ceil(64)` words, also when empty; `Answered::default()` with records is refused. A wrong record count without open records is NOT noticed (161 for 160 went through). `starts`: one per record or empty; must be exact or marks are wrong without an error. Leave records too large to test open. `is_open_ended` must be right or the chunk is not tested again after growth. After growth `believes` is false for the new part until the grown state is saved (up to a minute, or file close). Never call `stamp`, `set_identity` or `clear` inside `while_current` (deadlock). On a cleared folder `stamp` gives a worthless number and `set_identity` gives Ok without writing; only `None` from `while_current` tells. `clear` deletes in `<16 hex>/` only files named `records.*` or `<8 hex>.*`. Helpers `saved::{random, make_folder, write_new, not_written}`, `IndexFolder::make` (pub(crate)).

## e1 (sessions from the command line)
From c: call `Locked::refused()` after `change` and after `write`, else the user is not told (Drop only logs). `Locked::has_lock()` for the word in the terminal. Remove `#![allow(dead_code)]` from `saved_sessions.rs`. Clean control characters of `info.first` before printing to a terminal. `is_full` accepts `C:\x` on Linux where the PathBuf is relative: never open such a path. A test project must not be a folder that contains the `Folders::under` data folder, or its files are held. Several sessions with one name: `find` only logs; e1 can see it in `list`. Once the user opened a stranger's session it is sealed as their own; a `./a.jsonl` that LATER becomes a link outside is no longer held: consider checking links inside a project at every open. New private limit: a state above 500,000 values is damaged.
From b: on `Changed`, always `clear` and use the folder it returns. After opening, compare the identity of the opened file with `folder.identity()`; do not rely on an earlier `Same`. One `IndexFolder` per file, cloned. `Containers` never writes the identity: for a document call `set_identity` on the empty folder. When a file grew: `grow` first, then `keep_in` with the new identity (wrong order: nothing saved). Call `Lines::keep_in` before closing a file that grew (nothing saves on drop); skip for files that did not change. `keep_in` reports no error: ask `record_index`. Check that the session folder itself is not a link. Folder and `indexes` around it are made when missing, none further out.
From w review: `session.save` never names files in `missing`: the server must keep their places itself. Cap 20 places and clamp `fraction`. `view` in `hello` and `session.updated`: the newest saved view, from memory not disk. `session.mend`: one unknown path refuses all with `not_found`; `no_session` without a session; the event always follows. Provide a source in the protocol for "This file changed since the session was used" (UI reference 15) or report that it needs a seam.
Other: two test files fail clippy on other systems: `crates/bigjson/tests/sources.rs:127,150` (unneeded `mut` on Windows), `tests/pipe.rs:11,14` (unused imports on macOS); e1 owns both: mend.

## e2 (switching, storage)
`session.updated` MUST follow the answer of `session.create`, `session.open`, `session.mend`; "the same session again" sends no event. `create` with `current` sends `files.updated` too; an export does not make it busy. Ignore a `session.save` whose `session` is not the open one. Order of the list: a duplicate counts as used now.

## f (sessions page, Sonnet)
Rejections can carry the code `disconnected`. `saved.missing` is only as fresh as the last `session.updated`. No protocol field yet says a file changed since the session was used. `Opening NAME…` has no state in `Session`: f knows the name and the running promise. At 380 px the shown `#session-button` overlaps `Open…` until f's narrow rules exist. The demo never produces: `folder`, other reasons for `missing`, `input` of a pipe: f must push these in tests.
E2E needs `BIGJSON_CHROMIUM=/opt/pw-browsers/chromium`.

## g (indexes page, Sonnet)
`unindexed` is fixed when the view opens: the hint must hide itself after an index was made. Index actions without a file reject with `not_open`. Real `fromIndex` is below 1 for JSONL (last chunk never kept). The demo never produces `failed` indexes or "no room": push them in tests. Until h, the page's `index.list` fails silently against the real program and `indexes` stays null.

## h (field indexes in the server)
`refused` order: `inside`, then `small`, then `session`. `index.updated` after create, stop, delete: always sent (the page has no other way). Record index size: if saved later than `done`, send `index.updated`, or the panel stays at 0 bytes. "Rebuild" must drop the old `Lines`/`Containers` and use the folder `clear` returns; after an error from `clear` call it again. An old clone answers as an empty folder without an error. A build must return `is_kept() == false`, and its pass name must differ from every filter's. Known, unguarded: a panic inside a container's own answers in the pass.

## d: from the review of package a (binding for d)
1. Seal first: check the seal of the piece head with its summary before `Summary::read`, and the SHA-256 of the body before `Column::read`. The three `read` functions check the form only. A plain checksum is not enough: keyed seal.
2. Check the number of records before handing out a summary: the piece head's count must equal `Records::len()`; if it differs answer `None` for both `summary` and `column`.
3. Exactly one call for each record, in order: `add` for each Valid one, `add_unknown` for each Broken or Unread one, in every column. A valid record entered as unknown is not in the summary, so `x == 7` loses it.
4. Never write a piece from a cancelled walk (a stopped picker looks like "not valid").
5. Validity, text and size must be those of the pass: same strict parser, `bytes` as the length of the text in `Content::Text`. Unread = above `TESTED_RECORD_MAX_BYTES`.
6. The value is the picker's span, unchanged: the last of doubled names, as written.
7. `first()` must be exact or `None` (an estimate gives wrong `$line`).
8. Raise the format version when the hash, probes, numbering or any byte form changes, and when `moment`, `Number::written`, `decode_string` or `day_exists` changes what it says.
9. Keep a plan with its condition and its list of fields: a plan of another condition of the same form is not noticed.
10. `Decided` does not count broken or too-large records: take those from `Records`. Unread records are always open.
11. Threads that call `plan` or `on_columns` need `cond::STACK_BYTES`.
12. Indexed fields are names only; `plan` never uses a field with `[*]` or a negative position. `indexed_field` must give `None` for ".".


## d and e1: from the mends of package b
- d: ask for the end of the file BEFORE reading the chunk (`Answered::is_open_ended`); asked afterwards, a file that grew meanwhile makes the last record look finished. A number from `stamp` can stop counting during a run: ask for it for each piece instead of keeping it.
- e1: closing a growing file with `keep_in` keeps the run numbers only with a clone of the SAME `IndexFolder`; with one made apart they go and field indexes are rebuilt. `Lines` drops all runs when the folder holds another state than the one its file grew from.

## e2, f, j and d: from the second review of package w
- e2: on `session.create` too, `files.updated` must come BEFORE `session.updated`, always, also when the list has not changed (other tabs rely on it).
- f: redraw on the topic `session`, not on the promise of `mendFiles` (it can settle just before `missing` is new). `web/test/backend.ts` (shared helper) gained `inTurns`, `keepsBack`, `letIn`; test with one message per turn as well.
- j (owns web/e2e): `filter.spec.ts:93-101` "keeps the record on top" reads the gutter while it can show an estimate with `≈` -> NaN. Fix: `expect.poll(() => topNumber(page)).toBeGreaterThan(40_000)`, then read the number.
- a's mend: a Summary now holds its number of records (4 bytes more); one of another chunk with the SAME count is still believed: d must pair summary and column rightly.
