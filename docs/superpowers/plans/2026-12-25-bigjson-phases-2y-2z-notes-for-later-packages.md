# Phases 2y and 2z: notes for the briefs of later packages

Collected by the coordinator from the reports and reviews of the first waves, up to 2026-12-25 18:10 UTC. Raw notes: each line is for the brief of the package it names. "e2", "b", "f1b" and so on are packages of 2y unless "2z" stands before them.

## e2 brief (from review of e1)
- `missing` arrives unchecked ("", -1x, nul, OMIT pass e1): refuse with code 2 naming the option.
- `--in ""`, `--filter ""` arrive as Some(""): empty filter = none; empty --in: decide (treat as none).
- Decide in brief: --excel/--no-guard with jsonl/json: ignored (test no mark written); --missing without query: ignored; `--out -`: check plan; else refuse code 2; `--query-file -`: plain file name; output to terminal: just write; --out naming a folder: code 1.
- Names to terminal only through `printable` (main.rs Err arm) if e1 did not do it.
- comment on server::run in src/server.rs still says Options::parse().
## b brief
- warm patterns with unlimited Watch; ask is_spent; Watch::scans counts at most one chunk for a text: L12 wants one step per KiB, count the rest with go_on for texts above 4 MiB.
- regex crate vs cases untested; demo differences: \d \w \b ASCII in demo, . stops at \r, (?i), \z invalid in demo.
## f1b brief
- from f1a report: openExport(settings) gives columns, outputsOf, textOf; tokensOf, read, parse, isAll, columnsOf; table without query throws; QueryRecord cannot say only start of large record known (program: failed); QueryError is queries/lexer.ts; refuse missing that is no JSON before.
- take away demo refusals in handlers/export.ts, handlers/prefs.ts (keep guard for `queries`), tests in demo-filter.test.ts.
- leaves demo/stages.ts, demo/handlers/stages.ts to 2z.
## f2: badges `method`,`query`; badge column 34px (styles/filter.css) may not fit `method`.
## a2: last case is 262,145 bytes: an_unfinished_text_has_colours must skip or sample.
- e2: e1 could not clean file names in clap's message (printable is private in server/program.rs; main.rs is its own crate: needs something pub from lib). Test in tests/export_command.rs names_do_not_reach_the_terminal_as_they_are with a second file name holding an escape.
## b brief (from review of c)
- hold one `idle` allowance per record for all write/json_text calls (c's *_within variants); look at cancel between outputs.
- never put an infinite number into Value::Number (to_json gives garbage): hand on record numbers as Value::Json, infinite results are Missing.
- `most` = what is left of 64 MiB for the record; lead and line end do not count, commas/tabs do.
- every `{…}` of the text is a Value::Object with members in text order, absent ones included.
- remove expect(dead_code) on `form` in query/outputs.rs.
- hold 1,000 levels while a value is made (c does not check depth).
- "the same columns" = the same paths, not names (`[{"a.b":1},{a:{b:2}}]` has no columns).
- a template stops at its first part that is not there.
- Number::to_json (cond/number.rs:223) allocates several Strings per number: slow for calculated fractions (680-1000 ms per million rows of three); cond is not b's file → note for j or a repair.
- HANDOFF: a_later_field_joins_the_build (crates/bigjson/tests/indexes.rs) fails now and then in optimized builds (5 of 12 on untouched de22ae3, opt-level 1); two_pipes_in_one_session (tests/start.rs) failed once under load. web tests time out under load (scroller, marks, session).
- reference 16.1: add three 'too large' forms of the demo (patterns the browser cannot hold: 40,000 é, 30,000 a*, 120,000 a; ~~ nested from 8 levels; more than about 500 classes in one class). Do in my own docs PR.
- flaky: files::indexes::tests::a_reader_can_be_taken_back (crates/bigjson/src/files/indexes.rs:2345): after close, fields still open for a moment; 1 of 9 runs failed on 2z s1 merged with main (s1 does not touch the file). Repair with two_pipes_in_one_session (start.rs:700: wait_until on copies(&folder)).
- reference (my docs PR after a1 merges): cases for `$.map typeof` (Use is… 6–12; typeof keeps its message behind a step too), `$.map(r => r.= 1)` (Expected a name after "." 12–13), `$.map(r => is.a)` (Unknown function "is.a". 11–15, no hint); section 14 + limits: at most 10,000 columns, message 'A table can have at most 10,000 columns', code query, span of the step that decides.
- second column limit: 4 MiB (UTF-8 bytes) for the joined names of all columns, message 'The names of these columns are too long', code query, same span; reference section 14 + cases; DEMO needs it too (f1b brief: add to web/src/demo/queries/table.ts, count UTF-8 bytes).
- a2 brief: shape / shape_of_items give the first 10,000 columns when there are more: take the error from columns.
## from review of d1
- b: `make` runs with `alone` held for large records: never wait in it for anything that needs the writer (the heavy-record lock inside make is fine). Outputs that fail after many bytes: d1 shrinks now; check memory with failing records.
- d3: cancel the export when the index fails or the file closes and report the index's error; when the 2 s are up and nothing was found, first_outputs gives is_all and the frame's `empty` ([]\n for JSON): do not show as the result; for end: all at exactly 1,000 records look in own Matching whether another follows; a stalled download holds back up to `threads` chunks and the page's index cannot finish meanwhile.
- e2: on Ctrl+C with a blocked output pipe export_made does not return until the write does: the process must exit by itself; index error as in d3.
- reviewers: each checkout its OWN target folder (cargo gives all checkouts of the workspace the same artifact hash; a binary from a scratch copy ran for another worktree).
## from review of a1
- OPEN, existing product: `cond/pattern.rs` Pattern::new: a long pattern in a FILTER needs up to 1.7 GB before the crate refuses it (\W1 × 87,000: 0.95 s, 1.68 GB; size_limit does not bound the syntax step). Queries cap a pattern at 8 KiB in the lexer (decided); conditions have no cap. Needs a repair in cond + Conditions reference; owner should know.
- reference: pattern at most 8 KiB as written → too large (16.1 says "above the limit of the crate": add); 14.3: say whether r[`a`] and r[-1] need the whole record (Rust: r[`a`] is a Member, no; r[-1] yes).
- f1b (demo faults, reference supports Rust; add a case each): (1) `/` behind a character that starts no token: $.map(r => `${# /`/}`) must be Unexpected "#" 14–15 (TS #isAfterValue treats every non-word piece as a value); (2) hyphen advice with a number that has . or e+: r.a-b-1.5 → r["a-b-1"] (also r.a-b-1e+5, r.a-b-2.5-c); (3) hint distance counts code points not UTF-16 units: (ab𝒳,b)=>ab hints ab𝒳; (4) length of a known name is of the name as written, not lower-cased: $.map(İr => r) no hint; (5) pattern cap 8 KiB; (6) column constant belongs in demo/limits.ts (now private COLUMNS in table.ts); second limit 4 MiB of names.
- a2: compile once per call and use that Query for error, columns, whole; tokens_before gives every pattern as Bad with empty message: never show as error; unclosed template = one bad token to the end (same in TS tokensOf); shape cuts silently at 10,000; messages carry the token as typed up to 256 KiB with control characters: limit for the page.
- b: Expr::Name(i) counts from outside, 0 is the step's name; Function::names are the last the body sees; chains are flat: loops; parentheses leave no node; r[`a`] is a Member, r[-1] is At(Negative).
- d3: compile and columns need the STACK_BYTES stack: run on a work thread; a newer query.analyze replaces an older one.
## from review of 2z s2
- w: to empty the bar of the stage on screen use enterFilter('') but set editing = null first (else applyEdit); after an accepted edit clear editing and draft yourself (goTo does not run for the same stage); host.open false also means "replaced by a newer request" (#openFailed already told a refusal); when the shown stage was deleted elsewhere host.open(parent) drops the bar's filter: decide whether it stays as a draft; changed() does nothing for a place not on screen; fill Stages.counted (filter.text === '', stage !== null, done, not cancelled); one literal expectation for the export label (labelOf gives '' until w).
- f: #query-box also holds clear/history/help buttons: the capturing listener must check target is #query and isComposing; completion.isOpen is out of reach from stagebar.ts: read aria-expanded of #query; if stopEditing empties the bar the same Esc moves focus to the records (filterbar.ts Escape branch): test; rowactions.ts still says "clears the filter" for an empty bar.
- f1b: forFilter takes a list of texts; Refusal has a fourth argument link; keep order fill, putInto, addMissing in DemoSessions.save.
- f2: #remember is the pattern for the history of queries; copyText takes a promise; layout.test.ts counts nine style sheets, yours is the tenth.
- f3: Ctrl Enter already listed in the shortcuts dialog under "Filter" (26 keys in help.test.ts, /Enter$/ in keys.spec.ts); the end of bulk.test.ts `the export says in which stage it is` was taken out for you.
## a1 final (5aee404)
- reference: a pattern above 8 KiB says "too large" before anything about its flags (reference has flag first: add the words; demo same). New limits QUERY_COLUMNS_MAX 10,000, QUERY_COLUMN_NAMES_MAX_BYTES 4 MiB (order at one column: number, then length of names, then doubled name; exactly 4 MiB allowed; a doubled name counts in the length until reached), QUERY_PATTERN_MAX_BYTES 8 KiB.
- OPEN for a2/d3: 16 valid patterns (/\pL…/i × 200 each, 9.8 KB of query) take 1.8 s and 183 MiB per compile; worst single 8 KiB pattern (\PL repeated, flag i) 0.89 s, 106 MiB. With a2 at each key: keep compiled patterns between analyses or compile only changed ones; run on a work thread and let a newer analyze replace an older.
- a2: new token kind Lexical::PatternLeft (a pattern not compiled: behind a bad pattern, and every pattern in tokens_before): colour as regex; a second bad pattern is not an error colour until the first is mended (demo may differ).
- 2z s2 left: a filter entered during a move to a stage and refused: refusal shown under the bar, page stays on old stage.
## from 2z a (report)
- 2z b: the text of a chain can be about nine times as long as the chain and compile needs up to ~470 bytes of memory per byte of text: look at the length against FILTER_MAX_BYTES BEFORE compiling the copy; joined_text needs a stack of STACK_BYTES like compiling.
- 2z w (demo must write the same text; each easy to get wrong): a test on literals alone (1 == 1) is answered on a broken record and not on a too large one; a text search inside a value counts too: ("a" and $line > 2) == true, any($key, "a"); a pattern used as a value (len(/x/)) is no text search; a link is trimmed with the language's white space (is_space, as trim in JavaScript; Rust's trim leaves U+FEFF); needs own cases for "text searches or literals taken as known of too large records" (the plan's table does not notice them).
