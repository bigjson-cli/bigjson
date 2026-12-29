# One filter syntax: package join (everything together)

Plan: [one filter syntax](2026-12-29-bigjson-one-filter-syntax.md), section 8. Design: D 4. Branch `claude/syn-join`.

## Tasks

- [x] 1. The shared run: each case of Conditions as a condition and inside of `$.filter(…)`, in both engines: results, errors with their places, colours, completion.
- [x] 2. Random conditions in the bar, in `$.filter(…)`, in `some`, `every`, `find` against `any`, `all`, in both engines; once with 20 times the count.
- [x] 3. The contract tests: queries in the new form, the JavaScript that Node judges beside them, new requests with every new form, completion by one list.
- [x] 4. The fuzz targets know the new words; ten minutes each.
- [x] 5. Speed against `main`.
- [x] 6. What is left of the old form; names and guards that nothing uses.
- [x] 7. `docs/HANDOFF.md` and the line in the design document.

## Decisions

- **What is left out of the shared run** stands in the test as a list of conditions with their reasons. The test works out by itself which cases have to be left out, and fails when the list and that differ.
- **One rule for the place of an error** is written once in each engine's test, from the Conditions reference, 17.1, and not taken from the code of the engine.
- **The oracle of fuzzing** compares a condition with the same one in `$.filter(…)` on each input: a query reads what the bar reads, and keeps the same records.
- **Speed is counted in instructions,** because the same run on this machine differs by 30 in 100 on the clock.
- **`matches` takes a pattern and nothing behind it, the sign of a list and of a position belongs to its number, and a word of a condition has no `$`:** in all three the demo was wrong against the reference (Conditions, 3, 12 and 2.1), and was mended.
