# bigjson: the simple view, the filter popup and the choice of files — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One bar with a search, `Filter`, `Schema` and a menu stands above the records. The filter is read and edited in a popup, as code or as a tree. One, some or all open files are in view at once, and each file says how many of its records match.

**Architecture:** The program reads every filter and gives its tree with places, cut from the tokens, in `analyze`. The page writes text from the tree and asks again. The search is one more link of the chain that a view has already. The records of several files are joined **in the page**: each file keeps its own view, change state and saves, and a class `Joined` puts their lists behind each other for the scroller. Counts of files that nobody looks at come from one request, `tally.open`, and need no view.

**Tech Stack:** as in phase 4. No new crate and no new npm package.

**The designs** are the authority: [simple view](../specs/2026-12-30-bigjson-simple-view-design.md) and [filter popup](../specs/2026-12-30-bigjson-filter-popup-design.md), both approved by the owner. The preview is older than one point: `Collapse all` does not close the menu, as Simple, 6 says.

## In short

| Question | Answer |
|---|---|
| Does the parser need places in its tree? | No. The tree of the popup is cut from the tokens, which have places. `Tree` and the parser stay as they are |
| How does an edit become text? | The page writes the whole text from the tree. The words of boxes that were not edited stay |
| What becomes of the stages of a session? | The way to the shown stage becomes the filter. Every stage stays in the session and stands in `Recent`. Nothing is deleted |
| One list over several files: where? | In the page, over one view for each file near the screen |
| Can the popup and the bar be used before the files? | Yes. Packages v1 to v12 make a whole that can be released. n1 to n8 come after |
| What of phase 4 comes first? | c1 at once, then c2. s3 waits for v11. See "Phase 4 beside it" |
| Is anything slow? | No: see the numbers below |

## What was tried before this plan was written

The seams were built in a scratch copy of `d1113f8`, which is thrown away. All numbers are from Linux with 4 cores, the release build and the real program unless a row says otherwise.

| What | Result |
|---|---|
| **The tree of a filter**, 435 cases of the Conditions reference that have a tree and 10,000 random filters: written from the tree and read again | the same tree each time. For the random ones also the same answer on 9 records, broken ones among them |
| The demo against the program: all 506 cases and 10,000 random filters | 10,506 texts, 10,435 trees, **no difference**. With one guard taken out, 387 and 1,278 differ, so the test can fail |
| The tree of a filter of 10,006 characters | 0.5 ms in the program, beside 0.6 ms for the rest of `analyze`; 1 ms in the demo; writing it in the page 0.04 ms |
| The layout of Code, all 10,435 texts | only white space moves; laying out twice changes nothing; 0.9 ms for 9,855 characters. The filter of section 4 of the design comes out as printed there |
| Building that filter in the browser, by keys in the boxes, with undo and `add` | works against the demo server |
| The 45 lines of the help with their 93 records | all right in the demo |
| **The search** as a link of the chain | 171 ms for 1,000,000 records (323 MB). Search and filter: 65 ms, as long as one filter with `and`, and the same 6,226 records |
| **500 files, 163 MB, with 500 views** opened by a client | counted in 240 to 620 ms; 1,000 to 1,300 messages, 1.1 to 1.6 MB; memory of the program 55 to 84 MB. **More than 256 requests at once are refused**, so the client has to send them in parts |
| **The same with one `tally.open`**, 8 files at a time | 250 to 750 ms; 7 to 160 messages, 37 to 45 KB; 50 to 90 MB; the first count after 1 to 15 ms, once 46 ms |
| The same, one file at a time | 1.0 to 1.8 s for a new filter |
| A tally that sleeps 20 ms between two looks | 1.1 to 1.5 s for the same: the pause has to begin at 1 ms |
| **The joined list** in the browser, on the demo server, 5 to 500 files of 3 to 40 records | every record once and in order, down and up, with and without a filter |
| 200 files of which 67 have something, scrolled from top to bottom | 6.4 s when a file is opened only at the border; **1.25 s** when 8 files are opened ahead |
| Files above the screen taken out and put back | the same record stays at the top |
| 500 files of which only the last one matches | 1 view is opened when the counts are known, 500 when they are not |
| **One field list for 500 files** | 145 ms; for one file it equals today's profile |
| `cargo clippy` over the core and the program | clean, after `wanted` was put into a `Box`: `enum Look` in `saved_sessions.rs` had become too large |
| The new texts against the dictionary | pass with the changes of "Words" |

**Learned on the way**

- The design of the popup names `count(tags) >= 2` as an example. The language refuses it: `count` takes a list and a condition. Every text of ours says `count(tags, . == "a") >= 2`.
- **The size of the matches** differed at first between a chunk that was read and one that an index answered: an index knows where records start, not where they end. Now a record counts from its start to the start of the next one in its chunk, and the last one to the end of its text. All tests of the pass then agree but one, whose fixed limit counts the bytes of `Checked`.
- Another request of the same tab replaces an `analyze` that is on its way. The lists under the boxes would so end the check of the draft: they need a lane of their own.
- The completion offers no field behind a comparison yet.
- An `analyze` that was replaced rejects with `cancelled`. Whoever asks has to catch it.
- **The compiler does not say that a new field of a session is not written.** `content.rs` takes it out of what is kept as unknown, so it would be lost at the next save.

**Not tried:** the popup with its real look; the session, the choice and the joined list together in the real page; editing in the joined list; an export of several views; a tally with a schema; a file that changes while it is counted; Firefox and WebKit.

## Global Constraints

- "Global Constraints" and "Rules for every package" of the [plan of phase 4](2026-12-26-bigjson-phase-4-schema.md) hold here, and the [rules for sessions](2026-12-29-bigjson-rules-for-sessions.md) win over both. The commands of the checks stand in the rules.
- The two designs are the authority. Where this plan decides what they leave open, it stands under "Decided in the plan".
- **Only the program knows what a filter means.** No package puts a parser into the page. The demo server has one, and only it uses it.
- No package changes the language of filters. The search is no part of it.
- Every number of a limit is a constant: in Rust in `limits.rs`, in the page in `web/src/limits.ts`, in the demo in `web/src/demo/limits.ts`.
- `cargo tree -p bigjson -e normal` prints the same packages before and after. `web/package-lock.json` does not change.
- A package that changes what a screen shows changes `design/` in the same branch. It takes its screens out of the section "Not built yet" of `screens.json`.
- **No release is made from `main` between the merge of v8 and that of v12.** Before v8 the page is that of today. After v12 it is whole.
- Commits: one line in the imperative with a prefix, no body, no line about a tool.

---

## How to read this plan

- **You are one session with one package.** Read "Decided in the plan", "Seams", "Words" and your own section. First comes the task list, `docs/superpowers/plans/2026-12-30-bigjson-simple-view-<id>-<name>.md`, then the work, test-first.
- "Simple" is the design of the simple view, "Popup" that of the filter popup, "plan 4" the plan of phase 4. "Core" is `crates/bigjson-core/`.
- A seam under "Seams" is the code as it was tried. Its package may give it better names inside; the names that others use stay.

| Word | Meaning |
|---|---|
| place | One list of one file as the tab knows it, `TabPlace` |
| scope | What one search, one filter and one check narrow: all files in view, or one list inside a file. From n2 on |
| tally | The count of many files without views |
| part | One file of the joined list |
| link | One condition of the chain of a view: `StageFilter`. From now on also the search |

## Map

"New" files are made by the package unless "stub" stands there: v4 makes the stubs, and they belong to the package of this table from then on. A package has its files alone while it runs; the column "Needs" makes that so.

### Part one: the bar, the popup and the search

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **v1** Tree and search in the core | core: new `src/cond/form.rs`, `src/cond.rs`, `src/cond/{chain,complete,eval,facts,program,tree}.rs`, `src/cond/chain/`, `src/cond/columns/plan.rs`, `src/cond/pattern.rs` (a test), `benches/stages.rs`, new `tests/{form,search}.rs`, `tests/{stages_property,usage_stages}.rs`; in the program one line each in `src/session/{chain,stages}.rs` and `tests/stages.rs`; the Conditions reference and its cases, both copies | p4-s2, 5-p1 | Opus: a wrong tree changes what a filter means | `claude/v1-core` |
| **v2** Protocol and server | the program: `src/protocol.rs`, `src/protocol/`, `src/session/{analyze,chain,export,requests,saved}.rs`, `src/session/saved/`, `src/saved_sessions/`, `src/saved_sessions.rs`, `src/files.rs`, `src/files/{convert,switch}.rs`, `src/stages.rs`, `src/stages/`, `src/prefs.rs`, `src/server/work.rs`; `tests/{protocol,support,typescript}/`, `tests/{analyze,chains,prefs,sessions,filter}.rs`; the generated `web/src/protocol/`; one line each in `web/src/demo/{server,shapes}.ts`, so that the page compiles | v1, p4-c1 | Opus: the state of a session is the user's work | `claude/v2-server` |
| **v3** The demo server | `web/src/demo/`: new `form.ts`, new `handlers/tally.ts`, `handlers/{analyze,view,profile}.ts`, `query.ts`, `stages.ts`, `shapes.ts`, `server.ts`, `sessions.ts`, `limits.ts`; their tests; new `web/test/{demo-form,demo-search,demo-tally}.test.ts`; `web/contract/` | v2 | Opus: the page is built on it, and it has to say what the program says | `claude/v3-demo` |
| **v4** Seams in the page, words | new `web/src/{filtertext,filterdraft}.ts` with tests; `web/src/{session,files,savestate,layers,limits}.ts` with tests; stubs `web/src/{filterpopup,codefield,filtertree,filterlists,filterhelp,searchbar,viewmenu,found}.ts` and `web/src/styles/{popup,tree,lists,bar}.css`; `web/index.html`, `web/demo.html`; `crates/bigjson-text/` | v3, l6a, 5-o, 5-p2, the owner's answer to question 1 | Opus: it touches the core of the page | `claude/v4-page-seams` |
| **v5** The popup with Code | `web/src/{filterpopup,codefield}.ts`, `web/src/styles/popup.css` (stubs); new `web/test/{filterpopup,codefield}.test.ts` | v4 | Opus: focus, undo and answers that cross | `claude/v5-popup` |
| **v6** Tree | `web/src/filtertree.ts`, `web/src/styles/tree.css` (stubs); new `web/test/filtertree.test.ts` | v4 | Opus: many small states, and an edit must never change another row | `claude/v6-tree` |
| **v7** Suggested, Recent, Syntax | `web/src/{filterlists,filterhelp}.ts`, `web/src/styles/lists.css` (stubs); new `web/test/{filterlists,filterhelp}.test.ts` | v4 | Sonnet: lists with their rules written down | `claude/v7-lists` |
| **v8** The bar and its menu | `web/src/{searchbar,viewmenu}.ts`, `web/src/styles/bar.css` (stubs); `web/src/{layout,panels,sidebar,statusbar,help,rowactions,bulk,bulkedit}.ts`; `web/src/styles/{filter,layout,panels}.css`; deletes `web/src/{filterbar,suggestbar,viewbar}.ts`; their tests; `web/e2e/`; `web/design/steps.ts`, `design/` | v5, v6, v7 | Opus: it takes the old controls away, and nothing may be lost with them | `claude/v8-bar` |
| **v9** What was found, in the row | `web/src/found.ts` (stub); `web/src/{render,dataview,marks,markworker}.ts`, `web/src/styles/data.css`; new `web/test/found.test.ts`, `web/test/{render,states,marks,markworker}.test.ts` | v4 | Opus: it runs for each row while the user scrolls | `claude/v9-found` |
| **v10** The stages go | `web/src/{session,files,savestate,stages,bulk,pending,recordeditor,saveas,statusbar,help,dataview,scroller,rowactions,indexpanel,panels,layout,filterlists,bulkedit}.ts`; deletes `web/src/{stagebar,stagespanel}.ts`, `web/src/styles/stages.css`; their tests; `web/e2e/{stages,stages-queries}.spec.ts` | v8, v9 | Opus: the user's filters must survive | `claude/v10-stages` |
| **v11** The program lets go of them | the program: `src/session/{stages,requests}.rs`, `src/stages.rs`, `src/protocol/{stages,requests,events}.rs`; the generated types; `web/src/demo/{stages,shapes}.ts`, `web/src/demo/handlers/stages.ts`; tests | v10 | Sonnet: it removes two requests | `claude/v11-less` |
| **v12** Joining one | new `web/e2e/{popup,simple-view}.spec.ts`, `web/contract/`, `README.md`, the UI reference (new section 23), `design/parts/SimpleView.html` | v11 | Opus: its faults lie between two programs | `claude/v12-joining` |

### Part two: the files in view

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **n1** Counts of many files | core: `src/pass.rs`, `src/pass/`, `tests/{pass_property,pass_changes,usage_pass}.rs`; the program: new `src/session/tally.rs`, `src/session/filter.rs`, `src/session/filter/`, `src/session.rs`, `src/session/{requests,tab}.rs`; new `tests/tally.rs` | v11 | Opus: passes, tabs and files that grow | `claude/n1-tally` |
| **n2** The choice | new `web/src/{chosen,scope,tallies}.ts`; `web/src/{session,files,savestate,sidebar,topbar,searchbar}.ts`, `web/src/styles/panels.css`; their tests | v12, p4-s3 | Opus: it changes to whom a filter belongs | `claude/n2-choice` |
| **n3** One list | new `web/src/{joined,rowkey}.ts`; `web/src/{dataview,scroller,lines,statusbar,banner,session,files}.ts`, `web/src/styles/data.css`; their tests | n1, n2, p4-f1, p4-f2 | Opus: the most delicate part of the page | `claude/n3-joined` |
| **n4** The fields of several files | core: `src/profile.rs`, `src/profile/sample.rs`, new `tests/usage_profile_lists.rs`; the program: `src/files/profiles.rs`, `src/session/requests.rs`, `tests/requests.rs`; `web/src/demo/{profile.ts,handlers/profile.ts}`; `web/src/{sidebar,filterlists,session,files}.ts` | n3, p4-c2 | Opus: shares that are not right look right | `claude/n4-fields` |
| **n5** Changes in several files | new `web/src/filesteps.ts`; `web/src/{changes,pending,editing,recordeditor,rowactions,saveas,bulkedit,help,session,files}.ts`; their tests | n6, p4-q | Opus: the user's work | `claude/n5-changes` |
| **n6** An export of several files | the program: `src/session/export.rs`, `src/export.rs`, `src/export/`, `src/session/query.rs`, `tests/export.rs`; `web/src/{bulk,session}.ts`, `web/src/demo/handlers/export.ts`; their tests | n4, question 2 | Opus: one file out of many, and a query that counts over all | `claude/n6-export` |
| **n7** A check over several files | `web/src/{schemacheck,schemapanel,tallies}.ts`, `web/src/styles/schema.css`; their tests; the program: `src/session/tally.rs`, `tests/tally.rs` | n5, p4-j | Opus: each file has a schema of its own | `claude/n7-check` |
| **n8** Joining two | new `web/e2e/files-in-view.spec.ts`, `web/contract/`, `README.md`, the UI reference (section 23), `design/parts/` | n7 | Opus: as v12 | `claude/n8-joining` |

```text
p4-s2, 5-p1, l6a, 5-o, 5-p2 on main; question 1 answered

  v1 core ----+
              +--> v2 server --> v3 demo --> v4 seams of the page --+--> v5 popup, Code --+
  p4-c1 ------+                                                     +--> v6 Tree ---------+--> v8 the bar --+
    |                                                               +--> v7 lists --------+                 |
    +--> p4-c2 (beside all of this)                                 +--> v9 in the row ---------------------+
                                                                                                            |
  v10 the stages go (after v8 and v9) <---------------------------------------------------------------------+
    +--> v11 the program lets go --+--> v12 joining one: can be released
                                   +--> n1 tally
                                   +--> p4-s3 --> p4-d --> p4-w --> p4-f1, p4-f2 --> p4-j --> p4-q

  n2 the choice (v12, p4-s3)
    +--> n3 one list (n1, p4-f1, p4-f2) --> n4 fields (p4-c2) --> n6 export --> n5 changes (p4-q)
           --> n7 check over files (p4-j) --> n8 joining two
```

At most four run side by side in part one (v5, v6, v7, v9), and beside them p4-c2. In part two the page's `session.ts` is wanted by nearly all, so n3, n4, n6 and n5 follow each other.

**Who goes first in a shared file**

| File | Order |
|---|---|
| `web/src/session.ts`, `files.ts`, `savestate.ts` | v4, v10, p4-s3, n2, n3, n4, n6 (`session.ts`), n5 |
| `web/src/layout.ts`, `panels.ts` | v8, v10, p4-s3 |
| `web/src/dataview.ts` | v9, v10, p4-f2, n3 |
| `web/src/bulk.ts`, `rowactions.ts` | v8, v10, p4-f2, n6 (`bulk.ts`), n5 (`rowactions.ts`) |
| `web/src/statusbar.ts` | v8, v10, p4-f1, n3 |
| `web/src/sidebar.ts`, `filterlists.ts` | v8 and v7, v10 (`filterlists.ts`), n2 (`sidebar.ts`), n4 |
| `web/src/render.ts`, `styles/data.css` | v9, p4-f2, n3 |
| the program's `session/requests.rs`, `files.rs`, `tests/filter.rs` | p4-c1, v2; then `requests.rs`: v11, n1, n4 |
| the program's `session/filter.rs` | p4-c1, n1, p4-q |
| `web/src/demo/shapes.ts`, `server.ts` | v2 (one line), v3, v11, p4-s3 |
| `design/`, `web/design/steps.ts` | v8. v9 leaves them alone: the one of the two that is merged last draws `SimpleSearch` |
| `crates/bigjson-text/` | l6a, v4. A later package that needs a text of phase 4 or 5 adds it in its own area |

p4-q has `session/filter.rs` after n1. When n1 is late, q goes first and n1 merges behind it: nothing else hangs on that order.

## Phase 4 beside it

**What can start now:** c1 after p4-s2, beside v1, then c2 beside everything. v2 waits for c1, because both have `files.rs` and `session/requests.rs`.

**What waits:** s3 waits for v11, so that it hangs its hooks on a page without stages. d, w, f1, f2, j and q follow it as in plan 4.

**What changes in plan 4**, by its sections. The coordinator puts these sentences into the plan before s3 starts:

| Section of plan 4 | What changes |
|---|---|
| "Decided in the plan" 14 | The search and the filter narrow a check. `within` has them as links, the search first. There is no stage on the screen |
| 15 | "Next stage" is gone. A check is still no filter |
| 25 | **`Check` loses `filter`**, and is split in two. Which records are listed: `isOn`, `show`, `kind`. The schema of the list: `schema`, `isEdited`, `isPartly`. n2 moves the first to the scope and leaves the second with each file. `CheckDraft` stays with the schema |
| 26 | Stays, for each file |
| 28 | `Filter by this`, a suggestion and a filter of the history narrow the check and do not end it. A click on a field opens the popup, also in a check. `Show in context` ends search, filter and check together |
| 29 | `Bulk edit` is off in a check and says `not in a schema check` (Simple, 6). **This is against package q of plan 4:** see question 3 |
| 30 | The button `Schema` takes the place of the switch. `/` goes to the search, also in a check |
| 31 | `SessionPlace.check` as it is. `filter` is the filter, and not one to go back to |
| 32 | Places with an own schema go last from a state that is too large. What it says of stages holds for the kept trees |
| "Seams", TypeScript, `schemacheck.ts` | `newCheck(filter)`, `offCheck`, the field `filter` and the last sentence of `CheckHost.open` go. `specOf(check, within)` stays: `within` are the links of the search and the filter |
| "Seams", TypeScript, hooks | Written anew on the `main` that has v10. The elements `modes`, `schema-bar` and `edit-schema` of the layout do not come: the second line has them, from v8. The hook in `help.ts` goes |
| Package s3 | Its tests `the filter behind a check is saved`, `another stage has no old filter`, `a check does not count for its stage`, `the slash does nothing during a check` and `a filter ends a check` go. New: `a filter narrows a check`, `the search narrows a check` |
| Package w | `off goes back to the filter` becomes `off leaves search and filter as they are`. `a stage under a check` goes |
| Package f1 | Its files are `schemapanel.ts`, `styles/schema.css`, `statusbar.ts` and their tests. `suggestbar.ts`, `sidebar.ts` and `stagebar.ts` go from its list. The texts of the bar are those of Simple, 2 and 5: `N do not fit · P%`, in the search field. Task 1 is `the button changes the line`, for the second line that v8 has made |
| Package f2 | The empty messages: `Every match fits the schema` when a search or a filter is on. The button is `Show all records`. A reason and what the search has found stand in one place: the reason wins |
| Package j | `checks a stage` becomes `checks what search and filter leave`: every combination equals the command line with `and` |
| Package q | Waits for question 3 |

## Decided in the plan

**The filter**

