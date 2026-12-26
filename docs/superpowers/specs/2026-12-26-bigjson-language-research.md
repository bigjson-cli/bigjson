# bigjson: the language of the product (research)

Date: 2026-12-26. State of the code: `main` at `062e564`. Plan of phase 3: branch `claude/plan-phase-3`.

This is research. It changes no code and no other document. The words "today" and "now" mean the commit above.

Contents: 1 Summary · 2 The inventory in numbers · 3 The inconsistencies that matter most · 4 Style guide · 5 The dictionary (draft) · 6 The catalogue of messages · 7 How the build enforces it · 8 Rules for packages that run now · 9 Other languages · 10 Questions for the owner · 11 How this was made, and what is not certain · Appendix A Words and their rivals · Appendix B Demo and program · Appendix C Exit codes · Appendix D Texts of phases 3, 4 and 5 · Appendix E Full inventory.

---

## 1. Summary

**The request.** One dictionary of terms. One defined list of every text that a user can see. The project may use only those.

**What is there today**

- A user can see **1,444 texts** in the page, the demo server, the program, the core and the npm launcher. Of these, **1,088** are different. The developer commands have 45 more.
- The references are already half a dictionary. They define the words of the page well: 528 of its 713 texts stand in a reference. They hardly define what the program says: only 56 of its 332 texts do.
- No text has an id. No file holds the texts. They stand in the code at the place where they are used.
- The words are plain and friendly. The product never says "sorry", never says "we", and never uses title case. Those rules are kept today without being written down.
- The problems are rivals (two words for one thing), full stops, and sentences that are written twice and are no longer the same.

**The three findings that matter most**

1. **The demo server and the program say different things in 25 places.** The contract tests compare the *codes* of errors and never their *sentences*, so nobody noticed.
2. **The code reads its own sentences.** In three places code looks into a sentence to decide what to do. For example, the page looks for the words ` cannot be saved: `. If somebody improves the sentence, the page shows the wrong question. (The demo has a fourth place, `query.ts:322`.)
3. **One size is shown in three ways.** The page counts 1 KB as 1,000 bytes. The list of `--sessions` counts 1,024 bytes, and also writes "KB". One message writes "kB". So one session has two sizes.

**The recommendation**

1. **One catalogue.** A small crate `bigjson-text` holds all texts in TOML files, one file for each area. A command, `cargo texts`, writes a Rust module and a TypeScript module from them. This works like `cargo protocol-types` today.
2. **Closed doors.** A type `Text` that only the catalogue can make. The functions that show something to a user take a `Text` and nothing else. A text that is not in the catalogue then **does not compile**. This was tried here on both sides, and it works.
3. **Three small guards** for what types cannot see: a rule in Clippy, a rule in Biome, and a word checker that knows the dictionary.
4. **Seven packages.** The first two are small and should start now. The texts of phases 3, 4 and 5 then go directly into the catalogue. Section 8 is one page of rules for every session that works now.

A lint that only looks at string literals is **not** recommended as the main way. In a trial it raised 2,174 findings, 882 of them false, and it missed 185 real texts.

---

## 2. The inventory in numbers

"Text" means one place in the code that makes words for a user. The full list is in Appendix E.

### By area and kind

| Kind | Page | Demo | Program | Core | npm | All | Developer commands |
|---|---|---|---|---|---|---|---|
| action (button, menu) | 138 | 1 | | | | 139 | |
| title | 24 | | | | | 24 | |
| label | 108 | 1 | 7 | 1 | | 117 | 2 |
| hint | 76 | | 5 | 3 | | 84 | |
| placeholder | 9 | | | | | 9 | |
| status | 88 | | 10 | | | 98 | |
| empty | 17 | | 1 | | | 18 | |
| notification | 16 | | 2 | | | 18 | |
| question | 12 | 1 | 6 | | | 19 | |
| warning | 23 | | 15 | | | 38 | |
| error | 30 | 148 | 184 | 122 | 2 | 486 | 13 |
| help | 120 | 63 | 54 | 57 | | 294 | 22 |
| only for screen readers | 52 | | | | | 52 | |
| output of the command | | | 3 | | | 3 | 8 |
| log line (`--verbose`) | | | 45 | | | 45 | |
| **All** | **713** | **214** | **332** | **183** | **2** | **1,444** | **45** |
| different texts | 574 | 187 | 308 | 163 | 2 | 1,088 | 43 |

- One third of all texts are errors.
- Of the 187 different texts of the demo, 113 are the same as elsewhere and 74 exist only in the demo.

### How they are made, and what holds them

| | Page | Demo | Program | Core |
|---|---|---|---|---|
| a named constant or table | 235 | 67 | 5 | 55 |
| written where it is used | 321 | 88 | 146 | 73 |
| built from parts or values | 127 | 59 | 173 | 55 |
| depends on a number (plural) | 30 | 0 | 8 | 0 |
| **defined in a reference** | 528 of 713 | 163 of 214 | **56 of 332** | 156 of 183 |
| **words stand in a test** | 548 of 713 | 163 of 214 | **114 of 332** | 159 of 183 |

- Without log lines, 276 texts stand in no reference and in no test: 167 in the program, 70 in the page, 31 in the demo, 6 in the core, 2 in the launcher.
- 87 sentences of four words or more stand in more than one file.
- The numbers of the last two rows come from a script that compares words. For very short texts such as "Open" they are too high.

### Where texts leave the code (the doors)

This matters for section 7. There are few doors.

| Side | Door | Texts or places |
|---|---|---|
| Rust | `Failure::new(code, message)`: errors for the page and the terminal | 171 texts, 105 calls |
| Rust | `complain(…)`: every line on standard error | about 40 texts |
| Rust | clap: `--help` and wrong options | 60 texts |
| Rust | `tracing` macros: log lines | 45 texts |
| Rust | plain pages with an error (HTTP) | 6 texts |
| Rust | `#[error("…")]` of the core, and the two error types of the languages | 183 texts |
| Rust | standard output, written by hand | 10 texts |
| Page | `h(…)`: children, `title`, `aria-label`, `placeholder` | most texts |
| Page | `openDialog`, `openMenu`, `openPopover`, `toast` | titles, buttons, entries |
| Page | `element.textContent = …` | 48 lines |
| Page | the markup in `layout.ts` (`innerHTML`, once) | 53 texts |
| Demo | `Refusal`, `QueryError`, offers of the completion | 214 texts |

There is no `println!` or `eprintln!` in the program outside of tests. That is a good start.

---

## 3. The inconsistencies that matter most

Paths are short: `web/` is `web/src/`, `program/` is `crates/bigjson/src/`, `core/` is `crates/bigjson-core/src/`.

### Faults that a user can meet

| # | What | Where | Example |
|---|---|---|---|
| 1 | Demo and program differ in 25 sentences | Appendix B | demo `This record is no longer there.`, program `There is no record or value at {place}` |
| 2 | Code decides by reading a sentence | web/sessionspanel.ts:104; program/files/switch.rs:94 and :212 | the page looks for ` cannot be saved: `; the server cuts a sentence at the first `. ` and replaces `The session` |
| 3 | Sizes are counted in two ways | web/format.ts (1,000); program/server.rs `size` (1,024) | both write `KB`. The comment in the program says "as the page writes it", which is not so |
| 4 | Three styles for a size | web/format.ts `3.0 MB`; web/indexpanel.ts:110 `3 MB`; core/fields/room.rs:78 `3 kB` | also raw numbers: `This has {bytes} bytes.` (core/error.rs:143) and `MiB` in four texts |
| 5 | Wrong plurals | web/dataview.ts:242 and :342; web/sidebar.ts:382; web/filterbar.ts:566 and web/statusbar.ts:43 | `1 records checked`, `1 records · 3 MB`, `1 match` and `62 match` |
| 6 | Sentences that name nothing | core/error.rs:154 and :143; program/server/http.rs:109 | `This was cancelled`, `This has 5 bytes.`, `This is not possible here.` |
| 7 | A sentence that tells no reason | core/error.rs:187 | `Something went wrong while filtering`. The program also uses it when an export ends on a fault |

### Two words for one thing

| # | Thing | Words today (number of texts) | Examples |
|---|---|---|---|
| 8 | what the filter finds | record (97), line (some of 21), broken one (1) | `{count} broken record\|records` (web/bulk.ts:105), `broken lines` (web/filterbar.ts:542), `broken one\|ones` (program/export/command.rs:327) |
| 9 | a thing in a list inside a record | item (11), element (9) | `{count} item\|items` (web/render.ts:126), `any element` (web/filterbar.ts:522) |
| 10 | a name with a value in an object | member (6), key (7), field (56) | `This object has no members.` (web/banner.ts:289), `{count} key\|keys` (web/render.ts:126) |
| 11 | the text in the filter bar | filter (67), condition (4) | `This filter is too long`, `This condition is nested too deeply` (core/cond/parser.rs:102) |
| 12 | text between `/ /` | regular expression (17), pattern (5) | `"matches" needs a pattern` (core/cond/parser.rs:212) |
| 13 | stages in a row | stages (38), chain (5), tree (1) | `A chain has at most {n} stages` (program/stages.rs:111) |
| 14 | data from another program | standard input (17), piped in (9), the pipe (6), stdin (1) | `Standard input is open` (web/sessionspanel.ts:120), `through the pipe` (:14), `What was piped in` (:123): one file, three words |
| 15 | to end work | stop (24), cancel (4 of 15) | the button under a running count is `Cancel`, and the text beside it is `counting stopped at` (web/statusbar.ts:39) |
| 16 | to go on | Try again (6), Go on (3), Search on (2) | web/dataview.ts:327, web/indexpanel.ts:406 |
| 17 | to open and close a record | Collapse, Expand (4), Fold, Unfold (3) | the buttons in web/layout.ts:98 against the list of keys in web/help.ts:37. The plan of phase 5 adds "closed" and "open" |
| 18 | to end the place of a file in a session | Take out (5), Close (23), Remove | `Take out of the session` (web/sidebar.ts:204), `Remove a file or a starred filter first` (program/saved_sessions/content.rs:112) |
| 19 | to write a setting | save (19), store (8) | `The setting could not be stored` (program/prefs.rs:533) |
| 20 | a place for files | disk (9), drive (1) | `The drive may be disconnected` (program/server/work.rs:261) |

### One word for two things

| # | Word | Meanings today |
|---|---|---|
| 21 | link | an address of a page (`Open this link in your browser`), and a link in the file system (`it is a link or a file`) |
| 22 | list | a list of records, a list of paths, and a file of an index (`The list of an index is not written`) |
| 23 | kind | JSON or JSONL (`Treat the given files as this kind`), and in phase 4 the kind of a violation |
| 24 | is not | the words for `!=` in the completion list, and an operator of the language with another meaning |
| 25 | record number | the explanation of `$line`. The name says line, the explanation says record |

### Style

| # | What | Numbers and examples |
|---|---|---|
| 26 | Full stop after one sentence alone | errors, warnings and notifications of one sentence: page 26 of 44 have it, program 17 of 148, core 2 of 81, demo 33 of 115. `The session {name} is open in another bigjson.` has it and `The session {name} is open` has not |
| 27 | Small or capital first letter in a status | page: 29 small, 24 capital. `searching…` and `Copying…` |
| 28 | cannot, could not | 99 texts and 8 texts, for the same thing: `The file could not be copied` and `This file cannot be copied into the session`, both in program/browse/upload.rs |
| 29 | Quotes around a name | the demo has 25 texts with backquotes. The program has nearly none |
| 30 | Names of keys | `Shift click` (web/help.ts:49), `Shift-click` (web/filterbar.ts:462) |

**Smaller points.** `…` is used everywhere; `...` is used nowhere in texts. Only one text begins with `Warning:`. Numbers from a thousand up are written `1,204` in the page and in one line of the program, and without a comma in most errors. `Colours` is the only British word in the page; `cancelled` is in two errors and `Licence` in the README. The only `please` is in the npm launcher.

**The plans bring new rivals.** They are not built yet, so they are cheap to change now:

- Changes that go away: "will be lost" (UI reference), "which would be lost" and "Drop them and switch?" (phase 3), "Discard all" (UI reference). "Drop" already means drag and drop.
- One button is called `Review`, and it opens a panel called `Changes`.
- `Rename key…`, `Rename a field…` and "There is a member with this name already" are all in phase 3.
- `Saving in place was never tried on Windows. Use Save as.` tells about our tests and not about the user's file.
- The spec says ports 4190 to 4289; phase 5 says 4191 to 4290. The text must follow the constant.

---

## 4. Style guide

These are the rules for every text. A bad example is a text of today, unless it says "plan".

**1. One thing has one word.** Use the word of the dictionary (section 5). Do not change the word to avoid repeating it.
Good: `No record matches the filter`. Bad: `false for broken lines`, when every other text says "broken records".

**2. Short, plain sentences.** One idea in one sentence. Prefer the active form. Use no idioms.
Good: `Delete one to add another.` Bad: `Whether the lists in {file} are still where they were was not found out in time.`

**3. An error says what happened, why, and what to do.** In this order. Name the thing. Leave out a part only when nothing is known about it.
Good: `Port {port} is in use. Choose another with --port.` Bad: `This was cancelled`.

**4. Use "cannot" for what does not work.** Not "could not", "failed to", "unable to" or "may not".
Good: `The file cannot be read: {reason}`. Bad: `The setting could not be stored: {reason}`.

**5. The words of the system stand at the end, after a colon.** They are not ours, and we do not change them.
Good: `Standard input cannot be read: {reason}`. Bad: `Could not find this file. Browsers do not reveal where a dropped file lives.` It has no reason from the system, but it sounds as if the browser had failed.

**6. A question before a loss names the thing, the loss and what stays.** The title is a question. The button repeats the verb of the title. The other button is `Cancel`.
Good: `Delete {name}?` · `This deletes the session, its filters, indexes and copies ({size}). Your files stay as they are.` · `Delete`. Bad: the title `Replace the file` without a question mark, and (plan) `Drop them and switch?`.

**7. A button is a verb.** Add the noun when it is not clear. Use `…` when a dialog or a further choice follows. A button never says `OK` or `Yes`.
Good: `Export…`, `Stop it and switch`. Bad: `Go on`, which does not say with what.

**8. A notification says what is done, in one short sentence.** It uses the past form and names the thing.
Good: `Session {name} was saved`. Bad: `Records were added.`, because it does not say how many. It is right only when the number is not known.

**9. Capital letters as in a sentence.** The first letter is a capital, and so are names. The same holds for a status that stands alone. A part behind `·` or behind a colon begins small.
Good: `Reading a sample…`. Bad: `searching…`.

**10. One sentence alone has no full stop. Two or more sentences all have one.** A question has `?`. Nothing has `!`.
Good: `No file at {path}`. Bad: `This list is empty.`

**11. Numbers go through the catalogue.** It writes `1,204`, `62 matches`, `1 match`, `3 MB`, `<0.1%`. 1 KB has 1,000 bytes. Nobody writes a number or a plural by hand.
Good: `{count:record}` gives `1 record` and `1,204 records`. Bad: `{count} records · {size}`.

**12. What the user wrote stands apart.** Names, files and paths stand bare, and the page draws them as data. Words from a filter or a query stand in `"…"`. Backquotes are only for documents.
Good: `Unknown function "{name}"`. Bad: `` There is a session `{name}` already ``.

**13. bigjson speaks about itself as "bigjson" and to the user as "you".** Never "we", "the program", "the server" or "the user". No "please" and no "sorry".
Good: `bigjson reads the whole file again.` Bad: `please report it at {link}`.

**14. Text for screen readers uses the same words as the page.** A button with only an icon has the same words as label and as tooltip. A changing number is not read out each time; its end is.
Good: `{field} is indexed`. Bad: the clear button with the label `Clear the filter` and the tooltip `Clear`.

**15. Keys have one name each.** `Ctrl`, `Shift`, `Alt`, `Enter`, `Esc`, `Space`, `Tab`, with a blank between them: `Ctrl Enter`, `Shift click`. On a Mac: `⌘`, `⇧`, `⌥`.
Good: `Shift click`. Bad: `Shift-click`.

**16. A text is whole.** Never join a sentence from pieces in the code. Never read a sentence in code to decide something; use the code of the error.
Good: one message with places. Bad: `{sentence}. Add --overwrite to replace it.`

---

## 5. The dictionary (draft)

"Kind" is thing, action, state or unit. "Do not use" holds for texts that a user sees. Names in the code, options and codes of the protocol may stay as they are. A term with **(Q…)** waits for an answer in section 10.

### Things: files and records

| Term | Kind | Definition | Do not use | Note |
|---|---|---|---|---|
| file | thing | What the user opens, on the disk | source, dataset | |
| folder | thing | A place for files | directory | `DIR` in `--help` becomes `FOLDER` |
| path | thing | The full way to a file, or the way to a value in a record | address, location | Say "path to the file" when both could be meant |
| JSON document | thing | A file that holds one JSON value | single document | "document" alone only where it is clear |
| record | thing | One item of the list on the screen: a line of a JSONL file, an item of an array, or a key of an object | row, line, entry, element | **(Q2)** The word of the spec |
| line | thing | One line of text in a file, a filter or a query | | Only for lines of text. `$line` is a name of the language and stays |
| new record | thing | A record that was inserted or duplicated and is not saved yet | inserted record, member | Phase 3 uses it; the spec says "inserted" |
| list | thing | Records that belong together: a file, or an array inside it | container, view, array | "array" only as the name of the JSON type |
| item | thing | One value in an array inside a record | element, entry | The Queries reference says "item" |
| object | thing | A JSON value with keys | | |
| key | thing | The name of a value in an object | member, property, attribute | **(Q3)** The spec says "member" |
| field | thing | A value that many records have, named by its path, such as `user.email` | column, attribute, property | |
| column | thing | One column of a CSV or TSV table. Also the place of an error in a line | | Both are usual. Never for a field |
| value | thing | What a key, a field or an item holds | content | |
| text | thing | A value in quotes | string | "string" only as the name of the JSON type in the languages |
| type | thing | What a value is: string, number, integer, boolean, array, object, null | kind | |
| format | thing | JSON, JSONL, CSV or TSV. For a text value: email, uuid, date-time | kind | `Treat the given files as this kind` becomes "format" |
| broken record | state | A record that is not valid JSON | broken line, bad, invalid, corrupt | `Broken lines` in the suggestions becomes `Broken records` |
| sample | thing | The records that bigjson looked at to know the fields | profile | |
| disk | thing | Where files are kept | drive, storage | |
| copy | thing | A file that bigjson made for itself, from a dropped file or from piped data | upload | The code of the protocol `upload` stays |
| piped data | thing | What another program sends to bigjson | the pipe, stdin, what was piped in | In the terminal "standard input" is right, because the user typed `--from-pipe` or `-` |

### Things: filters, stages, queries

| Term | Kind | Definition | Do not use | Note |
|---|---|---|---|---|
| filter | thing | The text that chooses records | condition, search, query | The language is called Conditions in the documents only |
| suggested filter | thing | A filter that bigjson offers | condition, suggestion alone | The heading `Conditions` in the card of a field becomes `Filters` |
| match | thing | A record that the filter lets through | hit, result | With a number: `62 matches` |
| regular expression | thing | A search text between slashes | pattern, regex | "pattern" only as the word of a JSON Schema |
| stage | thing | A filter on the records that the stage above it left | step, level | |
| the rest | thing | The records of the stage above that a stage did not match | remainder, others | |
| stages | thing | All stages of a list, also the way from the top to one of them | chain, tree | `A chain has at most 20 stages` becomes `Stages can be at most 20 deep` |
| query | thing | The text that says what an export makes of each record | script, expression | |
| step | thing | One `.map(…)`, `.filter(…)` or `.flatMap(…)` of a query | stage | Not for undo and not for work |
| output | thing | One value that a query gives | result, row | Not for standard output |
| export | thing, action | To write records to a new file. Your file stays as it is | save, dump | |
| download | thing, action | An export that the browser saves | | |
| preview | thing | The first outputs, before the export | | |
| left out | state | Not in the export, because the record is broken | skipped, ignored, dropped | |
| not finished | state | The query took too much work on this record | failed, aborted | |

### Things: sessions and indexes

| Term | Kind | Definition | Do not use | Note |
|---|---|---|---|---|
| session | thing | A named piece of work: files, filters, stages, places and indexes | project, workspace | |
| place | thing | Where you were in a list | position, location, anchor | |
| index | thing | What bigjson keeps so that it need not read a file again | cache | |
| index on a field | thing | An index that makes filters on one field fast | field index | |
| index cache | thing | The indexes of files without a session | cache folder, cache alone | Terminal and `Storage` only |
| storage | thing | What sessions, indexes and copies take on the disk | | The title of the dialog |
| star | thing | The mark that keeps a filter or a query in the history | pin, favorite | The three names of the button become `Add star`, `Remove star` |
| history | thing | The filters or queries that you used | recent (as a noun) | `Recent filters` as a title stays |
| tab | thing | A tab of the browser | window | In documents "browser tab" |
| page | thing | The page of bigjson in the browser | UI, app, site | Needed in the terminal only |
| link | thing | The address that bigjson prints | URL, address | |
| symbolic link | thing | A link in the file system | link, symlink, shortcut | So "link" has one meaning |
| setting | thing | A choice that bigjson remembers | preference, option | |
| option | thing | A word of the command line such as `--port` | flag, switch, parameter | |
| limit | thing | The most that bigjson allows | maximum, quota | |

### Things and states: editing (phase 3)

| Term | Kind | Definition | Do not use | Note |
|---|---|---|---|---|
| change | thing | One thing that you changed and have not saved | edit (noun), modification | |
| pending change | thing | The same. "pending" says that it is not saved | unsaved change, draft | One pair: "pending" and "saved" |
| bulk change | thing | One change on all records of a filter | bulk edit (as a thing), mass change | The button `Bulk edit` stays: it is an action |
| edit | action | To change a value or a record by hand | modify, update | |
| insert, duplicate | action | To add a new record; to add a copy of one | create, clone | |
| delete | action | To take a record away. It goes with the next save | remove, drop | See "Actions" for the other uses |
| restore | action | To take back the deletion of a record | undelete, recover | |
| revert | action | To take back one change from the list | reset, undo | |
| undo, redo | action | To take back the last step; to do it again | | |
| discard | action | To take back all pending changes | drop, throw away, lose | `Drop them and switch?` becomes `Discard and switch` |
| save | action | To write the pending changes into the file | store, write, commit | Also for a session and a setting |
| save as | action | To write the file with its changes under another name | export | The menu says `Save as…` |
| no longer matches | state | The record was changed and stays listed until the filter is applied again | stray, kept | |
| late change | thing | What another program wrote into the old file after a save | late writer | Not a word for the user. The text says what happened: `Another program still writes to the old {file}` |

### Things and states: schema check (phase 4)

| Term | Kind | Definition | Do not use | Note |
|---|---|---|---|---|
| schema | thing | A JSON Schema: rules that records should follow | definition, model | |
| schema check | thing | The mode that tests each record against the schema | validation | "check" alone only inside this mode |
| inferred schema | thing | A schema that bigjson made from a sample | generated, guessed | |
| fits | state | The record follows all rules | valid, matches, passes | **(Q5)** "valid" is only for JSON, "match" only for filters |
| does not fit | state | The record breaks at least one rule | violates, fails, invalid | **(Q5)** The mockup says `Violations` and `Matches` |
| reason | thing | What is wrong at one place of a record | message, violation, error | The text at the right of a line |
| kind | thing | Records that do not fit for the same rule at the same field | violation kind, category | From now on only this meaning |
| untested | state | The record is too large or takes too much work | skipped, unknown | `3 untested` in place of `3 too large to test`, because size is not the only cause |

### Actions

| Term | Definition | Do not use | Note |
|---|---|---|---|
| open | To show a file, a session or a list | load, launch | |
| close | To take a file, a dialog or a panel off the screen. Nothing on the disk is lost | exit, dismiss | |
| leave | To close a session. It stays on the disk | exit, close | |
| remove | To take a thing out of a group: a file from a session, a star, a field from records | take out | `Take out of the session` becomes `Remove from the session` |
| delete | To destroy something: a session, a copy, an index, a record | remove, erase | |
| clear | To empty an input, a history or a cache | reset, empty | `Empty the cache folder first` becomes `Clear the index cache first` |
| stop | To end work that runs | cancel, abort, quit | The button beside a running count becomes `Stop` |
| cancel | To close a dialog and do nothing | | Only this |
| continue | To go on with work that was stopped | go on, search on, resume | |
| try again | To do the same thing again after an error | retry | |
| reload | To read the file again after it changed | refresh, re-read | |
| rebuild | To make an index anew | | |
| apply | To make the text in the bar the filter | run, submit | |
| copy | To put something on the clipboard | | The thing "copy" is another word. `Copy value` and "its copy" are never in one sentence |
| fold, unfold | To close a record to one line, and to open it | collapse, expand, open, close | `Fold all`, `Unfold all` |
| zoom in | To show a list inside a record on its own | drill down, open on its own | |
| drop | To let go of a file over the page | | Only drag and drop |
| show | To put something on the screen | display, view | |
| replace | To write over a file that exists | overwrite | The option `--overwrite` stays |

### Units and signs

| Term | Definition | Do not use |
|---|---|---|
| B, KB, MB, GB, TB | Steps of 1,000 **(Q4)** | kB, KiB, MiB, GiB in texts |
| 1,204 | Whole numbers with commas | 1204, 1.204, 1 204 |
| ≈ | From a sample | about, ~, circa |
| … | Not known yet, still running, cut, or "a dialog follows" | ... |
| 1.4 s | Seconds with one decimal | sec, ms |

The dictionary has 98 lines. In the full form it is a data file (`words.toml`), so that the checker of section 7 can read it.

### Where spec and code disagree

| Point | Spec and references | Code | Proposed |
|---|---|---|---|
| Names in an object | member | member and key | key **(Q3)** |
| Stop a count | `Cancel` | `Cancel`, and `Stop` for indexes and exports | `Stop` |
| Open and close records | fold, unfold in the text; `Collapse all` in the wording | both | fold, unfold |
| New records | inserted record; `new` in the gutter | not built | new record |
| `No permission` | "You may not read `<path>`" | the same | `You are not allowed to read {path}` |
| Names in backquotes | in the spec, because it is a document | the demo copied the backquotes | no backquotes |
| Internal fault | "Something went wrong while filtering" | also for exports | one text for each of the two |

---

## 6. The catalogue of messages

### Form

One TOML file for each area. The first lines of a message say what it is. The text has named places. A place says its type.

```toml
# crates/bigjson-text/texts/export.toml

[export.done]
kind = "notification"
where = "after an export"
text = "Exported {count:record} to {path}"

[export.exists]
kind = "question"
code = "exists"                      # the code of the protocol that it belongs to
where = "export dialog"
text = "{name} exists. Replace it?"

[file.added]
kind = "notification"
one = "{count:record} was added"     # two forms, when the verb changes too
other = "{count:record} were added"
```

```toml
# crates/bigjson-text/texts/units.toml
record = { one = "record", other = "records" }
match = { one = "match", other = "matches" }
```

| Part | Rule |
|---|---|
| id | `area.thing` or `area.thing.detail`, small letters and `_`. It never changes when the words change |
| `kind` | One of the kinds of section 2. The word checker uses it: an action begins with a verb, a question ends with `?` |
| `code` | Only for errors: a code of `ErrorCode`. A test looks that the code exists |
| `where` | One line for the person who translates or reviews |
| `text`, or `one` and `other` | The words. Never both |
| `{name}` | Data of the user: a name, a path, a value. The page draws it as data |
| `{count:record}` | A number with its unit, in the right form |
| `{n:number}` `{size:bytes}` `{share:percent}` `{time:seconds}` | Numbers with their format |
| `{port:plain}` | A number without commas |
| `{reason:system}` | Words of the operating system |
| `{why:text}` | Another text of the catalogue |

**What the two sides get** (made by the trial of section 7):

```rust
/// question
pub fn export_exists(name: impl fmt::Display) -> Text { … }
```

```ts
/** question */
exportExists: (name: string): Text => …
```

A forgotten value, a value too many or a wrong type does not compile.

### Forty messages, before and after

"Before" is the text of today. In "after", `{count:record}` stands for "1 record" or "1,204 records".

