# Phase 5, package g (Colours and sizes): task list

Plan: [phase 5](2026-12-26-bigjson-phase-5-hardening.md), "Package g: Colours and sizes", decisions 17 to 21 and "Colours" under "Seams".

## Decisions left to the package

- **Which rule makes the one color of the stale rows.** One rule in `data.css`, `.viewport.stale .flow, .viewport.stale .flow :not(mark)` with `color: var(--text-muted)`, placed behind the rules of the rows so that it wins. The copy in `filter.css` goes. Marked text keeps `--text` (decision 18: muted text on the dark theme's marks has less than 4.5).
- **Whether the depth buttons grow or get room.** They grow to 24 by 24 pixels: the group gets 26 pixels, like the other groups, and loses its inner padding.

## Tasks

- [x] 1. `fix: raise the contrast of faint and coloured text`: `tokens.css`, the rule for marked text, the rule for a chosen row of a dialog, the unused 75 in 100 of the key in a primary button. Tests: text on every background, chosen row, marked text, thumb, order of brightness.
- [x] 2. `fix: show rows of a refused filter in one colour`: `data.css`, `filter.css`, `export.css`. Tests: the stale rules; the line of `test/states.test.ts` that names the old opacity.
- [x] 3. `fix: give fields an edge that can be seen`: `--border-field` and every `input` and `textarea`; `.said` in `layout.css` for package h. Tests: edges reach 3, every field uses the token.
- [x] 4. `fix: make small buttons 24 pixels large`: the depth buttons, the parts of the folder path. Test: their sizes.
- [x] 5. `test: hold the contrast of both themes`: the guards over all style sheets (opacity, tokens).
- [ ] All checks, screenshots before and after, one push, report.