1. **The tree is cut from the tokens, not from the parser's tree.** The parser says whether the text is a filter; only then the tokens are cut at `or`, `and`, `not` and the brackets around them. So negative numbers and parentheses need no special case, and no other user of the parser pays for places.
2. **Parentheses that change nothing are not shown.** A level in a level with the same word is one level. `(a)` is `a`, and two `not` are none. That is why writing and reading again gives the same tree.
3. **A row** has a path, a name with `$`, or one function around one of them at its left, and the same or one value at its right. Everything else is code. `1 == a` is code too: its field is not at the left.
4. **The values of `in` come one by one**, and each value of text also without its quotes. So the page needs not to read a list or a string.
5. **More than 500 nodes give no tree.** The page sees it by itself: it has asked for the tree, the text has no error and is not empty, and there is none.
6. **After an edit in the tree the boxes stay as they were drawn.** The answer of the server says only whether the text is right. The tree of the server is taken when the user opens the view, comes from Code, undoes a step or adds a filter. Otherwise a level would vanish while somebody fills it.
7. **A field box that holds more than a field** makes a text that reads as another tree. After each answer the page compares its own rows with those of the server: `field`, `op` and the number of values, in order. The first that differs is marked, with `This is not a field name`, and `Apply` is off.
8. **A box of code** goes into the text in parentheses after it was edited, and is analyzed once alone. So `a) or (b` cannot change the rows around it. The parentheses go when the text is read again.
9. **The lists under the boxes ask `analyze` with a small text of their own**, `level == ` with the caret at its end, without `tree`. The program and the session work off this kind in a lane of its own: `Kind::List`.
10. **Fields behind a comparison** come after the values, those of the same type first, also in Code. The 50 best.
11. **Undo** keeps 200 steps for each list, as long as the page is open. Typing in one box is one step until another box is used.
12. **The draft, the view of the popup and the unfinished rows** belong to the list, as the draft of the bar does today. `filterView` is a setting. The draft is not in the session; the applied filter is.

**The search**

13. **What it finds:** the record's text as it is written, or the same text with every escape of JSON read. So `é` finds `\u00e9`, a line break finds `\n`, and what stands on the screen is found as it stands there. Broken records are searched too.
14. **Case** is ignored as in `/…/i`: letter by letter, by Unicode. `ß` does not find `SS`.
15. **It is a link of the chain**, the first one, with `search: true`. So windows, counts, exports, bulk changes and checks know it without a new request. The name of the pass has the search as it was typed, blanks included. Blanks alone are no search.
16. **`stages.text` refuses a search**, with `bad_request`: the language cannot say it exactly. The drawer of the changes says `Search: …` for a link that is one.
17. The search is not in the history. The session keeps it.

**The view, step by step**

18. **Until n2 each file has its own search and filter**, as each has its own filter today. The bar shows those of the file on the screen. So part one is whole without part two.
19. **The second line** stands in the flow between the bar and the records, 34px high. The popup opens over the records and moves nothing.
20. **A list of a record** has the line with the breadcrumb above the records, and a search and a filter of its own. `Backspace` goes back to those of the file.
21. **Nothing of a control is lost.** v8 keeps a table of all old controls with their new places in its test `every old control has a new place`: it is acceptance 3 of Simple.

**The stages**

22. **When a session or a tab brings a list with stages**, the page asks `stages.text` for the way to the shown stage with the filter in the bar. The answer becomes the filter. The note says: `The stages of this file are one filter now. The others are in Recent.`
23. **Every stage of the list stands in `Recent`**, below the history, under `Stages of before`, with its name or its text. A click asks `stages.text` for its way and puts that into the draft. A rest is one too: `joined_text` writes it.
24. **The state of the session keeps the trees as they are**, and writes them back. An older bigjson finds them again. They go when the user removes the file from the session, as today. The page sends them no more; v2 keeps what a message does not name.
25. **When a way does not fit into one filter** (it is too long or has too many regular expressions), the view opens without a filter, the note says so, and the stage is in `Recent`. A click shows the reason of the server.
26. **In the protocol** `within`, `stages.get`, `stages.text` and `SessionPlace.stages` stay. `stages.change` and `stages.updated` go with v11. `rest` stays for the kept stages.
27. **Exports and queries** name a view, and a view has a chain. So one that started from a stage starts from the filter that it became, with the same records. The dialog says `Where` with the search and the filter. The command line knows no stages, and does not change.
28. **The count and the share** are about all records of the list: `matched` of `checked`. Before, the share was that of the stage above. With the stages this number goes, too.

**Several files**

29. **The list is joined in the page, not in the program.** The program would need record ids, change states, saves, moved anchors, growth and `not_open` for a view over many files. All of that exists for one file, on both sides, and is tested. In the page the scroller already reads its records through one small interface, `Source`.
30. **A view is opened for a file when the list comes near it**, 8 files ahead in the direction of scrolling, and stays while it is among the 24 used last. A file without a match, by its tally, is passed over without a view, unless it has pending changes: a changed record can stay listed.
31. **The scrollbar** is over the bytes of all files. A file has its share by its size; inside it, all is as today. Marks come from the tick marks of open views; a file without a view has its matches spread evenly.
32. **A row is named** `file/record` in the list and in the scroller. `LineRef` gets `file`. Whoever acts on a line asks `session.placeOf(line)` and no longer `session.place`.
33. **`session.place` is that of the file of the first row**, or of the file with the open editor. What is about one file, such as `Go to record`, the index panel and `Save as`, is about that one and names it.
34. **Counting.** One tally for each tab: first the files in view, in the order of the list, then the others, 8 at a time. The design says "one by one" for the others: a small file is one chunk for one thread, so the other threads would wait, and it took about 2.5 times as long. Counts are kept in the page by the text of the spec and the change state of the file. A file that changes is counted again alone.
35. **The size of the matches** is the bytes that they take in the file, from the start of a record to the next one. For `All files` they add up. A changed record counts with its size in the file, a new record with nothing.
36. **The fields of several files** come from one sample over all of them: at least 20 records of each file, else by their bytes. The shares are then those of the records together, and the suggested filters are made as for one file. The page does not add up profiles: a share of a share would not be right.
37. **A file that is one object** says so in `OpenFile.holds`, before a view of it is opened.
38. **A bulk change over files** is one change in each file. The page adds them one after the other. When one is refused, it takes back the ones before, and says which file refused. `Undo` takes back all of them; a step of another tab in one of the files is taken back in its place, as today.
39. **`Save` saves every file in view that has changes**, one after the other. The first that fails stops the row, and the bar names it. The bar says `7 changes in 2 files`. `Changes` lists them under their files.
40. **A check over files:** `isOn`, `show` and the kind are of the scope, the schema is of the file. A kind that a file does not know lists nothing of it.
41. **An opened file** is in view alone, as today. The click on it leads back to the files before.
42. **What a session keeps:** `chosen`, and `wanted` with search and filter of the files in view. Beside it each root place keeps its `filter`, so that an older bigjson shows it. A state without `wanted` is an old one: the filter of the shown file becomes that of the view, and the filters of the other files go into the history, unless they are there.

## Seams

All of this compiled in the form in which it stands here, together, on `d1113f8`. The Rust parts are formatted; the TypeScript parts pass `tsc` and the linter.

### Core: the tree of a filter (`cond/form.rs`, by v1)

