# bigjson phase 5, package p1: task list

**Package:** small points of the server and the core, from "Package p" in `2026-12-26-bigjson-phase-5-hardening.md`, by the list of the brief. Branch `claude/p5-p1-server`.

For each point first a test or a run that shows it. A point that does not hold any more gets one line and no code. A mend of more than about 60 lines, or one that changes what the design says, goes into the report. One commit for each point.

- [x] 1. An export of a list that is gone is refused with `container_gone`, before the target is touched
- [x] 2. The guard of CSV and TSV: a cell that begins with a tab or a carriage return too (question 13). References, cases, demo, README
- [x] 3. The core index reports the chunks that it drops, and a deleted `.data` file is made again
- [x] 4. Standard input: one faulty line, blanks alone, `--in` in a document that breaks off
- [x] 5. `hello` takes the turn of the trees before the hub
- [x] 6. The points 14, 15 and 33 of the plan
- [x] 7. Windows: error 5 of a file that may not be written. The errors 32 and 33 of `rename_patiently`: its file is that of package 4-s2, so the mend stands in the report
- [x] 8. `RowSearch::new` hears its signal
- [x] 9. `run_export_with`, `Files::laid`, `line_numbers_wait_for_the_index`

## Decisions

- **1.** The look stands where the records of a view are taken (`taken_of`), before the target is known. So an export and its preview give one answer, with a filter, with a query and as a download.
- **2.** A line feed gets no `'`: question 13 names the tab and the carriage return. In TSV both are written as `\t` and `\r`, and the `'` stands before them.
- **3.** The core counts what an index has lost until it is written again (`FieldIndex::lost`), so growth hides nothing. The server asks when a pass is done, and builds again once in a run, as the spec says. A data file that is gone counts as the loss of all its chunks, and the next piece begins a new one.
- **4, `--in`.** One rule: code 1 when the document breaks off before all that was asked for was there, code 0 when the list is whole, code 2 only when the document is whole and the list is not in it. A document of blanks gives no record, the sentence and code 1, as it did with a query.
- **4, a list that breaks off itself (review).** It is opened where its name was found (`Containers::open_by_names`), and not through the index of the document, which has no such record once it has come to the break. So what is there is written every time.
- **4, one faulty line from standard input.** Taken as JSONL by the table in section 14 of the spec ("cannot be the start of a JSON value"). A change would change the design: it goes into the report, and no code.
- **6.** Point 15 is there since phase 3 (`unsaved`), and the comments of point 33 say what is counted. Point 14: a copy that is open has a lock beside it, which several programs can hold.
- **7.** Error 5 says to whoever opens a file that this user may not write to it. Only a rename says it of a file that somebody has open.
- **9.** Nothing but one test called `Files::laid`, so it goes. The test of the line numbers gives the export four threads: one alone reads the chunks in their order and never waits for a number.