| # | Id | Kind | Before | Place | After |
|---|---|---|---|---|---|
| 1 | `view.fold_all` | action | `Collapse all` | web/layout.ts:98 | `Fold all` |
| 2 | `view.unfold_all` | action | `Expand all` | web/layout.ts:99 | `Unfold all` |
| 3 | `view.colors` | action | `Colours` | web/layout.ts:104 | `Colors` **(Q1)** |
| 4 | `count.stop` | action | `Cancel` | web/layout.ts:122 | `Stop` |
| 5 | `search.continue` | action | `Search on` | web/dataview.ts:327 | `Continue the search` |
| 6 | `index.continue` | action | `Go on` | web/indexpanel.ts:406 | `Continue` |
| 7 | `session.remove_file` | action | `Take out of the session` | web/sidebar.ts:204 | `Remove from the session` |
| 8 | `history.add_star` | action | `Star` | web/bulk.ts:171 | `Add star` |
| 9 | `export.replace.title` | title | `Replace the file` | web/bulk.ts:742 | `Replace {name}?` |
| 10 | `session.input_open.title` | title | `Standard input is open` | web/sessionspanel.ts:120 | `Piped data is still arriving` |
| 11 | `field.filters` | label | `Conditions` | web/sidebar.ts:622 | `Filters` |
| 12 | `suggest.broken` | label | `Broken lines` | web/suggestbar.ts:27 | `Broken records` |
| 13 | `filter.click_hint` | hint | `Click to use, Shift-click to add with "and"` | web/filterbar.ts:462 | `Click to use it. Shift click to add it with "and".` |
| 14 | `index.why` | hint | `An index makes filters on its field fast, also when the file is larger than your memory. Filters that search the whole record do not use it.` | web/indexpanel.ts:26 | no change |
| 15 | `filter.placeholder` | placeholder | `Filter records, e.g. level == "error" and latency_ms > 500` | web/filterbar.ts:21 | `Filter records, such as level == "error" and latency_ms > 500` |
| 16 | `search.running` | status | `searching… {count} records checked` | web/dataview.ts:242 | `Searching… {count:record} checked` |
| 17 | `search.stopped` | status | `search stopped · {count} records checked` | web/dataview.ts:342 | `Search stopped · {count:record} checked` |
| 18 | `count.done` | status | `{count} match` | web/statusbar.ts:43 | `{count:match}` |
| 19 | `count.untested` | status | `{count} record\|records too large to test` | web/statusbar.ts:46 | `{count:number} untested` |
| 20 | `file.summary` | status | `{count} records · {size}` | web/sidebar.ts:382 | `{count:record} · {size:bytes}` |
| 21 | `list.empty` | empty | `This list is empty.` | web/banner.ts:290 | `This list is empty` |
| 22 | `object.empty` | empty | `This object has no members.` | web/banner.ts:289 | `This object has no keys` **(Q3)** |
| 23 | `file.added` | notification | `{count} record\|records was\|were added.` | web/banner.ts:64 | `{count:record} was added` and `{count:record} were added` |
| 24 | `session.left` | notification | `Left {name}. Everything in it is saved.` | web/sessionspanel.ts:157 | `You left {name}. Everything in it is saved.` |
| 25 | `file.changed` | warning | `This file changed on disk.` | web/banner.ts:36 | `{name} changed on the disk. Reload it to see the new content.` |
| 26 | `file.deleted` | warning | `This file was deleted. bigjson still shows what it had open.` | web/banner.ts:38 | `{name} was deleted. bigjson still shows what it had open.` |
| 27 | `input.lost` | warning | `What was piped in is deleted. It cannot be opened again.` | web/sessionspanel.ts:123 | `The piped data is deleted. It cannot be opened again.` |
| 28 | `export.running.question` | question | `An export is running. Stop it and switch?` | program/files/switch.rs:103 | no change; the demo gets the same words |
| 29 | `input.arriving.question` | question | `Data is still coming through the pipe. Save without it?` | program/files/switch.rs:277 | `Piped data is still arriving. Save without it?` |
| 30 | `request.stopped` | error `cancelled` | `This was cancelled` | core/error.rs:154 | `The request was stopped` |
| 31 | `file.no_permission` | error `no_permission` | `You may not read {path}` | core/error.rs:114 | `You are not allowed to read {path}` |
| 32 | `record.too_large` | error `too_large` | `This has {bytes} bytes. The limit is {limit} bytes.` | core/error.rs:143 | `This record has {size:bytes}. The limit is {limit:bytes}.` |
| 33 | `record.gone` | error `bad_id` | `There is no record or value at {place}` | core/error.rs:133 | `This record is no longer there` |
| 34 | `setting.not_saved` | error `write_failed` | `The setting could not be stored: {reason}` | program/prefs.rs:533 | `The setting cannot be saved: {reason:system}` |
| 35 | `folder.no_answer` | error `read_failed` | `The folder does not answer. The drive may be disconnected.` | program/server/work.rs:261 | `The folder does not answer. Is its disk still connected?` |
| 36 | `filter.too_deep` | error `filter` | `This condition is nested too deeply` | core/cond/parser.rs:102 | `This filter has too many levels of ( )` |
| 37 | `filter.needs_regex` | error `filter` | `"matches" needs a pattern such as /time ?out/i` | core/cond/parser.rs:212 | `"matches" needs a regular expression such as /time ?out/i` |
| 38 | `help.as` | help | `Treat the given files as this kind` | program/cli.rs:78 | `Read the given files as this format` |
| 39 | `command.exported` | output | `Wrote {count} record\|records.` | program/export/command.rs:307 | `Exported {count:record}` |
| 40 | `filter.clear` | reader | `Clear the filter`, with the tooltip `Clear` | web/layout.ts:80 | `Clear the filter` for both |

### How large the full catalogue is

| Part | Messages |
|---|---|
| Different texts of page, program, core and launcher, without log lines | 978 |
| of these, 38 are examples of the language and names of keys. They go into the catalogue too, with the kind `help` | |
| Texts that only the demo has and that should stay (it keeps no copies, it knows only its samples, …) | about 10 |
| New texts of phases 3, 4 and 5: 291 listed, 17 of them exist already | about 275 |
| **After phase 5** | **about 1,260** |

Many sentences that differ only in a few letters become one, so the real number will be a little lower.

### How the texts of the three plans enter

Appendix D lists them: 236 have exact words, and 55 are left to the package ("the words are up to you"). Both kinds follow the same way:

1. The package writes its messages into the TOML file of its area **first**, before the code.
2. The reviewer reads that file against sections 4 and 5. It is short, and it holds every new word at one place.
3. The code can only use what is in the file.
4. When the package is merged, its texts are defined. No reference has to be written a second time.

---

## 7. How the build enforces "only defined texts"

### The model that exists: `cargo protocol-types`

- The Rust types are the source. A test in `crates/bigjson/tests/protocol_typescript.rs` builds the TypeScript text from them.
- The alias `cargo protocol-types` runs a second, ignored test that writes the file into `web/src/protocol/`.
- The written file is in Git. `cargo test` fails when it is out of date, so CI needs no new step.
- Nothing runs at build time, so the page can be built without Rust.

The catalogue can work in the same way, with one difference. Its source is a TOML file, and it writes two files, one for each side.

### The ways, compared

| | A. Catalogue with generator | B. Lint of string literals | C. Closed doors (a type `Text`) | D. Word checker | E. Contract test of sentences |
|---|---|---|---|---|---|
| What it does | One source; Rust and TypeScript are made from it | Looks at each string and guesses whether a user sees it | Functions that show something accept only a text of the catalogue | Compares each text with the dictionary | Asks the demo and the program the same, and compares the words too |
| Catches | Out-of-date files, a missing or wrong value, a wrong plural | Texts that never reach a known door | Every text outside of the catalogue that goes through a door | Forbidden words, new words, a wrong end or first letter | The right message in the wrong situation |
| Does not catch | A text that does not use it | Short words, joined texts; many false findings | A door that takes plain strings: the DOM itself, a macro | A sentence that is correct and unclear | Texts that no test asks for |
| Tried here | yes: 12 messages, both sides compile | yes: on all 8,111 literals | yes: in both code bases | yes: on 1,444 texts, the README and the plans | no: counted by reading only |
| Result | Works. See below | 2,174 findings; 1,292 right, 882 false, 185 missed | 302 errors in the page, 137 in the program: these are the places to move. No false one was seen | 151 hits, 100 right, 51 false | 25 pairs differ today |
| Cost to build | small | small | large once: every text moves | small | small |
| Cost to keep | one entry for each text, and one command | high: a list of exceptions that grows | none: the compiler does it | a new word needs a line in the list | none |

### What was tried, in detail

All of this was done in a scratch copy of the repository. Nothing of it is committed.

**A. The generator.** A crate `bigjson-text` with 12 messages, three units, one test and one ignored test, about 200 lines in all. `cargo texts` wrote both files.

- Rust and TypeScript compiled.
- Both sides printed 83 texts from the same values, and **81 were equal**. The two others were `0%` against `<0.1%`, because the trial had its own simple percent function. So both sides need the same test values for numbers. This belongs into the first package.
- An error of the core can use it: `#[error("{}", bigjson_text::file_not_found(…))]`. The program then printed `No file at /nowhere/a.json` and ended with code 1, as today.
- `--help` can use it: `#[arg(help = bigjson_text::HELP_PORT.as_str())]`. This needs `static` and not `const` in the generated file. With `const` it did not compile.
- Cost: one new crate in the workspace, and one new outside crate (`toml`), for tests only.

**B. The lint of literals.** A script took every string of the code and asked: does it look like words? Then its answers were compared with the inventory.

| | Strings | Findings | Right | False | Missed texts |
|---|---|---|---|---|---|
| Page | 3,207 | 1,000 | 585 | 415 | 103 |
| Demo | 2,575 | 406 | 190 | 216 | 32 |
| Program | 830 | 458 | 339 | 119 | 25 |
| Core | 1,499 | 310 | 178 | 132 | 25 |
| All | 8,111 | 2,174 | 1,292 | 882 | 185 |

Two of five findings are false. A better script would do better, but `'open'` as a state and `'open'` as a word look the same to every script.

**C. The closed doors.**

- *Rust.* `Failure`, `complain` and `fail` took only a `Text`. The compiler then named 137 places in the program. It stops early at some faults, so the real number is a little higher. Outside of the crate nobody can make a `Text` from words of their own, because its inside is private. There is one open way, `Text::data(…)`, for names and paths of the user. It is easy to find in a review.
- *Page.* A `Text` is a string with a mark that only the type checker sees. It costs nothing when the page runs. `h(…)`, `openDialog`, `openMenu`, `openPopover` and `toast` took only a `Text`. The checker then named 302 places in 23 files.
- These did not compile, as wanted: `h('p', {}, 'Hello')`; the same with a variable; a text with a full stop added to it; a tooltip `'Hello'`; `toast(text + '!')`; a wrong type of value.
- These still compiled, and need a guard: `element.textContent = 'Hello'`; `'Hello' as Text`; `data('Hello')`.

**The guards for the holes.**

- *Biome* (page): a plugin of a few lines finds `.textContent = '…'` and `.title = …`. It found 45 places. It works with the version of today.
- *Clippy* (program): `disallowed-macros` and `disallowed-methods` in `clippy.toml` forbid `println!`, `writeln!` and `io::stderr()`. It named 12 places in the program: the real printing functions, which get an `#[expect]` with a reason. CI already runs Clippy with warnings as errors.
- *Log lines* go through macros of `tracing`. A type cannot close them. The word checker can read them from the code, if the owner wants log lines under the rule **(Q8)**.

**D. The word checker.** 25 rules, such as "`cancel` for a job: use `stop`".

| Where | Hits | Judged |
|---|---|---|
| Texts of today | 151 | 100 right, 51 false |
| README (162 lines with words) | 23 | read quickly: about half are right |
| Exact texts of the plans (236) | 20 | "drop" for a loss 5, "member" 4, "pattern" 3 (words of JSON Schema, false), "kind" 6 (right use from now on), 2 others |

- The false ones are easy to name: `Cancel` in dialogs (11), "standard input" in the terminal (19), "drop a file" (10), "array" as a type (6), 5 others. With `kind` and area in the catalogue, a rule can say "only for errors" or "not in the terminal". Then nearly all false hits go away.
- The stricter form is "every word must be known". The texts use **732 different words**, 195 of them only once. That is a list of a size that one person can read. A new word then needs one new line in the list, and a reviewer sees it. This is the owner's rule in its strict form.

**E. The contract test.** `web/contract/contract.test.ts` keeps `error.code` and drops the sentence. When both sides use the catalogue, the same id gives the same words, so most of the 25 differences cannot come back. The test should still compare the sentences, because each side chooses the id by itself.

### Recommendation: A and C together, with D, E and the two small guards

A alone defines the texts but does not force anybody to use them. C alone forces but needs A to have something to accept. Together they give what the owner asked for: **a text that is not defined does not compile.** D keeps the words right inside the catalogue. B is not needed.

**One rule for the way there.** The doors cannot close on one day while phases 3 to 5 add texts. So there are two doors for a time: the new strict one and the old one. A test counts the uses of the old door, and the number may only go down. The last package takes the old door away.

### The packages

Size is the number of texts that a package touches. S: up to 60. M: up to 250. L: more.

| Package | What | Model | Size | After | Beside |
|---|---|---|---|---|---|
| **l1 Catalogue** | The crate, `cargo texts`, the types `Text` on both sides, the strict doors beside the old ones, the numbers with shared test values, the counting test, the rules for Clippy and Biome, the 40 messages of section 6 in their **old** words | Opus | S | the owner's yes | everything |
| **l2 Dictionary** | `words.toml` from section 5, the list of plain words, the word checker, the style guide in `docs/`. The checker reads the catalogue, `--help` and, if wanted, the README | Opus | S | l1 | everything |
| **l3 Program and core** | Move all texts of the program and the core. **The words stay.** Tests compare with the catalogue | Sonnet | L (about 470) | l1 | l4, l5 |
| **l4 Page** | The same for the page, file by file, and the markup in `layout.ts` | Sonnet | L (about 710) | l1 | l3, l5 |
| **l5 Demo** | The same for the demo. It takes the messages of the program, so the 25 differences end. The contract test compares sentences | Sonnet, reviewed by Opus | M (about 210) | l1 and l3 | l4 |
| **l6 New words** | Change the words in the TOML files by sections 4 and 5. Correct the references and the README. End the three places where code reads a sentence. One size for one session | Opus | L | l2, l3, l4, l5, and the answers of section 10 | nothing |
| **l7 Close** | Take the old doors away. The counting test goes, and the word checker takes no exceptions without a reason | Opus | S | l6 and phase 5 | nothing |

- **Why "move" and "change" are apart.** A move that changes no word is easy to check: all tests stay green. A change of words is easy to read when only TOML files change. Both in one step cannot be reviewed.
- **l3 and l4 can be split** by files when phases 3 to 5 need them: `sidebar.ts`, `bulk.ts` and `sessionspanel.ts` are used by many packages. A file moves when nobody else has it.
- **The tests.** About 980 of today's texts also stand in tests. After the move, a test should name the message (`texts.viewNone`) and not its words. The words are then tested once, in the catalogue.

**Beside phases 3, 4 and 5**

| Point | What it means |
|---|---|
| l1 changes `Cargo.toml`, `Cargo.lock` and `.cargo/config.toml` | Phase 3 allows this only to its package s1. l1 must be merged before s1 starts or after s1 is merged. The coordinator decides the order |
| l1 changes `dom.ts` and `layers.ts` | Only additions: a strict door beside the old one |
| Phase 3 adds a code `unsaved` for "the session cannot be saved" | This ends the first of the three places where code reads a sentence. l6 does the two others |
| Phase 5 has a package for user documents | It should wait for l6, or it writes the old words |

**What it costs to keep.** For each new text: one entry in a TOML file and one run of `cargo texts`. For each new word: one line in the list. In CI: one more small test program; here it took 6.5 seconds to build once with its outside crates. At run time: nothing that can be measured.

---

## 8. Rules for packages that run now

One page. It can be given to every package session at once.

> **Texts of bigjson: rules from today**
>
> The owner wants one dictionary and one list of all texts. The catalogue is not there yet. These rules make sure that your texts can move into it without work.
>
> 1. **All your new texts stand in one place.** In Rust: `crates/bigjson/src/texts/<area>.rs` or `crates/bigjson-core/src/texts/<area>.rs`. In the page: `web/src/texts/<area>.ts`. One file for each package, so that nobody shares a file. Areas: `editing`, `saving`, `schema`, `keys`, and so on. When `crates/bigjson-text` is on `main`, write into `texts/<area>.toml` there in place of this.
> 2. **One constant or one function for each text.** A text without values is a constant. A text with values is a function with named values. No code outside of that file writes words for a user: no button, tooltip, `aria-label`, error, toast or line in the terminal.
> 3. **A text is whole.** Do not join sentences from pieces. Do not add a full stop, an "s" or a unit in the code. Use `plural`, `formatCount` and `formatBytes` inside of the function.
> 4. **Never read a sentence in code.** If the page must know which error it is, use its code. If there is no code for it, report it.
> 5. **The demo says the same words.** It imports the text or copies it letter by letter. Write the pair into your report.
> 6. **Use these words:** record (not row, line, entry) · item (not element) · key (not member) · filter (not condition) · regular expression (not pattern) · new record (not inserted record) · pending change · discard (not drop) · remove from a group, delete for good, clear an input or a cache · stop work, `Cancel` a dialog · continue (not go on) · fold, unfold (not collapse, expand) · save (not store) · cannot (not could not, may not) · fits, does not fit (schema) · untested (not skipped).
> 7. **Style:** first letter a capital, the rest as in a sentence. One sentence alone has no full stop; two or more all have one. A button is a verb, with `…` when a dialog follows. An error says what happened, why, and what to do. A question before a loss names the thing, what is lost and what stays, and its button repeats the verb. No "please", "sorry", "we" or "!". `Ctrl Enter`, `Shift click`.
> 8. **If the plan or a reference gives exact words that break rule 6 or 7,** use the exact words of the plan, and list them in your report under "Texts". The words change later, all at once.
> 9. **Your report has a section "Texts":** a table with a proposed id (`save.late`), the kind, the words, and where they appear. The reviewer reads this table first.

Rules 6 and 7 follow the proposals of this document. If the owner answers a question of section 10 in another way, only rule 6 changes.

---

## 9. Other languages

The spec says "English only" for version 1. The catalogue can carry other languages later without a new design. The ids, the named places and the whole sentences are what a translation needs.

| What would be added | How large |
|---|---|
| One folder of TOML files for each language, with the same ids; a test that no id is missing | small |
| Plural forms: many languages have more than two. `one` and `other` get neighbors such as `few` and `many`. Units get the same | small |
| Numbers and dates in the form of the language | small in the page, some work in Rust |
| **Errors travel as a sentence today.** For another language the server must send the id and the values, and the page makes the sentence. The event `error` would get two new fields | the largest part; the protocol grows but does not break |
| `--help` and the terminal: clap has its own English words, such as "Usage" | some work, or leave the terminal English |
| The words of the operating system come in the language of the system | nothing to do |

One thing helps already now: never write a sentence in pieces. The rest can wait.

---

## 10. Questions for the owner

| # | Question | Recommendation | If yes | If no |
|---|---|---|---|---|
| Q1 | American spelling in all texts (`Colors`, `canceled`, `License`)? | **Yes.** Developers read "color" everywhere. Only 4 places change | `Colours` becomes `Colors`, also in the UI reference. Codes such as `cancelled` stay | British stays the rule; the checker refuses American forms |
| Q2 | "record" for the things in the list, and never "row" or "line"? | **Yes.** The spec and 97 texts say it already | 8 texts with "broken line" and "broken one" change | "row" would mean about 100 changed texts and the whole spec |
| Q3 | "key" in place of "member" for names in an object? | **Yes.** Everybody who knows JSON knows "key". The page already says `3 keys` | 6 texts, 4 texts of phases 3 and 4, and the sentences of the references change | "member" stays, and `3 keys` becomes `3 members` |
| Q4 | 1 KB is 1,000 bytes everywhere, also in limits? | **Yes.** The page does it today. A limit of 64 MiB is then shown as `67.1 MB` | One function for all sizes. `--sessions` shows the same size as the page | With 1,024 the page changes everywhere, and sizes differ from those that macOS shows |
| Q5 | In the schema check: `Does not fit` and `Fits` in place of `Violations` and `Matches`? | **Yes.** "Violation" is a hard word. "Match" already belongs to the filter | The approved mockup and the plan of phase 4 change in about 8 texts, before they are built | The words of the mockup stay, and "match" has two meanings |
| Q6 | May codes of the protocol be renamed to fit the dictionary (`cancelled`, `upload`)? | **No.** Nobody sees them, and each new name costs work on both sides | Program, page, demo and tests change at once | Codes and words differ; the dictionary has a note |
| Q7 | May the demo say something else than the program? | **Only where it cannot do the same**, such as `The demo server keeps no copies.` | About 10 texts of its own, marked `demo.…` | The demo would have to pretend |
| Q8 | Are log lines (`--verbose`) under the rule? | **Yes for the words, no for the catalogue.** They help with faults, and a user sends them to us | The word checker reads 45 lines; they stay in the code | Log lines are free |
| Q9 | Is the README under the rule? | **Yes for the words, no for the catalogue** | The checker reads it; about 12 lines change once | The README may use other words than the product |
| Q10 | Are the developer commands (`xtask`) under the rule? | **No.** Only we use them | 45 more texts | They stay as they are |
| Q11 | May one new outside crate, `toml`, be added, for tests only? | **Yes.** TOML can hold comments and is easy to read | As in section 6 | JSON files work too, with a crate that is there already, but without comments |
| Q12 | Strict words: may a text use only words that are in the dictionary or in a list of plain words? | **Yes.** This is your request in its strict form. The list has about 730 words | Each new word needs one line in the list, seen by a reviewer | Only the forbidden words are checked |
| Q13 | May l1 and l2 start now, beside phase 3? | **Yes.** Each day without them adds texts that must be moved later | The texts of phases 3 to 5 are born in the catalogue | About 275 more texts to move after phase 5 |

---

## 11. How this was made, and what is not certain

**Made by**

- Two small programs listed every string literal of the Rust and TypeScript code outside of tests: 8,706 literals. A filter by their place in the code left 3,434 candidates.
- Five sessions of a smaller model judged the candidates, one area each, with the code open. A sixth read the three plans. A random sample of 45 texts was read again by the author; no wrong judgement was found in it.
- 12 texts that the programs had not found were added by hand, among them `bigjson has stopped.` in `http.rs`, which stands inside of a macro.
- All numbers of sections 2, 3 and 7 come from scripts over that list.

**Not certain**

- The judgement "a user can see it" has a gray zone. Suggested filters such as `exists(x)` are language and not prose; three of them are in the list, the others are not. Names of functions in the completion list are left out.
- The columns "defined in" and "test" in Appendix E compare words. For single words they can be wrong.
- Reasons behind a colon, such as `it is not UTF-8`, are listed with their full sentence. So the frame of such a sentence is counted more than once.
- The number 137 for the program is what the compiler named in one run.
- Of the README, only the hits of the checker were read again. It was not rewritten.

**Not checked**

- Nothing was tried on Windows or macOS, in a browser or with a screen reader.
- The words of clap itself (`Usage`, `error: unexpected argument`) are not in the list. They cannot be changed one by one.
- No reader whose first language is not English has tested the words of section 5.
- The full move was not tried. The trial moved a few messages, not whole files.

---

## Appendix A: words and their rivals

The first word of each group is the proposed one, except where section 5 says something else ("key", "continue", "fold", "piped data"). "Texts" counts the texts that have the word at least once, without the developer commands. "In the four references" counts every use in the design spec, the UI reference and the two language references.

