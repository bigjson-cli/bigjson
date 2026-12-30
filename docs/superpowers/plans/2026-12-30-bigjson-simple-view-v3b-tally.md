# bigjson simple view, part v3b: the demo counts many files

**Package:** "Package v3: The demo server" in [the plan](2026-12-30-bigjson-simple-view.md), the four tests `a tally counts each file once` to `an export of several views`. Branch `claude/v3-tally`.

- [x] 1. The size of the matches: `Count.bytes` in `passes.ts`
- [x] 2. `tally.open` and `tally.close`: `handlers/tally.ts`, 8 files at once, 500 at most, one tally for each tab
- [x] 3. The tally follows its files: an edit, a save, a reload, a closed file
- [x] 4. `profile.get` with `more`: one sample over all files
- [x] 5. `export` with `more`: one file after the other, the columns of all
- [x] 6. A new file in `web/contract/`: the demo against the program, for what the program answers already
- [x] 7. The search in a tally, once `v3a` has it

## Decisions

- **A tally uses `Count`**, which counts a view. So both say the same, a change is followed record by record, and the pace of the tests holds for both. `passes.ts` gets one number more, the bytes.
- **The size of the last match** ends with its text; every other one goes to the start of the next record, so with its line end. That is the rule of the core (`sizes_at`).
- **The number of a tally is that of its request**, as in the program. A page compares it.
- **A refused filter leaves the tally before as it was**, as in the program: only a tally that is answered ends the one before.
- **A file that is not open, or is an object, is `failed`** when its turn comes. One that is closed later is told no more, and does not keep `done` back.
- **How the tally hears of a change:** `DemoPending` has `followers`, who are told of each step in the records of a file, and when all of them are others. Views are not used for that: a save tells the page where each view leads.
- **Growth:** the files of the demo grow only when a test says so, and what is new is seen after a reload. So growth is an index that goes on, and a reload.
- **The share of each file in a common profile** is that of its bytes, and 20 records at least. One file alone has the sample of today.
- **`profile.ready` of several files** names the file of the request, once the index of the last one is there. A bulk change in any of them names that file, as today.
- **What does not fit** (`more` beside a container, an object among them, a view named twice, more than 500) is `bad_request`: no page of ours asks for it.
- **The number of the first record that failed** in an export is that in its own file: the answer has no place for the name of the file.
- **`analyze` with `more`** offers the fields and values of the common profile, which is kept until a file, its changes or its known records are others.
