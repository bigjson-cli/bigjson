# What part one of phase 5 has reached

- Day: 2026-12-29
- Commit of the tables: 59cf173dc560
- What it covers: phases 0 to 2z. Editing and the schema check are looked at in part two.
- Tables: [targets.md](targets.md), [large-file.md](large-file.md), [fuzzing.md](fuzzing.md). Machine, build and all runs stand there.

This page is written by hand from those tables and from the tests. Its numbers are those of commit 59cf173dc560; the tables have been taken again since. "Met" means met by every run on that machine: 4 virtual cores, Linux, a virtual disk.

## The targets of the design spec, section 18

| Target | Goal | Seen: worst run | Result |
|---|---|---|---|
| `file.open` to the first window, JSONL of any size | under 100 ms | 14.8 ms, 10 GB | met |
| A jump with the scrollbar | under 200 ms | 24.2 ms, with the file out of memory | met |
| A window while scrolling | within 30 ms | 5.05 ms, while a count runs | met |
| Indexing a JSONL file | at least 1 GB/s on an NVMe disk | 1.56 GB/s out of memory, 12.7 in memory | met here; **an NVMe disk: the owner has to look** |
| Indexing a single JSON document | at least 0.5 GB/s on one core | 0.842 GB/s | met |
| A filter pass on two fields | at least 300 MB/s for each core | 445 MB/s | met |
| Memory while filtering a file of 100 GB | under 300 MB | 36.4 MB with 10 GB; 145 MB with lines of 15 to 60 MiB | met with 10 GB. **100 GB was not measured here**: 69 MB before the phase plan was written, on an older program. Package m measures it again |
| Memory while field indexes are built | under 300 MB on 4 cores; at most 5 MB for each thread and field | 37.6 MB; 2.70 MB | met |
| Building one field index | at least half as fast as a filter on that field | 0.620 | met |
| A filter that indexes answer, a value or a range, for each GB | under 100 ms | 62.3 ms | met |
| The same, a text search over values that are all different | under 300 ms | 196 ms | met |
| Opening a session with a file of 10 GB, to the first window | under 200 ms | 52.0 ms | met |

No target was missed. Slower than in the normal build, and without a target: an export whose outputs are as large as the records, 2.6 s against 1.8 s for 1 GB (the middle runs).

## The acceptance points of phase 5

| Point | What proves it | Result |
|---|---|---|
| 1. Each target of section 18 is measured, and the result is written down, met or not | the table above, `targets.md` | met for phases 0 to 2z, on Linux. **The owner has to look:** a real NVMe disk, more than 4 cores, macOS, Windows. 100 GB: package m |
| 2. The large-file job passes on a 10 GB file | `large-file.md`: all 13 steps, 191 s, the highest peak 184 MB of 300 | met, without editing and the schema check (package m). On GitHub it has not run |
| 3. Fuzzing runs for 1 hour per target without a crash | `fuzzing.md`: an hour for each of the five targets on 2026-12-26, on commit 91959e81c541, and 12 minutes for each on the commit of this page, after the readers had changed. No find in either | met on the older commit; **the full hour was not run again on this one**. Package n runs it for all nine targets |
| 4. Every action can be done by keyboard … | `web/e2e/accessibility.spec.ts`: `everything has a key` (five tests, no press of a pointer), and after each action the focus is on the page; `the focus can be seen`; `every shortcut` in `web/e2e/keys.spec.ts` | met in Chromium for what phases 0 to 2z built. Editing: package o. **The owner has to look:** Firefox, Safari, and a screen reader |
| … and contrast meets WCAG AA in both themes | `web/test/contrast.test.ts`; `axe finds nothing` in 28 states of the page and both themes | met. Two rules are left out for the query field of the export dialog; the reason stands in the test |

## The acceptance points of phase 2

The hand-off said that this report was missing.

| Point | What proves it | Result |
|---|---|---|
| 1. Every case of the Conditions cases file passes | `every_case_gives_its_result` in `crates/bigjson-core/tests/conditions.rs` | met |
| 2. While a count runs, scrolling stays within the target for windows | `targets.md`: 200 windows, the longest 5.05 ms of 30. `large-file.md`: 2,814 windows during one count of 10 GB, the longest 8.8 ms. `scrolls while it counts` in `web/e2e/filter.spec.ts` | met |
| 3. A filter with one match at the end of a 10 GB file finds it, shows progress and can be cancelled | `large-file.md`: record 29,533,087 found in 1.7 s; a count stopped after 272,328 records. `finds one match at the end` and `stops a search and a count` in `web/e2e/filter.spec.ts`, which look at the progress on the page, with a smaller file | met |
| 4. The number of lines exported as JSONL equals the count. As a JSON array, items plus records left out equal the count | `large-file.md`: 915,840 lines and matches. `the_lines_equal_the_count` in `crates/bigjson/tests/export.rs`; `exports lines` and `exports an array` in `web/e2e/export.spec.ts` | met |
