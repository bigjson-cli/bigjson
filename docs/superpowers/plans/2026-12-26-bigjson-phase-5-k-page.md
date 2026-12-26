# bigjson phase 5, package k: task list

**Package:** "Package k: Points of the page" of `2026-12-26-bigjson-phase-5-hardening.md`, points 24 to 28 and `marks` of 29. Branch `claude/p5-k-page`.

Each task: the test, see it fail (or, for a guard or rule that is there already, take it out by hand and see the test fail), the code, see it pass, one commit. No new text for a user. The seam lines of s2 of phase 3 in `session.ts` stay.

**Decisions left to the package:** the plan names none for k.

## Tasks

- [x] 1. `text that was typed back stays` (`test/session.test.ts`): "Show in context", before its view is there a letter is typed and taken away; the bar keeps its text. `src/stages.ts` tells the count of writes, `src/session.ts` asks it instead of comparing texts, also where the view is that of the stage above.
- [x] 2. `a place that is gone is left once` (`test/stages-session.test.ts`): a refused text stands under the bar, this tab deletes the stage; the bar is empty and no refusal is left. Holds the guard of `#leaveGone`.
- [x] 3. `the bar is filled only with what was asked` (`test/stages-session.test.ts`): the bar has the filter of the edited stage; what the page writes on the way to another stage stays. Holds `bar.filled.text === draft`.
- [x] 4. `a refusal ends with the settings it was for` (`test/bulk.test.ts`): find by taking them out one by one which three parts of the refusal code in `src/bulk.ts` no test notices; one test case for each.
- [ ] 5. `the note on whole records stays` (`test/bulk.test.ts`): a query with `{...r}`, a refused preview, a preview that succeeds; the note is there. The fault was mended by package j of 2y; the test holds it.
- [ ] 6. `a changed file is told once in each tab` (`test/session.test.ts`): a tab looked at a file that had changed, looks at another one, a second tab reloads the first; coming back there is no note. `src/session.ts`.
- [ ] 7. `is "url" takes a moment on a long text` (`test/demo-query.test.ts`): 200 KB take at most four times the looks of 50 KB, also when the text does not fit. `src/demo/evaluate.ts`: a scan that counts its looks, the same language as the old pattern.
- [ ] 8. `many texts to mark are spread over turns` (`test/marks.test.ts`): the clock is turned by the test already; the limit of 5 s is met by real work only, so the test does less of it and still needs several turns.
