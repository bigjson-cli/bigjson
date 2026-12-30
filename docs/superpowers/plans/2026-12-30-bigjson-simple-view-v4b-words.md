# bigjson: simple view, part v4b — words, style sheets, layers

A part of package v4 of the [plan](2026-12-30-bigjson-simple-view.md). It has `crates/bigjson-text/`, `web/src/layers.ts` with its tests, the two pages, and four new style sheets. Nothing on the screen changes.

## Decisions

1. **Left out are the words of what comes later.** Of the schema check: `fits`, `does_not_fit`, `schema_line`, `which_records`, `show_misfits`, `show_fits`, `every_kind`, `edit_schema`, `end_check` and `not_in_check` in `view_bar`; `fits_with_size`, `misfits_with_size` and `schema_of` in `files_in_view`. Of n5: `bulk_edit_in_files` in `view_bar`; `changes_in_files`, `changes_elsewhere`, `bulk_refused`, `bulk_stays` and `bulk_half_done` in `files_in_view`. The plan has no words that are only for n6.
2. **`schema_button` and `schema_hint` are in:** the button stands in the bar from v8 on, off.
3. **Four new terms, not five.** `collapse, expand` is in the dictionary since l6a.
4. **`search` and `level` leave the list for reviewers,** because a term needs no line there.
5. **Each new style sheet has one comment.** It says what belongs into it.
6. **`isKept` gets the event, not only the place.** A popover hears `Esc` before everything in it. So `isKept` is asked for a press outside and for `Esc`: with a list or a card open, the first `Esc` is theirs, as the design of the popup says in sections 6 and 9.
7. **No stub element is in the HTML.** The bodies of both pages are empty, and `layout.ts` and `layers.ts` make every element.

## Tasks

- [x] The words, the terms, the two rules and 20 plain words; `cargo texts`
- [x] `popup.css`, `tree.css`, `lists.css`, `bar.css`, loaded by both pages before `layers.css`
- [x] `isKept` in `layers.ts`: a press on what belongs to the popover, a press beside it, `Esc`
- [ ] All checks on the merged tree
