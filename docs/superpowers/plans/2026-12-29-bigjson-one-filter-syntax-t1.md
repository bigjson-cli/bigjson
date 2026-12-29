# One filter syntax: package t1 (what Conditions learn, in the demo)

Plan: [one filter syntax](2026-12-29-bigjson-one-filter-syntax.md), sections 2.2, 2.3 and 6. Design: D 2.

## Tasks

- [x] 1. The seam: arithmetic (needed by `sum` and by conditions in a query), cut, read, test.
- [x] 2. `$record`, `$index`, `$name`, `.[…]`, `sum number text json`, steps behind `json(…)`, objects in `any all count sum`.
- [x] 3. `passes.ts`, `fieldindexes.ts`, `overlay.ts`, `stages.ts`: each new form, with a test.
- [x] 4. Completion (D 2.7).
- [ ] 5. The new messages of package r1, when pushed; the cases of package ref, when they arrive.

## Decisions

- The demo had no arithmetic and no value in parentheses (differences 1 to 5 of `query.ts`). `sum(items, price * qty)` and `$.filter(a * b > 1)` need both, so the demo learns them by Conditions, 14.1 and 14.2. Texts are ordered by code point (difference 8), because queries order them so.
- `overlay.ts` takes only the type of a path step from a condition; nothing there asks what one reads.
- A condition without its `)` that is not finished has the message of the unfinished condition, at the end of the text; a finished one has `Missing ")"`.
