# Language package l6b: sizes, and code that reads a sentence — tasks

Section "Packages l6a, l6d and l6b" of the language plan, and the brief. Test-first; each guard is seen to fail.

## 1. Sizes

- [x] `values.json` with the rows of the plan; `format::bytes` and `formatBytes` write `3 MB`, and never `1000 KB`.
- [x] `size` in `server.rs`, `in_short` in `room.rs` and `size` in `indexpanel.ts` go. Test `a_session_has_one_size`.
- [x] Limits that say MiB: `paths.list_too_large`, `sessions.state_too_large`, `sessions.room_in_bytes`, `bulk_edit.too_large_stay`.
- [x] Two sizes in one sentence that read the same are written exactly: `files.too_large`, `record_editor.too_large_to_edit`, `sessions.message_too_large`.
- [x] Counts have their separators: `{count:plain}` of a thing that is counted becomes `{count:<unit>}` or `{count:number}`.

## 2. Code that reads a sentence

- [x] `with_unsaved`, `unsaved`: the name of the session and the reason are two values.
- [x] `Reason::of` in `switch/loss.rs` cuts a question at `. `: each reason has its fact as a message.
- [x] `showStates`, `analysis.ts`, `Start from the fields`, `stdin`, and what the new test finds beside them.
- [x] Test `no_code_reads_a_sentence`.

## 3. Messages of l6a that need code

- [x] `files.bad_id`, `banners.changed`, `banners.deleted`, `export_dialog.replace_title`, `Stop` beside a count, `sidebar.records_and_size`, `files.fault`, `quitting.piped_in_no_session` behind the reading, the two log lines.

## 4. Messages that said something untrue

Asked for by the coordinator while the package ran, from the reports of the feature documentation.

- [x] `terminal.input_not_open_yet`, `terminal.help_clear_cache`, `terminal.read_only`, `saving.copy_dropped`, `storage.delete_copies_warning`, and the answer to `index.rebuild` for a file beside the open session.

## Decisions left to the package

| Point | Decided |
|---|---|
| Exact bytes | `1,048,577 B`, with the sign that small sizes have already. One function on each side gives both sizes, as whole numbers when they would read the same |
| Rounding | As today (`toFixed`); only a size that would read `1000 KB` goes on to the next unit |
| Sizes in the errors of a schema | Stay: the Schema reference, 13, gives their words |
| What stays `plain` | Ports, statuses, lines, columns, percentages, `1.2 billion` |
| Isolated `The session` | `the_session` and `the_session_named` go; the two questions name the session themselves |
| How a session says why it cannot be written | A type `NotSaved` with the reason alone; it becomes the failure of today where nobody asks for the reason |
| `files.bad_id` | The words of the research, "This record is no longer there". The core keeps the place in its error, for tests and developers |
| `files.fault` | Stays for a filter. Every other fault says `terminal.inside_fault`, which exists |
| `Stop` | `common.stop`, for the count alone: the brief names no other place |
| Billions of records | A message of its own, `billions_and_size`: the unit cannot count a rounded number |
| The name `stdin` | `session.list` says how many files came through a pipe, in the new field `piped`. Without it the page can only compare a name, and a file of the user can have that name. The guess about files that the list does not name goes with it |
| `Start from the fields` | It is the only offer of a whole query whose label is not what it inserts. No change of the protocol |
| Left alone | The stage bar and the stages panel; joined pieces beside the messages above |