| Thing or action | Word | Texts | In the four references | Three examples |
|---|---|---|---|---|
| one thing of a list | record | 97 | 891 | `Records were added.` (web/banner.ts:63); `record {number}` (web/files.ts:328); `{count} record\|records too large to test` (web/statusbar.ts:46) |
|  | line | 21 | 387 | `JSONL, one record per line` (web/bulk.ts:59); `Actions for this line` (web/rowactions.ts:176); `Unknown field "{field}". Use $line, $bytes, $valid, $raw` (web/demo/query.ts:481) |
|  | member | 6 | 152 | `This object has no members.` (web/banner.ts:289); `{count} member\|members` (web/statusbar.ts:95); `member\|record ≈{estimate} · ` (web/statusbar.ts:112) |
|  | item | 11 | 175 | `items[*].price > 100` (web/filterbar.ts:522); `{count} item\|items` (web/render.ts:126); `This function takes one or two names: the item and its position` (web/demo/queries/parser.ts:232) |
|  | element | 9 | 31 | `any element` (web/filterbar.ts:522); `how many elements` (web/filterbar.ts:524); `every element passes` (web/demo/query.ts:70) |
|  | entry | 3 | 39 | `Only the first {count} entries are shown.` (web/openfiles.ts:221); `Open the files that this JSON file names: ["a.json", "logs/b…` (program/cli.rs:295); `{path} is not a manifest: entry {number} must be a path, or…` (program/sources.rs:262) |
|  | row | 0 | 117 | – |
| what the records stand in | list | 38 | 317 | `This list is empty.` (web/banner.ts:290); `Expected a value in the list` (web/demo/query.ts:453); `Whether the lists in {} are still where they were was not fo…` (program/files/restore.rs:488) |
|  | file | 163 | 1002 | `This file changed on disk.` (web/banner.ts:36); `The stages of this list are gone: the file has changed.` (web/stages.ts:132); `The indexes of a file cannot be deleted: {error}` (program/files/restore.rs:1220) |
|  | document | 5 | 69 | `The file to read, or - for standard input. That is first cop…` (program/cli.rs:123); `Export this list inside a JSON document, not its top, such a…` (program/cli.rs:167); `The document is broken at offset {}: {reason}. What follows…` (program/export/command.rs:292) |
|  | array | 7 | 96 | `JSON array` (web/bulk.ts:60); `Arrays` (web/filterbar.ts:520); `length of text, array, object` (web/demo/query.ts:65) |
|  | container | 1 | 212 | `Indexes of the container on screen` (web/help.ts:47) |
|  | view | 2 | 173 | `This view is not open.` (web/demo/server.ts:289); `View, filter and edit very large JSON and JSONL files in the…` (program/cli.rs:45) |
| a named value in a record | field | 56 | 381 | `Start from the fields` (web/bulk.ts:44); `Indexes on fields: {size} of {max}` (web/storagepanel.ts:226); `"{value}" needs a field name` (web/demo/query.ts:527) |
|  | name | 75 | 511 | `These records have too many fields for this, or too long nam…` (web/bulk.ts:46); `"{text}" needs a name here, such as {{name}: {text}}` (web/demo/queries/parser.ts:719); `The session has no room for this name. Remove a file or a st…` (program/saved_sessions/content.rs:112) |
|  | key | 7 | 120 | `$key startswith "user_"` (web/filterbar.ts:550); `Unknown field "{text}". Use $line, $key, $bytes` (web/demo/queries/parser.ts:753); `The session {name} cannot be read: two files have the same key` (program/saved_sessions/content.rs:380) |
|  | path | 24 | 252 | `Paste its full path` (web/drop.ts:125); `The path does not end with the name of a file` (program/browse/access.rs:172); `The session does not remember {name}: its path is not valid…` (program/saved_sessions/content.rs:839) |
|  | column | 11 | 68 | `The columns are the fields of the records. Start from the fi…` (web/bulk.ts:54); `{message} (line {line}, column {column})` (web/queryfield.ts:214); `The names of these columns are too long` (web/demo/queries/table.ts:99) |
| the text that chooses records | filter | 67 | 399 | `No record matches the filter` (web/dataview.ts:383); `clears the filter` (web/rowactions.ts:303); `A stage needs a filter` (web/demo/stages.ts:37) |
|  | condition | 4 | 146 | `Add a condition with "and"` (web/help.ts:49); `Conditions` (web/sidebar.ts:622); `This condition is nested too deeply` (web/demo/query.ts:364) |
| a search text between slashes | regular expression | 17 | 59 | `regular expression` (web/filterbar.ts:492); `This regular expression is not valid` (web/demo/queries/pattern.ts:8); `This filter needs too much memory. Use fewer or simpler regu…` (program/files/conditions.rs:38) |
|  | pattern | 5 | 49 | `Matches of the pattern are not marked` (web/statusbar.ts:69); `"matches" needs a pattern such as /time ?out/i` (web/demo/query.ts:430); `"{op}" needs text, use "matches" for a pattern` (web/demo/query.ts:433) |
| filters on filters | stage | 38 | 162 | `No records are left at this stage` (web/dataview.ts:399); `The stages of this list are gone: the file has changed.` (web/stages.ts:132); `The filters of these stages are too long together` (web/demo/stages.ts:273) |
|  | the rest | 5 | 31 | `The rest of {filter}` (web/stagebar.ts:94); `the rest` (web/stages.ts:126); `the rest of {name\|filter}` (web/stages.ts:127) |
|  | chain | 5 | 32 | `This chain is too long for one filter` (web/demo/handlers/stages.ts:31); `A chain has at most {STAGE_DEPTH} stages` (web/demo/stages.ts:34); `A chain has at most {STAGE_DEPTH_MAX} stages` (program/session/chain.rs:28) |
|  | tree | 1 | 39 | `The tree of stages` (web/help.ts:31) |
| what a query gives | output | 4 | 71 | `{outputs} output\|outputs so far, still looking for matching…` (web/bulk.ts:115); `All {outputs} output\|outputs of {looked} record\|records[ · {…` (web/bulk.ts:117); `None of the first {looked} record\|records gives an output[ ·…` (web/bulk.ts:119) |
|  | record (go into the query) | 1 | 1 | `{count} record\|records goes\|go into the query[ so far]` (web/bulk.ts:508) |
| data from another program | standard input | 17 | 45 | `Standard input is open` (web/sessionspanel.ts:120); `Standard input cannot be stored: {error}` (program/pipe.rs:162); `There is not enough space for the rest of standard input. Wh…` (program/pipe.rs:351) |
|  | piped (in) | 9 | 16 | `What was piped in is deleted. It cannot be opened again.` (web/sessionspanel.ts:123); `Close {count} files that were piped in and {others} other fi…` (web/sidebar.ts:148); `Nothing is piped into bigjson. For example: kubectl logs my-…` (program/export/command.rs:631) |
|  | pipe | 6 | 27 | `Data is still coming through the pipe. Save without it?` (web/sessionspanel.ts:14); `It also deletes 1 copy\|{count} copies of data that came thro…` (web/sessionspanel.ts:456); `It also deletes its copies. For data that came through a pip…` (web/sessionspanel.ts:487) |
|  | stdin | 1 | 12 | `stdin` (program/pipe.rs:25) |
| a file that bigjson holds for you | copy (thing) | 31 | 110 | `bigjson refused the copy (status {status}).` (web/backend.ts:38); `Copies outside of sessions` (web/storagepanel.ts:14); `Read what is piped into bigjson. Data is shown while it arri…` (program/cli.rs:311) |
|  | upload | 0 | 9 | – |
| a session that is in use | open elsewhere | 1 | 8 | `open elsewhere` (web/sessionspanel.ts:39) |
|  | open in another bigjson | 5 | 6 | `The session {name} is open in another bigjson.` (web/sessionspanel.ts:96); `` The session `{name}` is open in another bigjson. `` (web/demo/sessions.ts:444); `The session {} is open in another bigjson.` (program/saved_sessions.rs:664) |
|  | opened in another tab | 1 | 1 | `Session {name} was opened in another tab` (web/session.ts:689) |
| to make a thing go away | delete | 55 | 165 | `This file was deleted. bigjson still shows what it had open.` (web/banner.ts:38); `Close and delete` (web/sidebar.ts:142); `The indexes of a file cannot be deleted: {error}` (program/files/restore.rs:1220) |
|  | clear | 11 | 46 | `Clear history` (web/bulk.ts:188); `clears the filter` (web/rowactions.ts:303); `Clearing…` (web/storagepanel.ts:138) |
|  | remove | 10 | 26 | `Remove star` (web/bulk.ts:171); `The filter was not applied\|removed, because the records were…` (web/session.ts:134); `The filter history is full. Remove a starred filter first.` (program/prefs.rs:368) |
|  | take out | 5 | 3 | `Take {count} file\|files out of the session?` (web/sidebar.ts:105); `Take out` (web/sidebar.ts:107); `Take {name} out of the session?` (web/sidebar.ts:112) |
|  | drop (lose) | 1 | 0 | `The session {} is full. Dropped its {dropped} oldest filters…` (program/saved_sessions/content.rs:504) |
|  | close | 23 | 54 | `Close` (web/banner.ts:83); `Close and delete` (web/sidebar.ts:142); `Close {count} file\|files` (web/sidebar.ts:357) |
| to end work that runs | stop | 24 | 64 | `bigjson stopped.` (web/banner.ts:252); `Opening another session stops it.` (web/sessionspanel.ts:127); `bigjson has stopped` (program/files/hub.rs:432) |
|  | cancel | 15 | 64 | `Cancel` (web/bulk.ts:634); `This was cancelled` (program/session/tab.rs:286) |
| to go on with work | try again | 6 | 5 | `Try again` (web/dataview.ts:377); `bigjson is still opening this file. Try again in a moment.` (web/sidebar.ts:193); `{OFFERS_MAX} downloads are waiting already. Try again in a m…` (program/server/download.rs:272) |
|  | go on | 3 | 8 | `Go on` (web/indexpanel.ts:406); `Go on with` (web/topbar.ts:57); `{reason}, and the session {name} cannot be saved: {reason}.…` (program/files/switch.rs:96) |
|  | search on | 2 | 1 | `Search on` (web/dataview.ts:327) |
|  | open again / reload | 2 | 18 | `Reload` (web/banner.ts:35); `The copy in the session is another one. Reload the file first.` (program/files/restore.rs:960) |
| to put on the disk | save | 19 | 150 | `Save as session…` (web/indexpanel.ts:279); `Save` (web/sessionspanel.ts:312); `The session cannot be saved: it has no folder for copies` (program/files/switch.rs:669) |
|  | write | 51 | 152 | `These records have too many fields for this, or too long nam…` (web/bulk.ts:46); `"{name}" is written {name\|/…/.test}({args})` (web/demo/queries/parser.ts:628); `The download cannot be written: {reason}` (program/failure.rs:53) |
|  | store | 8 | 13 | `Standard input cannot be stored: bigjson has stopped` (program/pipe.rs:60); `There is not enough space to store standard input` (program/pipe.rs:206); `The setting could not be stored: it cannot be written as JSON` (program/prefs.rs:133) |
|  | export | 21 | 140 | `Exported {count} record\|records[ to {path}][, {skipped} brok…` (web/bulk.ts:105); `Export, in the export dialog` (web/help.ts:45); `Export this list inside a JSON document, not its top, such a…` (program/cli.rs:167) |
|  | download | 14 | 17 | `There is not enough space for the download.` (web/bulk.ts:84); `There is not enough space for the download` (program/failure.rs:59); `The download cannot be written: its folder is a link` (program/server/download.rs:152) |
| to open a record | collapse, expand | 4 | 9 | `Collapse all` (web/layout.ts:98); `Expand all` (web/layout.ts:99) |
|  | fold, unfold | 3 | 23 | `Fold` (web/help.ts:35); `Unfold, fold` (web/help.ts:37); `Unfold a record fully` (web/help.ts:38) |
|  | open on its own | 1 | 0 | `Only an array or an object can be opened on its own.` (web/session.ts:956) |
| it did not work | cannot | 99 | 114 | `The download cannot be written.` (web/bulk.ts:88); `The secret for your sessions, {path}, cannot be used: {reason}` (program/folders.rs:142); `The session cannot be saved: its folder for copies is a link…` (program/saved_sessions/locked.rs:167) |
|  | could not | 8 | 3 | `Could not find this file. Browsers do not reveal where a dro…` (web/drop.ts:141); `The file could not be copied: the folder for copies is a lin…` (program/browse/upload.rs:110); `The setting could not be stored: it cannot be written as JSON` (program/prefs.rs:133) |
|  | was not, were not, did not | 10 | 28 | `Files that were not opened` (web/banner.ts:156); `The filter was not applied\|removed: the connection to bigjso…` (web/session.ts:133); `Whether the lists in {} are still where they were was not fo…` (program/files/restore.rs:488) |
|  | may not | 2 | 2 | `may not be read` (web/sidebar.ts:162); `You may not read {path}` (core/error.rs:114) |
|  | failed | 1 | 15 | `` The demo server failed on `{op}`: {error} `` (web/demo/server.ts:360) |
| a record that is not valid JSON | broken record | 7 | 41 | `Exported {count} record\|records[ to {path}][, {skipped} brok…` (web/bulk.ts:105); `All {outputs} output\|outputs of {looked} record\|records[ · {…` (web/bulk.ts:117); `The first {outputs} output\|outputs of {looked} record\|record…` (web/bulk.ts:120) |
|  | broken line | 6 | 19 | `broken lines` (web/filterbar.ts:542); `Broken lines` (web/suggestbar.ts:27); `false for broken lines` (web/demo/query.ts:76) |
|  | broken one | 1 | 5 | ` Left out {count} broken one\|ones and {count} that is\|are to…` (program/export/command.rs:327) |
|  | not valid JSON | 33 | 37 | `cannot be read` (web/sessionspanel.ts:40); `The session {name} cannot be read: it was made by a newer ve…` (program/saved_sessions/content.rs:355); `The session {name} cannot be read: {name} is not as expected…` (program/saved_sessions/entry.rs:25) |
| not in the result | left out | 9 | 50 | `Exported {count} record\|records[ to {path}][, {skipped} brok…` (web/bulk.ts:105); `None of the first {looked} record\|records gives an output[ ·…` (web/bulk.ts:119); `Broken records are left out` (web/bulk.ts:517) |
|  | not finished | 5 | 4 | `Exported {count} record\|records[ to {path}][, {skipped} brok…` (web/bulk.ts:105); `{outputs} output\|outputs so far, still looking for matching…` (web/bulk.ts:115); `All {outputs} output\|outputs of {looked} record\|records[ · {…` (web/bulk.ts:117) |
|  | too large to test | 1 | 7 | `{count} record\|records too large to test` (web/statusbar.ts:46) |
| over a limit | too long | 22 | 11 | `These records have too many fields for this, or too long nam…` (web/bulk.ts:46); `The names of these fields are too long for one query. Write…` (web/demo/queries/analysis.ts:251); `The filters of these stages are too long together` (web/demo/stages.ts:273) |
|  | too large | 7 | 24 | `{count} record\|records too large to test` (web/statusbar.ts:46); `"{number}" is too large for a number` (web/demo/queries/lexer.ts:236); `This regular expression is too large` (web/demo/queries/pattern.ts:9) |
|  | too many | 3 | 8 | `These records have too many fields for this, or too long nam…` (web/bulk.ts:46); `Too many lists are open in this tab. Close some files.` (program/files/hub.rs:357); `Too many requests of this tab are waiting` (program/session/tab.rs:181) |
|  | too much | 4 | 1 | ` Left out {count} broken one\|ones and {count} that is\|are to…` (program/export/command.rs:327); `This filter needs too much memory. Use fewer or simpler regu…` (program/files/conditions.rs:38); `The open filters need too much memory. Clear one of them first.` (program/files/conditions.rs:39) |
|  | at most | 12 | 91 | `This has {size} MiB. At most {limit} MiB can be copied.` (web/demo/handlers/record.ts:37); `A chain has at most {STAGE_DEPTH} stages` (web/demo/stages.ts:34); `A chain has at most {STAGE_DEPTH_MAX} stages` (program/session/chain.rs:28) |
|  | more than | 17 | 44 | `These records have more than 1,000 fields. Write a query wit…` (web/demo/queries/analysis.ts:238); `Open the JSON and JSONL files in this folder. Can be given m…` (program/cli.rs:301); `These are {0} files. Add --yes to open more than {SOURCE_FIL…` (program/server.rs:299) |
|  | The limit is | 2 | 3 | `This needs a message of {} bytes. The limit is {MESSAGE_MAX_…` (program/session/tab.rs:635); `This has {bytes} bytes. The limit is {limit} bytes.` (core/error.rs:143) |
| what a file or a value is | format | 10 | 84 | `Format` (web/bulk.ts:607); `Expected a type or format after "{is\|is not}"` (web/demo/query.ts:441); `FORMAT` (program/cli.rs:144) |
|  | type | 19 | 110 | `Existence and types` (web/filterbar.ts:504); `Type outliers` (web/suggestbar.ts:23); `Unknown type "{kind}".[ Did you mean "{name}"?]` (web/demo/query.ts:443) |
|  | kind | 4 | 150 | `Treat the given files as this kind` (program/cli.rs:78); `KIND` (program/cli.rs:79); `The session {name} cannot be read: {name} in its folder is a…` (program/saved_sessions.rs:542) |
| the text type | text | 33 | 529 | `The value must be JSON: text needs double quotes` (web/bulk.ts:52); `A text in quotes ends with its line. Write \n, or use backqu…` (web/demo/queries/lexer.ts:283); `Only the records that match this filter, written as in the f…` (program/cli.rs:128) |
|  | string | 7 | 97 | `latency_ms is string` (web/filterbar.ts:508); `{≈}{percent} of the strings look like {format}` (web/sidebar.ts:605); `Use is(x, "string") in place of typeof` (web/demo/queries/parser.ts:326) |
| where bigjson shows itself | page | 4 | 88 | `This request does not come from the page of bigjson, so it i…` (program/server/http.rs:31); `The page asks for each of them.` (program/server.rs:500); `Somebody else made this session. The page asks for each of t…` (program/server.rs:502) |
|  | tab | 9 | 100 | `TSV, a table with tabs` (web/bulk.ts:62); `The filter of this stage was changed in another tab` (web/stages.ts:131); `Too many requests of this tab are waiting` (program/session/tab.rs:181) |
|  | browser | 6 | 56 | `Could not find this file. Browsers do not reveal where a dro…` (web/drop.ts:141); `View, filter and edit very large JSON and JSONL files in the…` (program/cli.rs:45); `Write the records of a file, or what a query makes of them,…` (program/cli.rs:115) |
| the computer | disk | 9 | 50 | `This file changed on disk.` (web/banner.ts:36); `The other files stay on the disk as they are.` (web/sidebar.ts:131); `{:?} is {what:?} on disk` (program/files/watch.rs:337) |
|  | system | 4 | 21 | `The system lets bigjson open no more files` (program/files/restore.rs:1433); `The system lets bigjson open no more files, so {left_out} of…` (program/server.rs:698); `The system gives no random numbers: {error}` (program/server.rs:798) |
|  | drive | 1 | 2 | `The folder does not answer. The drive may be disconnected.` (program/server/work.rs:261) |

---

## Appendix B: where the demo server and the program differ

Demo paths are under `web/src/demo/`. The words of both sides were compared by reading the code; the two were not run.

| # | Demo | Program |
|---|---|---|
| 1 | fieldindexes.ts:40 `A list inside a record cannot be indexed.` | program/files/indexes.rs:917 the same, and `Go back to the file.` |
| 2 | handlers/export.ts:89, server.ts:325 `The request was stopped.` | core/error.rs:154, program/session/tab.rs:286 `This was cancelled` |
| 3 | handlers/export.ts:179 `` `{name}` is open here. Choose another name. `` | program/session/export.rs:187, without backquotes |
| 4 | handlers/export.ts:181 `` `{name}` exists. Replace it? `` | core/error.rs:160 `{path} exists`; the command adds `. Add --overwrite to replace it.` |
| 5 | handlers/file.ts:15 `` `{path}` is a folder. `` | core/error.rs:120 `{path} is a folder` |
| 6 | handlers/fs.ts:93 `` `{folder}` is not a folder `` | program/browse/paths.rs:59, without backquotes |
| 7 | handlers/fs.ts:94, server.ts:193 `` No file at `{path}` `` | core/error.rs:108, without backquotes |
| 8 | handlers/record.ts:22, handlers/view.ts:266 `This record is no longer there.` | core/error.rs:133 `There is no record or value at {place}` |
| 9 | handlers/record.ts:54 `This value is no longer there.` | the same line |
| 10 | handlers/record.ts:37 `This has {size} MiB. At most {limit} MiB can be copied.` | core/error.rs:143 `This has {bytes} bytes. The limit is {limit} bytes.` |
| 11 | handlers/view.ts:235 `This list or object is no longer there.` | core/error.rs:140 `This list is no longer there` |
| 12 | server.ts:186 `This file is not open.` | program/files.rs:1331 `This {what} is not open` |
| 13 | server.ts:289 `This view is not open.` | the same line, with `list` |
| 14 | sessions.ts:200 and :300 `No session is open.` | program/session/saved.rs:1038 the same, and `Save the open files as a session first.` |
| 15 | sessions.ts:302 `` `move` needs one file and its `path`. `` | program/session/saved.rs:1162 `` `path` is there only with `move`, which is for one file `` |
| 16 | sessions.ts:306 `` `{path}` is not missing in this session. `` | program/session/saved.rs:411 `One of these files is not a missing file of this session` |
| 17 | sessions.ts:374 `` The session `{name}` is open. Leave it first. `` | program/saved_sessions.rs:372 `The session {name} is open` |
| 18 | sessions.ts:436 `There is no such session.` | program/saved_sessions.rs:868, without the full stop |
| 19 | sessions.ts:444 `` The session `{name}` is open in another bigjson. `` | program/saved_sessions.rs:664, without backquotes |
| 20 | sessions.ts:447 `` The session `{id}` cannot be read: its state is damaged `` | program/saved_sessions.rs:575 `The session {name} cannot be read: {reason}`. No reason has these words, and the demo shows the id |
| 21 | sessions.ts:459 `` There is a session `{name}` already `` | program/saved_sessions.rs:697, session/switch.rs:154, without backquotes |
| 22 | sessions.ts:464 `An export is running.` | program/files/switch.rs:103 `An export is running. Stop it and switch?` |
| 23 | query.ts:481 `Unknown field "{field}". Use $line, $bytes, $valid, $raw` | core/cond/parser.rs:372 the list also has `$key`, which the demo does not know |
| 24 | handlers/sessions.ts:18 `` missing field `session` `` | program/session/message.rs:72 the same behind `The message cannot be read: ` |
| 25 | server.ts:374 to :378 `The message is not valid JSON.` and two more | program/session/message.rs:72 `The message cannot be read: {reason}` |

**Only in the demo:** `The demo server keeps no copies.` (backend.ts:11) · `` The demo server reads `{name}` only as {kind}. `` (handlers/file.ts:19, handlers/reload.ts:8) · `` The demo server has no handler for `{op}`. `` (server.ts:345) · `` The demo server failed on `{op}`: {error} `` (server.ts:360) · `` There is no preference `{key}`. `` (handlers/prefs.ts:115) · four sentences about wrong values of a request (handlers/view.ts:119 to :127).

---

## Appendix C: exit codes and their sentences

| Code | Situation | Sentence | Place |
|---|---|---|---|
| 0 | `--help`, `--version` | the words of clap and of the help | program/cli.rs |
| 0 | ended by Ctrl+C or by the system | none, or what could not be written | program/server/program.rs:135 |
| 0 | `--sessions` | the lines, or `There are no sessions in {folder}` | program/server.rs:524 |
| 0 | `--clear-cache` alone | none | program/server/program.rs:44 |
| 0 | export done | `Wrote {count} records.` and what was left out | program/export/command.rs:307 |
| 1 | cannot start | `bigjson cannot start: {error}` | program/server/program.rs:68 and :104 |
| 1 | the port is in use | `Port {port} is in use. Choose another with --port.` | program/server.rs:292 |
| 1 | no port is free | `No port from 4190 to 4289 is free. Choose another with --port.` | program/server.rs:294 |
| 1 | no file was opened | each reason, then `None of the files can be opened.` | program/server.rs:297 |
| 1 | export: the file, or writing, fails | for example `{name} exists. Add --overwrite to replace it.` | program/export/command.rs:189 |
| 1 | export stopped by Ctrl+C | `Stopped.` or `Stopped. Nothing was written.` | program/export/command.rs:253 |
| 2 | nothing is piped in | `Nothing is piped into bigjson. For example: …` | program/server/program.rs:27 |
| 2 | too many files | `These are {count} files. Add --yes to open more than 100 at once.` | program/server.rs:299 |
| 2 | export: a wrong filter or query | `{option}: {message} (line {line}, column {column})` | program/export/command.rs:164 |
| 2 | a wrong option or name | the words of clap | program/cli.rs |

---

## Appendix D: texts of phases 3, 4 and 5

291 texts. "Place" is a line of the plan (`p3`, `p4`, `p5`), of the UI reference (`ui`) or of the design spec (`spec`). "exact": the words are given. "open": the plan leaves the words to the package; the situation stands in `[ ]`. The lines of `p3` are those of the branch `claude/plan-phase-3` on 2026-12-26.