```rust
//! A condition as levels of `and` and `or`, with one test in each row: what the filter popup
//! shows as a tree. It is cut from the tokens, so the parser and its tree know nothing of it.

use std::ops::Range;

use super::TextSpan;
use super::lexer::{Arithmetic, Comparison, Keyword, Lexeme, Lexical};

/// The most nodes of a form. A longer condition has none.
pub const FORM_NODES_MAX: usize = 500;

/// A node of a [`form`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    /// Where it stands, with its `not` and its parentheses.
    pub span: TextSpan,
    /// Whether its result is turned around.
    pub not: bool,
    /// What it is.
    pub part: Part,
}

/// What a node of a form is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// Two or more nodes, joined with `or`, else with `and`. Only the top can have fewer.
    Level {
        /// Joined with `or`.
        or: bool,
        /// In the order of the text.
        nodes: Vec<Form>,
    },
    /// One field, one comparison, and what it is compared with.
    Row {
        /// As it is written.
        field: TextSpan,
        /// Its word in the reference: `==` also for `=`.
        op: &'static str,
        /// What stands at the right. None for `exists` and `missing`.
        right: Vec<Operand>,
    },
    /// Everything else, as it is written.
    Code,
}

/// One value, or the field, at the right side of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operand {
    /// Where it stands.
    pub span: TextSpan,
    /// What it is.
    pub is: OperandKind,
    /// The text without its quotes and escapes, for a text.
    pub text: Option<String>,
}

/// What an [`Operand`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum OperandKind {
    Text,
    Number,
    Boolean,
    Null,
    Date,
    Pattern,
    Kind,
    Field,
}

type Tokens = Range<usize>;

struct Cut<'a> {
    tokens: &'a [Lexeme],
    /// For each `(` and `[` the token that closes it, and for each other one itself.
    ends: Vec<usize>,
    /// Places in UTF-16 units of the start and the end of each token.
    units: Vec<TextSpan>,
    left: usize,
}

/// The form of the tokens of a text that compiles. `None`: too many nodes.
pub(super) fn form(tokens: &[Lexeme], units: Vec<TextSpan>) -> Option<Form> {
    let mut ends: Vec<_> = (0..tokens.len()).collect();
    let mut open = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            Lexical::Punctuation('(' | '[') => open.push(at),
            Lexical::Punctuation(')' | ']') => {
                if let Some(start) = open.pop() {
                    ends[start] = at;
                }
            }
            _ => {}
        }
    }
    let mut cut = Cut {
        tokens,
        ends,
        units,
        left: FORM_NODES_MAX,
    };
    let top = cut.node(0..tokens.len())?;
    Some(match top.part {
        Part::Level { .. } => top,
        _ => Form {
            span: top.span,
            not: false,
            part: Part::Level {
                or: false,
                nodes: vec![top],
            },
        },
    })
}

impl Cut<'_> {
    fn is(&self, at: usize, keyword: Keyword) -> bool {
        matches!(self.tokens[at].kind, Lexical::Keyword(found) if found == keyword)
    }

    fn span(&self, tokens: &Tokens) -> TextSpan {
        TextSpan {
            start: self.units[tokens.start].start,
            end: self.units[tokens.end - 1].end,
        }
    }

    /// The parts between a keyword that stands in no bracket.
    fn split(&self, all: &Tokens, keyword: Keyword) -> Vec<Tokens> {
        let mut parts = Vec::new();
        let (mut start, mut at) = (all.start, all.start);
        while at < all.end {
            if self.is(at, keyword) {
                parts.push(start..at);
                start = at + 1;
            }
            at = self.ends[at] + 1;
        }
        parts.push(start..all.end);
        parts
    }

    fn node(&mut self, all: Tokens) -> Option<Form> {
        let span = self.span(&all);
        for (keyword, or) in [(Keyword::Or, true), (Keyword::And, false)] {
            let parts = self.split(&all, keyword);
            if parts.len() > 1 {
                self.count()?;
                let mut nodes = Vec::with_capacity(parts.len().min(FORM_NODES_MAX));
                for part in parts {
                    let node = self.node(part)?;
                    match node.part {
                        // Parentheses that change nothing.
                        Part::Level {
                            or: inner,
                            nodes: more,
                        } if inner == or && !node.not => {
                            nodes.extend(more);
                        }
                        _ => nodes.push(node),
                    }
                }
                let part = Part::Level { or, nodes };
                return Some(Form {
                    span,
                    not: false,
                    part,
                });
            }
        }
        let mut inner = all;
        let mut not = false;
        while self.is(inner.start, Keyword::Not) {
            inner.start += 1;
            not = !not;
        }
        let is_group = matches!(self.tokens[inner.start].kind, Lexical::Punctuation('('))
            && self.ends[inner.start] == inner.end - 1;
        if is_group {
            let node = self.node(inner.start + 1..inner.end - 1)?;
            // Code is what stands behind its `not` and inside of its parentheses.
            let span = if node.part == Part::Code {
                node.span
            } else {
                span
            };
            return Some(Form {
                span,
                not: node.not != not,
                ..node
            });
        }
        self.count()?;
        let part = self.row(&inner).unwrap_or(Part::Code);
        // The code of a `not` is what stands behind it.
        let span = if part == Part::Code {
            self.span(&inner)
        } else {
            span
        };
        Some(Form { span, not, part })
    }

    fn count(&mut self) -> Option<()> {
        self.left = self.left.checked_sub(1)?;
        Some(())
    }

    fn row(&self, all: &Tokens) -> Option<Part> {
        let first = &self.tokens[all.start].kind;
        if let Lexical::Function(name) = first {
            let op = match name.as_str() {
                "exists" => Some("exists"),
                "missing" => Some("missing"),
                _ => None,
            };
            if let Some(op) = op.filter(|_| self.ends[all.start + 1] == all.end - 1) {
                let field = all.start + 2..all.end - 1;
                return self.is_path(&field).then(|| Part::Row {
                    field: self.span(&field),
                    op,
                    right: Vec::new(),
                });
            }
        }
        let mut at = all.start;
        let (op, width) = loop {
            if at >= all.end {
                return None;
            }
            if let Some(found) = self.operator(at) {
                break found;
            }
            at = self.ends[at] + 1;
        };
        let (field, right) = (all.start..at, at + width..all.end);
        if !self.is_field(&field) || right.is_empty() {
            return None;
        }
        let right = if op.ends_with("in") {
            self.list(&right)?
        } else {
            vec![self.operand(&right)?]
        };
        let field = self.span(&field);
        Some(Part::Row { field, op, right })
    }

    fn operator(&self, at: usize) -> Option<(&'static str, usize)> {
        let next = |keyword| at + 1 < self.tokens.len() && self.is(at + 1, keyword);
        Some(match self.tokens[at].kind {
            Lexical::Compare(comparison) => {
                let op = match comparison {
                    Comparison::Equal => "==",
                    Comparison::NotEqual => "!=",
                    Comparison::Greater => ">",
                    Comparison::GreaterOrEqual => ">=",
                    Comparison::Less => "<",
                    Comparison::LessOrEqual => "<=",
                };
                (op, 1)
            }
            Lexical::Keyword(Keyword::Not) if next(Keyword::In) => ("not in", 2),
            Lexical::Keyword(Keyword::Is) if next(Keyword::Not) => ("is not", 2),
            Lexical::Keyword(keyword) => {
                let op = match keyword {
                    Keyword::In => "in",
                    Keyword::Is => "is",
                    Keyword::Contains => "contains",
                    Keyword::Icontains => "icontains",
                    Keyword::Startswith => "startswith",
                    Keyword::Endswith => "endswith",
                    Keyword::Matches => "matches",
                    Keyword::And | Keyword::Or | Keyword::Not => return None,
                };
                (op, 1)
            }
            _ => return None,
        })
    }

    /// A path, a name with a `$`, or one function around one of them.
    fn is_field(&self, all: &Tokens) -> bool {
        if all.is_empty() {
            return false;
        }
        if let Lexical::Function(name) = &self.tokens[all.start].kind {
            let one = !matches!(
                name.as_str(),
                "any" | "all" | "count" | "sum" | "exists" | "missing"
            );
            return one
                && self.ends[all.start + 1] == all.end - 1
                && self.is_path(&(all.start + 2..all.end - 1));
        }
        self.is_path(all)
    }

    /// Whether the tokens are one path: nothing but names, dots and brackets that touch.
    fn is_path(&self, all: &Tokens) -> bool {
        let Some(first) = self.tokens.get(all.start).filter(|_| !all.is_empty()) else {
            return false;
        };
        matches!(
            first.kind,
            Lexical::Field(_) | Lexical::Dot | Lexical::Meta(_)
        ) && all.clone().skip(1).all(|at| {
            let in_brackets = matches!(
                self.tokens[at].kind,
                Lexical::Punctuation('*' | '[' | ']')
                    | Lexical::Number(_)
                    | Lexical::Calculate(Arithmetic::Subtract)
            );
            in_brackets
                || matches!(
                    self.tokens[at].kind,
                    Lexical::Field(_) | Lexical::Dot | Lexical::String(_)
                )
        }) && !all.clone().any(|at| {
            // A sign or a number outside of brackets is a calculation.
            let is_sign = matches!(self.tokens[at].kind, Lexical::Calculate(_));
            is_sign && !matches!(self.tokens[at - 1].kind, Lexical::Punctuation('['))
        })
    }

    fn list(&self, all: &Tokens) -> Option<Vec<Operand>> {
        let inner = all.start + 1..all.end - 1;
        let mut items = Vec::new();
        let mut start = inner.start;
        for at in inner.clone() {
            if matches!(self.tokens[at].kind, Lexical::Punctuation(',')) {
                items.push(self.operand(&(start..at))?);
                start = at + 1;
            }
        }
        if !inner.is_empty() {
            items.push(self.operand(&(start..inner.end))?);
        }
        Some(items)
    }

    fn operand(&self, all: &Tokens) -> Option<Operand> {
        let span = self.span(all);
        let one = &self.tokens[all.end - 1].kind;
        let is_signed = all.len() == 2
            && matches!(
                self.tokens[all.start].kind,
                Lexical::Calculate(Arithmetic::Subtract)
            )
            && matches!(one, Lexical::Number(_));
        let is = match one {
            Lexical::Number(_) if is_signed || all.len() == 1 => OperandKind::Number,
            Lexical::String(_) if all.len() == 1 => OperandKind::Text,
            Lexical::Boolean(_) if all.len() == 1 => OperandKind::Boolean,
            Lexical::Null if all.len() == 1 => OperandKind::Null,
            Lexical::Date if all.len() == 1 => OperandKind::Date,
            Lexical::Regex(_) if all.len() == 1 => OperandKind::Pattern,
            Lexical::Kind(_) if all.len() == 1 => OperandKind::Kind,
            _ if self.is_field(all) => OperandKind::Field,
            _ => return None,
        };
        let text = match one {
            Lexical::String(text) if is == OperandKind::Text => Some(text.clone()),
            _ => None,
        };
        Some(Operand { span, is, text })
    }
}
```

In `cond.rs`:

```rust
pub use form::{FORM_NODES_MAX, Form, Operand, OperandKind, Part};

/// The form of a condition. `None`: it does not compile, or has more than [`FORM_NODES_MAX`] nodes.
#[must_use]
pub fn form(text: &str) -> Option<Form> {
    let tokens = lexer::tokens(text);
    parser::parse(text, &tokens, Core::DAY_EXISTS).ok()?;
    let units = colours(text, &tokens)
        .into_iter()
        .map(|token| token.span)
        .collect();
    form::form(&tokens, units)
}
```

### Core: the search (by v1)

`Link` gets `is_search`. A search becomes `Tree::Seen`, which no text gives. `joined_text` does not know it and would read it as a filter: the caller refuses it before (decision 16).

```diff
--- crates/bigjson-core/src/cond/chain.rs
@@
 use super::outside::{Core, Outside};
 use super::parser::parse;
+use super::pattern::Pattern;
 use super::program::program;
 use super::tree::Tree;
@@
     /// it is unknown.
     pub is_rest: bool,
+    /// The text is no condition: it is looked for in the record, in any letter case.
+    pub is_search: bool,
 }
 
@@
     let mut patterns = 0;
     let mut trees = Vec::with_capacity(links.len());
-    for (link, Link { text, is_rest }) in links.iter().enumerate() {
+    for (
+        link,
+        Link {
+            text,
+            is_rest,
+            is_search,
+        },
+    ) in links.iter().enumerate()
+    {
+        if *is_search {
+            let pattern = Pattern::new(&regex::escape(text), "i");
+            let pattern = pattern.map_err(|message| ChainError {
+                link,
+                error: ConditionError::Pattern {
+                    message,
+                    span: TextSpan { start: 0, end: 0 },
+                },
+            })?;
+            trees.push(Tree::Seen((*text).to_owned(), Box::new(pattern)));
+            continue;
+        }
         let tree = parsed(text, &mut patterns).map_err(|error| ChainError { link, error })?;
         trees.push(if *is_rest {
@@
         return Err(ChainError { link: 0, error });
     };
-    let (_, highlights) = facts(last);
+    let mut highlights: Vec<_> = trees
+        .iter()
+        .filter(|tree| matches!(tree, Tree::Seen(..)))
+        .flat_map(|tree| facts(tree).1)
+        .collect();
+    if !matches!(last, Tree::Seen(..)) {
+        highlights.extend(facts(last).1);
+    }
     let tree = if trees.len() == 1 {
         trees.remove(0)
--- crates/bigjson-core/src/cond/tree.rs
@@
     Literal(Literal),
     Regex(Box<Pattern>),
+    /// The search of the page, in any letter case. No text gives it; only `compile_chain`
+    /// makes it.
+    Seen(String, Box<Pattern>),
     Meta(MetaField),
     Item(ItemField),
--- crates/bigjson-core/src/cond/program.rs
@@
     /// A regular expression alone.
     SearchPattern(Arc<Search>),
+    /// See [`Tree::Seen`].
+    Seen(Arc<Search>),
     /// Any other value alone.
     Bare(Operand<P>),
@@
                 TestKind::SearchPattern(pattern.search.clone())
             }
+            Tree::Seen(_, pattern) => {
+                self.note(|uses| uses.content = true);
+                TestKind::Seen(pattern.search.clone())
+            }
             other => TestKind::Bare(self.operand(other)),
         }
--- crates/bigjson-core/src/cond/facts.rs
@@
                 self.mark_pattern(pattern);
             }
+            Tree::Seen(text, _) => {
+                self.search(place);
+                self.mark(text, true);
+            }
             other => self.value(other, place),
         }
@@
             }
             Tree::Call(function, arguments) => self.call(*function, arguments, place),
-            Tree::Literal(_) | Tree::Regex(_) | Tree::Item(_) => {}
+            Tree::Literal(_) | Tree::Regex(_) | Tree::Item(_) | Tree::Seen(..) => {}
         }
     }
--- crates/bigjson-core/src/cond/eval.rs
@@
             TestKind::Search(needle) => self.finds::<O>(needle),
             TestKind::SearchPattern(search) => self.finds_pattern::<O>(search),
+            TestKind::Seen(search) => self.sees(search),
             TestKind::Bare(value) => self
                 .operand::<O>(value)
@@
     }
 
+    /// The search of the page: in the text as it is written, and with its escapes read.
+    fn sees(self, search: &Search) -> bool {
+        if !self.record.is_worked_on() {
+            return false;
+        }
+        let text = self.record.readable();
+        search.is_match(text, self.watch())
+            || (memchr::memchr(b'\\', text.as_bytes()).is_some()
+                && search.is_match(&crate::scan::decode_string(text.as_bytes()), self.watch()))
+    }
+
     /// The value of an operand, read from its JSON.
     fn read<O: Outside>(self, operand: &'a Operand<O::Picker>) -> Values<'a> {
--- crates/bigjson-core/src/cond/columns/plan.rs
@@
             | TestKind::Is { value, .. }
             | TestKind::Bare(value) => self.operand(value, in_item),
-            TestKind::Search(_) | TestKind::SearchPattern(_) => self.record |= !in_item,
+            TestKind::Search(_) | TestKind::SearchPattern(_) | TestKind::Seen(_) => {
+                self.record |= !in_item
+            }
         }
     }
```

The marks of all searches come first, then those of the last link.

### Protocol (all by v2; the answers by the packages of the map)

```diff
--- crates/bigjson/src/protocol/fields.rs
@@
     pub file: FileId,
     pub container: ContainerPath,
+    /// Other files, whose records are sampled together with those of `file`. All of them are
+    /// lists, and `container` is empty.
+    #[serde(default, skip_serializing_if = "Vec::is_empty")]
+    #[ts(as = "Option<Vec<FileId>>", optional)]
+    pub more: Vec<FileId>,
 }
 
@@
     pub text: String,
     pub cursor: u64,
+    /// The answer has the tree of the filter. Absent means no.
+    #[serde(default, skip_serializing_if = "is_false")]
+    #[ts(as = "Option<bool>", optional)]
+    pub tree: bool,
 }
 
@@
     /// What may be inserted at the cursor, best first.
     pub completions: Vec<Completion>,
+    /// The filter as levels and rows. Only when it was asked for. Absent when the text is empty,
+    /// has an error, or has more than 500 nodes.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub tree: Option<FilterNode>,
+}
+
+/// A node of a filter, as the popup shows it. `start` and `end` are its place in the text; a
+/// row and a level have their `not` in it, code has not.
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
+pub struct FilterNode {
+    pub start: u64,
+    pub end: u64,
+    /// The result is turned around. Absent means no.
+    #[serde(default, skip_serializing_if = "is_false")]
+    #[ts(as = "Option<bool>", optional)]
+    pub not: bool,
+    #[serde(flatten)]
+    pub part: FilterPart,
+}
+
+/// - `level`: its nodes are joined with `join`. Only the top can have fewer than two.
+/// - `row`: `field` as it is written, the word of the comparison, and what stands at its right:
+///   nothing for `exists` and `missing`, every value of the list for `in` and `not in`.
+/// - `code`: everything else, as it is written.
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
+#[serde(tag = "kind", rename_all = "lowercase")]
+pub enum FilterPart {
+    Level {
+        join: FilterJoin,
+        nodes: Vec<FilterNode>,
+    },
+    Row {
+        field: String,
+        op: String,
+        right: Vec<FilterValue>,
+    },
+    Code {
+        text: String,
+    },
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
+#[serde(rename_all = "lowercase")]
+pub enum FilterJoin {
+    And,
+    Or,
+}
+
+/// A value, or the other field, of a row.
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
+pub struct FilterValue {
+    pub is: FilterValueKind,
+    /// As it is written.
+    pub text: String,
+    /// Of a text: without its quotes and escapes.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub plain: Option<String>,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
+#[serde(rename_all = "lowercase")]
+pub enum FilterValueKind {
+    Text,
+    Number,
+    Bool,
+    Null,
+    Date,
+    Pattern,
+    Kind,
+    Field,
 }
 
--- crates/bigjson/src/protocol/stages.rs
@@
     #[ts(as = "Option<bool>", optional)]
     pub rest: bool,
+    /// `text` is no condition but the search of the page: it is looked for in the whole record,
+    /// in any letter case. Absent means no.
+    #[serde(default, skip_serializing_if = "is_false")]
+    #[ts(as = "Option<bool>", optional)]
+    pub search: bool,
 }
 
--- crates/bigjson/src/protocol/views.rs
@@
         #[ts(optional)]
         kind: Option<String>,
+        /// As for a filter.
+        #[serde(default, skip_serializing_if = "Vec::is_empty")]
+        #[ts(as = "Option<Vec<StageFilter>>", optional)]
+        within: Vec<StageFilter>,
     },
 }
--- crates/bigjson/src/protocol/files.rs
@@
 use super::common::{Empty, FileId};
 use super::sessions::OpenSession;
+use super::views::ViewKind;
 
 /// `hello`: the first request of a page. Phase 1.
@@
     pub name: String,
     pub kind: FileKind,
+    /// Whether the file is a list of records. `object`: it is looked at on its own, and no other
+    /// file can be in view beside it.
+    pub holds: ViewKind,
     /// In bytes, as on disk.
     pub size: u64,
--- crates/bigjson/src/protocol/sessions.rs
@@
     /// first. The first one of a file is the one that it shows.
     pub places: Vec<SessionPlace>,
+    /// The files in view, in the order of the list. Absent: `active` alone.
+    #[serde(default, skip_serializing_if = "Vec::is_empty")]
+    #[ts(as = "Option<Vec<String>>", optional)]
+    pub chosen: Vec<String>,
+    /// What narrows the lists of whole files. Absent: a state of an older bigjson, in which each
+    /// file has a filter of its own.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub wanted: Option<Box<SessionWanted>>,
+}
+
+/// Search and filter of the files in view.
+#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
+pub struct SessionWanted {
+    #[serde(default, skip_serializing_if = "String::is_empty")]
+    #[ts(as = "Option<String>", optional)]
+    pub search: String,
+    #[serde(default, skip_serializing_if = "String::is_empty")]
+    #[ts(as = "Option<String>", optional)]
+    pub filter: String,
 }
 
@@
     #[ts(optional)]
     pub filter: Option<String>,
+    /// The search of a list inside of a file. That of a whole file stands in `wanted`.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub search: Option<String>,
     /// The query of the last export of this container.
     #[serde(default, skip_serializing_if = "Option::is_none")]
--- crates/bigjson/src/protocol/changes.rs
@@
 pub struct Export {
     pub view: ViewId,
+    /// Views of other files, whose records come behind those of `view`, in this order.
+    #[serde(default, skip_serializing_if = "Vec::is_empty")]
+    #[ts(as = "Option<Vec<ViewId>>", optional)]
+    pub more: Vec<ViewId>,
     pub format: ExportFormat,
     /// Absent: the answer has a download.
--- crates/bigjson/src/protocol/requests.rs
@@
 };
 use super::stages::{StagesAnswer, StagesChange, StagesGet, StagesText, StagesTextAnswer};
+use super::tallies::{TallyClose, TallyOpen, TallyOpenAnswer};
 use super::views::{
     RecordGet, RecordGetAnswer, ViewClose, ViewHint, ViewOpen, ViewOpenAnswer, ViewWindow,
@@
     ViewHint "view.hint" => Empty;
     ViewClose "view.close" => Empty;
+    TallyOpen "tally.open" => TallyOpenAnswer;
+    TallyClose "tally.close" => Empty;
     RecordGet "record.get" => RecordGetAnswer;
     ProfileGet "profile.get" => ProfileGetAnswer;
--- crates/bigjson/src/protocol/events.rs
@@
 use super::sessions::SessionUpdated;
 use super::stages::StagesUpdated;
+use super::tallies::TallyCounts;
 use super::views::{DocumentError, ViewRecord, WindowEnd};
 
@@
     #[serde(rename = "view.count")]
     ViewCount(ViewCount),
+    #[serde(rename = "tally.counts")]
+    TallyCounts(TallyCounts),
     #[serde(rename = "view.records")]
     ViewRecords(ViewRecords),
```

`within` of `ViewSpec::Schema` comes with p4-s2 and is here only because the trial needed it. New is `protocol/tallies.rs`:

```rust
//! `tally.*`: how many records of many files match, without a view of each.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{FileId, is_false};
use super::views::ViewSpec;

/// `tally.open`: counts the records of whole files that a spec lists. A tab has one tally: a
/// new one ends the one before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyOpen {
    /// In the order in which they are counted.
    pub files: Vec<TallyFile>,
    pub spec: ViewSpec,
}

/// A file of a tally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyFile {
    pub file: FileId,
    /// In a schema check: the schema of this file, in place of the one in `spec`. Absent there:
    /// it is inferred from the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub schema: Option<String>,
}

/// The answer to `tally.open`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyOpenAnswer {
    pub tally: TallyId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyId(pub u64);

/// `tally.close`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyClose {
    pub tally: TallyId,
}

/// `tally.counts`: files of a tally whose count is new. The others stay as they were told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyCounts {
    pub tally: TallyId,
    pub counts: Vec<FileCount>,
    /// Every file is counted, or cannot be. When a file changes, more follows.
    pub done: bool,
}

/// What was counted in a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileCount {
    pub file: FileId,
    /// The change state that was counted.
    pub rev: u64,
    pub matched: u64,
    /// The bytes that the matches take in the file.
    pub bytes: u64,
    /// The records that were tested.
    pub checked: u64,
    pub done: bool,
    /// It cannot be counted: it is one object, or it cannot be read. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub failed: bool,
}
```

`Prefs` loses `strip_folded` and gets `filter_view: FilterView`, `code` or `tree`, at first `tree`. `prefs.set` gets the key `filterView`. A settings file with `stripFolded` is read, and the field is left out at the next write. This was not tried; it is the pattern of `colours`.

### Server: tree, chain and session (by v2)

```diff
--- crates/bigjson/src/session/analyze.rs
@@
 use crate::protocol::{
     Analyze, AnalyzeAnswer, Completion, CompletionKind, ContainerPath, ErrorCode, FileId,
-    FilterError, Token, TokenKind,
+    FilterError, FilterJoin, FilterNode, FilterPart, FilterValue, FilterValueKind, Token,
+    TokenKind,
 };
 use crate::server::work::{Kind, Typed, Work};
@@
             let cursor = usize::try_from(request.cursor).unwrap_or(usize::MAX);
             let analysis = cond::analyze(&request.text, cursor, track.kind(), profile.as_deref());
-            converted(analysis)
+            let form = (request.tree && analysis.error.is_none())
+                .then(|| cond::form(&request.text))
+                .flatten();
+            AnalyzeAnswer {
+                tree: form.map(|form| node(&request.text, form)),
+                ..converted(analysis)
+            }
         })
         .await
@@
         }),
         completions: completions(analysis.completions),
+        tree: None,
+    }
+}
+
+/// The places of a form count in UTF-16 units, so the text is cut in them too.
+fn node(text: &str, form: cond::Form) -> FilterNode {
+    let units: Vec<u16> = text.encode_utf16().collect();
+    node_of(&units, form)
+}
+
+fn node_of(units: &[u16], cond::Form { span, not, part }: cond::Form) -> FilterNode {
+    let cut = |span: cond::TextSpan| String::from_utf16_lossy(&units[span.start..span.end]);
+    let part = match part {
+        cond::Part::Level { or, nodes } => FilterPart::Level {
+            join: if or { FilterJoin::Or } else { FilterJoin::And },
+            nodes: nodes.into_iter().map(|node| node_of(units, node)).collect(),
+        },
+        cond::Part::Row { field, op, right } => FilterPart::Row {
+            field: cut(field),
+            op: op.to_owned(),
+            right: right
+                .into_iter()
+                .map(|value| FilterValue {
+                    is: value_kind(value.is),
+                    text: cut(value.span),
+                    plain: value.text,
+                })
+                .collect(),
+        },
+        cond::Part::Code => FilterPart::Code { text: cut(span) },
+    };
+    FilterNode {
+        start: span.start as u64,
+        end: span.end as u64,
+        not,
+        part,
+    }
+}
+
+fn value_kind(kind: cond::OperandKind) -> FilterValueKind {
+    match kind {
+        cond::OperandKind::Text => FilterValueKind::Text,
+        cond::OperandKind::Number => FilterValueKind::Number,
+        cond::OperandKind::Boolean => FilterValueKind::Bool,
+        cond::OperandKind::Null => FilterValueKind::Null,
+        cond::OperandKind::Date => FilterValueKind::Date,
+        cond::OperandKind::Pattern => FilterValueKind::Pattern,
+        cond::OperandKind::Kind => FilterValueKind::Kind,
+        cond::OperandKind::Field => FilterValueKind::Field,
     }
 }
@@
                 text,
                 cursor: 1,
+                tree: false,
             };
             let (files, work) = (self.files.clone(), self.work.clone());
--- crates/bigjson/src/session/chain.rs
@@
         let mut links = within;
         if !is_blank(&text) {
-            links.push(StageFilter { text, rest: false });
+            links.push(StageFilter {
+                text,
+                rest: false,
+                search: false,
+            });
         }
         Ok((!links.is_empty()).then_some(Self { links, stages }))
@@
     /// keeps its name, and with it the result of its pass.
     pub fn name(&self) -> String {
-        if let [StageFilter { text, rest: false }] = &self.links[..] {
+        if let [
+            StageFilter {
+                text,
+                rest: false,
+                search: false,
+            },
+        ] = &self.links[..]
+        {
             return format!("filter:{}", trimmed(text));
         }
-        let links = self
-            .links
-            .iter()
-            .map(|link| (trimmed(&link.text), link.rest));
+        let links = self.links.iter().map(|link| {
+            (
+                if link.search {
+                    link.text.as_str()
+                } else {
+                    trimmed(&link.text)
+                },
+                link.rest,
+                link.search,
+            )
+        });
         let links: Vec<_> = links.collect();
         format!("stages:{}", serde_json::json!(links))
@@
             text: &link.text,
             is_rest: link.rest,
+            is_search: link.search,
         });
         let links: Vec<_> = links.collect();
@@
             text: text.to_owned(),
             rest,
+            search: false,
         }
     }
--- crates/bigjson/src/saved_sessions/content.rs
@@
             file: context.file_of(file)?,
             filter: place.take("filter")?,
+            search: place.take("search")?,
             query: query.filter(|query| check_query_length(query).is_ok()),
             anchor: place.take("anchor")?,
@@
     let active: Option<FileName> = entry.take("active")?;
     let active = active.map(|active| context.file_of(active));
+    let chosen: Vec<FileName> = entry.take("chosen")?.unwrap_or_default();
+    let chosen = chosen.into_iter().map(|file| context.file_of(file));
+    let chosen = chosen.collect::<Result<_, _>>()?;
+    let wanted = entry.take("wanted")?;
     unknown.keep(&["view"], entry.others());
     Ok(SessionView {
         active: active.transpose()?,
         places,
+        chosen,
+        wanted,
     })
 }
--- crates/bigjson/src/files.rs
@@
             name: self.name.clone(),
             kind: self.kind,
+            holds: convert::view_kind(self.root.kind()),
             size,
             pending: self.pending_now().count,
--- crates/bigjson/src/files/switch.rs
@@
             plan.view = SessionView {
                 active: state.view.active.as_ref().and_then(renamed),
+                chosen: state.view.chosen.iter().filter_map(renamed).collect(),
+                wanted: state.view.wanted.clone(),
                 places: (state.view.places.iter())
                     .filter_map(|place| {
```

`content.rs` reads here and does not write yet: `ViewEntry` and `PlaceEntry` need the new fields as well.

### Core: the size of the matches (by n1)

```diff
--- crates/bigjson-core/src/pass.rs
@@
             Count {
                 matched: tally.matched + of_new(|new| new.matched),
+                matched_bytes: tally.matched_bytes,
                 // Until a change is looked at, these are the records from before it.
                 checked: match total {
@@
     /// Records that match.
     pub matched: u64,
+    /// The bytes of the file that they take.
+    pub matched_bytes: u64,
     /// Records that were tested.
     pub checked: u64,
--- crates/bigjson-core/src/pass/board.rs
@@
     pub(super) matches: Matches,
     pub(super) matched: u32,
+    /// The bytes of the file that these records take.
+    pub(super) matched_bytes: u64,
     /// The positions of those that were too large. They are larger than a chunk, so there is
     /// more than one only when changes have made them so.
@@
 /// they come in that of the file.
 pub(super) struct Board {
+    pub(super) matched_bytes: u64,
     matches: Collector,
     density: Density,
@@
     pub(super) fn new(cell: u64) -> Self {
         Self {
+            matched_bytes: 0,
             matches: Collector::default(),
             density: Density::new(cell),
@@
             board.once.join(&Collector::of(&changed.hidden));
         }
+        board.matched_bytes = checked.matched_bytes;
         board.matches = matches;
         board.density = checked.density.clone();
@@
     }
 
+    /// The positions of those that count.
+    pub(super) fn counted(&self) -> Vec<u32> {
+        self.matches.places().collect()
+    }
+
+    /// Whether a record is among those that count.
+    pub(super) fn counts(&self, position: u32) -> bool {
+        self.matches.has(position)
+    }
+
     /// Whether a record matched when it was counted, marked deleted or not.
     pub(super) fn has_matched(&self, position: u32) -> bool {
@@
     pub(super) fn finish(self, span: Span, records: u32) -> Checked {
         let Self {
+            matched_bytes,
             matches,
             mut density,
@@
         });
         Checked {
+            matched_bytes,
             span,
             records,
--- crates/bigjson-core/src/pass/state.rs
@@
 pub(super) struct Tally {
     pub(super) matched: u64,
+    pub(super) matched_bytes: u64,
     pub(super) checked: u64,
     pub(super) too_large: u64,
@@
     fn add(&mut self, checked: &Checked) {
         self.matched += u64::from(checked.matched);
+        self.matched_bytes += checked.matched_bytes;
         self.checked += u64::from(checked.left());
         self.too_large += checked.too_large.len() as u64;
@@
     fn remove(&mut self, checked: &Checked) {
         self.matched -= u64::from(checked.matched);
+        self.matched_bytes -= checked.matched_bytes;
         self.checked -= u64::from(checked.left());
         self.too_large -= checked.too_large.len() as u64;
--- crates/bigjson-core/src/pass/chunk.rs
@@
             let was_broken = board.asks_if_broken(position)
                 && self.was_broken(past.at, record, given, how, &mut buffer)?;
+            let did_count = board.counts(position);
             board.take_out(position, record.start, was_broken);
             let seen = self.look(&*self.laid, record, given, how, &mut buffer)?;
             board.put(position, record.start, seen);
+            if did_count != board.counts(position) {
+                let size = self.size_at(chunk, position, old.records)?;
+                if did_count {
+                    board.matched_bytes -= size;
+                } else {
+                    board.matched_bytes += size;
+                }
+            }
             if asked.has(position)
                 && !seen.matches()
@@
     }
 
+    /// The bytes of the file from the start of a record to that of the next one in its chunk; of
+    /// the last one, to the end of its text.
+    fn size_at(&self, chunk: &Chunk, position: u32, records: u32) -> Result<u64, Error> {
+        let both = [position, position + 1];
+        let wanted = if both[1] < records {
+            &both[..]
+        } else {
+            &both[..1]
+        };
+        let found = self.container.pick(chunk, wanted, &self.cancel)?;
+        let first = found.first().ok_or(Error::Changed)?;
+        let end = match found.get(1) {
+            Some(next) => next.start,
+            None => first.text_end.ok_or(Error::Changed)?,
+        };
+        Ok(end.saturating_sub(first.start))
+    }
+
     /// Finds out about all records of a chunk.
     fn whole(&self, chunk: &Chunk, past: &Past, how: Walk<'_>) -> Result<Checked, Error> {
@@
         let mut buffer = Vec::new();
         let mut later = Vec::new();
+        // Where each record ends that is looked at after the walk, and the one before this.
+        let mut later_sizes = Vec::new();
+        let mut before: Option<(u32, u64, bool)> = None;
         let records = self.container.walk(chunk, how, &mut |walked| {
+            if let Some((position, start, is_later)) = before {
+                let size = walked.record.start - start;
+                if is_later {
+                    later_sizes.push(size);
+                } else if board.counts(position) {
+                    board.matched_bytes += size;
+                }
+            }
+            let is_later = has_apart && apart.has(walked.position) && is_for_later(&walked.record);
+            before = Some((walked.position, walked.record.start, is_later));
             last_end = walked.record.text_end;
             if has_apart && apart.has(walked.position) {
@@
             Ok(())
         })?;
-        for (record, position) in later {
+        if let (Some((position, start, is_later)), Some(end)) = (before, last_end) {
+            if is_later {
+                later_sizes.push(end - start);
+            } else if board.counts(position) {
+                board.matched_bytes += end - start;
+            }
+        }
+        for ((record, position), size) in later.into_iter().zip(later_sizes) {
             let record = (&record, position, Given::Picked);
             self.look_apart(record, past, &apart, &mut board, how, &mut buffer)?;
+            if board.counts(position) {
+                board.matched_bytes += size;
+            }
         }
         let is_open_ended = last_end.is_some_and(|last| last >= end);
@@
             add(&mut board, position);
         }
+        for position in board.counted() {
+            let place = in_memory(position);
+            board.matched_bytes +=
+                match (answered.starts.get(place), answered.starts.get(place + 1)) {
+                    (Some(start), Some(next)) => next - start,
+                    _ => self.size_at(chunk, position, answered.records)?,
+                };
+        }
         Ok(Checked {
             open_end: answered.is_open_ended.then_some(end),
```

p4-s2 has changed these files when n1 starts: the diff is written again on them.

### Server: the tally (`session/tally.rs`, by n1)

`Filter::count` and its `Seen` become visible in `session`, and `Seen` has `bytes`. `Tab` gets `pub tally: watch::Sender<u64>`, at first 0.

```rust
//! `tally.*`: counts the matches of many files, some at a time (design of the simple view, 7).

use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until};

use super::chain::Chain;
use super::filter::{CompiledFilter, Filter};
use super::requests::{Context, not_yet};
use super::tab::{Event, Tab};
use crate::failure::Failure;
use crate::files::Files;
use crate::files::conditions::List;
use crate::protocol::{
    ContainerPath, Empty, FileCount, FileId, ServerEvent, TallyClose, TallyCounts, TallyId,
    TallyOpen, TallyOpenAnswer, ViewId, ViewKind, ViewSpec,
};
use crate::server::work::Work;

/// So many files are counted at once. A small file is one chunk, which one thread tests, so
/// one after the other would leave the other threads without work.
const AT_ONCE: usize = 8;
/// Between two messages of one tally.
const TOLD_EVERY: Duration = Duration::from_millis(120);

pub(super) async fn open(context: &Context, request: TallyOpen) -> Result<(), Failure> {
    let ViewSpec::Filter { text, within } = request.spec else {
        return Err(not_yet());
    };
    // What is wrong with the filter is said here and once.
    Chain::of(text.clone(), within.clone())?;
    let tally = TallyId(context.call.id());
    let wanted = context.tab.tally.subscribe();
    context.tab.tally.send_replace(tally.0);
    context.answer(&TallyOpenAnswer { tally });
    let app = &context.app;
    let one = One {
        files: app.files.clone(),
        work: app.work.clone(),
        tab: context.tab.id,
        text,
        within,
    };
    let tab = Arc::downgrade(&context.tab);
    let files = request.files.into_iter().map(|of| of.file).collect();
    tokio::spawn(run(Arc::new(one), tab, tally, files, wanted));
    Ok(())
}

pub(super) fn close(context: &Context, request: TallyClose) -> Result<(), Failure> {
    let tally = request.tally.0;
    context.tab.tally.send_if_modified(|wanted| {
        let is_this = *wanted == tally;
        if is_this {
            *wanted = 0;
        }
        is_this
    });
    context.answer(&Empty {});
    Ok(())
}

struct One {
    files: Files,
    work: Work,
    tab: u64,
    text: String,
    within: Vec<crate::protocol::StageFilter>,
}

async fn run(
    one: Arc<One>,
    tab: Weak<Tab>,
    tally: TallyId,
    files: Vec<FileId>,
    mut wanted: watch::Receiver<u64>,
) {
    let (told, mut news) = mpsc::unbounded_channel();
    let mut left = files.into_iter();
    let mut running = JoinSet::new();
    let mut counts: Vec<FileCount> = Vec::new();
    let mut due = Instant::now();
    loop {
        while running.len() < AT_ONCE
            && let Some(file) = left.next()
        {
            let (one, told) = (Arc::clone(&one), told.clone());
            running.spawn(async move { one.count(file, told).await });
        }
        let is_done = running.is_empty();
        tokio::select! {
            biased;
            // Dropped, the set ends all that runs, and with it the passes.
            _ = wanted.wait_for(|wanted| *wanted != tally.0) => return,
            Some(_) = running.join_next(), if !is_done => {}
            () = sleep_until(due), if is_done || !counts.is_empty() || !news.is_empty() => {
                while let Ok(count) = news.try_recv() {
                    // Of a file only the newest one counts.
                    counts.retain(|old: &FileCount| old.file != count.file);
                    counts.push(count);
                }
                let Some(tab) = tab.upgrade() else { return };
                let counts = std::mem::take(&mut counts);
                tab.tell(&Event::new(ServerEvent::TallyCounts(TallyCounts {
                    tally,
                    counts,
                    done: is_done,
                })));
                if is_done {
                    return;
                }
                due = Instant::now() + TOLD_EVERY;
            }
        }
    }
}

impl One {
    async fn count(&self, id: FileId, told: mpsc::UnboundedSender<FileCount>) {
        let failed = FileCount {
            file: id,
            rev: 0,
            matched: 0,
            bytes: 0,
            checked: 0,
            done: true,
            failed: true,
        };
        if self.counted(id, &told).await.is_none() {
            let _ = told.send(failed);
        }
    }

    async fn counted(&self, id: FileId, told: &mpsc::UnboundedSender<FileCount>) -> Option<()> {
        let file = self.files.get(id).ok()?;
        if file.info().holds != ViewKind::List {
            return None;
        }
        let container = ContainerPath(Vec::new());
        let track = file
            .track(&container, &bigjson_core::cancel::Cancel::new())
            .ok()?;
        let chain = Chain::of(self.text.clone(), self.within.clone()).ok()??;
        let list = List {
            tab: self.tab,
            file: id,
            container,
        };
        let filter = CompiledFilter::new(&self.files, &self.work, chain, &list)
            .await
            .ok()?;
        let moment = self.files.moment(&file, &track);
        let filter = Filter::open_at(&self.files, &track, filter, moment).ok()?;
        self.files.start_track(&track);
        let mut news = filter.news();
        let mut pause = Duration::from_millis(1);
        loop {
            news.mark_unchanged();
            let seen = filter.count(ViewId(0)).ok()?;
            let done = seen.count.done;
            let _ = told.send(FileCount {
                file: id,
                rev: seen.rev,
                matched: seen.count.matched,
                bytes: seen.bytes,
                checked: seen.count.checked,
                done,
                failed: false,
            });
            if done {
                return Some(());
            }
            seen.failure.is_none().then_some(())?;
            sleep_until(Instant::now() + pause).await;
            pause = (pause * 2).min(Duration::from_millis(50));
            news.changed().await.ok()?;
        }
    }
}
```

The trial ends a tally when all files are counted. n1 keeps it: see its tasks.

### Core: one profile of several lists (by n4)

```diff
--- crates/bigjson-core/src/profile.rs
@@
 }
 
+/// One profile of the records of several lists, by the records that each has in it: at least 20,
+/// and else its share of the bytes.
+///
+/// # Errors
+///
+/// As [`profile_within`].
+pub fn profile_of_lists(lists: &[&dyn Container], how: Walk<'_>) -> Result<Profile, Error> {
+    const LEAST: u64 = 20;
+    let cancel = how.cancel;
+    let bytes: u64 = lists.iter().map(|list| list.extent().span.len()).sum();
+    let mut tree = fields::Tree::new();
+    let (mut sizes, mut memory) = (Vec::new(), Vec::new());
+    let (mut sampled, mut is_whole, mut provisional) = (0, true, false);
+    for list in lists {
+        let part = list.extent().span.len() as f64 / bytes.max(1) as f64;
+        let most = ((SAMPLE_MAX_RECORDS as f64 * part) as u64).max(LEAST);
+        let found = list.progress().records.clamp(1, SAMPLE_MAX_RECORDS);
+        let step = found.div_ceil(most).max(1);
+        let mut at = 0;
+        let sample = sample::sample(*list, cancel, &mut |record: &Record| {
+            at += 1;
+            let Some(text) = record.text().filter(|_| (at - 1) % step == 0) else {
+                return Ok(());
+            };
+            sampled += 1;
+            sizes.push(text.len());
+            if text.len() > LONG_RECORD_ABOVE_BYTES {
+                return Ok(());
+            }
+            memory.resize(text.range().len(), 0);
+            read_text(&*list.bytes(), text, &mut memory, cancel)?;
+            tree.add(&memory, cancel)
+        })?;
+        is_whole &= sample.whole && step == 1;
+        provisional |= sample.provisional;
+    }
+    let mut suggestions = suggest::Suggestions::default();
+    suggestions.records(tree.broken, sampled, sizes);
+    let (partly, cut) = (tree.partly, tree.cut);
+    let shape = tree.shape(partly || cut, cancel)?;
+    let fields = tree.into_fields(cancel, &mut suggestions)?;
+    Ok(Profile {
+        sampled,
+        whole: is_whole && !cut,
+        provisional,
+        fields,
+        members: None,
+        suggestions: suggestions.finish(sampled, cancel)?,
+        partly: partly || cut,
+        shape,
+    })
+}
+
 /// How much is read of the records that were changed on their own, beside a sample. The one
 /// that comes to the end of the bytes is the last.
```

The trial reads all records that a sample looks at and takes every so many-th. n4 asks `sample` for fewer places, so that a large file is not read for nothing. It leaves out long records and pending changes, which n4 must not.

### Demo: the tree (`demo/form.ts`, by v3)

`Lexeme` is exported by `query.ts`.

```ts
// The tree of a filter, as `analyze` gives it: levels of `and` and `or`, and rows. It is cut from
// the tokens, as in the program (`cond/form.rs`).
import type { FilterJoin, FilterNode, FilterValue, FilterValueKind } from '../protocol/index.ts';
import { type Lexeme, parse, tokenize } from './query.ts';

const NODES_MAX = 500;
const LITERALS: Partial<Record<Lexeme['type'], FilterValueKind>> = {
  ...{ string: 'text', number: 'number', bool: 'bool', null: 'null' },
  ...{ date: 'date', regex: 'pattern', kind: 'kind' },
};
const OVER_ITEMS = new Set(['any', 'all', 'count', 'sum', 'exists', 'missing']);

/** `null`: it is no condition, or has more than 500 nodes. */
export function formOf(text: string): FilterNode | null {
  const tokens = tokenize(text);
  if (tokens.length === 0) return null;
  try {
    parse(text);
  } catch {
    return null;
  }
  return new Cut(text, tokens).top();
}

class Cut {
  readonly #text: string;
  readonly #tokens: readonly Lexeme[];
  /** For each `(` and `[` the token that closes it, and for each other one itself. */
  readonly #ends: number[];
  #left = NODES_MAX;

  constructor(text: string, tokens: readonly Lexeme[]) {
    this.#text = text;
    this.#tokens = tokens;
    this.#ends = tokens.map((_, at) => at);
    const open: number[] = [];
    tokens.forEach(({ type, value }, at) => {
      if (type !== 'punct') return;
      if (value === '(' || value === '[') open.push(at);
      if (value === ')' || value === ']') this.#ends[open.pop() ?? at] = at;
    });
  }

  top(): FilterNode | null {
    const top = this.#node(0, this.#tokens.length);
    if (this.#left < 0) return null;
    if (top.kind === 'level') return top;
    return { start: top.start, end: top.end, kind: 'level', join: 'and', nodes: [top] };
  }

  #is(at: number, type: Lexeme['type'], value?: string): boolean {
    const token = this.#tokens[at];
    return token?.type === type && (value === undefined || token.value === value);
  }
  #place(from: number, to: number): { start: number; end: number } {
    return { start: this.#tokens[from]?.start ?? 0, end: this.#tokens[to - 1]?.end ?? 0 };
  }
  #source(from: number, to: number): string {
    const { start, end } = this.#place(from, to);
    return this.#text.slice(start, end);
  }

  #split(from: number, to: number, word: string): [number, number][] {
    const parts: [number, number][] = [];
    let start = from;
    for (let at = from; at < to; at = (this.#ends[at] as number) + 1) {
      if (!this.#is(at, 'keyword', word)) continue;
      parts.push([start, at]);
      start = at + 1;
    }
    return [...parts, [start, to]];
  }

  #node(from: number, to: number): FilterNode {
    const place = this.#place(from, to);
    for (const join of ['or', 'and'] satisfies FilterJoin[]) {
      const parts = this.#split(from, to, join);
      if (parts.length === 1) continue;
      this.#left -= 1;
      const nodes: FilterNode[] = [];
      for (const [start, end] of parts) {
        if (this.#left < 0) break;
        const node = this.#node(start, end);
        // Parentheses that change nothing.
        if (node.kind === 'level' && node.join === join && !node.not) nodes.push(...node.nodes);
        else nodes.push(node);
      }
      return { ...place, kind: 'level', join, nodes };
    }
    let inner = from;
    let not = false;
    for (; this.#is(inner, 'keyword', 'not'); inner++) not = !not;
    if (this.#is(inner, 'punct', '(') && this.#ends[inner] === to - 1) {
      const { not: isTurned = false, ...node } = this.#node(inner + 1, to - 1);
      const isNot = not !== isTurned;
      return { ...node, ...(node.kind !== 'code' && place), ...(isNot && { not: true }) } as FilterNode;
    }
    this.#left -= 1;
    const turned = not && { not: true };
    const row = this.#row(inner, to);
    if (row) return { ...place, ...turned, ...row };
    return { ...this.#place(inner, to), ...turned, kind: 'code', text: this.#source(inner, to) };
  }

  #row(from: number, to: number): Extract<FilterNode, { kind: 'row' }> | null {
    type Row = Extract<FilterNode, { kind: 'row' }>;
    const first = this.#tokens[from];
    if (first?.type === 'func' && (first.value === 'exists' || first.value === 'missing')) {
      if (this.#ends[from + 1] === to - 1 && this.#isPath(from + 2, to - 1)) {
        return {
          kind: 'row',
          field: this.#source(from + 2, to - 1),
          op: first.value,
          right: [],
        } as unknown as Row;
      }
    }
    for (let at = from; at < to; at = (this.#ends[at] as number) + 1) {
      const operator = this.#operator(at);
      if (!operator) continue;
      const [op, width] = operator;
      if (!this.#isField(from, at)) return null;
      const right = op.endsWith('in') ? this.#list(at + width, to) : this.#one(at + width, to);
      return right && ({ kind: 'row', field: this.#source(from, at), op, right } as unknown as Row);
    }
    return null;
  }

  #operator(at: number): [string, number] | null {
    const token = this.#tokens[at];
    if (token?.type === 'op') {
      const op = String(token.value);
      return /^[=!<>]/.test(op) ? [op, 1] : null;
    }
    if (token?.type !== 'keyword') return null;
    if (token.value === 'not') return this.#is(at + 1, 'keyword', 'in') ? ['not in', 2] : null;
    if (token.value === 'is' && this.#is(at + 1, 'keyword', 'not')) return ['is not', 2];
    return token.value === 'and' || token.value === 'or' ? null : [String(token.value), 1];
  }

  /** A path, a name with a `$`, or one function around one of them. */
  #isField(from: number, to: number): boolean {
    const first = this.#tokens[from];
    if (from >= to || !first) return false;
    if (first.type !== 'func') return this.#isPath(from, to);
    const isOne = !OVER_ITEMS.has(String(first.value)) && this.#ends[from + 1] === to - 1;
    return isOne && this.#isPath(from + 2, to - 1);
  }

  #isPath(from: number, to: number): boolean {
    const tokens = this.#tokens.slice(from, to);
    const [first, ...rest] = tokens;
    if (!first || !['field', 'dot', 'meta'].includes(first.type)) return false;
    return rest.every(({ type, value }, at) => {
      if (type === 'field' || type === 'dot' || type === 'string') return true;
      const before = tokens[at]; // the one before it
      if (type === 'punct') return value === '[' || value === ']' || value === '*';
      if (type === 'number') return before?.value === '[' || before?.value === '-';
      return type === 'op' && (value === '-' || value === '*') && before?.value === '[';
    });
  }

  #list(from: number, to: number): FilterValue[] | null {
    const items: FilterValue[] = [];
    let start = from + 1;
    for (let at = start; at < to; at++) {
      if (!this.#is(at, 'punct', ',') && at !== to - 1) continue;
      if (at === start && at === to - 1) break; // `[]`
      const item = this.#operand(start, at);
      if (!item) return null;
      items.push(item);
      start = at + 1;
    }
    return items;
  }

  #one(from: number, to: number): FilterValue[] | null {
    const value = this.#operand(from, to);
    return value && [value];
  }

  #operand(from: number, to: number): FilterValue | null {
    const text = this.#source(from, to);
    const last = this.#tokens[to - 1];
    const isSigned = to - from === 2 && this.#is(from, 'op', '-') && last?.type === 'number';
    if (isSigned) return { is: 'number', text };
    const is = last && to - from === 1 ? LITERALS[last.type] : undefined;
    if (is === 'text') return { is, text, plain: String(last?.value) };
    if (is) return { is, text };
    return this.#isField(from, to) ? { is: 'field', text } : null;
  }
}
```

### Demo: the search, the requests (by v3)

```diff
--- web/src/demo/stages.ts
@@
 }
 
+const ESCAPE = /\\(?:u[\da-f]{4}|[^u])/gi;
+const readEscape = (written: string): string => {
+  try {
+    return JSON.parse(`"${written}"`) as string;
+  } catch {
+    return written.slice(1);
+  }
+};
+
+/** The search of the page: in the text as it is written, and with its escapes read, in any letter case. */
+function searchFor(text: string): Condition {
+  const wanted = new RegExp(text.replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&'), 'iu');
+  return {
+    highlights: [{ kind: 'text', text, ignoreCase: true }],
+    test: ({ state, raw }) => {
+      if (state === 'large') return null;
+      return wanted.test(raw) || (raw.includes('\\') && wanted.test(raw.replace(ESCAPE, readEscape)));
+    },
+  };
+}
+
 /** The condition of `view.open`. `null`: all records. Throws a `Refusal`, with `link`. */
 export function conditionOf(text: string, within: readonly StageFilter[]): Condition | null {
   if (utf8Length(text) > FILTER_BYTES) throw new Refusal('filter', filters.tooLong);
   checkChain(within);
-  const links = [...within, ...(text.trim() === '' ? [] : [{ text }])];
+  const links: StageFilter[] = [...within, ...(text.trim() === '' ? [] : [{ text }])];
   let patterns = 0;
   const conditions = links.map((link, at) => {
+    if (link.search) return { ...searchFor(link.text), isRest: false };
     const { condition, ...counted } = read(link.text, patterns, at < within.length ? at : undefined);
     ({ patterns } = counted);
@@
   const last = conditions.at(-1);
   if (!last) return null;
+  const searches = conditions.slice(0, -1).filter((_, at) => links[at]?.search);
   return {
-    highlights: last.highlights,
+    highlights: [...searches, last].flatMap(({ highlights }) => highlights),
     test: (record) => {
       let isKnown = true;
--- web/src/demo/shapes.ts
@@
 const as = maybe(oneOf('jsonl', 'json'));
 const format = oneOf('jsonl', 'json', 'csv', 'tsv');
-const within = listOf(object({ text, rest: absentOr(flag) }));
+const within = listOf(object({ text, rest: absentOr(flag), search: absentOr(flag) }));
 const query = { query: maybe(text), missing: maybe(either(oneOf('omit'), single({ value: text }))) };
 
@@
 };
 
+const spec = tagged('mode', {
+  filter: { text, within: absentOr(within) },
+  schema: { schema: text, show: oneOf('violations', 'matches'), kind: maybe(text), within: absentOr(within) },
+});
+
 const SHAPES: Record<Op, Fields> = {
   hello: {},
@@
   'view.open': {
     ...inList,
-    spec: orNull(
-      tagged('mode', {
-        filter: { text, within: absentOr(within) },
-        schema: { schema: text, show: oneOf('violations', 'matches'), kind: maybe(text) },
-      }),
-    ),
+    spec: orNull(spec),
   },
   'view.window': {
@@
   'view.hint': { view: count, anchor: orNull(text), keep: absentOr(listOf(text)), focus: absentOr(flag) },
   'view.close': { view: count },
+  'tally.open': { files: listOf(object({ file: count, schema: maybe(text) })), spec },
+  'tally.close': { tally: count },
   'record.get': { ...inList, record: text, path: absentOr(path), full: absentOr(flag) },
-  'profile.get': inList,
-  analyze: { ...inList, text, cursor: count },
+  'profile.get': { ...inList, more: absentOr(listOf(count)) },
+  analyze: { ...inList, text, cursor: count, tree: absentOr(flag) },
   export: {
-    ...{ view: count, format, path: maybe(text), overwrite: absentOr(flag), ...query },
+    ...{
+      view: count,
+      format,
+      path: maybe(text),
+      overwrite: absentOr(flag),
+      ...query,
+      more: absentOr(listOf(count)),
+    },
     ...{ guard: maybe(flag), excel: absentOr(flag) },
   },
--- web/src/demo/handlers/analyze.ts
@@
+import { formOf } from '../form.ts';
 import type { Handlers } from '../handler.ts';
 import { complete, parse, QueryError, tokenize } from '../query.ts';
@@
 export default {
   // A newer one ends the older ones of its tab: `DemoTab.receive`.
-  analyze: ({ file: id, container: path, text, cursor }, { server }) => {
+  analyze: ({ file: id, container: path, text, cursor, tree: wantsTree }, { server }) => {
     const file = server.file(id);
     const rows = server.pending.rowsThere(file, path);
@@
     const known = { ...profileOf(rows, file.rev, records), kind: container.kind };
     const tokens = tokenize(text).map(({ start, end, type }) => ({ start, end, type }));
+    const tree = wantsTree ? formOf(text) : null;
     return {
+      ...(tree && { tree }),
       tokens,
       // An empty input is no mistake.
```

`stripFolded` in `shapes.ts` and `server.ts` becomes `filterView`. `#info` in `server.ts` needs `holds`.

### Page: text from the tree (`filtertext.ts`, by v4)

```ts
// The text of a filter from its tree, and the layout of a text. What a text means, only the
// server knows: here are words, quotes and white space.
import type { FilterJoin, FilterNode, Token } from './protocol/index.ts';

/** A level of the popup. */
export interface Level {
  readonly not: boolean;
  readonly join: FilterJoin;
  readonly nodes: readonly (Level | Row | Code)[];
}
/** `right` is ready to stand in the filter; for `in` it is what stands in the brackets. */
export interface Row {
  readonly not: boolean;
  readonly field: string;
  readonly op: string;
  readonly right: string;
}
export interface Code {
  readonly not: boolean;
  readonly code: string;
}

/** Whether a row has all that it needs. `[]` is a list too. */
export const isWhole = ({ field, op, right }: Pick<Row, 'field' | 'op' | 'right'>): boolean =>
  field.trim() !== '' && (right.trim() !== '' || ['exists', 'missing', 'in', 'not in'].includes(op));

const isLevel = (node: Level | Row | Code): node is Level => 'nodes' in node;

/** What the tree writes: the layout of Code, without parentheses that change nothing. */
export function writtenOf(top: Level): string {
  const inside = nodesOf(top, top.not ? 1 : 0);
  if (!top.not || !inside) return inside;
  return `not (\n  ${inside}\n)`;
}

function nodesOf({ join, nodes }: Level, depth: number): string {
  const pad = '  '.repeat(depth);
  return nodes
    .map((node) => nodeText(node, depth))
    .filter(Boolean)
    .join(`\n${pad}${join} `);
}

function nodeText(node: Level | Row | Code, depth: number): string {
  if (isLevel(node)) {
    const pad = '  '.repeat(depth);
    const inside = nodesOf(node, depth + 1);
    if (!inside) return '';
    return `${node.not ? 'not ' : ''}(\n${pad}  ${inside}\n${pad})`;
  }
  const text = 'code' in node ? node.code.trim() : rowText(node);
  if (!text) return '';
  return node.not ? `not (${text})` : text;
}

/** Nothing for a row that is not finished: it is not part of the filter yet. */
function rowText({ field, op, right }: Row): string {
  if (!isWhole({ field, op, right })) return '';
  if (op === 'exists' || op === 'missing') return `${op}(${field})`;
  return `${field} ${op} ${op === 'in' || op === 'not in' ? `[${right}]` : right}`;
}

/** The level that the popup shows for the tree of the server. */
export function levelOf(node: FilterNode): Level {
  const drawn = drawnOf(node);
  return isLevel(drawn) ? drawn : { not: false, join: 'and', nodes: [drawn] };
}

function drawnOf(node: FilterNode): Level | Row | Code {
  const not = node.not ?? false;
  if (node.kind === 'level') return { not, join: node.join, nodes: node.nodes.map(drawnOf) };
  if (node.kind === 'code') return { not, code: node.text };
  return { not, field: node.field, op: node.op, right: node.right.map(({ text }) => text).join(', ') };
}

/** One test in each line, by the tokens of the server. It moves white space only. */
export function laidOut(text: string, tokens: readonly Token[]): string {
  const word = ({ start, end }: Token) => text.slice(start, end);
  /** For each open bracket: whether it is a group whose tests stand in lines of their own. */
  const groups = new Map<number, number>();
  const open: { at: number; isCall: boolean; has: boolean }[] = [];
  tokens.forEach((token, at) => {
    const sign = token.type === 'punct' ? word(token) : '';
    if (sign === '(' || sign === '[') {
      open.push({ at, isCall: sign === '[' || tokens[at - 1]?.type === 'func', has: false });
    } else if (sign === ')' || sign === ']') {
      const last = open.pop();
      if (last?.has && !last.isCall) groups.set(last.at, at);
    } else if (isJoin(token)) {
      const last = open.at(-1);
      if (last) last.has = true;
    }
  });
  function isJoin(token: Token): boolean {
    return token.type === 'keyword' && /^(and|or|&&|\|\|)$/i.test(word(token));
  }
  const closes = new Set(groups.values());
  let depth = 0;
  /** Brackets that are not such groups: inside of them everything stays on its line. */
  let inline = 0;
  /** The line break before a token. `null`: the line goes on. */
  const lineBefore = (at: number): string | null => {
    const token = tokens[at] as Token;
    const before = tokens[at - 1];
    if (inline > 0 || !before) return null;
    if (closes.has(at)) return `\n${'  '.repeat(depth - 1)}`;
    if (groups.has(at - 1)) return `\n${'  '.repeat(depth)}`;
    return isJoin(token) ? `\n${'  '.repeat(depth)}` : null;
  };
  let laid = '';
  tokens.forEach((token, at) => {
    const before = tokens[at - 1];
    const line = lineBefore(at);
    const isApart = before && before.end < token.start;
    laid += line ?? (isApart ? spaceBetween(word(before), word(token)) : '');
    laid += word(token);
    const sign = token.type === 'punct' ? word(token) : '';
    if (groups.has(at) && inline === 0) depth += 1;
    else if (closes.has(at) && inline === 0) depth -= 1;
    else if (sign === '(' || sign === '[') inline += 1;
    else if (sign === ')' || sign === ']') inline -= 1;
  });
  return laid;
}

const spaceBetween = (before: string, after: string): string =>
  before === '(' || before === '[' || after === ')' || after === ']' ? '' : ' ';

/** On one line, for the second line of the page. */
export function onOneLine(text: string, tokens: readonly Token[]): string {
  return tokens
    .map(({ start, end }, at) => {
      const before = tokens[at - 1];
      const own = text.slice(start, end);
      const isApart = before !== undefined && before.end < start;
      return isApart ? spaceBetween(text.slice(before.start, before.end), own) + own : own;
    })
    .join('');
}
```

### Page: the draft (`filterdraft.ts`, by v4)

One for each list. `DraftHost.analyze` is `session.analyze`, which gives `null` for a request that was replaced.

```ts
// The draft of the filter popup: its text, its tree, and the steps back. Both views edit it.
// What a text means, only the server knows: each text that is written here goes to `analyze`.
import { type Code, isWhole, type Level, levelOf, type Row, writtenOf } from './filtertext.ts';
import type { AnalyzeAnswer, Field, ValueType } from './protocol/index.ts';

/** What the draft needs of the page. */
export interface DraftHost {
  /** `analyze` with `tree: true`. `null`: a newer call was made, or it failed. */
  analyze(text: string, cursor: number): Promise<AnalyzeAnswer | null>;
  changed(): void;
}

/** What stands behind the draft now. */
export type DraftState =
  /** The answer is on its way. */
  | { is: 'asking' }
  | { is: 'empty' }
  | { is: 'right' }
  /** It has an error, or a box of the tree cannot be read. */
  | { is: 'wrong'; message: string; start: number; end: number }
  /** A row has no field or no value yet. `field` is empty when that is missing. */
  | { is: 'unfinished'; field: string; wants: 'field' | 'value' | 'other field' };

interface Step {
  readonly text: string;
  readonly tree: Level | null;
}

const EMPTY: Level = { not: false, join: 'and', nodes: [] };
const STEPS_MAX = 200;

export class FilterDraft {
  readonly #host: DraftHost;
  #now: Step = { text: '', tree: EMPTY };
  #answer: AnalyzeAnswer | null = null;
  readonly #back: Step[] = [];
  #forth: Step[] = [];
  /** What the last step was about: the same again is no new step. */
  #about: string | null = null;

  constructor(host: DraftHost) {
    this.#host = host;
  }

  get text(): string {
    return this.#now.text;
  }
  /** `null`: the text has an error, or it is too long for the tree. */
  get tree(): Level | null {
    return this.#now.tree;
  }
  /** Of the text as it is now. */
  get answer(): AnalyzeAnswer | null {
    return this.#answer;
  }
  get state(): DraftState {
    const { text, tree } = this.#now;
    const open = tree && unfinishedIn(tree);
    if (open) return open;
    if (!text.trim()) return { is: 'empty' };
    if (!this.#answer) return { is: 'asking' };
    const { error } = this.#answer;
    return error ? { is: 'wrong', ...error } : { is: 'right' };
  }

  /** Typed in Code. */
  async setText(text: string, cursor = text.length): Promise<void> {
    if (text !== this.#now.text) this.#take({ text, tree: null }, 'text');
    const answer = await this.#ask(cursor);
    if (answer) this.#now = { text, tree: treeOf(text, answer) };
    this.#host.changed();
  }

  /** An edit in Tree. `about` names the box, so that typing in it is one step. */
  async setTree(tree: Level, about: string | null = null): Promise<void> {
    this.#take({ text: writtenOf(tree), tree }, about);
    // The tree stays as it was drawn: a box keeps its words, also when they cannot be read.
    await this.#ask(0);
    this.#host.changed();
  }

  /** `and` this filter, which a list offers. An `or` or a `not` at the top becomes a level of its own. */
  async add(text: string): Promise<void> {
    const { tree } = this.#now;
    const answer = tree && (await this.#host.analyze(text, 0));
    if (!tree || !answer?.tree) return;
    const more = levelOf(answer.tree);
    const isOwn = tree.not || (tree.join === 'or' && tree.nodes.length > 1);
    const before = isOwn ? [tree] : tree.nodes.filter((node) => !isBlank(node));
    const added = more.join === 'and' && !more.not ? more.nodes : [more];
    await this.setTree({ not: false, join: 'and', nodes: [...before, ...added] });
  }

  async undo(isForth = false): Promise<void> {
    const [from, to] = isForth ? [this.#forth, this.#back] : [this.#back, this.#forth];
    const step = from.pop();
    if (!step) return;
    to.push(this.#now);
    this.#now = step;
    this.#about = null;
    await this.#ask(0);
    this.#host.changed();
  }

  #take(step: Step, about: string | null): void {
    if (about === null || about !== this.#about) this.#back.push(this.#now);
    if (this.#back.length > STEPS_MAX) this.#back.shift();
    this.#forth = [];
    this.#about = about;
    this.#now = step;
    this.#answer = null;
    this.#host.changed();
  }

  async #ask(cursor: number): Promise<AnalyzeAnswer | null> {
    const { text } = this.#now;
    const answer = await this.#host.analyze(text, cursor);
    if (!answer || this.#now.text !== text) return null;
    this.#answer = answer;
    return answer;
  }
}

function treeOf(text: string, { error, tree }: AnalyzeAnswer): Level | null {
  if (!text.trim()) return EMPTY;
  return error || !tree ? null : levelOf(tree);
}

const isBlank = (node: Level | Row | Code): boolean =>
  'nodes' in node
    ? node.nodes.every(isBlank)
    : 'code' in node
      ? !node.code.trim()
      : !node.field && !node.right;

function unfinishedIn(level: Level): Extract<DraftState, { is: 'unfinished' }> | null {
  for (const node of level.nodes) {
    if (isBlank(node) || 'code' in node) continue;
    if ('nodes' in node) {
      const inside = unfinishedIn(node);
      if (inside) return inside;
    } else if (!node.field.trim()) return { is: 'unfinished', field: '', wants: 'field' };
    else if (!isWhole(node)) {
      return { is: 'unfinished', field: node.field, wants: 'value' };
    }
  }
  return null;
}

// ------------------------------------------------------------------ values

const NUMBER = /^-?\d+(\.\d+)?([eE][+-]?\d+)?$/;
const DATE = /^\d{4}-\d{2}-\d{2}(T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2})?)?$/i;
const QUOTED = /^("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')$/s;

/** What the box says, as the filter has it (design of the popup, "How a value is written"). */
export function writtenValue(typed: string, seen: readonly ValueType[]): string {
  const text = typed.trim();
  if (QUOTED.test(text) || text === 'null' || DATE.test(text)) return text;
  const isOnlyText = seen.length > 0 && seen.every((type) => type === 'string' || type === 'null');
  const isWord = text === 'true' || text === 'false' || NUMBER.test(text);
  return isWord && !isOnlyText ? text : JSON.stringify(text);
}

/** What the box shows of a value: a text without its quotes, unless it would be read as another one. */
export function shownValue(written: string, plain: string | undefined, seen: readonly ValueType[]): string {
  if (plain === undefined) return written;
  const isSafe =
    plain !== '' && plain === plain.trim() && writtenValue(plain, seen) === JSON.stringify(plain);
  return isSafe && JSON.stringify(plain) === written ? plain : written;
}

export const typesOf = (field: Field | undefined): ValueType[] => field?.types.map(({ type }) => type) ?? [];
```

Decisions 7 and 8 are not in it: v4 adds them, with their tests. `typesOf` takes `Field` of the profile, whose `types` have a `type` each.

### Page: the parts of the popup (stubs by v4)

These signatures compiled as stubs in no trial. They bind v5 to v9; whoever finds that one does not hold stops and reports it.

```ts
// filterpopup.ts (v5)
export interface FilterPopup {
  readonly isOpen: boolean;
  /** `field`: a new row for it, with the focus in its value. */
  open(options?: { field?: string }): void;
  /** The draft stays. */
  close(): void;
}
export function mountFilterPopup(session: Session): FilterPopup;

/** What the popup gives to its three parts. Each part fills `host` and draws again when `changed` is called. */
export interface PopupPart {
  readonly host: HTMLElement;
  changed(): void;
  /** Gives the focus to its first box. */
  focus(): void;
  close(): void;
}
export interface PopupHost {
  readonly session: Session;
  readonly draft: FilterDraft;
  apply(): Promise<void>;
  showCode(): void;
}

// codefield.ts (v5), filtertree.ts (v6), filterlists.ts and filterhelp.ts (v7)
export function codeField(popup: PopupHost): PopupPart;
export function filterTree(popup: PopupHost, options: { field?: string }): PopupPart;
export function filterLists(popup: PopupHost): PopupPart;
export function filterHelp(popup: PopupHost): PopupPart;

// searchbar.ts (v8): the field, its count, the two buttons, and the second line.
export function mountSearchBar(session: Session, popup: FilterPopup): void;
// viewmenu.ts (v8)
export interface MenuActions {
  exportRecords(): void;
  bulkEdit(what: 'set' | 'remove' | 'rename' | 'delete'): void;
}
export function mountViewMenu(session: Session, actions: MenuActions): void;

// found.ts (v9)
export interface Found {
  readonly path: ValuePath;
  /** `null`: the name was found, and not the value. */
  readonly value: string | null;
}
/** The first place of a search in the text of a row, when the row is cut before it. */
export function foundIn(text: string, search: string): Found | null;
```

In `session.ts` and `files.ts` v4 adds:

```ts
interface Place {
  /** What stands in the search field. Applied 300 ms after the last key. */
  readonly search: string;
  /** The draft of the popup. Made when it is opened for the first time. */
  readonly filterDraft: FilterDraft | null;
}
class Session {
  /** Applies it at once with `isNow`. The top record stays, as with a filter. */
  setSearch(text: string, options?: { isNow?: boolean }): Promise<boolean>;
  /** The draft of the list on the screen. */
  draftOf(place: Place): FilterDraft;
  /** `analyze` for a list under a box: it replaces only others of its kind. */
  complete(text: string, cursor: number): Promise<AnalyzeAnswer | null>;
  readonly filterView: 'code' | 'tree';
  setFilterView(view: 'code' | 'tree'): void;
}
```

### Page: what narrows a list (`wanted.ts`, by v4)

```ts
// What narrows the list on the screen: search, filter and schema check, joined with `and`. One of
// them for all files in view, and one for each list inside of a file.
import type { StageFilter, ViewSpec } from './protocol/index.ts';

/** What a schema check adds to a spec. `Check` of `schemacheck.ts` gives it. */
export type CheckSpec = Omit<Extract<ViewSpec, { mode: 'schema' }>, 'mode' | 'within'>;

export interface Wanted {
  /** As it was typed. Blanks are looked for too, unless there is nothing else. */
  readonly search: string;
  /** Trimmed. Empty: none. */
  readonly filter: string;
  /** `null`: it is off, or its schema is not known yet. */
  readonly check: CheckSpec | null;
}

export const NOTHING: Wanted = { search: '', filter: '', check: null };

/** The records that pass all of it. `null`: every record. */
export function specOf({ search, filter, check }: Wanted): ViewSpec | null {
  const found: StageFilter[] = search.trim() ? [{ text: search, search: true }] : [];
  if (check) {
    const within = filter ? [...found, { text: filter }] : found;
    return { mode: 'schema', ...check, ...(within.length > 0 && { within }) };
  }
  if (!filter && found.length === 0) return null;
  return { mode: 'filter', text: filter, ...(found.length > 0 && { within: found }) };
}

/** By which a count is known: the same key has the same records in a file that is the same. */
export const keyOf = (wanted: Wanted): string => JSON.stringify(specOf(wanted));
```

### Page: the choice (`chosen.ts`, by n2)

```ts
// Which files are in view, and what a click on the list of files makes of it (design of the
// simple view, section 7). No DOM, no requests.
import type { FileId } from './protocol/index.ts';

export interface Chosen {
  /** Never empty while a file is open; in the order of the list. */
  readonly files: readonly FileId[];
  /** What was in view before one file, or all of them, were chosen: the same click leads back. */
  readonly before: readonly FileId[] | null;
  /** From here a click with Shift counts. */
  readonly last: FileId | null;
}

/** The open files in the order of the list. One that is an object is looked at on its own. */
export interface Listed {
  readonly id: FileId;
  readonly isList: boolean;
}

export const NONE: Chosen = { files: [], before: null, last: null };

const joinable = (listed: readonly Listed[]) => listed.filter(({ isList }) => isList).map(({ id }) => id);
const inOrder = (listed: readonly Listed[], files: ReadonlySet<FileId>) =>
  joinable(listed).filter((id) => files.has(id));

/** A click on the name of a file. */
export function viewOnly(now: Chosen, id: FileId): Chosen {
  const isAlone = now.files.length === 1 && now.files[0] === id;
  if (isAlone) return now.before ? { files: now.before, before: null, last: id } : now;
  return { files: [id], before: now.files, last: id };
}

/** The box of a file. `null`: it is the last one in view, or it is no list. */
export function toggle(now: Chosen, id: FileId, listed: readonly Listed[]): Chosen | null {
  if (!joinable(listed).includes(id)) return null;
  const files = new Set(now.files);
  if (!files.delete(id)) files.add(id);
  const next = inOrder(listed, files);
  return next.length === 0 ? null : { files: next, before: null, last: id };
}

/** `All files`. */
export function viewAll(now: Chosen, listed: readonly Listed[]): Chosen {
  const all = joinable(listed);
  if (all.length === 0) return now;
  if (all.length === now.files.length && all.every((id) => now.files.includes(id))) {
    return now.before ? { ...now, files: now.before, before: null } : now;
  }
  return { ...now, files: all, before: now.files };
}

/** A click with Shift. */
export function viewRange(now: Chosen, id: FileId, listed: readonly Listed[]): Chosen {
  const at = (one: FileId | null) => listed.findIndex((file) => file.id === one);
  const [from, to] = [at(now.last ?? id), at(id)].toSorted((a, b) => a - b) as [number, number];
  const range = listed.slice(Math.max(0, from), to + 1).map((file) => file.id);
  const files = inOrder(listed, new Set([...now.files, ...range]));
  return files.length === 0 ? now : { files, before: null, last: id };
}

/** Files were opened or closed. What is left in view stays; when nothing is, `next` comes. */
export function listChanged(now: Chosen, listed: readonly Listed[], next: FileId | null): Chosen {
  const known = new Set(listed.map(({ id }) => id));
  const files = now.files.filter((id) => known.has(id));
  const before = now.before?.filter((id) => known.has(id)) ?? null;
  const last = now.last !== null && known.has(now.last) ? now.last : null;
  if (files.length > 0) return { files, before: before?.length ? before : null, last };
  return next === null ? NONE : { files: [next], before: null, last: next };
}
```

### Page: one list (`rowkey.ts` and `joined.ts`, by n3)

```ts
// The name of a row in a list of several files: the file, and the id of the record in it.
import type { RecordId } from './protocol/index.ts';

/** `7/8421376+2`. In a list of one file it is the id alone. An id has no `/`. */
export type RowKey = string;

export const rowKey = ({ key }: { key: string }, id: RecordId): RowKey => `${key}/${id}`;

export function splitKey(key: RowKey): { file: string; id: RecordId } {
  const at = key.indexOf('/');
  return { file: key.slice(0, Math.max(0, at)), id: key.slice(at + 1) };
}
```

```ts
// The records of several files as one list: a source for the scroller, made of one source for
// each file. Of its records nothing is kept here but which file is at which border.

import type { Line } from './lines.ts';
import type { Direction, RecordId, ViewRecord, WindowFrom } from './protocol/index.ts';
import { type RowKey, rowKey, splitKey } from './rowkey.ts';
import type { Source } from './scroller.ts';

/** So many files with something in them are opened before they are on the screen. */
const FILES_AHEAD = 8;

/** A file of the list. */
export interface Part {
  /** Names the file in the keys of its rows. */
  readonly key: string;
  /** Of the file: they are its share of the scrollbar. */
  readonly bytes: number;
  /** It is known that nothing of it is listed. It is passed over, and no view is opened. */
  readonly isEmpty: boolean;
  /** `null` until its view is open. */
  readonly source: Source | null;
  /** Asks for its view. `Joined.changed` is called when it is there, or when `isEmpty` is known. */
  open(): void;
}

/** A search that goes on in the next file when one has nothing. */
interface Wish {
  at: number;
  from: WindowFrom;
  dir: Direction;
  found(id: RowKey | null): void;
  isAsked: boolean;
}

export class Joined implements Source {
  readonly #parts: readonly Part[];
  /** Where each file begins, and the end of the last one. */
  readonly #starts: readonly number[];
  readonly #places: ReadonlyMap<string, number>;
  /** The first record of a file that is listed, and the last one, once they were looked for. */
  readonly #edges = new Map<string, RecordId | 'asked' | 'none'>();
  readonly #tell: () => void;
  #wish: Wish | null = null;

  constructor(parts: readonly Part[], tell: () => void) {
    this.#parts = parts;
    this.#tell = tell;
    let sum = 0;
    this.#starts = [0, ...parts.map(({ bytes }) => (sum += Math.max(1, bytes)))];
    this.#places = new Map(parts.map(({ key }, at) => [key, at]));
  }

  /** The file of a row, and its id there. */
  #of(key: RowKey): { at: number; source: Source | null; id: RecordId } {
    const { file, id } = splitKey(key);
    const at = this.#places.get(file) ?? -1;
    return { at, id, source: this.#parts[at]?.source ?? null };
  }

  /** The place of a file in the list; -1: it is not in it. */
  placeOf(key: RowKey): number {
    return this.#of(key).at;
  }

  has(key: RowKey): boolean {
    const { source, id } = this.#of(key);
    return source?.has(id) ?? false;
  }
  record(key: RowKey): ViewRecord | null {
    const { source, id } = this.#of(key);
    return source?.record(id) ?? null;
  }
  lines(key: RowKey): readonly Line[] {
    const { source, id } = this.#of(key);
    return source?.lines(id) ?? [];
  }
  draw(line: Line): HTMLElement {
    return (this.#of(line.id).source as Source).draw(line);
  }

  next(key: RowKey, dir: Direction): RowKey | 'pending' | 'end' {
    const { at, source, id } = this.#of(key);
    const next = source?.next(id, dir) ?? 'pending';
    if (next !== 'end') return next === 'pending' ? next : rowKey(this.#parts[at] as Part, next);
    for (let other = at + dir; this.#parts[other]; other += dir) {
      const edge = this.#edge(other, dir);
      if (edge === 'none') continue;
      return edge;
    }
    return 'end';
  }

  /** The record of a file at which one comes in when one goes this way. */
  #edge(at: number, dir: Direction): RowKey | 'pending' | 'none' {
    const part = this.#parts[at] as Part;
    if (part.isEmpty) return 'none';
    const { source } = part;
    if (!source) {
      part.open();
      return 'pending';
    }
    const name = `${dir} ${part.key}`;
    const known = this.#edges.get(name);
    if (known === 'none') return source.isEmpty ? 'none' : this.#look(source, name, dir);
    if (known === undefined || (known !== 'asked' && !source.has(known))) {
      return this.#look(source, name, dir);
    }
    if (known === 'asked') return source.seeking ? 'pending' : this.#look(source, name, dir);
    const beyond = source.next(known, dir === 1 ? -1 : 1);
    if (beyond === 'end') return rowKey(part, known);
    // The server has not said yet that nothing stands before it. Or something does: the file has grown.
    return beyond === 'pending' ? beyond : this.#look(source, name, dir);
  }

  #look(source: Source, name: string, dir: Direction): 'pending' {
    this.#edges.set(name, 'asked');
    source.seek({ fraction: dir === 1 ? 0 : 1 }, dir, (id) => {
      this.#edges.set(name, id ?? 'none');
      this.#tell();
    });
    return 'pending';
  }

  /** A file has its view now, or its count, or other records. */
  changed(): void {
    const wish = this.#wish;
    if (wish && !wish.isAsked) this.#go(wish);
    this.#tell();
  }

  // ------------------------------------------------------------------ places

  fraction(key: RowKey, share: number): number {
    const { at, source, id } = this.#of(key);
    const [start = 0, end = 1] = this.#starts.slice(at, at + 2);
    const all = this.#starts.at(-1) as number;
    return source ? (start + source.fraction(id, share) * (end - start)) / all : 0;
  }

  seek(from: WindowFrom, dir: Direction, found: (key: RowKey | null) => void): void {
    this.stopSeek();
    if ('id' in from) {
      const { file, id } = splitKey(from.id);
      const at = this.#places.get(file) ?? 0;
      this.#go({ at, from: { id }, dir, found, isAsked: false });
      return;
    }
    if ('number' in from) throw new Error('A number belongs to one file.');
    const offset = from.fraction * (this.#starts.at(-1) as number);
    const after = this.#starts.findIndex((start) => start > offset);
    const at = after < 0 ? this.#parts.length - 1 : after - 1;
    const [start = 0, end = 1] = this.#starts.slice(at, at + 2);
    this.#go({ at, from: { fraction: (offset - start) / (end - start) }, dir, found, isAsked: false });
  }

  /** Looks in the file of the wish, and in the next one when nothing is there; at last the other way. */
  #go(wish: Wish, isBack = false): void {
    this.#wish = wish;
    for (;;) {
      const part = this.#parts[wish.at];
      if (!part) break;
      if (!part.isEmpty) {
        const { source } = part;
        if (!source) {
          part.open();
          return;
        }
        wish.isAsked = true;
        source.seek(wish.from, wish.dir, (id) => {
          if (this.#wish !== wish) return;
          if (id === null) {
            this.#next(wish, isBack);
            return;
          }
          this.#wish = null;
          wish.found(rowKey(part, id));
        });
        return;
      }
      wish.at += wish.dir;
      wish.from = { fraction: wish.dir === 1 ? 0 : 1 };
    }
    if (isBack) {
      this.#wish = null;
      wish.found(null);
      return;
    }
    const dir: Direction = wish.dir === 1 ? -1 : 1;
    const at = dir === 1 ? 0 : this.#parts.length - 1;
    this.#go({ ...wish, at, dir, from: { fraction: dir === 1 ? 0 : 1 }, isAsked: false }, true);
  }

  #next(wish: Wish, isBack: boolean): void {
    const at = wish.at + wish.dir;
    this.#go({ ...wish, at, from: { fraction: wish.dir === 1 ? 0 : 1 }, isAsked: false }, isBack);
  }

  stopSeek(): void {
    const at = this.#wish?.at;
    this.#wish = null;
    if (at !== undefined) this.#parts[at]?.source?.stopSeek();
  }
  get seeking(): boolean {
    return this.#wish !== null;
  }

  // ------------------------------------------------------------ all together

  get #open(): Source[] {
    return this.#parts.flatMap(({ source }) => source ?? []);
  }
  get stopped(): boolean {
    return this.#open.some(({ stopped }) => stopped);
  }
  moved(): void {
    for (const source of this.#open) source.moved();
  }
  isFirstRecord(key: RowKey): boolean {
    const { at, source, id } = this.#of(key);
    return at === 0 && (source?.isFirstRecord(id) ?? false);
  }
  get isEmpty(): boolean {
    return this.#parts.every(({ isEmpty, source }) => isEmpty || source?.isEmpty);
  }
  look(top: RowKey, bottom: RowKey, dir: Direction): void {
    const [first, last] = [this.#of(top), this.#of(bottom)];
    this.#fetchAhead(dir === 1 ? last.at : first.at, dir);
    for (let at = first.at; at <= last.at; at++) {
      const { source, key } = this.#parts[at] as Part;
      if (!source) continue;
      const from = at === first.at ? first.id : this.#edges.get(`1 ${key}`);
      const to = at === last.at ? last.id : this.#edges.get(`-1 ${key}`);
      const [one, other] = [from ?? to, to ?? from];
      if (one && other && source.has(one) && source.has(other)) source.look(one, other, dir);
    }
  }
  /** Opens the files that come next and looks for their first records, so that nobody waits at a border. */
  #fetchAhead(at: number, dir: Direction): void {
    let left = FILES_AHEAD;
    for (let next = at + dir; this.#parts[next] && left > 0; next += dir) {
      if (this.#edge(next, dir) !== 'none') left -= 1;
    }
  }
  get note(): Source['note'] {
    return this.#open.find(({ note }) => note !== '')?.note ?? '';
  }
  get isPartly(): boolean {
    return this.#open.some(({ isPartly }) => isPartly);
  }
  digits(keys: ReadonlySet<RowKey>): number {
    const byPart = new Map<Source, Set<RecordId>>();
    for (const key of keys) {
      const { source, id } = this.#of(key);
      if (!source) continue;
      byPart.set(source, (byPart.get(source) ?? new Set()).add(id));
    }
    return Math.max(3, ...[...byPart].map(([source, ids]) => source.digits(ids)));
  }
}
```

A part is made from a place: `source` is its `Rows`, `isEmpty` its tally with 0 matches and no pending change, `open` is `session.openPart(place)`. In the trial the rows gave their lines the joined key as `id`, and used the plain id for windows and folds.

### Page: steps over several files (`filesteps.ts`, by n5)

```ts
// The steps of this tab over several files: a bulk change in three files is undone at once.
// Each file has steps of its own on the server; here is only which of them belong together.
import type { FileId } from './protocol/index.ts';

/** What is needed of `Changes`. */
export interface StepHost {
  /** `false`: refused, and told. */
  undo(file: FileId): Promise<boolean>;
  redo(file: FileId): Promise<boolean>;
  canUndo(file: FileId): boolean;
  canRedo(file: FileId): boolean;
}

export class FileSteps {
  readonly #host: StepHost;
  #done: (readonly FileId[])[] = [];
  #undone: (readonly FileId[])[] = [];

  constructor(host: StepHost) {
    this.#host = host;
  }

  /** A step was made in these files: one for an edit, more for a bulk change. */
  made(files: readonly FileId[]): void {
    this.#done.push(files);
    this.#undone = this.#undone.map((step) => step.filter((id) => !files.includes(id)));
  }

  /** The files whose newest step `undo` takes back: of those in view, the last that this tab made. */
  next(view: readonly FileId[], isRedo = false): readonly FileId[] {
    const can = (id: FileId) => (isRedo ? this.#host.canRedo(id) : this.#host.canUndo(id));
    const steps = isRedo ? this.#undone : this.#done;
    const step = steps.findLast((files) => files.some((id) => view.includes(id) && can(id)));
    // A step of another tab, or of the session before: the first file in view that has one.
    return step?.filter(can) ?? view.filter(can).slice(0, 1);
  }

  async undo(view: readonly FileId[], isRedo = false): Promise<void> {
    const files = this.next(view, isRedo);
    if (files.length === 0) return;
    const [from, to] = isRedo ? [this.#undone, this.#done] : [this.#done, this.#undone];
    const at = from.findLastIndex((step) => files.every((id) => step.includes(id)));
    if (at >= 0) from.splice(at, 1);
    const run = isRedo ? this.#host.redo : this.#host.undo;
    const made = await Promise.all(files.map((id) => run.call(this.#host, id)));
    to.push(files.filter((_, index) => made[index]));
  }
}
```

## Words

v4 writes all texts of both parts into four areas, with these words. They were tried: `cargo texts` runs, and `cargo test -p bigjson-text-tools` passes with the changes below. **The owner has to say yes to them first** (question 1).

**`words.toml`:** new terms, and rules that do not hold in the area of the approved words.

| Term | Meaning |
|---|---|
| search | Plain text that is looked for in the whole record, beside the filter |
| tree | The filter as rows, with levels of "and" and "or" |
| level | Filters that are joined with one word. In `Expand levels`: how deep a record is open |
| in view | Its records are in the list on the screen |
| collapse all, expand levels | The two entries of the menu |

The rule `chain` gets `not_in = ["filter_popup"]`, `container` gets `files_in_view`. **The rule `collapse` goes with l6a**, which says "collapse, expand" everywhere and has the last term of the table. The trial had no l6a, so it gave that rule `not_in = ["view_bar"]`; v4 needs neither.

**`plain.txt`:** against, adds, always, code, comparison, compares, equal, f, finds, join, lay, means, second, smaller, tidy, turn, utc, v, viewed, zone. `terminal.about` leaves `old.txt`, because the dictionary knows `search` now.

**Where the words differ from the design,** by the style guide: one sentence alone has no full stop (`No record matches in orders.json`), and `matches` "fits a regular expression", not a pattern. `Colours` stays the message `layout.colours`, whatever l6a makes of it.

Kinds are in brackets. `one` and `other` stand with `/` between them.

**`view_bar.toml`**

| Id | Words |
|---|---|
| `search` (placeholder) | `Search the records` |
| `search_name` (reader) | `Search the records` |
| `clear_search` (action) | `Clear the search` |
| `filter_button` (action) | `Filter` |
| `filter_hint` (hint) | `Filter ({key:data})` |
| `schema_button` (action) | `Schema` |
| `schema_hint` (hint) | `Check the records against a schema` |
| `more` (reader) | `More` |
| `matched` (status) | `{count:number} match · {share:percent}` |
| `fits` (status) | `{count:number} fits · {share:percent}` / `{count:number} fit · {share:percent}` |
| `does_not_fit` (status) | `{count:number} does not fit · {share:percent}` / `{count:number} do not fit · {share:percent}` |
| `so_far` (status) | `{count:number} so far` |
| `filter_line` (label) | `Filter` |
| `edit_filter` (hint) | `Edit the filter` |
| `remove_filter` (action) | `Remove the filter` |
| `not_applied` (status) | `Changes not applied` |
| `schema_line` (label) | `Schema` |
| `which_records` (reader) | `Which records` |
| `show_misfits` (action) | `Does not fit` |
| `show_fits` (action) | `Fits` |
| `every_kind` (hint) | `Show every kind` |
| `edit_schema` (action) | `Edit schema` |
| `end_check` (action) | `End the schema check` |
| `export_dialog` (action) | `Export…` |
| `export_records` (action) | `Export {count:record}…` |
| `bulk_edit` (action) | `Bulk edit` |
| `bulk_edit_records` (action) | `Bulk edit {count:record}` |
| `bulk_edit_in_files` (action) | `Bulk edit {count:record} in {files:number} files` |
| `narrow_first` (part) | `search or filter first` |
| `not_in_check` (part) | `not in a schema check` |
| `expand_levels` (label) | `Expand levels` |
| `collapse_all` (action) | `Collapse all` |
| `wrap_lines` (action) | `Wrap long lines` |
| `zoom_into` (action) | `Zoom into a list` |
| `no_match_in` (empty) | `No record matches in {file:data}` |
| `no_match_in_files` (empty) | `No record matches in these {files:number} files` |
| `look_in_all` (action) | `Look in all files, {count:number} match` |
| `show_all` (action) | `Show all records` |
| `found_at` (reader) | `Found at {path:data}: {value:data}` |
| `stages_joined` (status) | `The stages of this file are one filter now. The others are in Recent.` |
| `stages_not_joined` (status) | `The stages of this file are too long for one filter. They are in Recent.` |
| `recent_stages` (title) | `Stages of before` |

**`files_in_view.toml`**

| Id | Words |
|---|---|
| `all_files` (action) | `All files` |
| `file_heading` (title) | `File` |
| `all_in_view` (reader) | `All files in view` |
| `in_view_name` (reader) | `{file:data} in view` |
| `view_only` (hint) | `View only this file` |
| `is_in_view` (hint) | `In view` |
| `back_to_files` (hint) | `Back to the {count:number} file before` / `Back to the {count:number} files before` |
| `back` (hint) | `Back to the files before` |
| `add_to_view` (hint) | `Add to the view` |
| `remove_from_view` (hint) | `Remove from the view` |
| `view_all` (hint) | `View all files` |
| `one_stays` (status) | `One file always stays in view` |
| `one_object` (reason) | `one object, so it is viewed on its own` |
| `matched` (part) | `{count:number} match` |
| `matches_with_size` (part) | `{count:number} match · {size:bytes}` |
| `fits_with_size` (part) | `{count:number} fits · {size:bytes}` / `{count:number} fit · {size:bytes}` by `count` |
| `misfits_with_size` (part) | `{count:number} does not fit · {size:bytes}` / `{count:number} do not fit · {size:bytes}` by `count` |
| `not_counted` (part) | `cannot be counted` |
| `files_title` (title) | `{files:number} files` |
| `all_title` (title) | `All {files:number} files` |
| `fields_of` (title) | `Fields of {files:number} files` |
| `record_of` (status) | `{file:data} · record {number:number}` |
| `schema_of` (label) | `File` |
| `changes_in_files` (status) | `{count:change} in {files:number} files` |

**`filter_popup.toml`**

| Id | Words |
|---|---|
| `code` (action) | `Code` |
| `tree` (action) | `Tree` |
| `view` (reader) | `How the filter is shown` |
| `tidy_up` (action) | `Tidy up` |
| `tidy_hint` (hint) | `Lay the text out again` |
| `as_code` (reader) | `Filter as code` |
| `suggested` (action) | `Suggested` |
| `recent` (action) | `Recent` |
| `syntax` (action) | `Syntax` |
| `applied` (status) | `Applied` |
| `no_filter` (status) | `No filter` |
| `not_applied_yet` (status) | `Not applied yet` |
| `reading` (status) | `Reading the filter…` |
| `clear` (action) | `Clear` |
| `apply` (action) | `Apply` |
| `all_must_pass` (part) | `all must pass` |
| `one_is_enough` (part) | `one is enough` |
| `none_may_pass` (part) | `not all pass` |
| `no_one_may_pass` (part) | `none passes` |
| `join` (reader) | `How these filters join` |
| `turn_level` (hint) | `Turn the result of this level around` |
| `add_filter` (action) | `+ Filter` |
| `add_level` (action) | `+ and/or level` |
| `into_level` (hint) | `Put into a new level` |
| `remove_level` (action) | `Remove this level` |
| `remove_row` (reader) | `Remove the filter on {field:data}` |
| `remove_empty` (reader) | `Remove this empty filter` |
| `field` (placeholder) | `Field` |
| `comparison` (reader) | `Comparison` |
| `value` (placeholder) | `Value` |
| `values` (placeholder) | `Values, with commas` |
| `field_to_compare` (reader) | `Field to compare with` |
| `is_value` (part) | `value` |
| `is_field` (part) | `field` |
| `is_value_short` (part) | `v` |
| `is_field_short` (part) | `f` |
| `to_field` (hint) | `Compares with a value. Click for another field.` |
| `to_value` (hint) | `Compares with another field. Click for a value.` |
| `stays_text` (hint) | `This filter has no single field and value, so it stays text` |
| `has_error` (empty) | `The tree can show the filter once its text has no error` |
| `go_to_code` (action) | `Go to the code` |
| `too_long` (empty) | `This filter is too long for the tree` |
| `choose_field` (error) | `Choose a field for this value` |
| `choose_value` (error) | `Choose a value for {field:data}` |
| `choose_other` (error) | `Choose a field to compare with {field:data}` |
| `no_field_name` (error) | `This is not a field name` |
| `mend_first` (hint) | `The filter has an error` |
| `click_to_add` (hint) | `Click to add it to your filter` |
| `add_to_filter` (action) | `Add to the filter` |

**`filter_syntax.toml`**

| Id | Words |
|---|---|
| `search` (placeholder) | `Search, e.g. date, list, missing` |
| `search_name` (reader) | `Search the syntax` |
| `go_to` (reader) | `Go to` |
| `nothing` (empty) | `Nothing found for “{typed:data}”` |
| `found` (reader) | `{count:number} found` |
| `this_matches` (label) | `Matches` |
| `this_does_not` (label) | `Does not match` |
| `group_compare` (title) | `Compare` |
| `group_text` (title) | `Text` |
| `group_dates` (title) | `Dates` |
| `group_missing_and_types` (title) | `Missing and types` |
| `group_lists` (title) | `Lists` |
| `group_combine` (title) | `Combine` |
| `group_calculate` (title) | `Calculate` |
| `group_the_record` (title) | `The record` |
| `word_equal` (help) | `equals` |
| `word_equal_note` (help) | `Upper and lower case count.` |
| `word_not_equal` (help) | `is not equal, or missing` |
| `word_greater` (help) | `is larger` |
| `word_greater_note` (help) | `Compares two numbers, two texts, or dates.` |
| `word_greater_or_equal` (help) | `is larger or equal` |
| `word_less` (help) | `is smaller` |
| `word_less_or_equal` (help) | `is smaller or equal` |
| `word_one_of` (help) | `is one of these` |
| `word_none_of` (help) | `is none of these, or missing` |
| `word_contains` (help) | `has this text in it` |
| `word_contains_note` (help) | `Upper and lower case count.` |
| `word_icontains` (help) | `the same, in any case` |
| `word_startswith` (help) | `begins with` |
| `word_endswith` (help) | `ends with` |
| `word_matches` (help) | `fits a regular expression` |
| `word_matches_note` (help) | `A regular expression. The i at the end means any case.` |
| `word_anywhere` (help) | `is anywhere in the record` |
| `word_lower` (help) | `the text in lower case` |
| `word_upper` (help) | `the text in upper case` |
| `word_a_day` (help) | `a day, without quotes` |
| `word_a_day_note` (help) | `This finds everything on that day.` |
| `word_a_time` (help) | `a time on a day` |
| `word_a_time_note` (help) | `Without a zone at the end it is UTC.` |
| `word_missing` (help) | `the field is not there` |
| `word_exists` (help) | `the field is there` |
| `word_is_null` (help) | `the value is null` |
| `word_has_type` (help) | `has this type or format` |
| `word_has_other_type` (help) | `has another one, or is missing` |
| `word_type_of` (help) | `the type as text` |
| `word_contains_item` (help) | `has this value` |
| `word_each_item` (help) | `at least one item` |
| `word_item_at` (help) | `the item at this place` |
| `word_item_at_note` (help) | `[0] is the first, [1] the second, [-1] the last.` |
| `word_any` (help) | `one item passes all of this` |
| `word_all` (help) | `every item passes` |
| `word_all_note` (help) | `An empty list passes, too.` |
| `word_count` (help) | `how many items pass` |
| `word_len` (help) | `how long the list is` |
| `word_len_note` (help) | `For a text it is the number of characters, for an object the number of fields.` |
| `word_both` (help) | `both must pass` |
| `word_either` (help) | `one is enough` |
| `word_either_note` (help) | `and goes before or.` |
| `word_opposite` (help) | `the opposite` |
| `word_grouped` (help) | `this goes first` |
| `word_calculate` (help) | `calculate with numbers` |
| `word_calculate_note` (help) | `Put a space before and after the minus. % gives the rest.` |
| `word_sum` (help) | `adds up all items` |
| `word_number` (help) | `a text as a number` |
| `word_text` (help) | `a value as text` |
| `word_json` (help) | `the JSON inside a text` |
| `word_line` (help) | `its number in the file` |
| `word_line_note` (help) | `Shows every record after number 1,000.` |
| `word_bytes` (help) | `its size in bytes` |
| `word_bytes_note` (help) | `Shows the records that take more than 900 bytes in the file.` |
| `word_valid` (help) | `whether it is valid JSON` |
| `word_raw` (help) | `its text as it is in the file` |
| `word_record` (help) | `the whole record, inside any() and so on` |

The usages, records and other words of the help are no texts: they are syntax and data. They stand in `filterhelp.ts` as in `SYNTAX` of `design/parts/SimpleView.html`. The names of the operators in the list `Comparison` are those that `analyze` gives as details.

---

## Package v1: Tree and search in the core

**Goal:** the core gives the tree of a filter, knows a search as a link, and offers fields behind a comparison.

**Read first:** Popup 5, 12 and 13; the Conditions reference, sections 9, 13 and 14.6; "Seams", the core; `cond/chain/text.rs` for how it cuts a text.

**Files:** those of the map. Must not touch: `parser.rs`, `lexer.rs`, `query/`.

**Interfaces.** Produces: `cond::{form, Form, Part, Operand, OperandKind, FORM_NODES_MAX}`, `Link::is_search`, for v2.

*Task 1: the tree* (`tests/form.rs`; the cases in the reference).

| Test | Input | Result |
|---|---|---|
| `every_case_has_its_tree` | each case of the reference gets `"tree"`: the shape as a short text, or `null` | equal. v3 runs the same |
| `what_the_tree_writes_is_the_same_filter` (proptest, 10,000) | random filters over all of the language, `&&`, `!` and doubled parentheses among them | the same tree again, and the same truth on records with missing fields, lists, broken and too large ones |
| `each_row_and_each_code` | `(a + 1) * 2 > 3`, `1 == a`, `a[-1] == -2`, `count(tags, . == "a") >= 2`, `len(tags) == 0`, `json(b).c == 1`, `$line > 2`, `b not in [null]`, `a in []` | code, code, row, code, row, code, row, row, row without values |
| `the_not_of_a_test` | `not (tags[*] == "a")`, `not not a`, `!(a)` | `not` on the row, none, `not` on code whose place is `a` alone |
| `places_count_in_utf16` | a name and a text with characters above U+FFFF before a row | the places of `analyze`'s tokens |
| `five_hundred_nodes` | 499 rows in one level; 500 | a tree; none |
| `a_text_with_an_error_has_none` | each case that does not compile | `None` |
| `deep_parentheses` | 190 pairs; `a or` 10,000 times | a tree; none, and no stack is used up |

*Task 2: the search* (`tests/search.rs`).

| Test | Input | Result |
|---|---|---|
| `the_search_reads_as_the_user_does` | `TIMED`; `a.c` on `abc`; `é` and `É` on `\u00e9`; a line break on `\n`; `\n` typed as two characters; `12` in 1234; a name; a broken record | found; not; found six times |
| `a_search_and_a_filter_are_one_and` (proptest) | random texts without escapes | the records of `/…/i and (…)` |
| `a_record_that_is_too_large` | above 64 MiB | unknown: counted as too large |
| `the_marks_of_both` | a search and `msg contains "x"` | two marks, the search first, without case |
| `an_index_does_not_answer_a_search` | a search beside a filter that an index answers | the records of a pass without an index |
| `a_long_search_is_refused` | 256 KiB and one byte more | the error of a regular expression that is too large |

*Task 3: fields behind a comparison* (`complete.rs`, its tests, section 13 of the reference): `latency_ms > `, `status == `, `level contains `, `status in [`, `a is `; with a word typed; in a condition of a query. After the values, the same type first, at most 50; none in a list, after `matches` and after `is`.

- [ ] Commits `feat: give the tree of a filter`, `feat: search the text of a record`, `feat: offer fields behind a comparison`

**Decisions left to the package:** whether `form` and `analyze` share the tokens. In the trial they are made twice, 0.5 ms for 10,000 characters.

**Pitfalls**

- `is_group` looks at the bracket that closes the first one: `(a) == b` is no group.
- The place of code is without its `not` and its parentheses, or `not not` is written. The trial had that fault.
- `needs.rs` says nothing of a search: it may not say "missing", because it ignores the case.
- The completion of queries uses `complete_within`: fields of the same type are looked up from its own names.

**Done when** all checks pass, and `cargo bench` on filters is as before within 3 %.

**Model:** Opus. **Needs:** p4-s2, 5-p1. **Branch:** `claude/v1-core`.

## Package v2: Protocol and server

**Goal:** every message of this plan is there. `analyze` gives the tree, a view takes a search, a session keeps the new fields.

**Read first:** "Seams", protocol and server; decisions 9, 15, 16, 24, 42; `saved_sessions/content.rs`, `Unknown`.

**Interfaces.** Produces: all of `web/src/protocol/index.ts` for both parts. `tally.open`, `profile.get` with `more` and `export` with `more` are refused as "not yet"; `tally.close` answers.

| Test | Input | Result |
|---|---|---|
| `analyze_gives_the_tree` | `tree: true`; without; an error; blank; 501 nodes | the tree; nothing of it, four times |
| `a_list_does_not_replace_the_check` | `analyze` with and without `tree` at the same time, both held at a gate | both are answered; a second one of either kind ends its first |
| `a_search_narrows_a_view` | search; search and filter; with blanks around it; blanks alone | windows, counts and marks; the blanks count; no search |
| `two_searches_have_two_names` | `a` and `A`; `a` and ` a`; a search `a` and a filter `a` | no result of one is given for the other |
| `a_chain_as_text_has_no_search` | `stages.text` with a search | `bad_request` |
| `the_drawer_knows_a_search` | a bulk change on a search | `where` with the link |
| `a_session_keeps_the_new_fields` | write, read, write; copies; files that have gone; a session folder that has moved | `chosen`, `wanted` and `search` as before; a name of a file that is gone is left out |
| `an_older_bigjson_keeps_them` | the state read with the fields as unknown | written back as they were |
| `trees_are_kept_without_being_named` | `session.save` with a place that has no `stages` | the tree of the state stays, for each place |
| `a_file_says_what_it_holds` | JSONL, `[…]`, `{…}`, a lone number | `list`, `list`, `object`, and what the view of it says |
| `the_view_of_the_filter_is_a_setting` | `filterView`; a settings file with `stripFolded` | kept; read without a warning |

- [ ] Commits `feat: add the messages of the simple view`, `feat: answer analyze with a tree`, `feat: keep search and files in view in a session`

**Pitfalls**

- `ViewEntry` and `PlaceEntry` write, `view_of` reads. Forgetting one side loses the field, and nothing complains.
- A search goes into the state and into messages, never into the log.
- `trees_are_kept…`: today a page that names a place without stages takes its tree away. That rule changes here, and `stages-session.test.ts` of the page has a test of the old one until v10.

**Done when** all checks pass, `contract` and `e2e` included: the page of today works on it.

**Model:** Opus. **Needs:** v1, p4-c1. **Branch:** `claude/v2-server`.

## Package v3: The demo server

**Goal:** the demo answers every message of v2 as the program does, tallies included.

**Read first:** "Seams", demo; `demo/{query,stages,passes,profile}.ts`; decisions 13 to 15, 34 to 36.

| Test | Input | Result |
|---|---|---|
| `the demo gives the trees of the program` | the cases with their trees, 10,000 random filters written by a script of `web/contract/` | equal |
| `the demo searches as the program` | the table of v1; in `contract`, 200 random searches on the generated files | the same records and marks |
| `a tally counts each file once` | 5 files, one an object, one empty, with `filtering` steps | `failed` for the object; the sums; `done` last |
| `a new tally ends the old one` | two at once; `tally.close`; a closed tab | no event of the old one after the answer to the new one |
| `a tally follows a file` | an edit, a save, growth, a closed file | a new count of that file alone; none of a closed one |
| `a profile of several files` | `more` with 1 and 2 files | the fields of the records together |
| `an export of several views` | `more`, JSONL and JSON | the records one file after the other |
| `fields come behind the values` | the table of v1, task 3 | equal |

- [ ] Commits `feat: give the tree of a filter in the demo server`, `feat: search and tally in the demo server`

**Pitfalls**

- `isPath` in the demo: `-` and `*` count only behind `[`.
- The size of the matches in the demo is the bytes of its made-up file, with the line end.
- The demo offers `query.ts`'s tokens without blanks; the places are those of the program.

**Done when** all checks of `web/` pass, `contract` on the built program included.

**Model:** Opus. **Needs:** v2. **Branch:** `claude/v3-demo`.

## Package v4: Seams in the page, words

**Goal:** the page can hold a search and a draft, and every module of part one has its place. The user sees no change.

**Read first:** "Seams", page; "Words"; decisions 6 to 12, 18, 19; `session.ts` from `draftFilter` to `showInContext`; `files.ts`.

*Task 1: words and text* (`test/filtertext.test.ts`, `test/filterdraft.test.ts`).

| Test | Input | Result |
|---|---|---|
| `the text of a tree gives the tree` | the cases, 10,000 random ones, on the demo | the same tree |
| `the layout moves white space only` | the same texts, laid out twice | the same tokens; the second time nothing changes |
| `the filter of the design` | section 4 of Popup | letter by letter |
| `one line for the second line` | a laid-out text; quotes with line breaks in them | single blanks; the text in quotes as it is |
| `each value both ways` | the five rules of Popup 5, with fields seen as text, number, both and never | from the box to the text and back |
| `an edit keeps every other box` | one of 20 rows is edited, with single quotes, `1.0`, a code row and a `not` around it | all others letter by letter |
| `a field box is no filter` | `a == 1 or b`, `a b`, `len(a`, `)`, `a) or (b` | that row is wrong, no other; the text of the others stays |
| `a box of code stays whole` | `a or b` typed into it | in parentheses in the text; the rows around it as before |
| `steps of the draft` | typing in two boxes, `add`, undo, redo, a new step after undo | one step for each box; the 201st goes |
| `adding to an or` | a top with `or`; with `not`; empty; an unfinished row | a level of its own, twice; the filter alone; the row stays |
| `an old answer is dropped` | two texts, answered in the other order | the state is that of the last one |

*Task 2: the session* (`test/session.test.ts`, `test/filter-session.test.ts`, `test/savestate.test.ts`, on the demo with `delay`).

| Test | Input | Result |
|---|---|---|
| `the search waits for a pause` | keys at 100 ms; `isNow` | one `view.open`, 300 ms after the last; at once |
| `a new key stops the search before it` | a slow pass, another key | `cancel` or `view.close` for the old one; its rows never come |
| `search and filter do not end each other` | each of them set, changed and removed, in every order | the spec with both |
| `a refused filter keeps the search` | `level ==` | the reason; the rows of before |
| `show in context ends both` | search and filter, a line | all records, the line at its place |
| `a search survives` | a lost connection, a reload, another file and back, a session | the same view |
| `a list under a box and the draft` | both at once | both have an answer |

*Task 3: stubs, style sheets, stub elements of the popup in `layers.ts`.* A popover gets `isKept`: a press on the list of a box does not close the popup.

- [ ] Commits `feat: add the words of the simple view`, `feat: write a filter from its tree`, `feat: hold a search beside the filter`

**Pitfalls**

- `#open` in `session.ts` takes one text today. It takes a `Wanted` from here on, and `opening`, `waiting`, `#noteScreen` and `savestate.ts` with it.
- `place.filter` is `null` when all records are shown. With a search alone it is there, with an empty text. Code that reads `filter.text === ''` as "a stage" is wrong then: `dataview.ts`, `rowactions.ts` and `bulk.ts`. Until v8 no search can be typed; v8 and v10 have these files. List what you find.
- `useCondition` adds to the applied filter, not to the draft of the popup. When the draft differs from the applied filter, it stays, and `Changes not applied` shows.

**Done when** all checks pass and `npm run design` shows no change.

**Model:** Opus. **Needs:** v3, l6a, 5-o, 5-p2, question 1. **Branch:** `claude/v4-page-seams`.

## Package v5: The popup with Code

**Goal:** the popup opens, holds the draft, applies it, and shows it as code.

**Read first:** Popup 1 to 4, 7 and 9 to 11; the preview; `queryfield.ts`, from which `codefield.ts` takes its painting, errors and list.

| Test | Result |
|---|---|
| `the popup opens in the view used last` | Tree the first time; kept over a reload |
| `the state of the draft` | each of `Applied`, `No filter`, `Not applied yet`, the error with line and column, `Choose a value for status`; announced when it changes, not on each key |
| `apply closes the popup` | the focus on `Filter`; one entry in the history; one `view.open` |
| `a refusal of the server stays` | the popup open, the reason in the foot, the rows of before |
| `closing keeps the draft` | `×`, `Esc`, a press outside, another popover, another file and back; also with an unfinished row |
| `clear applies nothing` | the draft empty, the records as before |
| `a text is laid out when Code opens` | with an error and above 20,000 characters: as it was typed |
| `enter keeps the indentation` | in a group, at the start, over a selection; the browser's undo does not reach another field |
| `undo stays in the popup` | `Ctrl Z` with pending changes in the file: the draft goes back, the file stays as it is |
| `code and tree show one draft` | from one to the other and back, with an error |
| `nothing moves behind it` | the first row before, during and after |

- [ ] Commits `feat: open the filter in a popup`, `feat: edit the filter as code`

**Pitfalls**

- The popup is no modal dialog, but it has the role `dialog`. `help.ts` asks for `dialog[open]`: the keys of the page must rest while the focus is in the popup.
- The undo of a `textarea` knows only what was typed. `Ctrl Z` is taken for the draft in both views, and the browser's own is not used.
- The list of completions lies in the popup, or a press on it closes the popup.

**Done when** all checks of `web/` pass; the popup opens from a line of the console. The report has pictures at 1280, 700 and 390px.

**Model:** Opus. **Needs:** v4. **Branch:** `claude/v5-popup`.

## Package v6: Tree

**Goal:** the filter is built and edited as rows and levels, by pointer and by keyboard alone.

**Read first:** Popup 5, 9 to 11; the preview, `drawTree` and `combo`; decisions 3, 6 to 9; `FilterDraft`.

| Test | Result |
|---|---|
| `the filter of section 4 by keyboard` | built with `Tab`, `↓`, `Enter` and typing; its text is that of the design |
| `each kind of row is drawn` | field, comparison and value; `exists` without a value; `in` with several; a field at the right; code with its tooltip; `not ==` |
| `a choice from a list` | the field written right, `."user agent"`; a value; a field at the right sets the switch; `in` adds one; `Tab` goes on to the next box |
| `comparisons fit the field` | by the answer of `analyze` for `field `; always `exists` and `missing`; with an unknown field all |
| `another comparison keeps the value` | `==` to `>`, to `contains`, to `exists` and back, to `in`; to `is` it is empty |
| `levels` | `+ Filter`, `+ and/or level` with two empty rows and the other word, the switch, `not`, a row into a level; an empty level goes, the top stays |
| `the seventh level is code` | six are drawn |
| `the text has an error` | the sentence and `Go to the code` |
| `too long for the tree` | 501 nodes |
| `a wrong row is marked` | its box, `aria-invalid`, the message; the others not |
| `a click on a field` | a new row with it, the focus in its value |
| `the focus is never lost` | removing a row, a level or the last row, and turning a level: it is on the nearest box |
| `three hundred rows` | drawn in less than 100 ms, and a key in a box draws no other row |
| `names are text` | markup, U+202E and a line break in a field and a value |

- [ ] Commits `feat: show the filter as a tree`, `feat: edit the tree by keyboard`

**Pitfalls**

- A redraw while somebody types takes the caret away. Draw a row anew only when its own node has changed.
- The answer for a list can come after the box has gone on: compare box and text.
- The width of a row at 640px and less: Popup 10. Two lines only for a finger.

**Done when** all checks of `web/` pass, and the report has the pictures of the preview beside those of the package.

**Model:** Opus. **Needs:** v4. **Branch:** `claude/v6-tree`.

## Package v7: Suggested, Recent, Syntax

**Goal:** the three lists at the right of the popup.

**Read first:** Popup 6 and 10; `suggestbar.ts` (`shareWriter`, the groups), `filterbar.ts` (`mountHistory`); `SYNTAX`, `usage` and `showCard` in the preview.

| Test | Result |
|---|---|
| `suggested adds with and` | to an empty draft, to an `or`; Shift the same; nothing is applied |
| `recent replaces` | Shift adds; the stars, `Clear history`; the applied filter is first |
| `an error stops adding` | Suggested and Syntax off, with the sentence; Recent works |
| `every line of the help is right` | 45 lines; each usage is a filter, each record matches or does not, in the demo; v12 does it in the program |
| `the search of the help` | each word in text, explanation, usage, group or other words; `regex` finds `matches`; nothing found; the number is said |
| `the groups` | a button scrolls; the group at the top is marked; one without a result is off |
| `the card` | with pointer, focus and tap; it stays while the pointer is on it; `Esc` hides it first; never outside the window at 1280, 700 and 390px |
| `the lists have one height` | the popup keeps its size when the list changes |
| `a thousand suggestions` | drawn, the rest said |

- [ ] Commits `feat: list suggested and recent filters in the popup`, `feat: explain the filter language in the popup`

**Pitfall:** the records in the help are data, not texts: they go through `data()`.

**Done when** all checks of `web/` pass.

**Model:** Sonnet. **Needs:** v4. **Branch:** `claude/v7-lists`.

## Package v8: The bar and its menu

**Goal:** one bar and a second line. The filter bar, the strip and the view bar are gone.

**Read first:** Simple 1 to 6, 8 to 11; UI reference, section 3, whole; the preview; every file that imports `filterbar.ts`.

*Task 1: the bar* (`test/searchbar.test.ts`).

| Test | Result |
|---|---|
| `the first record stands 45px below the top bar` | with nothing on. In e2e |
| `the count in the field` | empty; `1 match · 0.1%`; `1,204 so far`; after `Cancel` |
| `search keys` | `/` selects; `Enter` at once and to the records; `Esc` empties, then to the records |
| `the second line` | filter in colours on one line, `×`, `Changes not applied`; a click opens the popup |
| `the buttons say what is on` | the accent, `aria-expanded`, `aria-pressed` |
| `an object container` | search, `Filter` and `Schema` off; the menu of its lists; the breadcrumb only in a list of a record |
| `a field in the sidebar` | the popup with a row for it; in an object it goes to the member |
| `every old control has a new place` | a table: old id, new way, tried each |

`Schema` is there and off, with `Check the records against a schema`, until p4-s3.

*Task 2: the menu* (`test/viewmenu.test.ts`).

| Test | Result |
|---|---|
| `the entries` | the words with and without a filter; `Export…` off without a record; `Bulk edit` off with its reason |
| `what stays open` | the levels, `Collapse all`, `Colours`, `Wrap long lines`; the focus stays on the entry |
| `what closes it` | the export, the four bulk edits, `Esc` with the focus on `More` |
| `the levels` | the pressed one; `Collapse all` off when nothing is open |

*Task 3: the old tests.* The e2e specs reach the filter through `web/e2e/page.ts`: give it `applyFilter(text)` by `F`, Code, the text and `Ctrl Enter`, and `search(text)`. `web/design/steps.ts` in the same way. The screens `Simple*` and `Filter*` become steps of the running page. In `design/system/components/` the parts `FilterBar`, `SuggestionStrip` and `ViewBar` go, `SearchBar`, `FilterPopup` and `ViewMenu` get their rules.

- [ ] Commits `feat: search the records in one bar`, `feat: put the actions of the view into a menu`, `refactor: remove the old bars`, `docs: draw the simple view from the page`

**Pitfalls**

- `applyFilter`, `insertPath` and `showNotices` have users in other files. The reason of a refusal by `Filter by this` has no line to stand in any more: it is a toast.
- The progress line `count-progress` and `stale` hang on the old bar.
- `bulk-edit` is the id of the *export* button of today.
- At 520px and less the two buttons are icons with their names.

**Done when** all checks pass, `npm run design` included, and the table of the old controls is in the report.

**Model:** Opus. **Needs:** v5, v6, v7. **Branch:** `claude/v8-bar`.

## Package v9: What was found, in the row

**Goal:** what the search finds is marked, and a cut row shows its first place at the right.

**Read first:** Simple 3; the preview, `where`; `marks.ts`, `render.ts`, `jsontext.ts`; decision 13.

| Test | Result |
|---|---|
| `the first place` | in a value, a name, a number, deep in lists: path and value; a name alone: only the path |
| `only when it is cut away` | a match that shows in the row: nothing at the right; an open record: nothing |
| `45 percent at most` | a long path and a value of 1 MB: cut around the match, so that the mark shows |
| `an escape is marked` | `é` on `\u00e9`; a line break: the escape in the text is marked |
| `a broken record` | the text around the match, without a path |
| `the place is behind what was sent` | the text of the row was cut by the server: `record.get` is not asked; the row says nothing at the right |
| `marks of search and filter` | both, one over the other |
| `rows draw as fast as before` | the frame time of the scroller, in the report |
| `it is not copied` | select and copy; the menu `Copy` |
| `a reader hears it` | `Found at msg: upstream timed out` |

- [ ] Commits `feat: mark what the search has found`, `feat: show the first match of a cut row`

**Pitfalls**

- The text of a row is at most 4 KiB. For a match behind it the page knows nothing. Do not read each record whole: the note stays out, as decided.
- The case folding of JavaScript with `iu` is that of the regex crate for all letters but a few; where they differ, the row is listed without a mark.

**Done when** all checks of `web/` pass. Until v8 is there the search is set from a test.

**Model:** Opus. **Needs:** v4. **Branch:** `claude/v9-found`.

## Package v10: The stages go

**Goal:** no stage is made any more, and none that a session has is lost.

**Read first:** Simple 4; Popup 8; decisions 22 to 28; `stages.ts`, `savestate.ts`, `session.ts` whole.

| Test | Input | Result |
|---|---|---|
| `a way becomes one filter` | a session with a tree, a rest, a name, a filter in the bar, an outline | one `stages.text`; the same records as before; the note, once |
| `every stage is in recent` | 500 stages in a tree | each with its name or text; a click puts its way into the draft; nothing is applied |
| `a way that is too long` | the refusal | no filter; the note; the stage in `Recent`; its reason on a click |
| `the trees stay in the session` | open, filter, save, open with the state read as text | `stages` letter by letter |
| `an export starts from the filter` | a stage and a query on it | the same outputs as before the change |
| `nothing names a stage` | the page searched for the word | only `Stages of before` and the note |
| `the share is that of the file` | 60 of 1,000, after a filter that was a stage | 6 % |
| `the keys are gone` | `N`, `T`, `Ctrl Enter` outside of the popup | left to the browser |

- [ ] Commits `feat: read the stages of a session as one filter`, `refactor: take the stages out of the page`

**Pitfalls**

- `StageHost.open` is the only way in which a deleted stage closed its view. With it goes `left`, `stageCounts`, `outline`, `untold`. Read each use before it goes.
- `chainOf` has the search from v4. It moves to `wanted.ts` as `specOf`.
- A saved `anchor` of a place is that of the shown stage: it holds for the new filter, because the records are the same.
- Without a session the stages of a running program are lost when the program is replaced, as always.

**Done when** all checks pass, and an e2e test opens a state that was written by the release `0.2.0`.

**Model:** Opus. **Needs:** v8, v9. **Branch:** `claude/v10-stages`.

## Package v11: The program lets go of them

**Goal:** `stages.change` and `stages.updated` are gone; `stages.get`, `stages.text` and the trees in the state stay.

| Test | Result |
|---|---|
| `a tree can be read and not changed` | `stages.get` as before; `stages.change` is an unknown request |
| `trees go with their file` | removed from the session: gone. Missing, moved, reloaded, saved: there |
| `old_states_are_kept` | the states of `stages.rs` in the tests: read and written back |

- [ ] Commit `refactor: stop changing stages in the program`

**Pitfall:** the limits for trees stay where a state is read: it can come from anybody.

**Model:** Sonnet. **Needs:** v10. **Branch:** `claude/v11-less`.

## Package v12: Joining one

**Goal:** part one is proved on the real program. It can be released.

| Test (`web/e2e/`) | Proves |
|---|---|
| `search, filter and both equal the command line` (`simple-view`): 12 combinations on 100,000 records, with `bigjson export` | Simple 11.1 |
| `the first record stands 45px below the top bar` | Simple 11.2 |
| `every old control has a new place`, by mouse and by keyboard | Simple 11.3 |
| `builds the filter of the design by keyboard` (`popup`): then Code reads as printed, `Ctrl Enter`, the count of the command line | Popup 13.4 |
| `the help is right in the program`: 45 usages, 93 records | Popup 13.5 |
| `the records do not move` | Popup 13.7 |
| `contrast, names and focus`: both looks, 1280, 700 and 390px, popup, menu, second line | Simple 11.5, Popup 13.6 |
| `a session of 0.2.0 with stages` | decision 22 to 25 |
| `is safe with names from a file` | `<img onerror>` in names, values and suggestions |
| `follows a file that grows`, while a search counts | Simple 3 |

*Contract:* `every tree of the cases`, `random searches`, `random filters through the tree and back` (10,000; Popup 13.1 and 13.2).

*Documents:* `README.md` (filter, stages, keys). UI reference: a new section 23 that says what it replaces. `design/parts/SimpleView.html` loses what is built.

- [ ] Commits `test: prove the simple view in the real page`, `docs: tell of the simple view`

**Model:** Opus. **Needs:** v11. **Branch:** `claude/v12-joining`.

## Package n1: Counts of many files

**Goal:** `tally.open` counts many files, tells matches and their size, and follows the files.

**Read first:** Simple 7; decisions 34, 35; "Seams", size and tally; `session/filter/follow.rs`, `Pace`; p4-c1's way to open a check.

*Task 1: the size* (tests of the pass).

| Test | Result |
|---|---|
| `the_bytes_of_the_matches` | by hand: `\n`, `\r\n`, no last line end, an array with blanks, a record over several chunks |
| `every_record_is_the_whole_file` | a filter that all match: the sum of a list without a record over a border is its bytes, less what stands behind the last record |
| the property tests of the pass | equal between a chunk that was read, one that an index answered, and one that a change has touched |

*Task 2: the tally* (`tests/tally.rs`).

| Test | Input | Result |
|---|---|---|
| `a_tally_counts_like_views` | 40 files, random filters and searches | for each file the count of a view |
| `the_files_come_in_their_order` | a gate in the pass; 20 files | never more than 8 at work; the first ones first |
| `many_small_files` | 500 files | all counted; at most 10 messages in a second |
| `a_new_tally_ends_the_old_one` | while 8 are at work | its passes stop; no event after the answer |
| `a_tally_follows_its_files` | an edit, undo, a save, a line behind the file, a reload, a closed file | one new count of that file; `done` again |
| `a_file_that_cannot_be_counted` | an object; one that was cut; one that is closed | `failed`; the others go on |
| `a_refused_filter_is_said_once` | `level ==` | the error of the request, with its span; no event |
| `a_schema_for_each_file` | two schemas, and one file without | counts of the views; the third by its inferred schema |
| `the_user_goes_first` | a window of a view waits while a tally counts a large file | the window is answered before the next file begins |
| `it_leaves_with_its_tab` | the tab closes | no pass, no task, no room of a condition is left |
| `memory` | 500 files | the results are inside the limit of the passes |

A tally that is done holds no pass. It listens for the steps and the growth of its files and counts such a file anew. A request names at most 500 files.

- [ ] Commits `feat: know the size of the matches`, `feat: count many files with one request`

**Pitfalls**

- `Chunk` has no end for a record that goes on into the next chunk: `size_at` reads one record.
- The room for conditions is by tab, file and container: a tally and a view of one file have the same `List`. In the trial the tally took the place of the view's filter in the count of rooms. Give a tally a `List` that no view has.
- `watch` tells of each chunk. The pause between two looks begins at 1 ms and doubles up to 50 ms.
- `kept_results_stay_within_their_limit` has a fixed number that grows by 8 bytes for each chunk.

**Done when** all checks pass; 500 files of 1,000 records take less than 1 s; one filter over 323 MB is as fast as before within 3 %.

**Model:** Opus. **Needs:** v11. **Branch:** `claude/n1-tally`.

## Package n2: The choice

**Goal:** the list of files chooses what is in view, and each row says its matches. Search, filter and check belong to the view.

**Read first:** Simple 7 whole; the preview, `files` and `look`; decisions 30, 33, 34, 37, 41, 42; `sidebar.ts`, `savestate.ts`.

**Before n3** the list shows the file that was clicked last of those in view. So this package is merged with n3 in one go: its branch is reviewed alone and waits.

| Test | Input | Result |
|---|---|---|
| `what a click does` | the table of Simple 7, each row, twice | `chosen`; the same as the preview |
| `one file always stays` | the last box | the sentence in the status bar |
| `a file that is one object` | its box; its name; `All files` | off with its reason; alone; all but it |
| `one open file` | | the heading `File`, no box |
| `files come and go` | open, close the one in view, close all, another tab closes one | in view what decision 41 says |
| `the lines of a row` | nothing on; a filter; counting; 0; a check | the words; `…`; quieter |
| `all files has the sums` | with an object, with one that failed | the sum of the lists; it says `…` until all are known |
| `counts are kept` | a filter, another one, the first again | no second tally |
| `the files in view are counted first` | | the order in `tally.open` |
| `search and filter stay` | another file, some files, a popup with an unfinished row | the same words in all of them |
| `a list inside a file` | zoom in, a filter there, `Backspace` | its own; the files are back with theirs |
| `the title` | one, two, all | the name; `2 files`; `All 5 files`; the names in the tooltip |
| `a session` | save, open; one from before; an older bigjson | decision 42 |
| `keys` | Simple 9 | |
| `five hundred files` | with `Find a file` | a click is on the screen in less than 100 ms |

- [ ] Commits `feat: choose the files in view`, `feat: say the matches of each file`

**Pitfalls**

- `draft`, `filterDraft`, `search`, `filter` and `refused` move from the place to a `Scope`. The place reads them from there, so that v5 to v9 stay as they are.
- `files.updated` comes with each close. `listChanged` keeps the choice.
- `loadStages` of v10 works on the file that is shown first. The way of the others goes into `Recent` only.

**Done when** all checks of `web/` pass.

**Model:** Opus. **Needs:** v12, p4-s3. **Branch:** `claude/n2-choice`.

## Package n3: One list

**Goal:** the records of all files in view stand one file after the other, and everything about scrolling works over the borders.

**Read first:** "Seams", one list; decisions 29 to 33; `scroller.ts` (`Source`), `dataview.ts` (`Rows`), `windows.ts` (`seek`, `next`).

| Test | Input | Result |
|---|---|---|
| `every record once and in order` | 1 to 200 files, random matches, down and up, by wheel, keys, page and thumb | the records of the files one after the other |
| `borders` | empty files at the start, in the middle, at the end; two in a row; all empty | passed over; the message with `Look in all files, 44 match` |
| `files open ahead` | 200 files | at most 24 views; no wait at a border on the demo with a delay of 20 ms |
| `the place stays` | files added above and below, taken out, reordered; the file of the first row taken out | the same record at the top; the first record after it |
| `the thumb` | sizes of 1 KB and 1 GB; a file that is being indexed | over the bytes of all; monotone |
| `a file grows` | in the middle, while the user is below it | the rows on the screen stay |
| `a file is reloaded, saved, closed` | each, on the screen and off it | its rows anew; the others are not touched |
| `the row under the mouse` | | `orders.json · record 12`; without a mouse that of the first row |
| `a thin line between files` | wrapped, open records, a row of an error | above the first row of a file |
| `each line knows its file` | fold, copy, zoom, `Filter by this`, `Show in context`, the card | that file's record, also with equal ids in two files |
| `go to record` | with several files | in the file of the first row; the dialog names it |
| `a syntax error ends a document` | a broken JSON file between two others | its error row, then the next file |
| `one file is as before` | all tests of the scroller | unchanged |

- [ ] Commits `feat: show the records of several files as one list`, `feat: name the file of a row`

**Pitfalls**

- `session.place` is asked at about 60 places in 14 modules. Go through all of them with the question "the place of what?". n5 and n6 have those about changes and exports: list them there.
- Record ids are offsets: two files have the same ones. A `Map` by id alone is wrong everywhere in the data view.
- A search of `Windows` for the first record replaces another one that runs: `look` for the edge only when the part is not on the screen.
- `next(known, …)` says `pending` at a border until the server has said that nothing stands before. That is no reason to look again: the trial looped there.
- `Windows.told`, `kept` and the pins of a save stay with each place.

**Done when** all checks pass; the frame time is as before; the walk over 200 files is in the report.

**Model:** Opus. **Needs:** n1, n2, p4-f1, p4-f2. **Branch:** `claude/n3-joined`.

## Package n4: The fields of several files

**Goal:** the sidebar and the suggested filters are about all files in view.

| Test | Result |
|---|---|
| `one_list_is_today's_profile` | equal in every field, for random files; with pending changes |
| `shares_are_of_all_records` | 1,000 records with a field and 9,000 without, in two files: 10 % |
| `each_file_has_its_records` | one file of 1 GB and 200 small ones: at least 20 of each; at most 20,000 and 20 for each file |
| `whole_only_when_all_are` | `whole`, `provisional`, `partly` |
| `long_records` | one of 60 MiB in each file: the room of the passes, as for one file |
| `a_file_that_goes` | closed while it is sampled: the answer without it |
| `profile_ready` | once the index of the last one is there |
| page: `Fields of 2 files` | the heading, the share for each field; a click opens the popup |
| page: `suggested for all in view` | the groups; `Zoom in` never |

- [ ] Commits `feat: sample several files together`, `feat: list the fields of all files in view`

**Pitfalls**

- `sample` reads up to 20,000 records of a small file to its end. With 500 files the trial read all of them, 145 ms. Give it the number of places.
- The order of the fields is that of the first file. A later file adds behind.
- The choice of 20 changes the profile of 500 files with each click: wait 200 ms, and drop an old answer.

**Model:** Opus. **Needs:** n3, p4-c2. **Branch:** `claude/n4-fields`.

## Package n5: Changes in several files

**Goal:** a record is edited where it stands, a bulk change goes over all files in view as one step, and `Save` saves them.

**Read first:** decisions 38, 39; "Seams", steps; `changes.ts` whole; `quitting` in `saveas.ts`.

| Test | Input | Result |
|---|---|---|
| `an edit goes to its file` | equal ids in two files; edit, rename, insert, delete, the JSON editor | the change in that file alone |
| `a bulk change is one step` | 3 files, one without a match | two changes; undo and redo at once |
| `one file refuses` | it is being saved; it has no room; its view has ended | the others are taken back; the sentence names the file |
| `undo in order` | edits in two files, by turns, and another tab between them | each step once; the newest first |
| `the count must be done` | one of the files still counts | `Bulk edit` waits; the menu says so |
| `save saves all in view` | 3 files, the second has changed on disk | the first is saved, the third not; the question is about the second |
| `the bar and the drawer` | | `7 changes in 2 files`; the drawer under each file |
| `a file out of view keeps its changes` | taken out of view, closed | its count in its row; the question before a loss, as today |
| `random steps` (500, against a model of three files) | edits, bulk changes, undo, redo, save, choice | each file as its own model |

- [ ] Commits `feat: change records of several files in one step`, `feat: save all files in view`

**Pitfalls**

- A bulk change needs the view of each file with its count done. Files without a view are opened for it, 200 at a time: the program takes 256 requests of a tab at once.
- `rev` belongs to one file. Nothing of `Changes` may be looked up by a record id alone.
- 500 files with a bulk change each take their share of the 512 MiB for pending changes together.

**Model:** Opus. **Needs:** n6, p4-q. **Branch:** `claude/n5-changes`.

## Package n6: An export of several files

**Goal:** `Export N records…` writes what is listed, from all files in view, into one file.

| Test | Input | Result |
|---|---|---|
| `one_file_after_the_other` | JSONL, JSON, CSV, TSV; 3 views | the records in the order of the list; one array; one header |
| `columns_of_all` | tables of files with different fields | the columns of the first file, then the new ones |
| `a_query_goes_over_all` | `.map`, `.filter`, `.flatMap`, a preview | as over one file with all records |
| `one_view_is_as_before` | all tests of the export | unchanged |
| `a_file_changes_meanwhile` | the second of three | the refusal; no target is left |
| `it_can_be_stopped` | between two files | no target |
| `views_of_a_tab_only` | a view of another tab, the same view twice, 501 views | refused |
| `reading_and_writing_one_file` | the target is one of the sources | refused as today |
| page: the dialog | | `Where`, the search, the filter, the names of the files; the name of the target from the first file |

- [ ] Commits `feat: export the records of several views`, `feat: export all files in view`

**Pitfall:** the name of a column can stand in a later file. The header is written before the first record: collect the columns of all profiles first, as n4 does.

**Model:** Opus. **Needs:** n4, question 2. **Branch:** `claude/n6-export`.

## Package n7: A check over several files

**Goal:** the schema check works over all files in view, each with its schema.

| Test | Result |
|---|---|
| `each file has its schema` | inferred for each; an own one for one of them; the reasons in the rows |
| `the choice of the file in the panel` | the file of the first row at first; it stays when the files change, while its file is in view |
| `kinds of all files` | one list, the numbers added; a kind that only one file has |
| `the counts of the rows` | `39 do not fit · 11 KB`, also for files that are not in view |
| `search, filter and check` | every combination of the three over two files equals the command line |
| `a refused schema of one file` | its rows dimmed, the others as before |
| `forty files` | the schemas are inferred only for files that are shown or counted, one after the other |

- [ ] Commit `feat: check several files against their schemas`

**Pitfall:** a message takes 40 MiB, and a schema up to 1 MiB: an inferred schema is not sent back in a tally. Absent means inferred.

**Model:** Opus. **Needs:** n5, p4-j. **Branch:** `claude/n7-check`.

## Package n8: Joining two

| Test (`web/e2e/files-in-view.spec.ts`) | Proves |
|---|---|
| `one, some and all files equal the command line`: for each choice the records of `bigjson export` for these files, one after the other | Simple 11.4 |
| `the rows add up to all files` | Simple 11.4 |
| `nothing typed is lost`: search, popup with an unfinished row, an open editor, over ten choices | Simple 11.4 |
| `five hundred files`: open, `All files`, a filter, the end of the list, back | the numbers of this plan, within twice their time |
| `two tabs` with other choices; one saves | |
| `killed and started again`: choice, search, filter and place | decision 42 |
| `contrast, names and focus` with files in view | Simple 11.5 |

*Contract:* tallies, profiles and exports of several files, program against demo. *Documents:* as v12.

- [ ] Commits `test: prove the files in view in the real page`, `docs: tell of the files in view`

**Model:** Opus. **Needs:** n7. **Branch:** `claude/n8-joining`.

## Acceptance

| Point | Where it is proved |
|---|---|
| Simple 11.1 | v12; with the check in n7 and n8 |
| Simple 11.2, 11.3 | v8, v12 |
| Simple 11.4 | n8 |
| Simple 11.5 | v12, n8 |
| Popup 13.1, 13.2 | v1, v3, v4, v12 |
| Popup 13.3 | v4 |
| Popup 13.4 to 13.7 | v12 |
| Not in a cloud session: Firefox, WebKit, Windows, macOS, a finger on glass, a screen reader | when the owner turns the workflows on, or tries it |

## Spec coverage

| Section | Package |
|---|---|
| Simple 1, 2, 5, 8, 9, 10 | v8; the check in p4-s3, p4-f1 |
| Simple 3 | v1, v4, v8, v9 |
| Simple 4 | v4, v10; p4-c1, p4-s3 |
| Simple 6 | v8; `not in a schema check` with p4-s3 |
| Simple 7, "What a click does", "What a row says" | n2, n1 |
| Simple 7, "The records of several files" | n3; the fields n4; the panel n7 |
| Simple 7, "What the program needs" | v2, n1, n3, n4; bulk edit n5, export n6; the session v2 and n2 |
| Popup 1 to 4, 7, 9, 10, 11 | v5 |
| Popup 5 | v1, v4, v6 |
| Popup 6 | v7 |
| Popup 8 | v10, v11 |
| Popup 12 | v1, v2, v3 |
| Popup 14 | nothing of it is built |

## Points about the designs

No package changes them. The coordinator settles these with a `docs:` pull request:

1. Popup 5, "What is not one field and one value" and the list of what is code: `count(tags) >= 2` is no filter. `count(tags, . == "a") >= 2` is.
2. Simple 7, "the others after them, in the background and one by one": 8 at a time (decision 34).
3. Simple 7, the two sentences with a full stop, and the words of "Words" above.
4. Simple 3, the last point: the sentence of decision 13, which also finds an escape as it is written.
5. Design spec: section 8b (stages), 12 (the table of requests: `tally.open`, `tally.close`, `more`, `tree`, `search`), 14a (what a session holds) and 15 follow with v12 and n8.

## Not in this plan

| What | Why |
|---|---|
| An export into several files, or a `.zip` | The owner's wish of 2026-12-29, with a design of its own |
| A search with regular expressions or whole words | The filter has them |
| Going from match to match with keys | Not in the designs |
| Sorting or mixing the records of several files | Simple 7: one file after the other |
| The place of a match behind the first 4 KiB of a record | It would read each record whole for each row |
| A field index that answers a search | An index has values, not texts |

## Questions for the owner

| # | Question | Advice |
|---|---|---|
| 1 | The approved words need four new terms, exceptions from two rules and 20 plain words in the dictionary ("Words"). `v` and `f` for the narrow switch are among them. Yes? | **Yes.** They are the words that you approved in the preview. v4 waits for it |
| 2 | An export from several files makes one file for now, one file after the other. Right, until the export into several files has its design? | **Yes.** n6 waits for it, and nothing else |
| 3 | The menu says that `Bulk edit` is `not in a schema check`. The spec and package q of phase 4 offer it there: "change all records of one kind". Which one holds? | **Offer it in a check** when a kind is chosen, as acceptance 4 of phase 4 says. It is the quickest way to mend a file. The menu would then say `choose a kind first`. If not, package q goes |
| 4 | The stages of old sessions stay in the session and in `Recent` for good. Is that enough, or shall the list be cleared with `Clear history`? | **Keep them.** They take little room, and nobody has to decide anything |

Questions 2 to 4 stop nothing before n6 and p4-q.
