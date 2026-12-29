# Package l4b, page, the rest, second part (lang-l4b-3)

Branch `claude/lang-l4b-page-3`, start `0fdd0438`. Files: `web/src/{indexpanel,sessionspanel,sidebar}.ts` and their tests. Areas: `index_panel`, `session_dialogs`, `sidebar`.

## Tasks

For each file, in the order `indexpanel.ts`, `sessionspanel.ts`, `sidebar.ts`:

- [x] Write the texts into the area, with every letter as it is; `cargo texts`.
- [x] Change the code to the strict doors. The tests pass unchanged. Commit `refactor: take the texts of <file> from the catalogue`.
- [x] Name the messages in the tests. Commit `test: name the texts of <file> by their message`.

At the end:

- [x] Take the lines of the three files out of `not-moved.txt` (`cargo not-moved`), mark what is no text, fill `old.txt`.
- [x] Compare every text before and after by a script; read `moved.mjs`.
- [x] Merge `origin/main`, all checks, one push.

## Decisions

- **A message that exists with the same words and meaning is used**: `indexes.*` for the four reasons of the index panel, `sessions.{open_elsewhere,name_taken,name_length}`, `storage.{sessions,open_session,delete_session}`, `top_bar.all_sessions`, `suggestions.reading_sample`, `status_bar.indexing_percent`, `pending.switch_anyway`, and `common`.
- **States of a session** are messages: `STATES` becomes `Record<SessionState, Text | ''>`. `storagepanel.ts` and `topbar.ts` still compile.
- **Parts of a sentence** (`lastUsed`, the breadcrumb, the copy of standard input) stay as they are.
- **Counts** of time are units (`minute`, `hour`, `day`, `week`); a sentence with a count has `one` and `other`.
- **A choice with no number** ("Keep the open file") is a message of its own: the generator writes a form without a value as `format!`, which Clippy refuses.
- **Sizes** of the index panel stay a string of its own and go in as data (decision 7 of the plan).
- **Filters** that the field card offers (`exists(x)`, `x is not null`, `x == 1`) are syntax: `data`.

## For l6a: joined pieces that pass through `data()`

- `facts` of the index panel (`indexpanel.ts`, `stateLine`): the parts of a line, joined with `·`.
- The list of "… is indexed" (`indexpanel.ts`, `announce`): sentences joined with commas.
- The line of a file (`sidebar.ts`, `showStates`): the kind of the file, `·`, its state.