| Phase | Place | Kind | Text | Words |
|---|---|---|---|---|
| 3 | p3:3977 | action | `Bulk edit` | exact |
| 3 | p3:3979 | label | `Pending changes` | exact |
| 3 | ui:586 | status | `{count} pending change(s)` | exact |
| 3 | ui:586 | status | `1 pending change` | exact |
| 3 | ui:590 | action | `Review` | exact |
| 3 | ui:591 | action | `Undo` | exact |
| 3 | ui:592 | action | `Redo` | exact |
| 3 | ui:593 | action | `Discard all` | exact |
| 3 | p3:3986 | action | `Cancel` | exact |
| 3 | ui:594 | action | `Save ⌘S` | exact |
| 3 | ui:594 | action | `Save Ctrl S` | exact |
| 3 | ui:598 | question | `Discard all changes?` | exact |
| 3 | ui:598 | question | `This drops {count} pending change(s) to {file}. The file on disk stays as it is.` | exact |
| 3 | ui:600 | status | `Writing a new copy… {percent}%` | exact |
| 3 | p3:5148 | notification | `Saved` | exact |
| 3 | ui:604 | title | `Changes` | exact |
| 3 | ui:604 | empty | `No pending changes. Double-click a value to edit it.` | exact |
| 3 | p3:5138 | action | `Show older` | exact |
| 3 | ui:608 | title | `Record {number} · {path}` | exact |
| 3 | ui:608 | title | `Record {number} · whole record` | exact |
| 3 | ui:609 | title | `New record after {number} · {path}` | exact |
| 3 | ui:610 | title | `New record after {number}` | exact |
| 3 | ui:611 | title | `Record {number} · deleted` | exact |
| 3 | ui:612 | title | `Delete {count} records where` | exact |
| 3 | ui:613 | title | `Set {path} to {value} in {count} records where` | exact |
| 3 | ui:614 | title | `Remove {path} from {count} records where` | exact |
| 3 | ui:615 | title | `Rename {path} to {name} in {count} records where` | exact |
| 3 | ui:619 | action | `Go to this record` | exact |
| 3 | ui:619 | action | `Revert this change` | exact |
| 3 | ui:619 | hint | `Revert` | exact |
| 3 | ui:656 | hint | `Has pending changes` | exact |
| 3 | ui:517 | error | `Not valid JSON. Text needs double quotes, as in "warn".` | exact |
| 3 | ui:873 | reader | `New value as JSON` | exact |
| 3 | ui:874 | reader | `Record as JSON` | exact |
| 3 | ui:556 | status | `Valid JSON` | exact |
| 3 | ui:556 | error | `Not valid JSON: {message}` | exact |
| 3 | ui:556 | action | `Apply` | exact |
| 3 | ui:522 | notification | `Wait until the save is done` | exact |
| 3 | ui:522 | notification | `Restore the record before editing it` | exact |
| 3 | ui:533 | action | `Edit` | exact |
| 3 | ui:533 | notification | `Zoom in to edit this list` | exact |
| 3 | ui:534 | action | `Restore` | exact |
| 3 | ui:544 | action | `Edit record as JSON` | exact |
| 3 | ui:545 | action | `Insert record below` | exact |
| 3 | p3:5066 | action | `Insert record above` | exact |
| 3 | ui:546 | action | `Duplicate record` | exact |
| 3 | ui:547 | action | `Delete record` | exact |
| 3 | ui:547 | action | `Restore record` | exact |
| 3 | p3:5066 | action | `Rename key…` | exact |
| 3 | p3:5087 | label | [label/title of the field beside a member's line that asks for its new name] | open |
| 3 | p3:5105 | error | [note at the rename field: the new name is there already (server: "There is a member with this name already") or is refused] | open |
| 3 | ui:284 | label | `new` | exact |
| 3 | ui:580 | status | `no longer matches` | exact |
| 3 | ui:580 | hint | `Stays listed until the filter is applied again` | exact |
| 3 | p3:5044 | reader | `new record` | exact |
| 3 | p3:5044 | reader | `deleted` | exact |
| 3 | ui:565 | notification | `Duplicated below` | exact |
| 3 | ui:567 | notification | `A bulk change deletes this record. Revert it in Review` | exact |
| 3 | ui:625 | action | `Set a field…` | exact |
| 3 | ui:625 | action | `Remove a field…` | exact |
| 3 | ui:625 | action | `Rename a field…` | exact |
| 3 | ui:625 | action | `Delete matching records…` | exact |
| 3 | ui:625 | action | `Export matching records…` | exact |
| 3 | p3:5192 | hint | `Apply a filter first` | exact |
| 3 | ui:631 | title | `Delete matching records` | exact |
| 3 | ui:632 | title | `Set a field` | exact |
| 3 | ui:633 | title | `Remove a field` | exact |
| 3 | ui:634 | title | `Rename a field` | exact |
| 3 | ui:627 | label | `Where {filter}` | exact |
| 3 | ui:632 | label | `Field` | exact |
| 3 | ui:632 | placeholder | `user.plan` | exact |
| 3 | ui:632 | label | `Value as JSON` | exact |
| 3 | ui:632 | placeholder | `"pro", 12, true, null` | exact |
| 3 | ui:634 | label | `New name` | exact |
| 3 | ui:634 | placeholder | `tier` | exact |
| 3 | ui:627 | status | `{count} records affected` | exact |
| 3 | ui:627 | status | `≈{count} records affected, still counting` | exact |
| 3 | ui:627 | label | `The record` | exact |
| 3 | ui:627 | label | `First {count} records` | exact |
| 3 | ui:627 | label | `Record {number}` | exact |
| 3 | ui:632 | status | `(missing)` | exact |
| 3 | ui:627 | action | `Add to pending changes` | exact |
| 3 | ui:636 | error | `Expected a field path such as user.email` | exact |
| 3 | ui:636 | error | `The new name is one word, without dots or brackets` | exact |
| 3 | ui:636 | error | `The value must be JSON: text needs double quotes` | exact |
| 3 | ui:639 | notification | `Added to pending changes` | exact |
| 3 | p3:5196 | status | `Still counting` | exact |
| 3 | p3:5196 | error | `The count was stopped. Apply the filter again.` | exact |
| 3 | p3:5198 | warning | `{count} broken records stay as they are` | exact |
| 3 | p3:255 | warning | [bulk dialog says how many records above 64 MiB stay as they are (decision 17); p3:5198 covers "broken and too large ones" with the sentence "N broken records stay as they are"] | open |
| 3 | ui:769 | help | `Edit the current value` | exact |
| 3 | ui:769 | help | `Edit a value` | exact |
| 3 | ui:769 | help | `Save` | exact |
| 3 | p3:183 | error | `This version of bigjson cannot do this yet.` | exact |
| 3 | p3:244 | error | `This list is not in the file yet. Save to open it.` | exact |
| 3 | p3:247 | error | `There is a member with this name already` | exact |
| 3 | p3:1049 | error | `Not valid JSON: {parser_error}` | exact |
| 3 | p3:1058 | error | `This record is not valid JSON. Edit it as a whole.` | exact |
| 3 | p3:1061 | error | `A new member needs a name. Edit the record around it.` | exact |
| 3 | p3:1064 | error | `This file holds one single value, so there is no place for another one` | exact |
| 3 | p3:1067 | error | `This change is no longer pending` | exact |
| 3 | p3:1071 | error | `There are too many bulk changes. Save, or discard some.` | exact |
| 3 | p3:1075 | error | `There is no room for more pending changes. Save, or discard some.` | exact |
| 3 | p3:399 | error | `Saving needs about {needed} bytes, and {free} are free` | exact |
| 3 | p3:413 | error | `Another program has this file open` | exact |
| 3 | p3:407 | error | [cannot_replace: a whole sentence for each reason: hard links, not a regular file, write-protected, not writable by this user, folder takes no new file] | open |
| 3 | p3:4504 | error | [cannot_replace for hard links, begins "This file has {count} names…"] | open |
| 3 | p3:312 | error | `Saving in place was never tried on Windows. Use Save as.` | exact |
| 3 | p3:288 | error | [Save as onto the file's own path; the plan quotes "Use Save"] | open |
| 3 | p3:288 | error | [Save as onto a file that is open in bigjson] | open |
| 3 | p3:289 | error | [cannot_replace for a copy bigjson made (dropped file without or with a session, piped data, session copy): the Save as dialog shows the reason; package g2 decides a sentence for each kind] | open |
| 3 | p3:2316 | error | [too_large: a text above 1 MiB, a duplicate above 16 MiB, a record with more than 1,000,000 changed places] | open |
| 3 | p3:5061 | error | [value above 1 MiB cannot be edited in place: refused with the limit] | open |
| 3 | p3:5098 | error | [JSON editor: text above 1 MiB, Apply off with the size and the limit] | open |
| 3 | p3:5104 | error | [record above 1 MiB refused before it is asked for; contains "Edit single values"] | open |
| 3 | p3:2490 | error | `{file} has 1 pending change, which would be lost` | exact |
| 3 | p3:2490 | error | `{file} has {count} pending changes, which would be lost` | exact |
| 3 | p3:2537 | question | `{file} has pending changes. Drop them and switch?` | exact |
| 3 | p3:2538 | question | `{file} and 1 other file have pending changes. Drop them and switch?` | exact |
| 3 | p3:2539 | question | `{file} and {count} other files have pending changes. Drop them and switch?` | exact |
| 3 | p3:275 | question | [leaving a session with changes: busy, names of the files; new sentence when something else would be lost now] | open |
| 3 | p3:4905 | error | [leaving while saving: busy, begins "{file} is being saved…"] | open |
| 3 | p3:4906 | question | [one sentence that tells of a running export and of pending changes together] | open |
| 3 | p3:4909 | error | [code unsaved: the open session cannot be written; message names both reasons] | open |
| 3 | p3:5165 | title | [own title of the dialog for code unsaved] | open |
| 3 | p3:283 | question | `{file} is still being written to. What is added after the save is lost if that program keeps the file open.` | exact |
| 3 | p3:5150 | action | `Save anyway` | exact |
| 3 | p3:282 | warning | `Another program still writes to the old {file}. What it writes is not in the saved file.` | exact |
| 3 | p3:5154 | action | `Close` | exact |
| 3 | p3:5162 | title | `Close {file}?` | exact |
| 3 | p3:5162 | question | `It has {count} pending changes. They will be lost.` | exact |
| 3 | ui:660 | action | `Close without saving` | exact |
| 3 | p3:5162 | question | [one close question for several files: names of the first three and "and {count} more"] | open |
| 3 | p3:5163 | title | `Read {file} again?` | exact |
| 3 | p3:5163 | action | `Drop changes and reload` | exact |
| 3 | p3:5151 | title | [dialog Save as: title, path field and buttons; action name "Save as"] | open |
| 3 | p3:2318 | question | `{file} exists. Replace it?` | exact |
| 3 | p3:5156 | error | [Save as with an empty path] | open |
| 3 | p3:5149 | title | [dialog for each save failure of spec 17 (changed, no_space, cannot_replace, locked, write_failed) and its buttons] | open |
| 3 | spec:1433 | error | `The file changed since it was opened` | exact |
| 3 | spec:1437 | error | `Your file is unchanged and your changes are still pending` | exact |
| 3 | p3:5149 | action | `Save as` | exact |
| 3 | p3:5168 | action | `Save as…` | exact |
| 3 | spec:1423 | action | `Export pending changes` | exact |
| 3 | p3:5167 | warning | [banner of a changed file with pending changes: they cannot be applied to the changed file] | open |
| 3 | p3:4974 | warning | [a draft in the JSON editor is dropped after a save because its record has no new id] | open |
| 3 | p3:4975 | notification | `Pending changes are lost.` | exact |
| 3 | spec:1443 | error | `bigjson stopped. Pending changes are lost.` | exact |
| 3 | p3:5058 | notification | [inline field closes because another tab deleted the record, discarded all or saved] | open |
| 3 | p3:5101 | error | [JSON editor: server refuses (e.g. record deleted in another tab), sentence below the draft] | open |
| 3 | p3:5137 | notification | [drawer: the record or list a change leads to is gone] | open |
| 3 | p3:2316 | error | [change_refused from bulk.preview: path does not parse or value is no JSON] | open |
| 3 | p3:3059 | error | [change_refused: bulk change on a view of all records, or an action that cannot be read] | open |
| 3 | p3:4657 | error | [changed: a change on a file that was changed in place] | open |
| 3 | p3:297 | question | `{file} has pending changes. Press Ctrl+C again to quit without saving them.` | exact |
| 3 | p3:297 | question | `{file} is being saved. Press Ctrl+C again to stop that and quit.` | exact |
| 3 | p3:4897 | output | [quit question with more than 10 files: first 10 names, then "and 2 more"; wording for several files] | open |
| 3 | p3:4752 | output | `{file}.changes.json` | exact |
| 3 | p3:56 | output | [README: pending changes, what Save keeps, kill, export, Save never run on Windows/macOS, late writers] | open |
| 4 | p4:1928 | label | `Mode` | exact |
| 4 | p4:1928 | action | `Filter` | exact |
| 4 | p4:1928 | action | `Schema check` | exact |
| 4 | p4:1937 | label | `Which records` | exact |
| 4 | p4:1938 | action | `Violations` | exact |
| 4 | p4:1938 | action | `Matches` | exact |
| 4 | p4:1940 | hint | `Show every kind` | exact |
| 4 | p4:1943 | action | `Edit schema` | exact |
| 4 | ui:466 | status | `Reading a sample…` | exact |
| 4 | p4:2771 | label | `Inferred schema · {count} fields` | exact |
| 4 | p4:2771 | label | `Edited schema · {count} fields` | exact |
| 4 | p4:2771 | label | `Inferred schema · {count} fields, partly` | exact |
| 4 | p4:2772 | status | `{count} with violations · {percent}%` | exact |
| 4 | p4:2772 | status | `{count} match · {percent}%` | exact |
| 4 | p4:2772 | status | `{count} so far` | exact |
| 4 | p4:2772 | status | `{count} with {kind} · {percent}%` | exact |
| 4 | p4:2773 | status | `{count} with violations · {percent}% · counted in {seconds} s` | exact |
| 4 | ui:707 | status | `{count} match · {percent}% · counted in {seconds} s` | exact |
| 4 | p4:2773 | status | `{count} too large to test` | exact |
| 4 | ui:504 | title | `Schema` | exact |
| 4 | ui:506 | status | `Valid schema` | exact |
| 4 | ui:506 | action | `Reset to inferred` | exact |
| 4 | p4:2774 | help | `Draft 2020-12, with "format" checked. Other drafts are read as 2020-12. Unknown formats, idn-email and idn-hostname are not checked. References to other files or URLs are not followed.` | exact |
| 4 | p4:2774 | help | `Made from a sample of {count} records.` | exact |
| 4 | ui:507 | label | `{field} · {keyword}` | exact |
| 4 | ui:507 | label | `not valid JSON` | exact |
| 4 | ui:507 | empty | `Counting…` | exact |
| 4 | ui:507 | empty | `Every record counted so far fits the schema.` | exact |
| 4 | p4:2776 | label | `other kinds` | exact |
| 4 | p4:2776 | hint | `Only the first 1,000 kinds are counted one by one` | exact |
| 4 | p4:2815 | error | `too long to edit here` | exact |
| 4 | p4:2726 | error | [schema above 1 MiB (counted in UTF-8) is refused in the page before any request] | open |
| 4 | p4:2705 | notification | [schema.infer fails (io, lost connection, container_gone): the reason is told] | open |
| 4 | ui:314 | empty | `No record breaks the schema` | exact |
| 4 | ui:314 | empty | `No record fits the schema` | exact |
| 4 | p4:2854 | empty | `No record is of this kind` | exact |
| 4 | ui:314 | action | `Back to the filter` | exact |
| 4 | p4:2857 | hint | `leaves the schema check` | exact |
| 4 | p4:2859 | title | `Export matching records` | exact |
| 4 | p4:2859 | label | `In {chain}` | exact |
| 4 | p4:2859 | label | `Records that break the schema` | exact |
| 4 | p4:2859 | label | `Records that fit the schema` | exact |
| 4 | p4:2859 | label | `Records of the kind {kind}` | exact |
| 4 | p4:2859 | help | `The records are written without the reasons.` | exact |
| 4 | p4:2859 | output | `{file}.filtered.jsonl` | exact |
| 4 | ui:479 | reader | `{path}: {message}` | exact |
| 4 | p4:2840 | status | `{message}; {message}` | exact |
| 4 | p4:223 | status | `too much to look at here to say what is wrong` | exact |
| 4 | p4:2847 | reader | [reason cut at 45 % of width: whole text as tooltip and for screen readers] | open |
| 4 | p4:344 | status | `nothing is allowed here` | exact |
| 4 | p4:345 | status | `expected {type}, got {actual}` | exact |
| 4 | p4:345 | status | `expected {type} or {type}, got {actual}` | exact |
| 4 | p4:346 | status | `not one of {values}` | exact |
| 4 | p4:346 | status | `not one of {values}, …` | exact |
| 4 | p4:347 | status | `expected {value}` | exact |
| 4 | p4:348 | status | `not a valid {format}` | exact |
| 4 | p4:349 | status | `shorter than {count} characters` | exact |
| 4 | p4:349 | status | `longer than {count} characters` | exact |
| 4 | p4:350 | status | `does not match {pattern}` | exact |
| 4 | p4:351 | status | `less than {number}` | exact |
| 4 | p4:351 | status | `not more than {number}` | exact |
| 4 | p4:351 | status | `more than {number}` | exact |
| 4 | p4:351 | status | `not less than {number}` | exact |
| 4 | p4:351 | status | `not a multiple of {number}` | exact |
| 4 | p4:352 | status | `fewer than {count} items` | exact |
| 4 | p4:352 | status | `more than {count} items` | exact |
| 4 | p4:352 | status | `two items are the same` | exact |
| 4 | p4:354 | status | `fewer than {count} items fit "contains"` | exact |
| 4 | p4:354 | status | `more than {count} items fit "contains"` | exact |
| 4 | p4:355 | status | `fewer than {count} members` | exact |
| 4 | p4:355 | status | `more than {count} members` | exact |
| 4 | p4:356 | status | `missing "{name}"` | exact |
| 4 | p4:357 | status | `missing "{name}", because there is "{other}"` | exact |
| 4 | p4:358 | status | `unexpected "{name}"` | exact |
| 4 | p4:359 | status | `the name "{name}" is not allowed` | exact |
| 4 | p4:362 | status | `fits none of the schemas in "anyOf"` | exact |
| 4 | p4:363 | status | `fits none of the schemas in "oneOf"` | exact |
| 4 | p4:363 | status | `fits more than one of the schemas in "oneOf"` | exact |
| 4 | p4:364 | status | `fits the schema in "not"` | exact |
| 4 | p4:366 | status | `unexpected item` | exact |
| 4 | p4:344 | label | `{path} · not allowed` | exact |
| 4 | p4:211 | label | `{path} · {keyword}` | exact |
| 4 | p4:211 | label | `. · type` | exact |
| 4 | p4:374 | error | `Not valid JSON: {reason} (line {line}, column {column})` | exact |
| 4 | p4:375 | error | `Not a valid schema: {place} {reason}` | exact |
| 4 | p4:376 | error | `` References to other files or URLs are not followed: `{reference}` `` | exact |
| 4 | p4:378 | error | `Not a valid schema: a schema is a JSON object` | exact |
| 4 | p4:201 | error | `Not a valid schema: #/items must be a schema` | exact |
| 4 | p4:2124 | error | `#/type names a type that is not there` | exact |
| 4 | p4:2124 | error | `#/minimum must be a number` | exact |
| 4 | p4:2124 | error | `#/minLength must be a whole number from 0` | exact |
| 4 | p4:2124 | error | `#/anyOf must be a list of schemas` | exact |
| 4 | p4:2124 | error | `#/pattern is a regular expression that is too large` | exact |
| 4 | p4:2124 | error | `#/allOf/3/pattern is one regular expression too many: a schema has at most 100` | exact |
| 4 | p4:2124 | error | `#/$ref leads to nothing` | exact |
| 4 | p4:2124 | error | `#/properties/a leads back to itself` | exact |
| 4 | p4:2338 | error | [the other refusal sentences of the Schema reference: wording of a pattern that the regex crate refuses, limits of patterns (8 KiB, 16 KiB), etc.] | open |
| 4 | p4:2541 | error | `The open filters and schemas need too much memory. Close one of them first.` | exact |
| 4 | p4:2961 | error | [bulk change on a kind before the count is done: "the refusal of phase 3"] | open |
| 4 | p4:2963 | label | [drawer Changes: the "where" of a bulk change on a check: show, kind and the stages] | open |
| 4 | p4:2919 | output | [README part on the schema check with its limits; UI reference section 22] | open |
| 5 | p5:288 | action | `Unfold fully` | exact |
| 5 | p5:287 | help | [shortcuts dialog entry for "." and ",": next and previous value of a closed record; suggested words at p5:1378 "Next, previous value of the record; the row's actions are about it"] | open |
| 5 | p5:1378 | help | [shortcuts dialog: Shift Enter adds with "and"; suggested words "Add with `and`"] | open |
| 5 | p5:282 | reader | `bigjson` | exact |
| 5 | p5:298 | reader | `Record {number}, {path}: {value}` | exact |
| 5 | p5:298 | reader | `Record {number}, closed, {count} keys` | exact |
| 5 | p5:1020 | reader | `Record {number}, open, {count} keys` | exact |
| 5 | p5:1020 | reader | `{key}: "{value}"` | exact |
| 5 | p5:1020 | reader | [current line is a cut text: the first 100 characters] | open |
| 5 | p5:1020 | reader | `Record {number}, not valid JSON: …` | exact |
| 5 | p5:1020 | reader | `About record {number}` | exact |
| 5 | p5:1208 | reader | `Record {number}, edited` | exact |
| 5 | p5:1208 | reader | `Record {number}, deleted` | exact |
| 5 | p5:1208 | reader | `Record {number}, new` | exact |
| 5 | p5:1208 | reader | [the result of an undo] | open |
| 5 | p5:1208 | reader | [the progress of a save, at its begin and its end] | open |
| 5 | p5:264 | status | [a profile that looked at only 100,000 values of a record counts as partly: it says that fields may be missing] | open |
| 5 | p5:1053 | error | [session.save with a query of a place above 256 KiB: bad_request] | open |
| 5 | p5:1056 | log | [one log line: a starred history entry of 45 MiB in the settings file is dropped] | open |
| 5 | p5:1381 | output | `No free port from 4191 to 4290` | exact |
| 5 | p5:305 | output | [the link printed at start now uses port 4191 to 4290] | open |
| 5 | p5:139 | output | `Not built yet` | exact |
| 5 | p5:417 | output | [xtask measure/large/fuzz without the shipped program: how it is built; exit code 1] | open |
| 5 | p5:500 | output | [tables in docs/measurements/: title, machine, commit, build, day, rows] | open |
| 5 | p5:940 | output | [xtask fuzz: the two lines that install the toolchain and cargo-fuzz; a find and the line that runs it again] | open |
| 5 | p5:1106 | label | [hardening.yml: inputs large and fuzz_minutes; job says in words when less than 25 GB are free] | open |
| 5 | p5:1259 | output | [cargo xtask guide names what is wrong] | open |
| 5 | p5:1293 | output | `not run` | exact |
| 5 | p5:1280 | output | [npm/check.mjs: failures per check; THIRD-PARTY.txt] | open |
| 5 | p5:1237 | help | [README and docs/guide/*.md user guide] | open |
| 5 | p5:1273 | help | [docs/releasing.md] | open |

---

## Appendix E: the full inventory

Paths are short: `web/` is `web/src/`, `program/` is `crates/bigjson/src/`, `core/` is `crates/bigjson-core/src/`. In a text, `{name}` is a value, `a|b` are two forms, and `[…]` around words is a part that is not always there. "Defined in": `ui` the UI reference, `spec` the design spec, `cond` and `query` the two language references. "Test": the words stand in a test. Both columns come from a script (section 11).

### The page: 713 texts

| Place | Kind | Made | Text | Defined in | Test |
|---|---|---|---|---|---|
| web/backend.ts:38 | error | built | `bigjson refused the copy (status {status}).` | – | – |
| web/backend.ts:43 | error | inline | `The connection to bigjson was lost during the copy.` | – | – |
| web/banner.ts:11 | hint | built | `npx bigjson[ --session-dir={folder}][ --session={name}]` | ui, spec | yes |
| web/banner.ts:35 | action | inline | `Reload` | spec | yes |
| web/banner.ts:36 | warning | inline | `This file changed on disk.` | – | yes |
| web/banner.ts:38 | warning | inline | `This file was deleted. bigjson still shows what it had open.` | – | yes |
| web/banner.ts:63 | notification | inline | `Records were added.` | – | yes |
| web/banner.ts:64 | notification | plural | `{count} record\|records was\|were added.` | – | – |
| web/banner.ts:83 | action | inline | `Close` | ui | yes |
| web/banner.ts:83 | action | inline | `Close` | ui | yes |
| web/banner.ts:86 | hint | inline | `This file changed since the session was used. The place can differ.` | ui | yes |
| web/banner.ts:148 | action | inline | `Show them` | ui | yes |
| web/banner.ts:149 | action | inline | `Open them all` | ui | yes |
| web/banner.ts:156 | title | inline | `Files that were not opened` | – | yes |
| web/banner.ts:158 | action | inline | `Close` | ui | yes |
| web/banner.ts:176 | warning | plural | `This session was made by somebody else. {count} file\|files was\|were not opened.` | ui | yes |
| web/banner.ts:248 | status | inline | `Connecting again…` | – | yes |
| web/banner.ts:252 | error | inline | `bigjson stopped.` | spec | yes |
| web/banner.ts:254 | hint | inline | `Start it again with this session.` | ui | yes |
| web/banner.ts:255 | hint | built | `Start it again: {command}` | – | yes |
| web/banner.ts:289 | empty | inline | `This object has no members.` | – | – |
| web/banner.ts:290 | empty | inline | `This file has no records.` | – | yes |
| web/banner.ts:290 | empty | inline | `This list is empty.` | – | – |
| web/bulk.ts:44 | action | constant | `Start from the fields` | ui, spec, query | yes |
| web/bulk.ts:46 | error | constant | `These records have too many fields for this, or too long names. Write a query with those that you want.` | ui | yes |
| web/bulk.ts:52 | error | constant | `The value must be JSON: text needs double quotes` | ui, query | yes |
| web/bulk.ts:53 | hint | constant | `This query needs whole records and is slower` | ui | yes |
| web/bulk.ts:54 | hint | built | `The columns are the fields of the records. Start from the fields to choose them.[ A field that only few records have can be missing.]` | ui | yes |
| web/bulk.ts:56 | warning | constant | `Texts that begin with = + - @ can run as formulas in a spreadsheet` | ui | yes |
| web/bulk.ts:59 | label | constant | `JSONL, one record per line` | ui | yes |
| web/bulk.ts:60 | label | constant | `JSON array` | ui, spec | yes |
| web/bulk.ts:61 | label | constant | `CSV, a table with commas` | ui | yes |
| web/bulk.ts:62 | label | constant | `TSV, a table with tabs` | ui | yes |
| web/bulk.ts:84 | error | inline | `There is not enough space for the download.` | – | yes |
| web/bulk.ts:88 | error | inline | `The download cannot be written.` | – | yes |
| web/bulk.ts:105 | notification | plural | `Exported {count} record\|records[ to {path}][, {skipped} broken record\|records left out][, {failed} not finished[: the first is record {record}]][ before it was stopped]` | – | yes |
| web/bulk.ts:115 | status | plural | `{outputs} output\|outputs so far, still looking for matching records[ · {skipped} broken left out][ · {failed} not finished]` | ui | yes |
| web/bulk.ts:117 | status | plural | `All {outputs} output\|outputs of {looked} record\|records[ · {skipped} broken left out][ · {failed} not finished]` | ui, spec, cond, query | yes |
| web/bulk.ts:119 | status | plural | `None of the first {looked} record\|records gives an output[ · {skipped} broken left out][ · {failed} not finished]` | ui | yes |
| web/bulk.ts:120 | status | plural | `The first {outputs} output\|outputs of {looked} record\|records[ · {skipped} broken left out][ · {failed} not finished]` | ui, spec, cond, query | yes |
| web/bulk.ts:171 | action | inline | `Remove star` | ui | yes |
| web/bulk.ts:171 | reader | inline | `Star` | ui | yes |
| web/bulk.ts:172 | action | inline | `Remove star` | ui | yes |
| web/bulk.ts:172 | hint | inline | `Keep at the top` | ui | – |
| web/bulk.ts:183 | empty | inline | `Queries you use appear here.` | ui | yes |
| web/bulk.ts:188 | action | inline | `Clear history` | ui, spec | yes |
| web/bulk.ts:207 | reader | inline | `Recent queries` | spec | yes |
| web/bulk.ts:239 | label | inline | `All records` | ui, spec | yes |
| web/bulk.ts:256 | action | inline | `Leave them out` | ui | – |
| web/bulk.ts:257 | action | inline | `Write null` | ui, spec, query | – |
| web/bulk.ts:258 | action | inline | `Write this value` | ui, spec, query | – |
| web/bulk.ts:261 | reader | inline | `Value to write` | – | – |
| web/bulk.ts:267 | label | inline | `Preview` | ui, spec, cond | yes |
| web/bulk.ts:323 | action | inline | `Recent queries` | spec | yes |
| web/bulk.ts:323 | action | inline | `Recent queries` | spec | yes |
| web/bulk.ts:508 | status | plural | `{count} record\|records goes\|go into the query[ so far]` | ui | yes |
| web/bulk.ts:508 | status | plural | `{count} record\|records to export[ so far]` | ui, spec | yes |
| web/bulk.ts:516 | warning | plural | `{count} broken record is\|records are left out` | ui, spec | yes |
| web/bulk.ts:517 | warning | inline | `Broken records are left out` | spec | yes |
| web/bulk.ts:587 | label | inline | `Values that are not there` | ui | – |
| web/bulk.ts:595 | label | inline | `Write texts as they are` | ui, spec | yes |
| web/bulk.ts:595 | label | inline | `For Excel` | ui, spec | yes |
| web/bulk.ts:601 | label | built | `In {stages}` | – | yes |
| web/bulk.ts:603 | label | built | `Where {filter}` | ui, cond | – |
| web/bulk.ts:605 | label | inline | `All records` | ui, spec | yes |
| web/bulk.ts:607 | label | inline | `Format` | ui, spec | yes |
| web/bulk.ts:609 | label | inline | `Preview` | ui, spec, cond | yes |
| web/bulk.ts:611 | label | inline | `Write to` | ui | yes |
| web/bulk.ts:615 | action | inline | `Download` | ui | yes |
| web/bulk.ts:623 | action | inline | `Export` | ui, spec | yes |
| web/bulk.ts:631 | title | inline | `Export matching records` | ui | yes |
| web/bulk.ts:631 | title | inline | `Export records` | ui | yes |
| web/bulk.ts:634 | action | inline | `Cancel` | ui, spec | yes |
| web/bulk.ts:663 | status | inline | `Stopping…` | – | yes |
| web/bulk.ts:663 | status | inline | `Exporting…` | – | yes |
| web/bulk.ts:738 | error | built | `{name} is open here. Choose another name.` | – | yes |
| web/bulk.ts:742 | title | inline | `Replace the file` | spec | yes |
| web/bulk.ts:743 | question | built | `{name} exists. Replace it?` | spec | yes |
| web/bulk.ts:744 | action | inline | `Cancel` | ui, spec | yes |
| web/bulk.ts:744 | action | inline | `Replace` | – | yes |
| web/client.ts:127 | error | inline | `The connection to bigjson was lost.` | – | yes |
| web/completion.ts:8 | label | constant | `field` | ui, query | yes |
| web/completion.ts:9 | label | constant | `fn` | – | – |
| web/completion.ts:11 | label | constant | `op` | spec, query | yes |
| web/completion.ts:12 | label | constant | `val` | – | yes |
| web/completion.ts:14 | label | constant | `method` | – | yes |
| web/completion.ts:15 | label | constant | `query` | ui, spec, query | yes |
| web/completion.ts:48 | label | built | `{text}…` | – | – |
| web/completion.ts:81 | reader | inline | `Completions` | – | yes |
| web/dataview.ts:242 | status | built | `searching… {count} records checked` | ui | yes |
| web/dataview.ts:243 | status | inline | `reading the file…` | – | yes |
| web/dataview.ts:243 | status | inline | `searching…` | spec | yes |
| web/dataview.ts:309 | hint | built | `record {number} · {share}` | ui, spec, cond | yes |
| web/dataview.ts:327 | action | inline | `Search on` | – | yes |
| web/dataview.ts:341 | status | inline | `search stopped` | – | yes |
| web/dataview.ts:342 | status | built | `search stopped · {count} records checked` | – | yes |
| web/dataview.ts:377 | error | inline | `Something went wrong while filtering` | spec | yes |
| web/dataview.ts:377 | action | inline | `Try again` | ui, spec | yes |
| web/dataview.ts:379 | action | inline | `Search on` | – | yes |
| web/dataview.ts:383 | empty | inline | `No record matches the filter` | ui | yes |
| web/dataview.ts:383 | action | inline | `Clear the filter` | ui | yes |
| web/dataview.ts:397 | label | inline | `All records` | ui, spec | yes |
| web/dataview.ts:398 | action | built | `Back to {name}` | ui | yes |
| web/dataview.ts:399 | empty | inline | `No records are left at this stage` | ui, spec | yes |
| web/dom.ts:50 | label | built | `Ctrl [Shift ]{key}` | – | – |
| web/drop.ts:73 | status | built | `Locating {name} on disk…` | ui | – |
| web/drop.ts:84 | title | inline | `Opening the dropped file` | ui | yes |
| web/drop.ts:84 | title | built | `Opening {count} dropped files` | ui, spec | yes |
| web/drop.ts:87 | action | inline | `Done` | ui | yes |
| web/drop.ts:106 | status | built | `Opening {path}…` | – | – |
| web/drop.ts:117 | status | built | `Found: {path}` | ui | – |
| web/drop.ts:125 | placeholder | inline | `Paste its full path` | ui | yes |
| web/drop.ts:126 | reader | inline | `Full path` | ui | yes |
| web/drop.ts:141 | error | inline | `Could not find this file. Browsers do not reveal where a dropped file lives.` | ui | yes |
| web/drop.ts:142 | action | inline | `Open` | – | yes |
| web/drop.ts:149 | action | built | `Open a copy (needs {size} free)` | – | yes |
| web/drop.ts:152 | hint | inline | `Changes go to the copy, not to your file.` | – | yes |
| web/drop.ts:161 | status | inline | `Copying…` | – | – |
| web/drop.ts:162 | action | inline | `Cancel` | ui, spec | yes |
| web/drop.ts:189 | question | inline | `Several files fit. Choose one:` | – | – |
| web/drop.ts:193 | action | inline | `None of these` | – | yes |
| web/drop.ts:200 | status | built | `Found: {path}` | ui | – |
| web/drop.ts:204 | action | inline | `Open` | – | yes |
| web/drop.ts:205 | action | inline | `Not this file` | – | yes |
| web/files.ts:328 | label | built | `record {number}` | ui, spec, cond | yes |
| web/files.ts:330 | label | inline | `record` | ui, spec, cond | yes |
| web/filterbar.ts:21 | placeholder | constant | `Filter records, e.g. level == "error" and latency_ms > 500` | ui | yes |
| web/filterbar.ts:236 | error | built | `{message} (column {column})` | – | yes |
| web/filterbar.ts:272 | status | inline | `applying…` | – | yes |
| web/filterbar.ts:272 | hint | inline | `Enter to apply` | ui | yes |
| web/filterbar.ts:401 | action | inline | `Remove star` | ui | yes |
| web/filterbar.ts:401 | reader | inline | `Star` | ui | yes |
| web/filterbar.ts:402 | action | inline | `Remove star` | ui | yes |
| web/filterbar.ts:402 | hint | inline | `Keep at the top` | ui | – |
| web/filterbar.ts:413 | empty | inline | `Filters you use appear here.` | ui | yes |
| web/filterbar.ts:420 | action | inline | `Clear history` | ui, spec | yes |
| web/filterbar.ts:441 | reader | inline | `Recent filters` | ui | yes |
| web/filterbar.ts:462 | hint | inline | `Click to use, Shift-click to add with "and"` | ui | yes |
| web/filterbar.ts:472 | reader | inline | `Filter syntax` | ui | – |
| web/filterbar.ts:479 | help | constant | `Compare` | ui | yes |
| web/filterbar.ts:481 | help | constant | `level == "error"` | ui, spec, cond, query | yes |
| web/filterbar.ts:481 | help | constant | `equals` | ui, cond | – |
| web/filterbar.ts:482 | help | constant | `status != 200` | ui | yes |
| web/filterbar.ts:482 | help | constant | `is not, or is missing` | ui | – |
| web/filterbar.ts:483 | help | constant | `latency_ms > 500` | ui, cond | yes |
| web/filterbar.ts:483 | help | constant | `also >= < <=` | ui | – |
| web/filterbar.ts:484 | help | constant | `ts >= 2026-12-15` | ui, cond | yes |
| web/filterbar.ts:484 | help | constant | `dates need no quotes` | ui | – |
| web/filterbar.ts:488 | help | constant | `Text` | ui, cond, query | yes |
| web/filterbar.ts:490 | help | constant | `msg contains "timed out"` | ui | yes |
| web/filterbar.ts:490 | help | constant | `icontains ignores case` | ui | – |
| web/filterbar.ts:491 | help | constant | `path startswith "/v1/orders"` | ui | yes |
| web/filterbar.ts:491 | help | constant | `also endswith` | ui | – |
| web/filterbar.ts:492 | help | constant | `msg matches /time(d)? ?out/i` | ui, cond | yes |
| web/filterbar.ts:492 | help | constant | `regular expression` | ui, spec, cond, query | yes |
| web/filterbar.ts:493 | help | constant | `"connection reset"` | ui, cond | yes |
| web/filterbar.ts:493 | help | constant | `anywhere in the record` | ui | – |
| web/filterbar.ts:497 | help | constant | `Sets` | ui | yes |
| web/filterbar.ts:499 | help | constant | `status in [500, 502, 503]` | ui, cond | yes |
| web/filterbar.ts:499 | help | constant | `one of these` | ui, spec, cond, query | yes |
| web/filterbar.ts:500 | help | constant | `service not in ["auth"]` | ui | – |
| web/filterbar.ts:500 | help | constant | `none of these` | ui, spec | yes |
| web/filterbar.ts:504 | help | constant | `Existence and types` | ui | yes |
| web/filterbar.ts:506 | help | constant | `missing(trace_id)` | cond | yes |
| web/filterbar.ts:506 | help | constant | `also exists(…)` | ui | – |
| web/filterbar.ts:507 | help | constant | `user.plan == null` | ui | – |
| web/filterbar.ts:507 | help | constant | `present, but null` | ui | – |
| web/filterbar.ts:508 | help | constant | `latency_ms is string` | ui | – |
| web/filterbar.ts:508 | help | constant | `type of the value` | ui | – |
| web/filterbar.ts:509 | help | constant | `type(tags) == "array"` | ui | yes |
| web/filterbar.ts:509 | help | constant | `type as text` | ui | – |
| web/filterbar.ts:513 | help | constant | `Formats` | ui | yes |
| web/filterbar.ts:515 | help | constant | `not (user.email is email)` | ui, cond | – |
| web/filterbar.ts:515 | help | constant | `also uuid, date-time, url` | ui | – |
| web/filterbar.ts:516 | help | constant | `trace_id is not uuid` | ui | – |
| web/filterbar.ts:516 | help | constant | `also ipv4, json, int` | ui | – |
| web/filterbar.ts:520 | help | constant | `Arrays` | ui | yes |
| web/filterbar.ts:522 | help | constant | `items[*].price > 100` | ui | yes |
| web/filterbar.ts:522 | help | constant | `any element` | ui, cond | – |
| web/filterbar.ts:523 | help | constant | `any(items, price > 100 and qty >= 2)` | ui, cond | yes |
| web/filterbar.ts:523 | help | constant | `one element, both` | ui | – |
| web/filterbar.ts:524 | help | constant | `count(items, qty > 1) >= 2` | ui, cond | – |
| web/filterbar.ts:524 | help | constant | `how many elements` | ui, cond | – |
| web/filterbar.ts:525 | help | constant | `tags contains "beta"` | ui | yes |
| web/filterbar.ts:525 | help | constant | `holds this value` | ui | – |
| web/filterbar.ts:526 | help | constant | `len(tags) == 0` | ui | – |
| web/filterbar.ts:526 | help | constant | `length` | query | yes |
| web/filterbar.ts:530 | help | constant | `Combine` | ui | yes |
| web/filterbar.ts:532 | help | constant | `level == "warn" or level == "error"` | ui, cond | – |
| web/filterbar.ts:532 | help | constant | `either` | ui | yes |
| web/filterbar.ts:533 | help | constant | `not (level == "info")` | ui | yes |
| web/filterbar.ts:533 | help | constant | `opposite` | – | – |
| web/filterbar.ts:534 | help | constant | `(status >= 500 or latency_ms > 5000) and service == "api"` | ui | – |
| web/filterbar.ts:534 | help | constant | `group` | ui | yes |
| web/filterbar.ts:538 | help | constant | `Record info` | ui | yes |
| web/filterbar.ts:540 | help | constant | `$line > 500000` | ui, cond | – |
| web/filterbar.ts:540 | help | constant | `record number` | ui, spec, cond | yes |
| web/filterbar.ts:541 | help | constant | `$bytes > 900` | ui, cond | yes |
| web/filterbar.ts:541 | help | constant | `size of the record` | ui, cond, query | – |
| web/filterbar.ts:542 | help | constant | `$valid == false` | ui, cond | yes |
| web/filterbar.ts:542 | help | constant | `broken lines` | ui, spec, cond | yes |
| web/filterbar.ts:543 | help | constant | `$raw contains "retry"` | ui | – |
| web/filterbar.ts:543 | help | constant | `the raw text` | ui, cond | yes |
| web/filterbar.ts:547 | help | constant | `Calculate and names` | – | yes |
| web/filterbar.ts:549 | help | constant | `end_ms - start_ms > 1000` | – | yes |
| web/filterbar.ts:549 | help | constant | `numbers, with spaces around the minus` | – | – |
| web/filterbar.ts:550 | help | constant | `$key startswith "user_"` | cond | yes |
| web/filterbar.ts:550 | help | constant | `the name, in an object` | – | – |
| web/filterbar.ts:564 | status | built | `{count} so far` | ui, spec, query | yes |
| web/filterbar.ts:566 | status | built | `{count} match · {share}` | ui | yes |
| web/format.ts:17 | label | built | `{percent}%` | – | – |
| web/format.ts:19 | label | built | `<{smallest}%` | – | – |
| web/format.ts:20 | label | built | `>{number}%` | – | – |
| web/format.ts:27 | label | inline | `100%` | – | yes |
| web/format.ts:27 | label | built | `≈{percent}` | – | – |
| web/format.ts:34 | label | constant | `B` | – | yes |
| web/format.ts:34 | label | constant | `KB` | – | – |
| web/format.ts:34 | label | constant | `MB` | – | yes |
| web/format.ts:34 | label | constant | `GB` | – | yes |
| web/format.ts:34 | label | constant | `TB` | – | – |
| web/format.ts:44 | label | built | `{seconds} s` | – | – |
| web/help.ts:9 | help | constant | `Filter` | ui | – |
| web/help.ts:11 | help | constant | `Focus the filter` | ui | yes |
| web/help.ts:12 | help | constant | `Enter` | ui | yes |
| web/help.ts:12 | help | constant | `Apply the filter` | ui | yes |
| web/help.ts:13 | help | constant | `Tab` | ui | yes |
| web/help.ts:13 | help | constant | `Accept a completion` | ui | yes |
| web/help.ts:14 | help | constant | `Open completion` | ui | yes |
| web/help.ts:15 | help | constant | `Ctrl Space` | ui | yes |
| web/help.ts:15 | help | constant | `Open completion` | ui | yes |
| web/help.ts:16 | help | constant | `↑ ↓ Enter` | – | yes |
| web/help.ts:16 | help | constant | `Move in the completion list, accept` | – | yes |
| web/help.ts:17 | help | constant | `Esc` | ui | yes |
| web/help.ts:17 | help | constant | `Back to the applied filter` | ui | yes |
| web/help.ts:18 | help | constant | `N` | ui | yes |
| web/help.ts:18 | help | constant | `Make the filter a stage` | ui | yes |
| web/help.ts:19 | help | constant | `Apply and make it a stage` | ui | yes |
| web/help.ts:23 | help | constant | `Move` | ui | – |
| web/help.ts:25 | help | constant | `Previous, next line` | ui | yes |
| web/help.ts:26 | help | constant | `Space` | – | yes |
| web/help.ts:26 | help | constant | `Page down (Shift: up)` | ui | yes |
| web/help.ts:27 | help | constant | `PgUp PgDn` | ui | yes |
| web/help.ts:27 | help | constant | `Page up, down` | ui | yes |
| web/help.ts:28 | help | constant | `Home End` | ui | yes |
| web/help.ts:28 | help | constant | `First, last record` | ui | yes |
| web/help.ts:29 | help | constant | `G` | – | yes |
| web/help.ts:29 | help | constant | `Go to a record or percentage` | ui | yes |
| web/help.ts:30 | help | constant | `Backspace` | ui | yes |
| web/help.ts:30 | help | constant | `Back to the parent list` | ui | yes |
| web/help.ts:31 | help | constant | `T` | – | yes |
| web/help.ts:31 | help | constant | `The tree of stages` | ui | yes |
| web/help.ts:35 | help | constant | `Fold` | ui | – |
| web/help.ts:37 | help | constant | `Unfold, fold` | ui | yes |
| web/help.ts:38 | help | constant | `⌥ click` | ui | – |
| web/help.ts:38 | help | constant | `Alt click` | ui | yes |
| web/help.ts:38 | help | constant | `Unfold a record fully` | ui, spec | yes |
| web/help.ts:42 | help | constant | `General` | ui | – |
| web/help.ts:44 | help | constant | `Open files` | ui, spec | yes |
| web/help.ts:45 | help | constant | `Export, in the export dialog` | – | yes |
| web/help.ts:46 | help | constant | `Shift S` | ui | yes |
| web/help.ts:46 | help | constant | `All sessions` | ui | yes |
| web/help.ts:47 | help | constant | `I` | – | yes |
| web/help.ts:47 | help | constant | `Indexes of the container on screen` | – | yes |
| web/help.ts:48 | help | constant | `This list` | ui | yes |
| web/help.ts:49 | help | constant | `Shift click` | ui | yes |
| web/help.ts:49 | help | constant | `Add a condition with "and"` | ui | yes |
| web/help.ts:50 | help | constant | `Esc` | ui | yes |
| web/help.ts:50 | help | constant | `Close a menu, dialog or card` | – | yes |
| web/help.ts:51 | help | constant | `↑ ↓ Home End` | ui | yes |
| web/help.ts:51 | help | constant | `Move in a menu or the file list` | – | yes |
| web/help.ts:52 | help | constant | `Into the card of a field and back` | – | yes |
| web/help.ts:59 | title | inline | `Keyboard shortcuts` | ui | yes |
| web/help.ts:73 | action | inline | `Close` | ui | yes |
| web/indexpanel.ts:19 | hint | constant | `Indexes are kept in a session.` | ui | yes |
| web/indexpanel.ts:20 | hint | constant | `This file is small: filters on it are fast without an index.` | ui | yes |
| web/indexpanel.ts:21 | hint | constant | `A list inside a record cannot be indexed. Go back to the file.` | ui | yes |
| web/indexpanel.ts:23 | hint | built | `{max} fields are indexed. Delete one to add another.` | ui | yes |
| web/indexpanel.ts:24 | empty | constant | `Nothing is known about the indexes yet.` | – | yes |
| web/indexpanel.ts:26 | hint | constant | `An index makes filters on its field fast, also when the file is larger than your memory. Filters that search the whole record do not use it.` | – | – |
| web/indexpanel.ts:122 | label | built | `today, {time}` | – | – |
| web/indexpanel.ts:123 | label | built | `yesterday, {time}` | – | – |
| web/indexpanel.ts:131 | status | built | `building {percent}%[ · {size}]` | ui, spec | yes |
| web/indexpanel.ts:132 | status | built | `ready[ · {size}][ · {when}]` | ui | yes |
| web/indexpanel.ts:134 | status | built | `stopped at {percent}%[ · {size}]. The built part is used.` | ui | yes |
| web/indexpanel.ts:136 | error | inline | `The index could not be built.` | – | – |
| web/indexpanel.ts:163 | status | inline | `Indexed` | ui | yes |
| web/indexpanel.ts:165 | status | built | `Indexing {percent}%` | ui, spec | – |
| web/indexpanel.ts:170 | action | inline | `Index this field` | ui | yes |
| web/indexpanel.ts:181 | status | built | `indexing {path} {percent}%` | – | yes |
| web/indexpanel.ts:245 | label | inline | `Where each record starts` | ui, spec | yes |
| web/indexpanel.ts:249 | label | inline | `Records` | ui | – |
| web/indexpanel.ts:250 | label | inline | `Where each record starts` | ui, spec | yes |
| web/indexpanel.ts:258 | label | inline | `Field to index` | ui | yes |
| web/indexpanel.ts:259 | placeholder | inline | `Field to index` | ui | yes |
| web/indexpanel.ts:274 | action | inline | `Add` | – | yes |
| web/indexpanel.ts:279 | action | inline | `Save as session…` | ui, spec | yes |
| web/indexpanel.ts:281 | label | inline | `Fields` | ui, spec | – |
| web/indexpanel.ts:284 | action | inline | `Rebuild all…` | ui | yes |
| web/indexpanel.ts:288 | action | inline | `Close` | ui | yes |
| web/indexpanel.ts:288 | action | inline | `Close` | ui | yes |
| web/indexpanel.ts:291 | label | inline | `Indexes` | – | yes |
| web/indexpanel.ts:293 | title | inline | `Indexes` | – | yes |
| web/indexpanel.ts:313 | action | inline | `Storage…` | – | yes |
| web/indexpanel.ts:358 | hint | built | `{list} is indexed: {field} is a part of it.` | ui | yes |
| web/indexpanel.ts:371 | title | built | `Rebuild the indexes of {name}?` | ui | yes |
| web/indexpanel.ts:375 | hint | inline | `bigjson reads the whole file again. Do this when the file was changed and its records or counts look wrong.` | ui | yes |
| web/indexpanel.ts:378 | action | inline | `Cancel` | ui, spec | yes |
| web/indexpanel.ts:380 | action | inline | `Rebuild` | spec | yes |
| web/indexpanel.ts:403 | action | inline | `Stop` | – | yes |
| web/indexpanel.ts:406 | action | inline | `Go on` | ui, spec | yes |
| web/indexpanel.ts:409 | action | inline | `Delete` | ui | yes |
| web/indexpanel.ts:410 | reader | built | `More for {path}` | – | yes |
| web/indexpanel.ts:418 | reader | built | `More for {path}` | – | yes |
| web/indexpanel.ts:418 | hint | inline | `More` | ui | yes |
| web/indexpanel.ts:492 | status | built | `{count} of {max}` | – | yes |
| web/indexpanel.ts:550 | status | built | `{used} of {max} used` | ui, spec, cond, query | yes |
| web/indexpanel.ts:563 | notification | built | `{path} is indexed` | ui, spec | yes |
| web/layers.ts:211 | hint | inline | `Close` | ui | yes |
| web/layers.ts:211 | hint | inline | `Close` | ui | yes |
| web/lines.ts:114 | error | built | `Syntax error at byte {offset}: {reason}` | – | yes |
| web/lines.ts:155 | status | inline | `…` | ui, spec, cond, query | yes |
| web/lines.ts:186 | label | built | `{name}…` | – | – |
| web/lines.ts:289 | action | inline | `Zoom in to see all` | spec | yes |
| web/lines.ts:302 | status | inline | `reading…` | – | yes |
| web/lines.ts:409 | status | inline | `"…"` | spec, cond | yes |
| web/openfiles.ts:121 | reader | inline | `Path` | ui, spec | yes |
| web/openfiles.ts:128 | reader | inline | `Folder` | ui | – |
| web/openfiles.ts:132 | reader | inline | `Files` | spec | yes |
| web/openfiles.ts:136 | reader | inline | `Which files` | ui | – |
| web/openfiles.ts:137 | label | inline | `JSON files` | ui | – |
| web/openfiles.ts:138 | label | inline | `All files` | ui, spec | – |
| web/openfiles.ts:140 | label | inline | `Recent` | ui | – |
| web/openfiles.ts:151 | action | built | `Open {count} files` | ui, spec | yes |
| web/openfiles.ts:151 | action | inline | `Open file` | ui, spec | yes |
| web/openfiles.ts:221 | hint | built | `Only the first {count} entries are shown.` | – | – |
| web/openfiles.ts:374 | title | inline | `Open files` | ui, spec | yes |
| web/openfiles.ts:390 | action | inline | `Cancel` | ui, spec | yes |
| web/openfiles.ts:392 | action | inline | `Open file` | ui, spec | yes |
| web/paths.ts:45 | label | built | `{name}.filtered\|export.{format}` | – | – |
| web/queryfield.ts:21 | placeholder | constant | `Optional: what to make of each record, such as $.map(r => ({id: r.id}))` | ui | yes |
| web/queryfield.ts:76 | label | inline | `Query` | ui, query | yes |
| web/queryfield.ts:214 | error | built | `{message} (line {line}, column {column})` | ui, query | yes |
| web/render.ts:49 | status | built | `≈{estimate}` | – | – |
| web/render.ts:99 | status | inline | `[…]` | – | – |
| web/render.ts:104 | status | built | `{text}…` | – | – |
| web/render.ts:121 | action | inline | `Reopen as JSONL` | ui, spec | yes |
| web/render.ts:123 | status | built | `… +{size}` | – | – |
| web/render.ts:123 | action | inline | `Show more` | ui, spec | yes |
| web/render.ts:124 | status | built | `… +{size}` | – | – |
| web/render.ts:126 | status | plural | `{count} item\|items` | – | – |
| web/render.ts:126 | status | plural | `{count} key\|keys` | – | – |
| web/render.ts:129 | action | inline | `Copy value` | ui, spec | yes |
| web/render.ts:156 | status | built | `{text}…` | – | – |
| web/rowactions.ts:161 | hint | inline | `Filter by this` | ui | yes |
| web/rowactions.ts:161 | hint | inline | `Filter by this` | ui | yes |
| web/rowactions.ts:166 | hint | inline | `Copy value` | ui, spec | yes |
| web/rowactions.ts:166 | hint | inline | `Copy value` | ui, spec | yes |
| web/rowactions.ts:171 | hint | inline | `More` | ui | yes |
| web/rowactions.ts:171 | hint | inline | `More` | ui | yes |
| web/rowactions.ts:176 | reader | inline | `Actions for this line` | ui | yes |
| web/rowactions.ts:232 | hint | inline | `Click to use, Shift-click to add with "and"` | ui | yes |
| web/rowactions.ts:233 | empty | inline | `Click on a value in the record to filter by it.` | – | – |
| web/rowactions.ts:241 | reader | inline | `Filter by this` | ui | yes |
| web/rowactions.ts:246 | error | inline | `Zoom in to copy from this list` | ui | yes |
| web/rowactions.ts:280 | action | inline | `Copy path` | ui | yes |
| web/rowactions.ts:282 | action | inline | `Copy record as JSON` | ui | yes |
| web/rowactions.ts:295 | action | inline | `Zoom in` | ui, spec | yes |
| web/rowactions.ts:303 | hint | inline | `shows the stage above` | ui | yes |
| web/rowactions.ts:303 | hint | inline | `clears the filter` | ui | yes |
| web/rowactions.ts:304 | action | inline | `Show in context` | ui | yes |
| web/rowactions.ts:307 | reader | inline | `More` | ui | yes |
| web/session.ts:127 | error | constant | `The browser did not allow copying` | ui | yes |
| web/session.ts:128 | error | constant | `This part of the file is gone.` | – | yes |
| web/session.ts:129 | notification | constant | `This part is shown as soon as the file has been read so far.` | ui | yes |
| web/session.ts:133 | error | built | `The filter was not applied\|removed: the connection to bigjson was lost.` | – | yes |
| web/session.ts:134 | error | built | `The filter was not applied\|removed, because the records were opened again. Press Enter to apply\|remove it.` | – | yes |
| web/session.ts:689 | notification | built | `Session {name} was opened in another tab` | ui | yes |
| web/session.ts:956 | error | inline | `Only an array or an object can be opened on its own.` | – | yes |
| web/session.ts:963 | error | inline | `This can be opened as soon as the number of the record is known.` | – | – |
| web/session.ts:1521 | error | inline | `These records are not open.` | – | – |
| web/session.ts:1566 | error | inline | `No file is open.` | – | – |
| web/session.ts:1805 | notification | inline | `Copied` | – | yes |
| web/session.ts:1889 | label | built | `record {number}` | ui, spec, cond | yes |
| web/session.ts:1890 | label | inline | `record` | ui, spec, cond | yes |
| web/session.ts:1890 | label | built | `record ≈{estimate}` | – | yes |
| web/sessionspanel.ts:13 | error | constant | `A name has 1 to 64 characters, without / and \` | ui, spec | yes |
| web/sessionspanel.ts:14 | question | constant | `Data is still coming through the pipe. Save without it?` | ui | yes |
| web/sessionspanel.ts:28 | status | inline | `now` | ui | yes |
| web/sessionspanel.ts:29 | status | plural | `{count} minute\|minutes` | – | – |
| web/sessionspanel.ts:30 | status | plural | `{count} hour\|hours` | – | – |
| web/sessionspanel.ts:31 | status | plural | `{count} day\|days` | – | – |
| web/sessionspanel.ts:32 | status | plural | `{count} week\|weeks` | – | – |
| web/sessionspanel.ts:38 | status | constant | `open` | ui, spec | yes |
| web/sessionspanel.ts:39 | status | constant | `open elsewhere` | ui, spec | yes |
| web/sessionspanel.ts:40 | status | constant | `cannot be read` | ui, spec, query | yes |
| web/sessionspanel.ts:96 | error | built | `The session {name} is open in another bigjson.` | ui, spec | yes |
| web/sessionspanel.ts:117 | title | inline | `The session cannot be saved` | ui, spec | yes |
| web/sessionspanel.ts:117 | action | inline | `Switch anyway` | spec | yes |
| web/sessionspanel.ts:120 | title | inline | `Standard input is open` | ui | yes |
| web/sessionspanel.ts:122 | warning | inline | `Opening another session ends the reading.` | ui | yes |
| web/sessionspanel.ts:123 | warning | inline | `What was piped in is deleted. It cannot be opened again.` | ui | yes |
| web/sessionspanel.ts:125 | action | inline | `Switch` | – | yes |
| web/sessionspanel.ts:127 | title | inline | `An export is running` | ui, spec | yes |
| web/sessionspanel.ts:127 | warning | inline | `Opening another session stops it.` | ui | yes |
| web/sessionspanel.ts:127 | action | inline | `Stop it and switch` | ui, spec | yes |
| web/sessionspanel.ts:131 | action | inline | `Cancel` | ui, spec | yes |
| web/sessionspanel.ts:157 | notification | built | `Left {name}. Everything in it is saved.` | ui | yes |
| web/sessionspanel.ts:191 | action | inline | `Cancel` | ui, spec | yes |
| web/sessionspanel.ts:244 | label | inline | `Name` | ui, spec, cond | yes |
| web/sessionspanel.ts:255 | error | built | `There is a session {name} already` | ui, spec | yes |
| web/sessionspanel.ts:305 | title | inline | `Save as session` | ui, spec | yes |
| web/sessionspanel.ts:308 | hint | inline | `Remembers the open files, their filters and places.` | ui | yes |
| web/sessionspanel.ts:312 | action | inline | `Save` | ui | yes |
| web/sessionspanel.ts:317 | status | plural | `Copying {count} file\|files…` | – | yes |
| web/sessionspanel.ts:321 | notification | built | `Session {name} was saved` | ui, spec | yes |
| web/sessionspanel.ts:335 | action | inline | `Save without it` | ui | yes |
| web/sessionspanel.ts:350 | label | inline | `Start empty` | ui | – |
| web/sessionspanel.ts:362 | action | inline | `Save without it` | ui | yes |
| web/sessionspanel.ts:362 | action | inline | `Create` | – | yes |
| web/sessionspanel.ts:367 | label | inline | `Keep the open file` | – | – |
| web/sessionspanel.ts:367 | label | built | `Keep the {count} open files` | ui, spec | yes |
| web/sessionspanel.ts:373 | title | inline | `New session` | ui | yes |
| web/sessionspanel.ts:375 | action | inline | `Create` | – | yes |
| web/sessionspanel.ts:412 | title | inline | `Rename session` | ui | yes |
| web/sessionspanel.ts:414 | action | inline | `Rename` | ui | yes |
| web/sessionspanel.ts:419 | notification | built | `Renamed to {name}` | ui | – |
| web/sessionspanel.ts:433 | label | built | `{name} copy` | – | yes |
| web/sessionspanel.ts:435 | title | inline | `Duplicate session` | ui | yes |
| web/sessionspanel.ts:436 | hint | inline | `Indexes are built again when it is opened.` | ui | yes |
| web/sessionspanel.ts:437 | action | inline | `Duplicate` | – | – |
| web/sessionspanel.ts:456 | warning | plural | `It also deletes 1 copy\|{count} copies of data that came through a pipe. There is no other copy.` | – | – |
| web/sessionspanel.ts:461 | question | built | `Delete {name}?` | ui | yes |
| web/sessionspanel.ts:466 | warning | built | `This deletes the session, its filters, indexes and copies ({size}). Your files stay as they are.` | ui | yes |
| web/sessionspanel.ts:470 | action | inline | `Delete` | ui | yes |
| web/sessionspanel.ts:477 | notification | built | `Deleted {name}` | ui | – |
| web/sessionspanel.ts:487 | warning | inline | `It also deletes its copies. For data that came through a pipe there is no other copy.` | – | yes |
| web/sessionspanel.ts:521 | placeholder | inline | `Find a session` | ui | – |
| web/sessionspanel.ts:522 | placeholder | inline | `Find a session` | ui | – |
| web/sessionspanel.ts:527 | reader | inline | `Sessions` | – | yes |
| web/sessionspanel.ts:533 | title | inline | `Sessions` | – | yes |
| web/sessionspanel.ts:538 | action | inline | `New session…` | ui | yes |
| web/sessionspanel.ts:546 | action | inline | `Open` | – | yes |
| web/sessionspanel.ts:595 | action | inline | `Delete…` | ui | yes |
| web/sessionspanel.ts:597 | hint | inline | `leave it first` | ui | yes |
| web/sessionspanel.ts:614 | action | inline | `Open` | – | yes |
| web/sessionspanel.ts:615 | action | inline | `Rename…` | ui | yes |
| web/sessionspanel.ts:616 | action | inline | `Duplicate…` | – | yes |
| web/sessionspanel.ts:620 | reader | inline | `More` | ui | yes |
| web/sessionspanel.ts:637 | hint | inline | `More` | ui | yes |
| web/sessionspanel.ts:637 | hint | inline | `More` | ui | yes |
| web/sessionspanel.ts:657 | status | built | `{names}, …` | – | – |
| web/sessionspanel.ts:661 | status | plural | `{count} file\|files` | – | – |
| web/sessionspanel.ts:679 | empty | inline | `No sessions yet. A session remembers files, filters, places and indexes.` | ui | – |
| web/sessionspanel.ts:680 | empty | inline | `No matching session` | – | yes |
| web/sessionspanel.ts:728 | label | built | `In {path}` | – | yes |
| web/sessionspanel.ts:787 | label | inline | `No session` | ui, spec | yes |
| web/sessionspanel.ts:789 | hint | inline | `No session` | ui, spec | yes |
| web/sessionspanel.ts:790 | reader | built | `Session: {name\|none}` | – | – |
| web/sessionspanel.ts:792 | status | built | `Opening {name}…` | – | – |
| web/sessionspanel.ts:837 | action | inline | `Rename…` | ui | yes |
| web/sessionspanel.ts:838 | action | inline | `Duplicate…` | – | yes |
| web/sessionspanel.ts:839 | action | inline | `Leave the session` | ui | yes |
| web/sessionspanel.ts:842 | action | inline | `Save as session…` | ui, spec | yes |
| web/sessionspanel.ts:857 | action | inline | `New session…` | ui | yes |
| web/sessionspanel.ts:858 | action | inline | `All sessions…` | ui | yes |
| web/sessionspanel.ts:859 | action | inline | `Storage…` | – | yes |
| web/sessionspanel.ts:866 | reader | inline | `Session` | – | – |
| web/sidebar.ts:30 | label | constant | `str` | ui | yes |
| web/sidebar.ts:31 | label | constant | `num` | – | – |
| web/sidebar.ts:32 | label | constant | `int` | cond | yes |
| web/sidebar.ts:33 | label | constant | `bool` | query | yes |
| web/sidebar.ts:34 | label | constant | `arr` | – | yes |
| web/sidebar.ts:35 | label | constant | `obj` | – | yes |
| web/sidebar.ts:36 | label | constant | `null` | spec, cond, query | yes |
| web/sidebar.ts:41 | status | built | `{count} billion` | ui | – |
| web/sidebar.ts:70 | warning | built | `Its indexes ({size}) are deleted.` | – | yes |
| web/sidebar.ts:71 | warning | built | `The indexes of {count} of them ({size}) are deleted.` | ui | yes |
| web/sidebar.ts:89 | action | inline | `Cancel` | ui, spec | yes |
| web/sidebar.ts:98 | warning | inline | `The copy is deleted too. The file that you dropped stays as it is.` | ui | yes |
| web/sidebar.ts:99 | hint | inline | `The file stays as it is.` | ui | yes |
| web/sidebar.ts:101 | warning | plural | `Its indexes\|Its index\|Its {count} index\|indexes ({size}) is\|are deleted. {The file stays as it is.\|The copy is deleted too. The file that you dropped stays as it is.}` | ui, spec | yes |
| web/sidebar.ts:105 | question | plural | `Take {count} file\|files out of the session?` | ui | yes |
| web/sidebar.ts:106 | warning | built | `{sentence about the indexes} The files stay as they are.` | ui | yes |
| web/sidebar.ts:107 | action | inline | `Take out` | ui | yes |
| web/sidebar.ts:112 | question | built | `Take {name} out of the session?` | ui | yes |
| web/sidebar.ts:112 | action | inline | `Take out` | ui | yes |
| web/sidebar.ts:130 | hint | inline | `The other file stays on the disk as it is.` | ui | yes |
| web/sidebar.ts:131 | hint | inline | `The other files stay on the disk as they are.` | ui | – |
| web/sidebar.ts:136 | question | built | `Close {name}?` | ui | yes |
| web/sidebar.ts:136 | question | plural | `Close {name} and {count} other file\|files?` | ui, spec | yes |
| web/sidebar.ts:138 | warning | built | `{stopped}The copy of {name} is deleted. What was piped in cannot be opened again.` | ui | yes |
| web/sidebar.ts:142 | action | inline | `Close and delete` | ui, spec | yes |
| web/sidebar.ts:146 | question | built | `Close {count} files that were piped in?` | ui | yes |
| web/sidebar.ts:148 | question | plural | `Close {count} files that were piped in and {others} other file\|files?` | ui | yes |
| web/sidebar.ts:150 | warning | inline | `bigjson stops reading standard input.` | ui | yes |
| web/sidebar.ts:151 | warning | inline | `Their copies are deleted. What was piped in cannot be opened again.` | ui | yes |
| web/sidebar.ts:154 | action | inline | `Close and delete` | ui, spec | yes |
| web/sidebar.ts:160 | status | inline | `not opened: somebody else made this session` | ui | yes |
| web/sidebar.ts:161 | status | inline | `not found` | ui, spec | yes |
| web/sidebar.ts:162 | status | inline | `may not be read` | ui | yes |
| web/sidebar.ts:163 | status | inline | `outside the folders of --root` | ui | yes |
| web/sidebar.ts:180 | empty | inline | `No matching file` | ui | yes |
| web/sidebar.ts:193 | error | inline | `bigjson is still opening this file. Try again in a moment.` | – | – |
| web/sidebar.ts:201 | action | inline | `Open` | – | yes |
| web/sidebar.ts:201 | action | inline | `Try again` | ui, spec | yes |
| web/sidebar.ts:202 | action | inline | `Find it…` | ui | yes |
| web/sidebar.ts:204 | action | inline | `Take out of the session` | ui | yes |
| web/sidebar.ts:216 | hint | inline | `More` | ui | yes |
| web/sidebar.ts:216 | hint | inline | `More` | ui | yes |
| web/sidebar.ts:237 | hint | inline | `More` | ui | yes |
| web/sidebar.ts:237 | hint | inline | `More` | ui | yes |
| web/sidebar.ts:244 | action | inline | `Reopen as JSON` | ui, spec | yes |
| web/sidebar.ts:244 | action | inline | `Reopen as JSONL` | ui, spec | yes |
| web/sidebar.ts:250 | action | inline | `Close the others` | ui, spec | yes |
| web/sidebar.ts:253 | action | inline | `Indexes…` | – | yes |
| web/sidebar.ts:263 | reader | inline | `More` | ui | yes |
| web/sidebar.ts:267 | hint | inline | `Close` | ui | yes |
| web/sidebar.ts:357 | action | plural | `Close {count} file\|files` | ui | yes |
| web/sidebar.ts:373 | reader | built | `Close {name}` | ui | yes |
| web/sidebar.ts:381 | status | built | `indexing {percent}%` | – | yes |
| web/sidebar.ts:382 | status | built | `{count} records · {size}` | ui | yes |
| web/sidebar.ts:420 | empty | inline | `No matching field` | ui | yes |
| web/sidebar.ts:420 | status | inline | `Reading a sample…` | ui | yes |
| web/sidebar.ts:422 | hint | inline | `Only a part of the fields is listed.` | – | yes |
| web/sidebar.ts:442 | label | inline | `mix` | – | yes |
| web/sidebar.ts:478 | reader | built | `About {field}` | query | – |
| web/sidebar.ts:552 | action | built | `{path} is not null` | ui, cond | yes |
| web/sidebar.ts:552 | action | built | `exists({path})` | – | yes |
| web/sidebar.ts:552 | action | built | `missing({path})` | – | yes |
| web/sidebar.ts:590 | status | built | `≈{value}` | – | – |
| web/sidebar.ts:594 | label | constant | `minimum` | ui, cond | yes |
| web/sidebar.ts:595 | label | constant | `median` | ui | yes |
| web/sidebar.ts:596 | label | constant | `p95` | ui | yes |
| web/sidebar.ts:597 | label | constant | `maximum` | ui | yes |
| web/sidebar.ts:605 | hint | built | `{≈}{percent} of the strings look like {format}` | ui | – |
| web/sidebar.ts:617 | label | inline | `Types seen` | ui | yes |
| web/sidebar.ts:620 | label | inline | `In numbers` | ui | – |
| web/sidebar.ts:621 | label | inline | `Top values` | ui | yes |
| web/sidebar.ts:622 | label | inline | `Conditions` | ui, spec | yes |
| web/stagebar.ts:22 | label | built | `{text}…` | – | – |
| web/stagebar.ts:86 | status | inline | `…` | ui, spec, cond, query | yes |
| web/stagebar.ts:92 | label | inline | `All records` | ui, spec | yes |
| web/stagebar.ts:94 | hint | built | `The rest of {filter}` | ui, spec | yes |
| web/stagebar.ts:116 | hint | inline | `Make this filter a stage (N)` | ui | yes |
| web/stagebar.ts:126 | action | inline | `…` | ui, spec, cond, query | yes |
| web/stagebar.ts:160 | reader | inline | `Stages between` | ui | yes |
| web/stagebar.ts:177 | reader | built | `{count} more stages` | ui | yes |
| web/stagebar.ts:259 | status | built | `Editing {stage} · Enter changes it, Esc leaves it` | ui | yes |
| web/stages.ts:126 | label | inline | `the rest` | ui, spec, cond, query | yes |
| web/stages.ts:127 | label | built | `the rest of {name\|filter}` | ui, spec, cond, query | yes |
| web/stages.ts:130 | error | constant | `This stage is no longer there` | ui, spec | yes |
| web/stages.ts:131 | notification | constant | `The filter of this stage was changed in another tab` | ui | yes |
| web/stages.ts:132 | notification | constant | `The stages of this list are gone: the file has changed.` | ui | yes |
| web/stages.ts:153 | label | built | `{label}…` | – | – |
| web/stages.ts:387 | notification | built | `The stage {label} was deleted in another tab` | – | – |
| web/stagespanel.ts:95 | label | inline | `All records` | ui, spec | yes |
| web/stagespanel.ts:112 | hint | built | `The rest of {filter}` | ui, spec | yes |
| web/stagespanel.ts:138 | hint | inline | `More` | ui | yes |
| web/stagespanel.ts:138 | hint | inline | `More` | ui | yes |
| web/stagespanel.ts:154 | status | inline | `…` | ui, spec, cond, query | yes |
| web/stagespanel.ts:155 | reader | built | `{label}, count not known` | ui | yes |
| web/stagespanel.ts:155 | reader | plural | `{label}, {count} record\|records` | – | – |
| web/stagespanel.ts:361 | title | inline | `Rename the stage` | ui | yes |
| web/stagespanel.ts:366 | label | inline | `Name` | ui, spec, cond | yes |
| web/stagespanel.ts:367 | hint | inline | `Without a name it is shown by its filter` | ui, spec | yes |
| web/stagespanel.ts:371 | action | inline | `Cancel` | ui, spec | yes |
| web/stagespanel.ts:373 | action | inline | `Rename` | ui | yes |
| web/stagespanel.ts:405 | warning | built | `The {count} stages below it are deleted too.` | ui | yes |
| web/stagespanel.ts:406 | warning | inline | `The stage below it is deleted too.` | ui | yes |
| web/stagespanel.ts:407 | hint | inline | `The file stays as it is.` | ui | yes |
| web/stagespanel.ts:413 | question | built | `Delete {label}?` | ui | yes |
| web/stagespanel.ts:415 | action | inline | `Cancel` | ui, spec | yes |
| web/stagespanel.ts:415 | action | inline | `Delete` | ui | yes |
| web/stagespanel.ts:426 | action | inline | `Show` | – | yes |
| web/stagespanel.ts:429 | action | inline | `Rename…` | ui | yes |
| web/stagespanel.ts:430 | action | inline | `Edit the filter` | ui | yes |
| web/stagespanel.ts:431 | action | inline | `The rest` | ui, spec | yes |
| web/stagespanel.ts:434 | action | inline | `Copy as one filter` | ui, spec | yes |
| web/stagespanel.ts:436 | action | inline | `Delete…` | ui | yes |
| web/stagespanel.ts:439 | reader | inline | `More` | ui | yes |
| web/statusbar.ts:39 | status | built | `counting stopped at {percent}` | ui | yes |
| web/statusbar.ts:40 | status | built | `counting… {percent}%` | – | yes |
| web/statusbar.ts:43 | status | built | `{count} match` | – | yes |
| web/statusbar.ts:44 | status | built | `counted in {time}` | ui, spec, query | yes |
| web/statusbar.ts:46 | status | plural | `{count} record\|records too large to test` | spec, cond | yes |
| web/statusbar.ts:69 | status | inline | `Matches of the pattern are not marked` | – | yes |
| web/statusbar.ts:73 | action | inline | `Cancel` | ui, spec | yes |
| web/statusbar.ts:95 | status | plural | `{count} member\|members` | – | – |
| web/statusbar.ts:95 | status | plural | `{count} record\|records` | – | – |
| web/statusbar.ts:98 | status | built | `indexing {percent}%` | – | yes |
| web/statusbar.ts:98 | status | inline | `indexed` | – | yes |
| web/statusbar.ts:99 | status | inline | `indexed` | – | yes |
| web/statusbar.ts:100 | status | inline | `indexing` | – | yes |
| web/statusbar.ts:101 | status | built | `indexing {percent}%` | – | yes |
| web/statusbar.ts:112 | status | built | `member\|record ≈{estimate} · ` | – | – |
| web/statusbar.ts:121 | status | built | `Looking for record {number}…` | – | yes |
| web/statusbar.ts:142 | status | inline | `· index` | ui | yes |
| web/statusbar.ts:150 | hint | inline | `Answered from indexes` | – | yes |
| web/statusbar.ts:150 | hint | built | `Answered from the index\|indexes on {fields}` | ui | yes |
| web/statusbar.ts:185 | action | built | `Index {field}` | ui | yes |
| web/statusbar.ts:185 | action | built | `Index {count} fields` | ui, spec | yes |
| web/statusbar.ts:198 | placeholder | inline | `1204331, 60%, first or last` | ui | – |
| web/statusbar.ts:199 | reader | inline | `Go to record` | ui | yes |
| web/statusbar.ts:205 | hint | built | `A record number up to {count}, a percentage, first or last` | ui | yes |
| web/statusbar.ts:213 | error | inline | `Enter a number, a percentage, first or last` | ui | yes |
| web/statusbar.ts:225 | reader | inline | `Go to` | ui, spec | yes |
| web/storagepanel.ts:12 | label | constant | `Indexes not used for 30 days` | ui | yes |
| web/storagepanel.ts:13 | label | constant | `Index cache of files without a session` | ui | yes |
| web/storagepanel.ts:14 | label | constant | `Copies outside of sessions` | ui | yes |
| web/storagepanel.ts:43 | status | inline | `Adding up…` | ui | yes |
| web/storagepanel.ts:45 | label | inline | `Sessions` | – | yes |
| web/storagepanel.ts:56 | action | inline | `Clear` | ui | yes |
| web/storagepanel.ts:62 | title | inline | `Storage` | – | yes |
| web/storagepanel.ts:65 | action | inline | `Close` | ui | yes |
| web/storagepanel.ts:88 | question | built | `Delete the copies ({size})?` | – | yes |
| web/storagepanel.ts:89 | warning | inline | `Copies of dropped files are deleted. Your own files stay as they are.` | ui | yes |
| web/storagepanel.ts:91 | action | inline | `Cancel` | ui, spec | yes |
| web/storagepanel.ts:93 | action | inline | `Delete` | ui | yes |
| web/storagepanel.ts:119 | notification | built | `Freed {size}` | – | – |
| web/storagepanel.ts:138 | status | inline | `Clearing…` | – | yes |
| web/storagepanel.ts:138 | action | inline | `Clear` | ui | yes |
| web/storagepanel.ts:166 | action | inline | `Delete…` | ui | yes |
| web/storagepanel.ts:172 | action | inline | `Open` | – | yes |
| web/storagepanel.ts:182 | reader | inline | `More` | ui | yes |
| web/storagepanel.ts:191 | hint | inline | `More` | ui | yes |
| web/storagepanel.ts:191 | hint | inline | `More` | ui | yes |
| web/storagepanel.ts:218 | label | built | `indexes {size}` | – | yes |
| web/storagepanel.ts:219 | label | built | `copies {size}` | – | yes |
| web/storagepanel.ts:226 | label | built | `Indexes on fields: {size} of {max}` | ui | yes |
| web/storagepanel.ts:227 | label | built | `In {path}` | – | yes |
| web/suggestbar.ts:21 | label | constant | `Values` | ui, spec | yes |
| web/suggestbar.ts:22 | label | constant | `Missing fields` | ui | yes |
| web/suggestbar.ts:23 | label | constant | `Type outliers` | ui | – |
| web/suggestbar.ts:24 | label | constant | `Format outliers` | ui | – |
| web/suggestbar.ts:25 | label | constant | `Numbers` | ui | yes |
| web/suggestbar.ts:26 | label | constant | `Nulls and empties` | ui | – |
| web/suggestbar.ts:27 | label | constant | `Broken lines` | ui | yes |
| web/suggestbar.ts:28 | label | constant | `Large records` | ui, spec | – |
| web/suggestbar.ts:44 | status | built | `≈{value}` | – | – |
| web/suggestbar.ts:110 | hint | inline | `Click to use, Shift-click to add with "and"` | ui | yes |
| web/suggestbar.ts:125 | action | plural | `{count} item\|items · Zoom in` | ui | yes |
| web/suggestbar.ts:143 | status | inline | `Reading a sample…` | ui | yes |
| web/suggestbar.ts:153 | action | inline | `More…` | ui | yes |
| web/suggestbar.ts:191 | hint | built | `{count} more are not listed.` | – | yes |
| web/suggestbar.ts:194 | reader | inline | `All suggestions` | ui | yes |
| web/suggestbar.ts:201 | hint | inline | `Show suggestions` | ui | yes |
| web/suggestbar.ts:201 | hint | inline | `Hide suggestions` | ui | yes |
| web/topbar.ts:27 | action | inline | `All sessions…` | ui | yes |
| web/topbar.ts:50 | status | plural | `{count} file\|files` | – | – |
| web/topbar.ts:57 | label | inline | `Go on with` | ui | yes |
| web/topbar.ts:73 | empty | inline | `None of the files of this session could be opened` | ui | yes |
| web/topbar.ts:74 | empty | built | `{name} has no files yet` | ui | yes |
| web/topbar.ts:110 | label | built | `{name} · bigjson` | – | yes |
| web/topbar.ts:110 | label | inline | `bigjson` | spec | yes |
| web/topbar.ts:133 | label | built | `Ctrl O\|⌘O` | – | – |
| web/topbar.ts:134 | help | built | `npx bigjson big.jsonl` | ui, spec | – |
| web/layout.ts:40 | reader | constant | `Toggle sidebar` | ui | – |
| web/layout.ts:40 | hint | constant | `Toggle sidebar` | ui | – |
| web/layout.ts:41 | label | constant | `bigjson` | spec | yes |
| web/layout.ts:49 | action | constant | `Open…` | ui | – |
| web/layout.ts:50 | reader | constant | `Keyboard shortcuts` | ui | yes |
| web/layout.ts:50 | hint | constant | `Keyboard shortcuts` | ui | yes |
| web/layout.ts:51 | reader | constant | `Switch theme` | ui | – |
| web/layout.ts:51 | hint | constant | `Switch theme` | ui | – |
| web/layout.ts:55 | reader | constant | `Files and fields` | ui | – |
| web/layout.ts:55 | title | constant | `Files` | spec | yes |
| web/layout.ts:56 | reader | constant | `Open files` | ui, spec | yes |
| web/layout.ts:56 | hint | constant | `Open files` | ui, spec | yes |
| web/layout.ts:57 | placeholder | constant | `Find a file` | ui, spec | yes |
| web/layout.ts:57 | reader | constant | `Find a file` | ui, spec | yes |
| web/layout.ts:60 | hint | constant | `Drop files anywhere to open` | ui | – |
| web/layout.ts:62 | title | constant | `Stages` | spec | yes |
| web/layout.ts:65 | title | constant | `Fields` | ui, spec | – |
| web/layout.ts:66 | placeholder | constant | `Find a field` | ui | – |
| web/layout.ts:66 | reader | constant | `Find a field` | ui | – |
| web/layout.ts:62 | reader | constant | `Stages` | spec | yes |
| web/layout.ts:77 | reader | constant | `Filter` | ui | – |
| web/layout.ts:80 | reader | constant | `Clear the filter` | ui | yes |
| web/layout.ts:80 | hint | constant | `Clear` | ui | yes |
| web/layout.ts:81 | reader | constant | `Recent filters` | ui | yes |
| web/layout.ts:81 | hint | constant | `Recent filters` | ui | yes |
| web/layout.ts:82 | reader | constant | `Filter syntax` | ui | – |
| web/layout.ts:82 | hint | constant | `Filter syntax` | ui | – |
| web/layout.ts:84 | action | constant | `Next stage` | ui, spec | yes |
| web/layout.ts:85 | action | constant | `Export…` | – | yes |
| web/layout.ts:91 | label | constant | `Suggested` | – | – |
| web/layout.ts:93 | reader | constant | `Show or hide suggestions` | ui | – |
| web/layout.ts:93 | hint | constant | `Hide suggestions` | ui | yes |
| web/layout.ts:96 | reader | constant | `Place in the file` | ui | – |
| web/layout.ts:98 | reader | constant | `Collapse all` | ui | – |
| web/layout.ts:98 | hint | constant | `Collapse all` | ui | – |
| web/layout.ts:99 | reader | constant | `Expand all` | ui, spec | – |
| web/layout.ts:99 | hint | constant | `Expand all` | ui, spec | – |
| web/layout.ts:100 | reader | constant | `How deep records open` | ui | – |
| web/layout.ts:15 | action | constant | `1` | ui, spec, cond, query | yes |
| web/layout.ts:15 | action | constant | `2` | ui, spec, cond, query | yes |
| web/layout.ts:15 | action | constant | `3` | ui, spec, cond, query | yes |
| web/layout.ts:101 | action | constant | `All` | – | yes |
| web/layout.ts:104 | action | constant | `Colours` | ui | – |
| web/layout.ts:105 | action | constant | `Wrap` | ui | – |
| web/layout.ts:107 | reader | constant | `Records` | ui | – |
| web/layout.ts:109 | reader | constant | `No open files` | – | – |
| web/layout.ts:111 | empty | constant | `Drop JSON or JSONL files here` | ui | yes |
| web/layout.ts:112 | action | constant | `Open files…` | ui | yes |
| web/layout.ts:113 | empty | constant | `or run: {command}` | ui | yes |
| web/layout.ts:122 | action | constant | `Cancel` | ui, spec | yes |
| web/layout.ts:124 | hint | constant | `Go to a record` | ui | yes |
| web/layout.ts:127 | status | constant | `Drop to open` | ui | – |
| web/layout.ts:127 | status | constant | `JSON, JSONL, NDJSON · any size` | ui | – |
| web/index.html:6 | title | constant | `bigjson` | spec | yes |
| web/completion.ts:10 | label | constant | `$` | ui, cond, query | yes |
| web/completion.ts:13 | label | constant | `type` | ui, spec, cond | yes |
| web/banner.ts:66 | notification | built | `{file}: {notification}` | – | – |

### The demo server: 214 texts

| Place | Kind | Made | Text | Defined in | Test |
|---|---|---|---|---|---|
| web/demo/backend.ts:11 | error | inline | `The demo server keeps no copies.` | – | – |
| web/demo/fieldindexes.ts:38 | error | constant | `Indexes are kept in a session.` | ui | yes |
| web/demo/fieldindexes.ts:39 | error | constant | `This file is small: filters on it are fast without an index.` | ui | yes |
| web/demo/fieldindexes.ts:40 | error | constant | `A list inside a record cannot be indexed.` | ui | yes |
| web/demo/fieldindexes.ts:116 | error | inline | `Expected a field path such as user.email` | ui, cond | yes |
| web/demo/fieldindexes.ts:227 | error | inline | `16 fields are indexed. Delete one to add another.` | ui | yes |
| web/demo/handlers/export.ts:89 | error | inline | `The request was stopped.` | – | yes |
| web/demo/handlers/export.ts:121 | label | constant | `…` | ui, spec, cond, query | yes |
| web/demo/handlers/export.ts:179 | error | built | `` `{name}` is open here. Choose another name. `` | – | – |
| web/demo/handlers/export.ts:181 | question | built | `` `{name}` exists. Replace it? `` | spec | – |
| web/demo/handlers/file.ts:15 | error | built | `` `{path}` is a folder. `` | – | – |
| web/demo/handlers/file.ts:19 | error | built | `` The demo server reads `{name}` only as {kind}. `` | – | – |
| web/demo/handlers/fs.ts:93 | error | built | `` `{folder}` is not a folder `` | spec | – |
| web/demo/handlers/fs.ts:94 | error | built | `` No file at `{folder}` `` | spec | yes |
| web/demo/handlers/prefs.ts:65 | error | built | `This {filter\|query} is too long` | cond, query | yes |
| web/demo/handlers/prefs.ts:68 | error | built | `The {filter\|query} history is full. Remove a starred {filter\|query} first.` | – | yes |
| web/demo/handlers/prefs.ts:115 | error | built | `` There is no preference `{key}`. `` | – | – |
| web/demo/handlers/record.ts:22 | error | inline | `This record is no longer there.` | – | – |
| web/demo/handlers/record.ts:37 | error | built | `This has {size} MiB. At most {limit} MiB can be copied.` | – | yes |
| web/demo/handlers/record.ts:54 | error | inline | `This value is no longer there.` | – | – |
| web/demo/handlers/reload.ts:8 | error | built | `` The demo server reads `{name}` only as {kind}. `` | – | – |
| web/demo/handlers/sessions.ts:18 | error | inline | `` missing field `session` `` | – | – |
| web/demo/handlers/stages.ts:31 | error | inline | `This chain is too long for one filter` | – | yes |
| web/demo/handlers/view.ts:95 | error | inline | `This version of bigjson cannot do this yet.` | spec | yes |
| web/demo/handlers/view.ts:119 | error | inline | `` `dir` must be 1 or -1. `` | – | – |
| web/demo/handlers/view.ts:121 | error | inline | `` `count` must be a whole number. `` | – | – |
| web/demo/handlers/view.ts:124 | error | inline | `` `fraction` must be a number. `` | – | – |
| web/demo/handlers/view.ts:127 | error | inline | `` `number` must be a whole number. `` | – | – |
| web/demo/handlers/view.ts:235 | error | inline | `This list or object is no longer there.` | – | – |
| web/demo/handlers/view.ts:266 | error | inline | `This record is no longer there.` | – | – |
| web/demo/queries/analysis.ts:32 | error | inline | `This query is too long` | query | yes |
| web/demo/queries/analysis.ts:233 | error | inline | `The fields of these records are not known. Write a query that ends in {…} with fixed names.` | query | yes |
| web/demo/queries/analysis.ts:238 | error | inline | `These records have more than 1,000 fields. Write a query with those that you want.` | query | yes |
| web/demo/queries/analysis.ts:251 | error | inline | `The names of these fields are too long for one query. Write a query with those that you want.` | query | yes |
| web/demo/queries/analysis.ts:259 | help | constant | `record` | ui, spec, cond | yes |
| web/demo/queries/analysis.ts:260 | help | constant | `item` | – | yes |
| web/demo/queries/analysis.ts:260 | help | constant | `position` | – | yes |
| web/demo/queries/analysis.ts:261 | help | constant | `result so far` | query | yes |
| web/demo/queries/analysis.ts:261 | help | constant | `item` | – | yes |
| web/demo/queries/analysis.ts:261 | help | constant | `position` | – | yes |
| web/demo/queries/analysis.ts:795 | action | inline | `Start from the fields` | ui, spec, query | yes |
| web/demo/queries/analysis.ts:884 | help | constant | `record number` | ui, spec, cond | yes |
| web/demo/queries/analysis.ts:885 | help | constant | `size of the record` | ui, cond, query | – |
| web/demo/queries/analysis.ts:886 | help | constant | `name of the member` | cond | yes |
| web/demo/queries/analysis.ts:914 | help | inline | `minimum` | ui, cond | yes |
| web/demo/queries/analysis.ts:915 | help | inline | `median` | ui | yes |
| web/demo/queries/analysis.ts:916 | help | inline | `p95` | ui | yes |
| web/demo/queries/analysis.ts:917 | help | inline | `maximum` | ui | yes |
| web/demo/queries/analysis.ts:936 | help | constant | `str` | ui | yes |
| web/demo/queries/analysis.ts:937 | help | constant | `num` | – | – |
| web/demo/queries/analysis.ts:938 | help | constant | `int` | cond | yes |
| web/demo/queries/analysis.ts:939 | help | constant | `bool` | query | yes |
| web/demo/queries/analysis.ts:940 | help | constant | `null` | spec, cond, query | yes |
| web/demo/queries/analysis.ts:941 | help | constant | `arr` | – | yes |
| web/demo/queries/analysis.ts:942 | help | constant | `obj` | – | yes |
| web/demo/queries/analysis.ts:948 | help | inline | `mix` | – | yes |
| web/demo/queries/lexer.ts:173 | error | inline | `` Missing closing "`" `` | query | yes |
| web/demo/queries/lexer.ts:204 | error | inline | `Missing closing "*/"` | query | yes |
| web/demo/queries/lexer.ts:217 | error | built | `Unexpected "{found}"` | ui, cond, query | yes |
| web/demo/queries/lexer.ts:234 | error | built | `"{run}" is not a number. Write it as JSON does: 1, 0.5, 1e3` | query | yes |
| web/demo/queries/lexer.ts:236 | error | built | `"{number}" is too large for a number` | query | yes |
| web/demo/queries/lexer.ts:246 | error | inline | `Missing closing "/"` | ui, cond, query | yes |
| web/demo/queries/lexer.ts:253 | error | built | `This query has more than {QUERY_PATTERNS} regular expressions` | query | yes |
| web/demo/queries/lexer.ts:265 | error | inline | `This text has an escape that is not known` | query | yes |
| web/demo/queries/lexer.ts:283 | error | inline | `A text in quotes ends with its line. Write \n, or use backquotes` | query | – |
| web/demo/queries/lexer.ts:298 | error | inline | `Missing closing quote` | ui, cond, query | yes |
| web/demo/queries/parser.ts:163 | error | constant | `Expected .filter(…), .map(…) or .flatMap(…)` | query | yes |
| web/demo/queries/parser.ts:164 | error | constant | `Expected a function such as r => r.id` | query | yes |
| web/demo/queries/parser.ts:165 | error | constant | `A function takes plain names, such as r => r.id` | query | yes |
| web/demo/queries/parser.ts:166 | error | constant | `A function can stand only in map, filter, flatMap, some, every, find and reduce` | query | yes |
| web/demo/queries/parser.ts:171 | error | built | `"{word}" is not part of this language: a query has no statements` | query | yes |
| web/demo/queries/parser.ts:228 | error | constant | `This function takes one name` | query | yes |
| web/demo/queries/parser.ts:232 | error | constant | `This function takes one or two names: the item and its position` | – | yes |
| web/demo/queries/parser.ts:237 | error | constant | `This function takes two or three names: the result so far, the item and its position` | – | yes |
| web/demo/queries/parser.ts:269 | error | inline | `Expected a query such as $.map(r => r.id)` | query | yes |
| web/demo/queries/parser.ts:276 | error | built | `Unexpected "{text}" after the end of the query` | query | yes |
| web/demo/queries/parser.ts:326 | error | inline | `Use is(x, "string") in place of typeof` | query | yes |
| web/demo/queries/parser.ts:328 | error | inline | `Nothing can be set in a query. Use == to compare` | query | yes |
| web/demo/queries/parser.ts:329 | error | built | `Unexpected "{symbol}"` | ui, cond, query | yes |
| web/demo/queries/parser.ts:334 | error | built | `Missing "{symbol}"` | ui, cond, query | yes |
| web/demo/queries/parser.ts:339 | error | inline | `This query is nested too deeply` | query | yes |
| web/demo/queries/parser.ts:367 | error | built | `"{name}" is no step. The steps are filter, map and flatMap, and each works on one record by itself` | query | yes |
| web/demo/queries/parser.ts:406 | error | inline | `Put ( ) around the object: r => ({ … })` | query | yes |
| web/demo/queries/parser.ts:423 | error | inline | `Write a function here, such as x => Number(x)` | query | yes |
| web/demo/queries/parser.ts:438 | error | built | `"{text}" cannot be a name` | query | yes |
| web/demo/queries/parser.ts:440 | error | built | `This function has the name "{text}" twice` | query | yes |
| web/demo/queries/parser.ts:482 | error | built | `Put ( ) around "??" or around "{operator}"` | query | yes |
| web/demo/queries/parser.ts:522 | error | inline | `Put ( ) around one of the comparisons` | query | yes |
| web/demo/queries/parser.ts:588 | error | inline | `Expected a name after "."` | query | yes |
| web/demo/queries/parser.ts:593 | error | built | `Unknown method "{name}".[ Did you mean "{nearest}"?]` | query | yes |
| web/demo/queries/parser.ts:628 | error | built | `"{name}" is written {name\|/…/.test}({args})` | ui, cond, query | yes |
| web/demo/queries/parser.ts:657 | error | built | `Expected a value after "{text}"` | ui, cond, query | yes |
| web/demo/queries/parser.ts:678 | error | inline | `A regular expression can stand only in /…/.test(text)` | query | yes |
| web/demo/queries/parser.ts:713 | error | inline | `The names in an object are fixed. Use Object.fromEntries for others` | query | yes |
| web/demo/queries/parser.ts:715 | error | built | `Unexpected "{text}"` | ui, cond, query | yes |
| web/demo/queries/parser.ts:719 | error | built | `"{text}" needs a name here, such as {{name}: {text}}` | query | yes |
| web/demo/queries/parser.ts:734 | error | built | `Expected a value after "{text}"` | ui, cond, query | yes |
| web/demo/queries/parser.ts:751 | error | inline | `"$" stands only at the start. Inside a function use its name, such as r` | query | yes |
| web/demo/queries/parser.ts:753 | error | built | `Unknown field "{text}". Use $line, $key, $bytes` | query | yes |
| web/demo/queries/parser.ts:761 | error | built | `Unknown name "{text}".[ Write {path}["{name}"] for a name with a hyphen\| Did you mean "{nearest}"?]` | – | – |
| web/demo/queries/parser.ts:789 | error | built | `Unknown function "{name}".[ Did you mean "{nearest}"?]` | ui, cond, query | yes |
| web/demo/queries/parser.ts:803 | error | inline | `"is" needs a type in quotes, such as "string"` | query | yes |
| web/demo/queries/parser.ts:806 | error | built | `Unknown type "{value}".[ Did you mean "{nearest}"?]` | ui, cond, query | yes |
| web/demo/queries/parser.ts:844 | error | inline | `This query is too long` | query | yes |
| web/demo/queries/pattern.ts:8 | error | constant | `This regular expression is not valid` | ui, cond, query | yes |
| web/demo/queries/pattern.ts:9 | error | constant | `This regular expression is too large` | cond, query | yes |
| web/demo/queries/pattern.ts:10 | error | constant | `Look-around such as (?=…) is not supported` | spec, cond | yes |
| web/demo/queries/pattern.ts:11 | error | constant | `Back-references such as \1 are not supported` | cond | – |
| web/demo/queries/pattern.ts:40 | error | built | `The flag "{flag}" is not supported. Use i, m, s or x` | cond | yes |
| web/demo/queries/run.ts:722 | error | inline | `The fields of these records are not known. Write a query that ends in {…} with fixed names.` | query | yes |
| web/demo/queries/run.ts:729 | error | inline | `The value must be JSON: text needs double quotes` | ui, query | yes |
| web/demo/queries/table.ts:87 | error | inline | `A table needs a query that ends in {…} with fixed names.` | spec, query | yes |
| web/demo/queries/table.ts:94 | error | inline | `A table can have at most 10,000 columns` | query | yes |
| web/demo/queries/table.ts:99 | error | inline | `The names of these columns are too long` | query | yes |
| web/demo/queries/table.ts:101 | error | built | `Two columns have the name "{name}"` | query | yes |
| web/demo/query.ts:63 | help | constant | `the field is present` | ui, cond | – |
| web/demo/query.ts:64 | help | constant | `the field is absent` | ui, spec, cond | – |
| web/demo/query.ts:65 | help | constant | `length of text, array, object` | ui, cond | yes |
| web/demo/query.ts:66 | help | constant | `JSON type name` | ui, cond | – |
| web/demo/query.ts:67 | help | constant | `text in lower case` | ui, cond | – |
| web/demo/query.ts:68 | help | constant | `text in upper case` | ui, cond | – |
| web/demo/query.ts:69 | help | constant | `some element passes` | ui, cond | – |
| web/demo/query.ts:70 | help | constant | `every element passes` | ui, cond | – |
| web/demo/query.ts:71 | help | constant | `how many elements pass` | ui, cond | – |
| web/demo/query.ts:74 | help | constant | `record number` | ui, spec, cond | yes |
| web/demo/query.ts:75 | help | constant | `size of the record` | ui, cond, query | – |
| web/demo/query.ts:76 | help | constant | `false for broken lines` | ui, cond | – |
| web/demo/query.ts:77 | help | constant | `the raw text` | ui, cond | yes |
| web/demo/query.ts:144 | error | inline | `Missing closing quote` | ui, cond, query | yes |
| web/demo/query.ts:150 | error | inline | `This text has an escape that JSON does not allow` | ui, cond | yes |
| web/demo/query.ts:166 | error | constant | `This regular expression is not valid` | ui, cond, query | yes |
| web/demo/query.ts:170 | error | inline | `Missing closing "/"` | ui, cond, query | yes |
| web/demo/query.ts:222 | error | built | `Unexpected "{char}"` | ui, cond, query | yes |
| web/demo/query.ts:359 | error | built | `Missing "{value}"` | ui, cond, query | yes |
| web/demo/query.ts:364 | error | inline | `This condition is nested too deeply` | cond | yes |
| web/demo/query.ts:374 | error | inline | `This ")" has no matching "("` | ui, cond | yes |
| web/demo/query.ts:383 | error | built | `Unknown operator "{found}".[ Did you mean "{name}"?]` | ui, cond | yes |
| web/demo/query.ts:385 | error | built | `Expected "and" or "or" before "{found}"` | cond | yes |
| web/demo/query.ts:430 | error | inline | `"matches" needs a pattern such as /time ?out/i` | ui, cond | yes |
| web/demo/query.ts:433 | error | built | `"{op}" needs text, use "matches" for a pattern` | ui, cond | yes |
| web/demo/query.ts:441 | error | built | `Expected a type or format after "{is\|is not}"` | ui, cond | yes |
| web/demo/query.ts:443 | error | built | `Unknown type "{kind}".[ Did you mean "{name}"?]` | ui, cond, query | yes |
| web/demo/query.ts:448 | error | inline | `Expected a list such as ["a", "b"] after "in"` | ui, cond | yes |
| web/demo/query.ts:453 | error | inline | `Expected a value in the list` | ui, cond | yes |
| web/demo/query.ts:464 | error | built | `"{value}" is not a real date` | ui, cond | yes |
| web/demo/query.ts:481 | error | built | `Unknown field "{field}". Use $line, $bytes, $valid, $raw` | ui, cond | yes |
| web/demo/query.ts:495 | error | built | `Expected a value after "{previous}"` | ui, cond, query | yes |
| web/demo/query.ts:495 | error | inline | `Expected a field or a value` | ui, cond | yes |
| web/demo/query.ts:503 | error | built | `Unknown function "{name}".[ Did you mean "{name}"?]` | ui, cond, query | yes |
| web/demo/query.ts:516 | error | built | `"{name}" is written {name}({args})` | ui, cond, query | yes |
| web/demo/query.ts:527 | error | built | `"{value}" needs a field name` | ui, cond | yes |
| web/demo/query.ts:546 | error | inline | `Expected a field name after "."` | ui, cond | yes |
| web/demo/query.ts:572 | error | inline | `Expected a position such as [0], or [*]` | ui, cond | yes |
| web/demo/query.ts:592 | help | constant | `equals` | ui, cond | – |
| web/demo/query.ts:593 | help | constant | `is not` | ui, spec, cond, query | yes |
| web/demo/query.ts:594 | help | constant | `greater than` | ui, cond | – |
| web/demo/query.ts:595 | help | constant | `at least` | ui, spec, cond, query | yes |
| web/demo/query.ts:596 | help | constant | `less than` | ui, spec, cond, query | yes |
| web/demo/query.ts:597 | help | constant | `at most` | ui, spec, cond, query | yes |
| web/demo/query.ts:598 | help | constant | `is one of` | ui, spec, cond, query | yes |
| web/demo/query.ts:599 | help | constant | `holds` | – | yes |
| web/demo/query.ts:600 | help | constant | `begins with` | ui, spec, cond, query | yes |
| web/demo/query.ts:601 | help | constant | `ends with` | ui, spec, cond, query | yes |
| web/demo/query.ts:602 | help | constant | `regular expression` | ui, spec, cond, query | yes |
| web/demo/query.ts:603 | help | constant | `type or format` | ui, cond | yes |
| web/demo/query.ts:604 | help | constant | `is null` | ui, spec, cond, query | yes |
| web/demo/query.ts:607 | help | constant | `str` | ui | yes |
| web/demo/query.ts:608 | help | constant | `num` | – | – |
| web/demo/query.ts:609 | help | constant | `int` | cond | yes |
| web/demo/query.ts:610 | help | constant | `bool` | query | yes |
| web/demo/query.ts:611 | help | constant | `null` | spec, cond, query | yes |
| web/demo/query.ts:612 | help | constant | `arr` | – | yes |
| web/demo/query.ts:613 | help | constant | `obj` | – | yes |
| web/demo/query.ts:785 | help | inline | `both must pass` | ui, cond, query | – |
| web/demo/query.ts:785 | help | inline | `either may pass` | ui, cond | – |
| web/demo/query.ts:869 | help | inline | `broken lines` | ui, spec, cond | yes |
| web/demo/query.ts:870 | help | inline | `readable records` | ui, cond | yes |
| web/demo/query.ts:878 | help | inline | `minimum` | ui, cond | yes |
| web/demo/query.ts:879 | help | inline | `median` | ui | yes |
| web/demo/query.ts:880 | help | inline | `p95` | ui | yes |
| web/demo/query.ts:881 | help | inline | `maximum` | ui | yes |
| web/demo/query.ts:891 | help | inline | `mix` | – | yes |
| web/demo/server.ts:186 | error | inline | `This file is not open.` | – | yes |
| web/demo/server.ts:193 | error | built | `` No file at `{path}` `` | spec | yes |
| web/demo/server.ts:289 | error | inline | `This view is not open.` | – | – |
| web/demo/server.ts:325 | error | inline | `The request was stopped.` | – | yes |
| web/demo/server.ts:345 | error | built | `` The demo server has no handler for `{op}`. `` | – | – |
| web/demo/server.ts:360 | error | built | `` The demo server failed on `{op}`: {error} `` | – | – |
| web/demo/server.ts:374 | error | inline | `The message is not valid JSON.` | – | – |
| web/demo/server.ts:377 | error | inline | `` The message has no `id`. `` | – | – |
| web/demo/server.ts:378 | error | inline | `` The message has no `op`. `` | – | – |
| web/demo/sessions.ts:200 | error | inline | `No session is open.` | – | – |
| web/demo/sessions.ts:283 | error | inline | `Not opened: somebody else made this session` | spec | yes |
| web/demo/sessions.ts:300 | error | inline | `No session is open.` | – | – |
| web/demo/sessions.ts:302 | error | inline | `` `move` needs one file and its `path`. `` | – | – |
| web/demo/sessions.ts:306 | error | built | `` `{path}` is not missing in this session. `` | – | – |
| web/demo/sessions.ts:374 | error | built | `` The session `{name}` is open. Leave it first. `` | – | – |
| web/demo/sessions.ts:436 | error | inline | `There is no such session.` | – | – |
| web/demo/sessions.ts:444 | error | built | `` The session `{name}` is open in another bigjson. `` | ui, spec | yes |
| web/demo/sessions.ts:447 | error | built | `` The session `{id}` cannot be read: its state is damaged `` | – | – |
| web/demo/sessions.ts:456 | error | inline | `A name has 1 to 64 characters, without / and \` | ui, spec | yes |
| web/demo/sessions.ts:459 | error | built | `` There is a session `{name}` already `` | ui, spec | yes |
| web/demo/sessions.ts:464 | error | inline | `An export is running.` | spec | – |
| web/demo/stages.ts:33 | error | constant | `This stage is no longer there` | ui, spec | yes |
| web/demo/stages.ts:34 | error | constant | `A chain has at most {STAGE_DEPTH} stages` | spec | yes |
| web/demo/stages.ts:37 | error | inline | `A stage needs a filter` | – | yes |
| web/demo/stages.ts:78 | error | inline | `The filters of these stages are too long together. Delete some stages first.` | spec | yes |
| web/demo/stages.ts:179 | error | built | `A list has at most {STAGES} stages. Delete some first.` | spec | yes |
| web/demo/stages.ts:195 | error | inline | `There is a stage with this filter already` | spec | yes |
| web/demo/stages.ts:203 | error | built | `A name has 1 to {STAGE_NAME_CHARS} characters` | ui, spec | yes |
| web/demo/stages.ts:251 | error | inline | `This filter is too long` | cond | yes |
| web/demo/stages.ts:257 | error | built | `{These stages have\|This filter has} more than {PATTERNS} regular expressions` | spec, cond, query | yes |
| web/demo/stages.ts:273 | error | inline | `The filters of these stages are too long together` | spec | yes |
| web/demo/stages.ts:279 | error | inline | `This filter is too long` | cond | yes |

### The program: 332 texts

| Place | Kind | Made | Text | Defined in | Test |
|---|---|---|---|---|---|
| program/browse/access.rs:172 | error | inline | `The path does not end with the name of a file` | – | yes |
| program/browse/access.rs:298 | error | inline | `The path is too long` | – | yes |
| program/browse/access.rs:307 | error | built | `{} is outside the folders given with --root` | – | – |
| program/browse/folder.rs:71 | error | built | `No JSON or JSONL files in {}` | – | – |
| program/browse/paths.rs:59 | error | built | `{} is not a folder` | – | yes |
| program/browse/upload.rs:49 | error | inline | `The name of the file cannot be read` | – | – |
| program/browse/upload.rs:110 | error | built | `The file could not be copied: the folder for copies is a link or a file, so it is left alone` | – | – |
| program/browse/upload.rs:149 | error | inline | `There is not enough space to copy the copies into the session` | – | – |
| program/browse/upload.rs:150 | error | inline | `The session cannot be saved: a copy cannot be copied` | – | – |
| program/browse/upload.rs:153 | error | inline | `There is not enough space to copy this file into the session` | – | – |
| program/browse/upload.rs:154 | error | inline | `This file cannot be copied into the session` | – | yes |
| program/browse/upload.rs:250 | error | inline | `Another session was opened during the copy. Drop the file again.` | – | – |
| program/browse/upload.rs:277 | error | built | `The file could not be copied: {error}` | – | yes |
| program/cli.rs:45 | help | inline | `View, filter and edit very large JSON and JSONL files in the browser` | – | – |
| program/cli.rs:51 | label | inline | `bigjson` | spec | yes |
| program/cli.rs:53 | help | inline | `bigjson export writes records to a file or to standard output. See bigjson export --help.` | – | – |
| program/cli.rs:57 | help | inline | `Use this port` | spec | – |
| program/cli.rs:61 | help | inline | `Bind this address instead of 127.0.0.1. Anyone on the network who has the link can then reach the files` | – | – |
| program/cli.rs:63 | help | inline | `ADDR` | – | – |
| program/cli.rs:66 | help | inline | `Do not open the browser` | spec | – |
| program/cli.rs:70 | help | inline | `No editing and no saving` | spec | – |
| program/cli.rs:74 | help | inline | `Limit file access to this folder. Can be given more than once` | – | – |
| program/cli.rs:75 | help | inline | `DIR` | – | – |
| program/cli.rs:78 | help | inline | `Treat the given files as this kind` | spec | – |
| program/cli.rs:79 | help | inline | `KIND` | – | – |
| program/cli.rs:82 | help | inline | `Do not read or write the index cache` | spec | – |
| program/cli.rs:86 | help | inline | `Empty the cache folder first` | spec | – |
| program/cli.rs:90 | help | inline | `Open this session, or make it. It remembers the files, their filters, places and indexes. Files that are given too are added to it` | – | – |
| program/cli.rs:92 | help | inline | `NAME` | ui, cond, query | yes |
| program/cli.rs:95 | help | inline | `Keep the sessions in this folder instead of your data folder` | – | – |
| program/cli.rs:96 | help | inline | `DIR` | – | – |
| program/cli.rs:99 | help | inline | `List the sessions and exit` | spec | – |
| program/cli.rs:103 | help | inline | `Log what the server does to the terminal, never the content of records` | – | – |
| program/cli.rs:115 | help | inline | `Write the records of a file, or what a query makes of them, without the browser` | – | – |
| program/cli.rs:121 | label | inline | `bigjson export` | spec, query | yes |
| program/cli.rs:121 | label | inline | `bigjson export` | spec, query | yes |
| program/cli.rs:123 | help | inline | `The file to read, or - for standard input. That is first copied to the disk, to its end, and the copy is deleted when the command ends. One line alone is read as a document: for a log, give --as jsonl` | – | – |
| program/cli.rs:128 | help | inline | `Only the records that match this filter, written as in the filter bar. One that begins with - is given as --filter=TEXT` | – | – |
| program/cli.rs:130 | help | inline | `TEXT` | query | yes |
| program/cli.rs:133 | help | inline | `Write what this query makes of the records, such as '$.map(r => ({id: r.id}))'. Without a query they are written as they are` | – | – |
| program/cli.rs:135 | help | inline | `TEXT` | query | yes |
| program/cli.rs:138 | help | inline | `Read the query from this file` | – | – |
| program/cli.rs:139 | help | inline | `PATH` | – | – |
| program/cli.rs:142 | help | inline | `Write this format. Without it, the ending of --out tells the format, and otherwise it is jsonl` | – | – |
| program/cli.rs:144 | help | inline | `FORMAT` | – | – |
| program/cli.rs:147 | help | inline | `What stands for a value that is not there: omit leaves it out, and any JSON is written in its place, such as null or '"-"'` | – | – |
| program/cli.rs:151 | help | inline | `omit\|JSON` | – | – |
| program/cli.rs:152 | help | inline | `omit` | spec | yes |
| program/cli.rs:158 | help | inline | `Do not put a ' before texts that begin with =, +, - or @. Spreadsheets run such cells of a table as formulas` | – | – |
| program/cli.rs:163 | help | inline | `Begin a table with the mark that Excel needs to read UTF-8` | – | – |
| program/cli.rs:167 | help | inline | `Export this list inside a JSON document, not its top, such as data.orders` | – | – |
| program/cli.rs:169 | help | inline | `PATH` | – | – |
| program/cli.rs:172 | help | inline | `Write to this file instead of standard output` | – | – |
| program/cli.rs:173 | help | inline | `PATH` | – | – |
| program/cli.rs:176 | help | inline | `Replace the file of --out if it exists` | – | – |
| program/cli.rs:177 | help | inline | `out` | – | yes |
| program/cli.rs:181 | help | inline | `KIND` | – | – |
| program/cli.rs:184 | help | inline | `Do not read or write the index cache` | spec | – |
| program/cli.rs:194 | error | inline | `give omit or JSON, such as null` | – | – |
| program/cli.rs:223 | error | inline | `a value is required for '--missing <omit\|JSON>' but none was supplied` | – | – |
| program/cli.rs:230 | hint | built | `a text that begins with - is joined to its option: {option}='…'` | – | yes |
| program/cli.rs:270 | help | inline | `JSON or JSONL to show` | spec | – |
| program/cli.rs:272 | help | inline | `A list of files to open, one path on each line` | – | – |
| program/cli.rs:274 | help | inline | `` The same with a zero byte after each path, as from `find -print0` `` | – | – |
| program/cli.rs:292 | help | inline | `Files to open. For a folder, the file dialog opens there` | – | – |
| program/cli.rs:295 | help | inline | `Open the files that this JSON file names: ["a.json", "logs/b.jsonl"]. Relative paths count from its folder. An entry can also be {"path": "a.log", "as": "jsonl"}. Can be given more than once` | – | – |
| program/cli.rs:298 | help | inline | `MANIFEST` | – | – |
| program/cli.rs:301 | help | inline | `Open the JSON and JSONL files in this folder. Can be given more than once` | – | – |
| program/cli.rs:303 | help | inline | `DIR` | – | – |
| program/cli.rs:306 | help | inline | `With --from-dir: also the files in its subfolders, but not in hidden ones, in node_modules or behind links` | – | – |
| program/cli.rs:311 | help | inline | `Read what is piped into bigjson. Data is shown while it arrives, from a copy that is deleted when bigjson ends, unless a session is open` | – | – |
| program/cli.rs:315 | help | inline | `WHAT` | – | – |
| program/cli.rs:322 | help | inline | `Open more than 100 files from --from-file, --from-dir and --from-pipe` | – | – |
| program/export/command.rs:114 | error | built | `bigjson cannot start: {error}` | – | – |
| program/export/command.rs:164 | error | built | `{option}: {message} (line {line}, column {column})` | ui, query | yes |
| program/export/command.rs:189 | error | built | `{sentence}. Add --overwrite to replace it.` | – | yes |
| program/export/command.rs:253 | status | inline | `Stopped.` | – | yes |
| program/export/command.rs:254 | status | inline | `Stopped. Nothing was written.` | – | yes |
| program/export/command.rs:255 | status | inline | `Stopped.` | – | yes |
| program/export/command.rs:286 | hint | inline | `The columns are the fields of a sample. Name them with --query to be sure.` | – | yes |
| program/export/command.rs:292 | warning | built | `The document is broken at offset {}: {reason}. What follows there is missing.` | – | – |
| program/export/command.rs:307 | output | plural | `Wrote {count} record\|records.` | – | – |
| program/export/command.rs:327 | output | plural | ` Left out {count} broken one\|ones and {count} that is\|are too large or took too much work: it\|the first is record {number}.` | – | yes |
| program/export/command.rs:376 | status | built | `Exporting {percent}%` | – | – |
| program/export/command.rs:405 | error | inline | `--out: the export goes to standard output without --out. A file of this name is given as ./-` | – | – |
| program/export/command.rs:530 | error | inline | `--in: name the list by the way to it, such as orders, data.orders or ."odd name"` | – | – |
| program/export/command.rs:558 | error | built | `--query-file: {name} cannot be read: {error}` | – | yes |
| program/export/command.rs:563 | error | built | `--query-file: This query is too long` | – | yes |
| program/export/command.rs:569 | error | built | `--query-file: {name} is not UTF-8 text` | – | yes |
| program/export/command.rs:631 | error | inline | `Nothing is piped into bigjson. For example: kubectl logs my-pod \| bigjson export - --query '…'` | – | – |
| program/export/command.rs:707 | error | built | `--in: {} has a record on each line. Only a JSON document has lists inside.` | – | – |
| program/export/command.rs:722 | error | built | `--in: {given} leads to no list and no object in {name}` | – | yes |
| program/export/command.rs:773 | error | built | `Standard output goes to {}, which is the file that is read. Choose another one.` | – | – |
| program/export/command.rs:784 | error | built | `{} is the file that is read. Choose another name.` | – | – |
| program/export/command.rs:802 | error | built | `{name} is a folder` | spec | yes |
| program/export/command.rs:813 | error | built | `{name} is not a regular file, so it cannot be replaced. To write to standard output, leave --out away.` | – | – |
| program/export.rs:134 | error | inline | `This value is too long` | – | yes |
| program/export.rs:138 | error | inline | `The value must be JSON: text needs double quotes` | ui, query | yes |
| program/failure.rs:41 | error | inline | `This version of bigjson cannot do this yet.` | spec | yes |
| program/failure.rs:53 | error | built | `The download cannot be written: {reason}` | – | yes |
| program/failure.rs:59 | error | inline | `There is not enough space for the download` | – | yes |
| program/failure.rs:63 | error | built | `The download cannot be written: its name is taken` | – | yes |
| program/files/conditions.rs:38 | error | constant | `This filter needs too much memory. Use fewer or simpler regular expressions.` | – | yes |
| program/files/conditions.rs:39 | error | constant | `The open filters need too much memory. Clear one of them first.` | – | yes |
| program/files/hub.rs:357 | error | inline | `Too many lists are open in this tab. Close some files.` | – | – |
| program/files/hub.rs:432 | error | inline | `bigjson has stopped` | ui | – |
| program/files/indexes.rs:237 | log | built | `An index that nobody needs stays: {error}` | – | – |
| program/files/indexes.rs:447 | log | built | `An index that nobody needs stays: {error}` | – | – |
| program/files/indexes.rs:817 | log | built | `The list of an index is not written: {error}` | – | – |
| program/files/indexes.rs:915 | error | inline | `Indexes are kept in a session.` | ui | yes |
| program/files/indexes.rs:916 | error | inline | `This file is small: filters on it are fast without an index.` | ui | yes |
| program/files/indexes.rs:917 | error | inline | `A list inside a record cannot be indexed. Go back to the file.` | ui | yes |
| program/files/indexes.rs:939 | error | inline | `Expected a field path such as user.email` | ui, cond | yes |
| program/files/indexes.rs:945 | error | inline | `There is not enough space for the index` | ui, spec | yes |
| program/files/indexes.rs:946 | error | built | `The index cannot be written: {reason}` | – | – |
| program/files/indexes.rs:1228 | log | built | `An index that nobody needs stays: {error}` | – | – |
| program/files/indexes.rs:1613 | log | built | `The list of an index is not written: {error}` | – | – |
| program/files/indexes.rs:1743 | log | built | `The index on {} is damaged, and is built again` | – | – |
| program/files/indexes.rs:1842 | error | inline | `This file is not in the session, so its indexes have no place there.` | – | – |
| program/files/indexes.rs:1865 | error | built | `{FIELD_INDEXES_MAX} fields are indexed. Delete one to add another.` | ui | yes |
| program/files/indexes.rs:1954 | log | built | `The list of an index is not written: {error}` | – | – |
| program/files/indexes.rs:2040 | error | inline | `This is a fault of bigjson` | – | – |
| program/files/passes.rs:84 | log | built | `A thread for filters is missing: {error}` | – | – |
| program/files/profiles.rs:299 | log | built | `The fields of a file cannot be described: {failure}` | – | – |
| program/files/restore.rs:477 | warning | built | `The list {name} in {} was not found in time, so its place is not restored.` | – | – |
| program/files/restore.rs:488 | warning | built | `Whether the lists in {} are still where they were was not found out in time. Their places stay as they are, and the next start looks again.` | – | – |
| program/files/restore.rs:538 | error | inline | `Not opened: a link leads out of the project now` | – | – |
| program/files/restore.rs:690 | log | built | `Opened {:?}` | – | – |
| program/files/restore.rs:955 | error | inline | `The old indexes of this file cannot be deleted` | – | yes |
| program/files/restore.rs:960 | error | inline | `The copy in the session is another one. Reload the file first.` | – | – |
| program/files/restore.rs:965 | error | inline | `What the session knows of this file cannot be written` | – | – |
| program/files/restore.rs:1045 | log | built | `The state of a file is not kept in its session: {error}` | – | – |
| program/files/restore.rs:1168 | log | built | `The state of a file is not kept in its session: {error}` | – | – |
| program/files/restore.rs:1220 | log | built | `The indexes of a file cannot be deleted: {error}` | – | – |
| program/files/restore.rs:1230 | error | inline | `The old indexes of this file cannot be deleted, so they are not built again` | – | – |
| program/files/restore.rs:1426 | error | inline | `Not opened: somebody else made this session` | spec | yes |
| program/files/restore.rs:1433 | error | inline | `The system lets bigjson open no more files` | – | – |
| program/files/switch.rs:96 | question | built | `{reason}, and the session {name} cannot be saved: {reason}. Switch, and lose both?\|Go on without it, and lose what changed?` | – | – |
| program/files/switch.rs:103 | question | inline | `An export is running. Stop it and switch?` | spec | – |
| program/files/switch.rs:106 | question | inline | `Standard input is still open. Stop reading it and switch?` | – | – |
| program/files/switch.rs:115 | question | inline | `What was piped in is in no session. Delete it and switch?` | – | – |
| program/files/switch.rs:201 | question | built | `The {unsaved}. Switch and lose what changed?` | – | yes |
| program/files/switch.rs:277 | question | inline | `Data is still coming through the pipe. Save without it?` | ui | yes |
| program/files/switch.rs:428 | log | inline | `The disk does not answer: a session is given back later` | – | – |
| program/files/switch.rs:439 | log | built | `A session is given back too early: {error}` | – | – |
| program/files/switch.rs:669 | error | inline | `The session cannot be saved: it has no folder for copies` | – | – |
| program/files/track.rs:609 | log | built | `The index of a file ended early: {failure}` | – | – |
| program/files/watch.rs:109 | log | built | `Files are not watched: {error}` | – | – |
| program/files/watch.rs:161 | log | built | `Files are not watched: {error}` | – | – |
| program/files/watch.rs:175 | log | built | `{folder:?} is not watched: {error}` | – | – |
| program/files/watch.rs:321 | log | built | `{:?} cannot be compared: {error}` | – | – |
| program/files/watch.rs:337 | log | built | `{:?} is {what:?} on disk` | – | yes |
| program/files.rs:494 | log | built | `Opened {:?}` | – | – |
| program/files.rs:635 | log | built | `Closed {:?}` | – | – |
| program/files.rs:866 | log | built | `Read {:?} again` | – | – |
| program/files.rs:1325 | error | inline | `Another session was opened meanwhile, so this file was not opened` | – | – |
| program/files.rs:1331 | error | built | `This {what} is not open` | spec | yes |
| program/folders.rs:69 | error | built | `The current folder cannot be used: {error}` | – | – |
| program/folders.rs:83 | error | inline | `Your home folder cannot be found` | – | – |
| program/folders.rs:142 | error | built | `The secret for your sessions, {path}, cannot be used: {reason}` | – | – |
| program/folders.rs:159 | error | built | `The secret for your sessions, {path}, cannot be used: it is damaged. If you delete it, bigjson makes a new one, and your sessions count as made by somebody else.` | – | – |
| program/folders.rs:228 | error | built | `The cache cannot be emptied: {error}` | – | – |
| program/folders.rs:258 | warning | built | `{path} is {kind}, so --clear-cache does not empty it.` | – | – |
| program/folders.rs:261 | warning | built | `{path} is {kind}, so nothing in it is used or deleted, and dropped files cannot be copied.` | – | – |
| program/folders.rs:265 | warning | built | `{path} is {kind}, so nothing in it is used or deleted, and exports cannot be downloaded.` | – | – |
| program/folders.rs:273 | warning | built | `{path} is a link\|not a folder, so {effect}.` | – | – |
| program/folders.rs:523 | error | built | `The cache cannot be emptied: {path} is not a folder but a link or a file, so it is left as it is` | – | – |
| program/pipe.rs:25 | label | inline | `stdin` | ui | yes |
| program/pipe.rs:60 | error | built | `Standard input cannot be stored: bigjson has stopped` | – | – |
| program/pipe.rs:162 | error | built | `Standard input cannot be stored: {error}` | – | – |
| program/pipe.rs:206 | error | inline | `There is not enough space to store standard input` | – | – |
| program/pipe.rs:208 | error | built | `Standard input cannot be stored: {error}` | – | – |
| program/pipe.rs:220 | error | built | `Standard input cannot be read: {error}` | – | yes |
| program/pipe.rs:291 | log | inline | `Standard input has ended` | – | – |
| program/pipe.rs:343 | error | built | `Standard input cannot be read any further: {error}. What came until then stays open.` | – | – |
| program/pipe.rs:351 | error | built | `There is not enough space for the rest of standard input. What came until then stays open.` | – | – |
| program/pipe.rs:353 | error | built | `The rest of standard input cannot be stored: {error}. What came until then stays open.` | – | – |
| program/prefs.rs:89 | warning | built | `Your settings cannot be read, so the defaults are used: {reason}` | – | – |
| program/prefs.rs:133 | error | built | `The setting could not be stored: it cannot be written as JSON` | – | – |
| program/prefs.rs:137 | error | built | `The setting could not be stored: it has no key and value` | – | – |
| program/prefs.rs:275 | error | inline | `This filter is too long` | cond | yes |
| program/prefs.rs:287 | error | inline | `This query is too long` | query | yes |
| program/prefs.rs:368 | error | inline | `The filter history is full. Remove a starred filter first.` | – | yes |
| program/prefs.rs:372 | error | inline | `The query history is full. Remove a starred query first.` | – | yes |
| program/prefs.rs:533 | error | built | `The setting could not be stored: {reason}` | – | – |
| program/saved_sessions/content.rs:112 | error | inline | `The session has no room for this name. Remove a file or a starred filter first.` | – | – |
| program/saved_sessions/content.rs:341 | error | built | `The session {name} cannot be read: it is not UTF-8: {error}` | – | – |
| program/saved_sessions/content.rs:344 | error | built | `The session {name} cannot be read: it has more than {VALUES_MAX} values` | – | – |
| program/saved_sessions/content.rs:355 | error | built | `The session {name} cannot be read: it was made by a newer version of bigjson` | – | yes |
| program/saved_sessions/content.rs:356 | error | built | `The session {name} cannot be read: it does not say its format` | – | – |
| program/saved_sessions/content.rs:369 | error | built | `The session {name} cannot be read: its name is not allowed` | – | – |
| program/saved_sessions/content.rs:373 | error | built | `The session {name} cannot be read: it has more than {SESSION_FILES_MAX} files` | – | – |
| program/saved_sessions/content.rs:380 | error | built | `The session {name} cannot be read: two files have the same key` | – | – |
| program/saved_sessions/content.rs:504 | log | built | `The session {} is full. Dropped its {dropped} oldest filters, queries and places` | – | – |
| program/saved_sessions/content.rs:534 | error | built | `The session cannot be saved: its filters and queries with a star take too much room` | – | yes |
| program/saved_sessions/content.rs:544 | error | built | `The session does not remember {name}: a session has room for {max} MiB\|{VALUES_MAX} values` | – | – |
| program/saved_sessions/content.rs:620 | error | built | `The session {name} cannot be read: the name of a copy is not one of bigjson` | – | – |
| program/saved_sessions/content.rs:664 | error | built | `The session {name} cannot be read: the key of a file is not one of bigjson` | – | – |
| program/saved_sessions/content.rs:674 | error | built | `The session {name} cannot be read: a file has no path, or two` | – | – |
| program/saved_sessions/content.rs:686 | error | built | `The session {name} cannot be read: it does not say where a file came from` | – | – |
| program/saved_sessions/content.rs:836 | error | built | `The session does not remember {name}: a session has at most {SESSION_FILES_MAX} files` | – | yes |
| program/saved_sessions/content.rs:839 | error | built | `The session does not remember {name}: its path is not valid UTF-8` | – | yes |
| program/saved_sessions/content.rs:842 | error | built | `The session does not remember {name}: its path is not a full one` | – | – |
| program/saved_sessions/content.rs:845 | error | built | `The session does not remember {name}: it is not a copy of bigjson` | – | – |
| program/saved_sessions/content.rs:848 | error | built | `The session does not remember {name}: it has no key of its own` | – | – |
| program/saved_sessions/content.rs:1075 | error | built | `The session does not remember {name}: {reason}` | – | yes |
| program/saved_sessions/content.rs:1089 | warning | plural | `The session has no room for the stages of 1 list\|{lists} lists in {file}. They stay until bigjson ends.` | – | – |
| program/saved_sessions/content.rs:1099 | error | built | `The session cannot be saved: {reason}` | ui, spec | yes |
| program/saved_sessions/entry.rs:17 | error | built | `The session {name} cannot be read: it is not as expected: {error}` | – | – |
| program/saved_sessions/entry.rs:25 | error | built | `The session {name} cannot be read: {name} is not as expected: {error}` | – | – |
| program/saved_sessions/entry.rs:30 | error | built | `The session {name} cannot be read: the field {name} is missing` | – | – |
| program/saved_sessions/entry.rs:73 | error | built | `The session {name} cannot be read: it is not as expected: a field is there twice` | – | – |
| program/saved_sessions/lock.rs:91 | log | built | `There are no locks at {path:?}, so nothing keeps another bigjson from opening this session: {error}` | – | – |
| program/saved_sessions/locked.rs:167 | error | built | `The session cannot be saved: its folder for copies is a link or a file` | – | – |
| program/saved_sessions/names.rs:38 | error | built | `A name has 1 to {SESSION_NAME_MAX_CHARS} characters, without / and \` | ui, spec | yes |
| program/saved_sessions/project.rs:139 | error | built | `The session {name} cannot be read: a path in it leads outside of its project` | – | – |
| program/saved_sessions.rs:155 | error | built | `The folder {} cannot be used for sessions: {error}` | – | yes |
| program/saved_sessions.rs:234 | log | built | `{} sessions have the name {name:?}. The one that was used last is taken.` | – | yes |
| program/saved_sessions.rs:372 | error | built | `The session {} is open` | – | yes |
| program/saved_sessions.rs:378 | error | built | `The session cannot be deleted: {error}` | – | yes |
| program/saved_sessions.rs:413 | log | built | `{deleted:?} cannot be deleted yet: {error}` | – | yes |
| program/saved_sessions.rs:436 | log | built | `{folder:?} cannot be deleted: {error}` | – | yes |
| program/saved_sessions.rs:448 | error | built | `The folder of sessions, {}, cannot be used: {reason}` | – | yes |
| program/saved_sessions.rs:454 | error | built | `The folder of sessions, {path}, cannot be used: it is a link or a file` | – | – |
| program/saved_sessions.rs:542 | error | built | `The session {name} cannot be read: {name} in its folder is a link, or of another kind` | – | yes |
| program/saved_sessions.rs:549 | error | built | `The session {name} cannot be read: its state has more than {max} MiB` | – | – |
| program/saved_sessions.rs:575 | error | built | `The session {name} cannot be read: {reason}` | ui, spec | yes |
| program/saved_sessions.rs:609 | log | built | `The values in the sessions are not kept out of Git: {error}` | – | yes |
| program/saved_sessions.rs:642 | error | built | `The session {} cannot be read: its lock is a link or a folder` | – | yes |
| program/saved_sessions.rs:655 | error | built | `The session {} cannot be locked: {error}` | – | yes |
| program/saved_sessions.rs:664 | error | built | `The session {} is open in another bigjson.` | – | yes |
| program/saved_sessions.rs:697 | error | built | `There is a session {name} already` | ui, spec | yes |
| program/saved_sessions.rs:868 | error | inline | `There is no such session` | – | yes |
| program/server/addresses.rs:15 | log | built | `The network addresses of this computer cannot be read: {error}` | – | – |
| program/server/addresses.rs:52 | output | built | `http://{host}/?t={token}` | – | yes |
| program/server/download.rs:94 | log | built | `A download could not be deleted: {error}` | – | – |
| program/server/download.rs:146 | error | built | `The download cannot be written: {error}` | – | yes |
| program/server/download.rs:152 | error | built | `The download cannot be written: its folder is a link` | – | – |
| program/server/download.rs:185 | error | built | `The download cannot be offered: the file is not in its folder` | – | – |
| program/server/download.rs:198 | error | built | `The download cannot be offered: bigjson has stopped` | – | – |
| program/server/download.rs:272 | error | built | `{OFFERS_MAX} downloads are waiting already. Try again in a minute.` | – | yes |
| program/server/download.rs:279 | error | built | `The download cannot be offered: {reason}` | – | – |
| program/server/download.rs:390 | label | inline | `download` | spec | yes |
| program/server/http.rs:30 | error | constant | `Open the link that bigjson printed in the terminal.` | spec | yes |
| program/server/http.rs:31 | error | constant | `This request does not come from the page of bigjson, so it is refused.` | – | – |
| program/server/http.rs:32 | error | constant | `This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again.` | – | – |
| program/server/http.rs:109 | error | inline | `This is not possible here.` | – | – |
| program/server/http.rs:167 | error | inline | `There is nothing here.` | – | – |
| program/server/program.rs:27 | error | inline | `Nothing is piped into bigjson. For example: kubectl logs my-pod \| bigjson --from-pipe` | – | – |
| program/server/program.rs:68 | error | built | `bigjson cannot start: {error}` | – | – |
| program/server/program.rs:80 | error | built | `Something went wrong inside bigjson, at {place}.` | – | yes |
| program/server/program.rs:104 | error | built | `bigjson cannot start: {error}` | – | – |
| program/server/program.rs:125 | warning | inline | `Warning: anyone on the network who has the link can reach the files, and the connection is not encrypted.` | – | – |
| program/server/program.rs:147 | hint | inline | `Press Ctrl+C to stop bigjson.` | – | – |
| program/server/program.rs:157 | hint | built | `Open this link in your browser: {url}` | – | – |
| program/server/upload.rs:59 | error | inline | `The copy was stopped, because nothing more of the file came` | – | – |
| program/server/upload.rs:76 | error | inline | `The name of the file cannot be read` | – | – |
| program/server/upload.rs:125 | error | inline | `The connection was lost during the copy` | – | – |
| program/server/work.rs:261 | error | inline | `The folder does not answer. The drive may be disconnected.` | – | – |
| program/server/work.rs:299 | log | built | `A thread for filters is missing: {error}` | – | – |
| program/server/work.rs:473 | error | inline | `Something went wrong inside bigjson. Try again.` | – | – |
| program/server.rs:200 | log | built | `The server ended: {error}` | – | – |
| program/server.rs:203 | log | built | `Serving on {address}` | – | – |
| program/server.rs:283 | warning | inline | `The disk does not answer, so bigjson ends without waiting for it. The last changes of the session may be missing.` | – | – |
| program/server.rs:292 | error | built | `Port {0} is in use. Choose another with --port.` | spec | yes |
| program/server.rs:294 | error | built | `No port from {FIRST_PORT} to {LAST_PORT} is free. Choose another with --port.` | – | – |
| program/server.rs:297 | error | inline | `None of the files can be opened.` | – | yes |
| program/server.rs:299 | error | built | `These are {0} files. Add --yes to open more than {SOURCE_FILES_UNASKED_MAX} at once.` | – | yes |
| program/server.rs:302 | error | built | `These are more than {SOURCE_FILES_MAX} files. That is the most that bigjson opens at once from a manifest, a folder or a list.` | – | – |
| program/server.rs:362 | log | built | `Deleted {old} old copies` | – | – |
| program/server.rs:464 | notification | built | `{count} sessions have the name {name}. The one that was used last is open.` | – | – |
| program/server.rs:500 | hint | inline | `The page asks for each of them.` | – | – |
| program/server.rs:502 | warning | inline | `Somebody else made this session. The page asks for each of them.` | – | – |
| program/server.rs:505 | warning | plural | `{count} file was\|files were not opened. {who}` | ui | yes |
| program/server.rs:524 | empty | built | `There are no sessions in {folder}` | – | yes |
| program/server.rs:544 | status | inline | `  open in another bigjson` | ui, spec | yes |
| program/server.rs:545 | status | inline | `  cannot be read` | ui, spec, query | yes |
| program/server.rs:558 | status | plural | `{count} file\|files` | – | – |
| program/server.rs:566 | label | built | `{number} B\|KB\|MB\|GB\|TB` | – | – |
| program/server.rs:588 | status | inline | `now` | ui | yes |
| program/server.rs:594 | status | plural | `{count} minute\|minutes\|hour\|hours\|day\|days ago` | – | yes |
| program/server.rs:698 | warning | plural | `The system lets bigjson open no more files, so {left_out} of them was\|were left out. On macOS and Linux, "ulimit -n" with a higher number before the start allows more.` | – | – |
| program/server.rs:736 | notification | inline | `Standard input is not open yet. It opens on the page by itself: lines as soon as there are two, a JSON document when all of it is here.` | – | – |
| program/server.rs:779 | status | plural | `{others} more problem\|problems{when}. The terminal names them all.` | – | yes |
| program/server.rs:798 | error | built | `The system gives no random numbers: {error}` | – | – |
| program/server.rs:834 | error | built | `The address cannot be used: {error}. Choose another with --host or --port.` | – | – |
| program/session/chain.rs:28 | error | built | `A chain has at most {STAGE_DEPTH_MAX} stages` | spec | yes |
| program/session/chain.rs:33 | error | inline | `The filters of these stages are too long together` | spec | yes |
| program/session/export.rs:158 | label | built | `{stem}.filtered\|export.{extension}` | – | – |
| program/session/export.rs:187 | error | built | `{} is open here. Choose another name.` | – | – |
| program/session/message.rs:65 | error | inline | `bigjson was started with --read-only, so nothing can be changed` | – | – |
| program/session/message.rs:72 | error | built | `The message cannot be read: {reason}` | – | – |
| program/session/saved.rs:166 | log | built | `There is no place for copies: {failure}` | – | – |
| program/session/saved.rs:263 | log | built | `Old indexes cannot be deleted: {error}` | – | – |
| program/session/saved.rs:411 | error | inline | `One of these files is not a missing file of this session` | – | – |
| program/session/saved.rs:495 | log | built | `A copy that nobody names cannot be deleted: {error}` | – | – |
| program/session/saved.rs:841 | log | built | `Old indexes cannot be deleted: {error}` | – | – |
| program/session/saved.rs:1030 | warning | built | `The folder of the session {name} knows no locks. Do not open it in another bigjson at the same time: both would lose changes.` | – | – |
| program/session/saved.rs:1038 | error | inline | `No session is open. Save the open files as a session first.` | – | – |
| program/session/stages.rs:348 | error | inline | `This chain is too long for one filter` | – | yes |
| program/session/storage.rs:309 | log | built | `Unused indexes cannot be deleted: {error}` | – | – |
| program/session/switch.rs:142 | log | built | `Something is left of a new session: {failure}` | – | – |
| program/session/switch.rs:154 | error | built | `There is a session {name} already` | ui, spec | yes |
| program/session/switch.rs:164 | error | inline | `This session was open here just now, and something still reads its files: the disk may not answer. Try again in a moment.` | – | – |
| program/session/tab.rs:181 | error | inline | `Too many requests of this tab are waiting` | – | – |
| program/session/tab.rs:286 | error | inline | `This was cancelled` | – | yes |
| program/session/tab.rs:311 | error | inline | `Another session was opened` | – | yes |
| program/session/tab.rs:635 | error | built | `This needs a message of {} bytes. The limit is {MESSAGE_MAX_BYTES} bytes.` | – | – |
| program/session.rs:36 | log | built | `Tab {} is connected` | – | – |
| program/session.rs:72 | log | built | `Tab {} is gone` | – | – |
| program/sources.rs:216 | error | built | `{path} is not a manifest: it is larger than {limit} MiB` | – | yes |
| program/sources.rs:231 | error | built | `{path} is not a manifest: {reason}` | spec | yes |
| program/sources.rs:236 | error | built | `{path} is not a manifest: it is not a file` | – | yes |
| program/sources.rs:250 | error | built | `{path} is not a manifest: it is not UTF-8` | – | – |
| program/sources.rs:252 | error | built | `{path} is not a manifest: it is not JSON ({error})` | – | yes |
| program/sources.rs:254 | error | built | `{path} is not a manifest: it is not an array` | – | yes |
| program/sources.rs:257 | error | built | `{path} is not a manifest: it names no files` | – | yes |
| program/sources.rs:262 | error | built | `{path} is not a manifest: entry {number} must be a path, or an object with "path" and, if wanted, "as": "json" or "jsonl"` | – | – |
| program/sources.rs:307 | error | built | `Standard input is not a list of paths: {reason}` | spec | yes |
| program/sources.rs:328 | error | built | `Standard input is not a list of paths: it is not UTF-8` | – | – |
| program/sources.rs:331 | error | built | `Standard input is not a list of paths: it names no files` | – | yes |
| program/stages.rs:111 | error | built | `A chain has at most {STAGE_DEPTH_MAX} stages` | spec | yes |
| program/stages.rs:116 | error | built | `A list has at most {STAGES_MAX} stages. Delete some first.` | spec | yes |
| program/stages.rs:122 | error | inline | `This list cannot have more stages. Close the file and open it again.` | – | yes |
| program/stages.rs:150 | error | inline | `There is a stage with this filter already` | spec | yes |
| program/stages.rs:198 | error | inline | `This stage is no longer there` | ui, spec | yes |
| program/stages.rs:222 | error | inline | `The filters of these stages are too long together. Delete some stages first.` | spec | yes |
| program/stages.rs:251 | error | inline | `A stage needs a filter` | – | yes |
| program/stages.rs:265 | error | built | `A name has 1 to {STAGE_NAME_MAX_CHARS} characters` | ui, spec | yes |
| program/stages.rs:284 | error | built | `A file has at most {TREES_MAX} lists with stages. Delete the stages of some first.` | – | yes |
| program/stages.rs:289 | error | inline | `This file cannot have stages in more lists. Close it and open it again.` | – | yes |
| program/server/http.rs:42 | error | inline | `bigjson has stopped.` | – | – |

### The core: 183 texts

| Place | Kind | Made | Text | Defined in | Test |
|---|---|---|---|---|---|
| core/cond/chain.rs:63 | error | inline | `Expected a field or a value` | ui, cond | yes |
| core/cond/chain.rs:94 | error | built | `These stages have more than {PATTERNS_MAX} regular expressions` | – | yes |
| core/cond/complete.rs:687 | help | inline | `both must pass` | ui, cond, query | – |
| core/cond/complete.rs:687 | help | inline | `either may pass` | ui, cond | – |
| core/cond/complete.rs:737 | help | inline | `broken lines` | ui, spec, cond | yes |
| core/cond/complete.rs:738 | help | inline | `readable records` | ui, cond | yes |
| core/cond/complete.rs:754 | help | inline | `minimum` | ui, cond | yes |
| core/cond/complete.rs:755 | help | inline | `median` | ui | yes |
| core/cond/complete.rs:756 | help | inline | `p95` | ui | yes |
| core/cond/complete.rs:757 | help | inline | `maximum` | ui | yes |
| core/cond/complete.rs:780 | help | constant | `mix` | – | yes |
| core/cond/complete.rs:781 | help | constant | `str` | ui | yes |
| core/cond/complete.rs:782 | help | constant | `int` | cond | yes |
| core/cond/complete.rs:783 | help | constant | `num` | – | – |
| core/cond/complete.rs:784 | help | constant | `bool` | query | yes |
| core/cond/complete.rs:785 | help | constant | `arr` | – | yes |
| core/cond/complete.rs:786 | help | constant | `obj` | – | yes |
| core/cond/complete.rs:787 | help | constant | `null` | spec, cond, query | yes |
| core/cond/complete.rs:844 | help | constant | `the field is present` | ui, cond | – |
| core/cond/complete.rs:845 | help | constant | `the field is absent` | ui, spec, cond | – |
| core/cond/complete.rs:846 | help | constant | `length of text, array, object` | ui, cond | yes |
| core/cond/complete.rs:847 | help | constant | `JSON type name` | ui, cond | – |
| core/cond/complete.rs:848 | help | constant | `text in lower case` | ui, cond | – |
| core/cond/complete.rs:849 | help | constant | `text in upper case` | ui, cond | – |
| core/cond/complete.rs:850 | help | constant | `some element passes` | ui, cond | – |
| core/cond/complete.rs:851 | help | constant | `every element passes` | ui, cond | – |
| core/cond/complete.rs:852 | help | constant | `how many elements pass` | ui, cond | – |
| core/cond/complete.rs:858 | help | constant | `record number` | ui, spec, cond | yes |
| core/cond/complete.rs:859 | help | constant | `size of the record` | ui, cond, query | – |
| core/cond/complete.rs:860 | help | constant | `false for broken lines` | ui, cond | – |
| core/cond/complete.rs:861 | help | constant | `the raw text` | ui, cond | yes |
| core/cond/complete.rs:862 | help | constant | `name of the member` | cond | yes |
| core/cond/complete.rs:868 | help | constant | `equals` | ui, cond | – |
| core/cond/complete.rs:869 | help | constant | `is not` | ui, spec, cond, query | yes |
| core/cond/complete.rs:870 | help | constant | `greater than` | ui, cond | – |
| core/cond/complete.rs:871 | help | constant | `at least` | ui, spec, cond, query | yes |
| core/cond/complete.rs:872 | help | constant | `less than` | ui, spec, cond, query | yes |
| core/cond/complete.rs:873 | help | constant | `at most` | ui, spec, cond, query | yes |
| core/cond/complete.rs:874 | help | constant | `is one of` | ui, spec, cond, query | yes |
| core/cond/complete.rs:875 | help | constant | `holds` | – | yes |
| core/cond/complete.rs:876 | help | constant | `begins with` | ui, spec, cond, query | yes |
| core/cond/complete.rs:877 | help | constant | `ends with` | ui, spec, cond, query | yes |
| core/cond/complete.rs:878 | help | constant | `regular expression` | ui, spec, cond, query | yes |
| core/cond/complete.rs:879 | help | constant | `type or format` | ui, cond | yes |
| core/cond/complete.rs:880 | help | constant | `is null` | ui, spec, cond, query | yes |
| core/cond/lexer.rs:265 | error | inline | `Missing closing quote` | ui, cond, query | yes |
| core/cond/lexer.rs:273 | error | inline | `This text has an escape that JSON does not allow` | ui, cond | yes |
| core/cond/lexer.rs:281 | error | inline | `Missing closing "/"` | ui, cond, query | yes |
| core/cond/lexer.rs:291 | error | built | `This filter has more than {PATTERNS_MAX} regular expressions` | cond | yes |
| core/cond/lexer.rs:355 | error | built | `"{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract` | cond | yes |
| core/cond/lexer.rs:359 | error | built | `Write ."{run}" for a field with a hyphen in its name, or put spaces around "-" to subtract` | cond | yes |
| core/cond/lexer.rs:419 | error | built | `Unexpected "{first}"` | ui, cond, query | yes |
| core/cond/parser.rs:95 | error | built | `Missing "{punctuation}"` | ui, cond, query | yes |
| core/cond/parser.rs:102 | error | inline | `This condition is nested too deeply` | cond | yes |
| core/cond/parser.rs:112 | error | inline | `This ")" has no matching "("` | ui, cond | yes |
| core/cond/parser.rs:115 | error | built | `Unknown operator "{source}".{hint}` | ui, cond | yes |
| core/cond/parser.rs:117 | error | built | `Expected "and" or "or" before {source}` | ui, cond | yes |
| core/cond/parser.rs:118 | error | built | `Expected "and" or "or" before "{source}"` | cond | yes |
| core/cond/parser.rs:198 | error | built | `"{name}" needs text, use "matches" for a pattern` | ui, cond | yes |
| core/cond/parser.rs:212 | error | inline | `"matches" needs a pattern such as /time ?out/i` | ui, cond | yes |
| core/cond/parser.rs:219 | error | inline | `Expected a type or format after "is not\|is"` | ui, cond | yes |
| core/cond/parser.rs:223 | error | built | `Unknown type "{name}".{hint}` | ui, cond, query | yes |
| core/cond/parser.rs:235 | error | inline | `Expected a list such as ["a", "b"] after "in"` | ui, cond | yes |
| core/cond/parser.rs:242 | error | inline | `Expected a value in the list` | ui, cond | yes |
| core/cond/parser.rs:274 | error | built | `"{source}" is not a real date` | ui, cond | yes |
| core/cond/parser.rs:372 | error | built | `Unknown field "{source}". Use {known}` | ui, cond, query | yes |
| core/cond/parser.rs:388 | error | built | `Expected a value after "{before}"` | ui, cond, query | yes |
| core/cond/parser.rs:390 | error | inline | `Expected a field or a value` | ui, cond | yes |
| core/cond/parser.rs:421 | error | built | `Unknown function "{source}".{hint}` | ui, cond, query | yes |
| core/cond/parser.rs:430 | error | built | `"{name}" is written {signature}` | ui, cond, query | yes |
| core/cond/parser.rs:432 | error | built | `"{name}" needs a field name` | ui, cond | yes |
| core/cond/parser.rs:464 | error | inline | `Expected a field name after "."` | ui, cond | yes |
| core/cond/parser.rs:559 | error | constant | `Expected a position such as [0], or [*]` | ui, cond | yes |
| core/cond/parser.rs:604 | hint | built | ` Did you mean "{name}"?` | ui, cond, query | yes |
| core/cond/pattern.rs:39 | error | constant | `This regular expression is not valid` | ui, cond, query | yes |
| core/cond/pattern.rs:46 | error | built | `The flag "{flag}" is not supported. Use i, m, s or x` | cond | yes |
| core/cond/pattern.rs:76 | error | inline | `This regular expression is too large` | cond, query | yes |
| core/cond/pattern.rs:80 | error | inline | `Look-around such as (?=…) is not supported` | spec, cond | yes |
| core/cond/pattern.rs:82 | error | inline | `Back-references such as \1 are not supported` | cond | – |
| core/error.rs:108 | error | built | `No file at {path}` | spec | yes |
| core/error.rs:114 | error | built | `You may not read {path}` | spec | yes |
| core/error.rs:120 | error | built | `{path} is a folder` | spec | yes |
| core/error.rs:126 | error | built | `This file is {found}. bigjson reads UTF-8 only.` | spec | yes |
| core/error.rs:133 | error | built | `There is no record or value at {place}` | – | yes |
| core/error.rs:140 | error | constant | `This list is no longer there` | – | yes |
| core/error.rs:143 | error | built | `This has {bytes} bytes. The limit is {limit} bytes.` | – | yes |
| core/error.rs:151 | error | constant | `The file changed since it was opened` | spec | yes |
| core/error.rs:154 | error | constant | `This was cancelled` | – | yes |
| core/error.rs:157 | error | built | `The file cannot be read: {reason}` | spec | yes |
| core/error.rs:160 | error | built | `{path} exists` | spec, cond | yes |
| core/error.rs:166 | error | built | `There is not enough space for {path}` | ui, spec | yes |
| core/error.rs:172 | error | built | `{path} cannot be written: {reason}` | spec | yes |
| core/error.rs:187 | error | constant | `Something went wrong while filtering` | spec | yes |
| core/fields/build.rs:243 | error | built | `` An index on `{field}` would take more than half as much space as the file `` | – | yes |
| core/fields/part.rs:125 | error | inline | `a link or a file is in the place of its folder` | – | – |
| core/fields/room.rs:34 | error | built | `All indexes on fields together take {used} of the {max} that they may take. Delete some of them to make room.` | – | – |
| core/fields.rs:205 | error | built | `` `{field}` cannot be indexed as a field `` | – | yes |
| core/query/analysis/complete.rs:474 | help | inline | `Start from the fields` | ui, spec, query | yes |
| core/query/analysis/complete.rs:532 | help | inline | `obj` | – | yes |
| core/query/analysis/complete.rs:533 | help | inline | `arr` | – | yes |
| core/query/analysis/complete.rs:595 | help | inline | `record` | ui, spec, cond | yes |
| core/query/analysis/complete.rs:596 | help | inline | `item` | – | yes |
| core/query/analysis/complete.rs:597 | help | inline | `position` | – | yes |
| core/query/analysis/complete.rs:598 | help | inline | `result so far` | query | yes |
| core/query/analysis/complete.rs:611 | help | inline | `record number` | ui, spec, cond | yes |
| core/query/analysis/complete.rs:612 | help | inline | `size of the record` | ui, cond, query | – |
| core/query/analysis/complete.rs:613 | help | inline | `name of the member` | cond | yes |
| core/query/analysis/complete.rs:667 | help | inline | `minimum` | ui, cond | yes |
| core/query/analysis/complete.rs:668 | help | inline | `median` | ui | yes |
| core/query/analysis/complete.rs:669 | help | inline | `p95` | ui | yes |
| core/query/analysis/complete.rs:670 | help | inline | `maximum` | ui | yes |
| core/query/analysis/first.rs:29 | error | inline | `The fields of these records are not known. Write a query that ends in {…} with fixed names.` | query | yes |
| core/query/analysis/first.rs:35 | error | inline | `These records have more than 1,000 fields. Write a query with those that you want.` | query | yes |
| core/query/analysis/first.rs:46 | error | inline | `The names of these fields are too long for one query. Write a query with those that you want.` | query | yes |
| core/query/columns.rs:43 | error | inline | `A table needs a query that ends in {…} with fixed names.` | spec, query | yes |
| core/query/columns.rs:54 | error | built | `Two columns have the name "{name}"` | query | yes |
| core/query/columns.rs:112 | error | inline | `A table can have at most 10,000 columns` | query | yes |
| core/query/columns.rs:117 | error | inline | `The names of these columns are too long` | query | yes |
| core/query/hint.rs:233 | hint | built | ` Did you mean "{name}"?` | ui, cond, query | yes |
| core/query/lexer.rs:227 | error | inline | `` Missing closing "`" `` | query | yes |
| core/query/lexer.rs:308 | error | inline | `Missing closing "*/"` | query | yes |
| core/query/lexer.rs:332 | error | inline | `A text in quotes ends with its line. Write \n, or use backquotes` | query | – |
| core/query/lexer.rs:335 | error | inline | `Missing closing quote` | ui, cond, query | yes |
| core/query/lexer.rs:343 | error | inline | `This text has an escape that is not known` | query | yes |
| core/query/lexer.rs:399 | error | inline | `Missing closing "/"` | ui, cond, query | yes |
| core/query/lexer.rs:411 | error | built | `This query has more than {QUERY_PATTERNS_MAX} regular expressions` | query | yes |
| core/query/lexer.rs:415 | error | inline | `This regular expression is too large` | cond, query | yes |
| core/query/lexer.rs:435 | error | built | `"{run}" is not a number. Write it as JSON does: 1, 0.5, 1e3` | query | yes |
| core/query/lexer.rs:445 | error | built | `"{number}" is too large for a number` | query | yes |
| core/query/lexer.rs:458 | error | built | `Unexpected "{first}"` | ui, cond, query | yes |
| core/query/parser.rs:153 | error | built | `Missing "{symbol}"` | ui, cond, query | yes |
| core/query/parser.rs:186 | error | built | `Unexpected "{symbol}"` | ui, cond, query | yes |
| core/query/parser.rs:189 | error | inline | `Use is(x, "string") in place of typeof` | query | yes |
| core/query/parser.rs:204 | error | built | `Expected a value after "{before}"` | ui, cond, query | yes |
| core/query/parser.rs:211 | error | built | `"{word}" is not part of this language: a query has no statements` | query | yes |
| core/query/parser.rs:218 | error | inline | `This query is nested too deeply` | query | yes |
| core/query/parser.rs:239 | error | constant | `Nothing can be set in a query. Use == to compare` | query | yes |
| core/query/parser.rs:240 | error | constant | `"is" needs a type in quotes, such as "string"` | query | yes |
| core/query/parser.rs:241 | error | constant | `A function takes plain names, such as r => r.id` | query | yes |
| core/query/parser.rs:256 | error | constant | `Expected .filter(…), .map(…) or .flatMap(…)` | query | yes |
| core/query/parser.rs:259 | error | inline | `Expected a query such as $.map(r => r.id)` | query | yes |
| core/query/parser.rs:274 | error | inline | `Unexpected "{source}" after the end of the query` | query | yes |
| core/query/parser.rs:294 | error | built | `"{name}" is no step. The steps are filter, map and flatMap, and each works on one record by itself` | query | yes |
| core/query/parser.rs:300 | error | inline | `Missing "("` | – | yes |
| core/query/parser.rs:350 | error | built | `"{name_of_it}" is written {signature}` | ui, cond, query | yes |
| core/query/parser.rs:360 | error | inline | `Put ( ) around the object: r => ({ … })` | query | yes |
| core/query/parser.rs:408 | error | inline | `This function takes one name\|one or two names: the item and its position\|two or three names: the result so far, the item and its position` | query | yes |
| core/query/parser.rs:421 | error | built | `"{word}" cannot be a name` | query | yes |
| core/query/parser.rs:424 | error | built | `This function has the name "{word}" twice` | query | yes |
| core/query/parser.rs:441 | error | inline | `Write a function here, such as x => Number(x)` | query | yes |
| core/query/parser.rs:444 | error | inline | `Expected a function such as r => r.id` | query | yes |
| core/query/parser.rs:515 | error | built | `Put ( ) around "??" or around "{other}"` | query | yes |
| core/query/parser.rs:552 | error | constant | `Put ( ) around one of the comparisons` | query | yes |
| core/query/parser.rs:731 | error | inline | `Expected a name after "."` | query | yes |
| core/query/parser.rs:751 | error | built | `Unknown method "{name}".{hint}` | query | yes |
| core/query/parser.rs:801 | error | constant | `A function can stand only in map, filter, flatMap, some, every, find and reduce` | query | yes |
| core/query/parser.rs:871 | error | inline | `The names in an object are fixed. Use Object.fromEntries for others` | query | yes |
| core/query/parser.rs:875 | error | built | `Unexpected "{source}"` | ui, cond, query | yes |
| core/query/parser.rs:897 | error | built | `"{word}" needs a name here, such as {{short}: {word}}` | query | yes |
| core/query/parser.rs:945 | error | inline | `A regular expression can stand only in /…/.test(text)` | query | yes |
| core/query/parser.rs:953 | error | inline | `"test" is written /…/.test(s)` | – | yes |
| core/query/parser.rs:968 | error | inline | `"$" stands only at the start. Inside a function use its name, such as r` | query | yes |
| core/query/parser.rs:975 | error | built | `Unknown field "{word}". Use {known}` | ui, cond, query | yes |
| core/query/parser.rs:1001 | error | built | `Unknown name "{word}".{hint}` | ui, query | yes |
| core/query/parser.rs:1020 | hint | built | ` Write {value}["{name}"] for a name with a hyphen` | query | yes |
| core/query/parser.rs:1030 | error | built | `Unknown function "{name}".{hint}` | ui, cond, query | yes |
| core/query/parser.rs:1034 | error | inline | `Missing "("` | – | yes |
| core/query/parser.rs:1066 | error | built | `Unknown type "{name}".{hint}` | ui, cond, query | yes |
| core/query.rs:72 | error | inline | `This query is too long` | query | yes |
| core/save/sink.rs:13 | label | constant | `standard output` | spec | yes |
| core/save/target.rs:87 | error | inline | `it is a folder` | – | yes |
| core/save/target.rs:89 | error | inline | `it is not a regular file` | – | yes |
| core/save/target.rs:174 | error | inline | `another file took the place of the new one` | – | – |
| core/saved.rs:260 | error | inline | `the state of the indexed file was not saved yet` | – | – |
| core/saved.rs:445 | error | inline | `a link or a file is in the place of its folder` | – | – |
| core/scan.rs:34 | error | constant | `empty line` | spec, query | yes |
| core/scan.rs:37 | error | constant | `not valid UTF-8` | spec | yes |
| core/scan.rs:41 | error | constant | `the value is not complete` | spec | yes |
| core/scan.rs:45 | error | constant | `unexpected character` | spec | yes |
| core/scan.rs:48 | error | constant | `escape that JSON does not allow` | ui, spec, cond | yes |
| core/scan.rs:51 | error | constant | `control character in a string` | spec | yes |
| core/scan.rs:54 | error | constant | `text after the end of the value` | spec | – |
| core/source.rs:156 | error | inline | `it is not a regular file` | – | yes |

### The npm launcher: 2 texts

| Place | Kind | Made | Text | Defined in | Test |
|---|---|---|---|---|---|
| npm/launcher/bin/bigjson.js:45 | error | built | `bigjson: there is no program for this system ({system}). Supported: {systems}. If yours is one of them, install again without --omit=optional. If it is not, please report it at {link}` | – | – |
| npm/launcher/bin/bigjson.js:86 | error | built | `bigjson: cannot start the program: {reason}` | – | – |

### Developer commands (`xtask`): 45 texts

| Place | Kind | Made | Text | Defined in | Test |
|---|---|---|---|---|---|
| xtask/src/generate/size.rs:20 | error | inline | `a size is a number and one of KB, MB, GB, KiB, MiB, GiB, such as 1.5GB or 10MiB` | – | – |
| xtask/src/generate/size.rs:35 | error | inline | `the size is too large` | – | – |
| xtask/src/generate.rs:30 | help | inline | `Requests of a web shop, as JSONL` | – | – |
| xtask/src/generate.rs:32 | help | inline | `Orders, as one JSON document` | – | – |
| xtask/src/generate.rs:34 | help | inline | `User accounts, as JSONL` | – | – |
| xtask/src/generate.rs:36 | help | inline | `Events of a browser, as JSONL` | – | – |
| xtask/src/generate.rs:71 | output | constant | `missing-user-id` | – | yes |
| xtask/src/generate.rs:72 | output | constant | `bad-email` | – | yes |
| xtask/src/generate.rs:73 | output | constant | `latency-as-text` | – | yes |
| xtask/src/generate.rs:75 | output | constant | `long-notes` | – | yes |
| xtask/src/generate.rs:85 | help | inline | `The size of the file, such as 500MB or 1GiB (KB, MB, GB: powers of 1000; KiB, MiB, GiB: powers of 1024). Whole records are added until the file is at least this large, so it can be larger by part of a record. 0KB gives no record. For orders, the size counts the whole document` | – | – |
| xtask/src/generate.rs:91 | help | inline | `The number of records` | – | yes |
| xtask/src/generate.rs:92 | help | inline | `N` | ui | yes |
| xtask/src/generate.rs:99 | help | inline | `The data set to write` | – | – |
| xtask/src/generate.rs:104 | help | inline | `Another seed gives other records; 0 gives those of the preview` | – | – |
| xtask/src/generate.rs:105 | help | inline | `N` | ui | yes |
| xtask/src/generate.rs:107 | help | inline | `The file to write [default: target/gen/DATASET.jsonl, or .json for orders, under the current folder]` | – | – |
| xtask/src/generate.rs:109 | help | inline | `PATH` | – | – |
| xtask/src/generate.rs:125 | error | built | `cannot write {path}: {error}` | – | yes |
| xtask/src/generate.rs:153 | output | built | `path: {path}` | – | – |
| xtask/src/generate.rs:154 | output | built | `bytes: {bytes}` | – | – |
| xtask/src/generate.rs:155 | output | built | `records: {records}` | – | – |
| xtask/src/generate.rs:156 | output | built | `broken: {broken}` | – | – |
| xtask/src/main.rs:12 | help | inline | `xtask` | – | yes |
| xtask/src/main.rs:12 | help | inline | `Developer commands for bigjson` | – | – |
| xtask/src/main.rs:20 | help | inline | `Write a synthetic test file` | – | – |
| xtask/src/main.rs:22 | help | inline | `Assemble the npm packages` | spec | – |
| xtask/src/npm/assemble.rs:37 | error | built | `Missing binary: {paths}` | – | – |
| xtask/src/npm/assemble.rs:69 | error | built | `{folder} is there already and is not the package {name}. Delete it or choose another --out.` | – | – |
| xtask/src/npm/assemble.rs:77 | error | built | `Cannot delete {folder}: {e}` | – | – |
| xtask/src/npm/assemble.rs:136 | label | inline | `View, filter and edit very large JSON and JSONL files in the browser.` | – | – |
| xtask/src/npm/assemble.rs:151 | label | built | `The bigjson program for {platform}.` | – | – |
| xtask/src/npm/assemble.rs:159 | error | built | `Cannot create {folder}: {e}` | – | – |
| xtask/src/npm/assemble.rs:165 | error | built | `Cannot copy {from} to {to}: {e}` | – | – |
| xtask/src/npm/assemble.rs:171 | error | built | `Cannot write {path}: {e}` | – | – |
| xtask/src/npm/assemble.rs:179 | error | built | `Cannot set the permissions of {path}: {e}` | – | – |
| xtask/src/npm/names.rs:19 | error | built | `Cannot read {shown}: {e}` | – | – |
| xtask/src/npm/names.rs:21 | error | built | `{shown} is not JSON: {e}` | – | – |
| xtask/src/npm/names.rs:24 | error | built | `` {shown} has no text `{key}` `` | – | – |
| xtask/src/npm.rs:18 | help | inline | `` The folder with `<platform>/bigjson` (`bigjson.exe` for Windows) `` | – | – |
| xtask/src/npm.rs:19 | help | inline | `DIR` | – | – |
| xtask/src/npm.rs:21 | help | inline | `The folder in which the package folders are written` | – | – |
| xtask/src/npm.rs:22 | help | inline | `DIR` | – | – |
| xtask/src/npm.rs:24 | help | inline | `Write the package of one platform only, beside the main package` | – | – |
| xtask/src/npm.rs:25 | help | inline | `PLATFORM` | – | – |
