# bigjson phase 3, package a: task list

**Package:** "Package a: Edits of a text" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-a-text`.

**Goal:** given the bytes of one record and what to do, the splices that do it, with every other byte as it was; and a table of cases that the core and the demo server both run.

**Files:** `CORE/src/overlay/text.rs` (the interface), `CORE/src/overlay/text/walk.rs` (`act`), `CORE/src/overlay/text/style.rs` (spacing), `CORE/tests/edits/cases.json`, `CORE/tests/edits.rs`, `CORE/tests/edits_property.rs`.

## Decisions left to the package

- **Does the scanner need a function that gives the place of a member's name?** No. `scan::machine` tells the span of every name already, and whether it has escapes. The walk in `text/walk.rs` uses it, and `scan.rs` stays as it is.

## Further decisions

The plan and the spec leave these open. Each has a case in `cases.json`.

- **One reading.** `act` checks the text and finds the places in one pass, whatever the length of the path, because a path from a request can have thousands of steps. Only a rename in an object with a doubled name, or with a member to take out, reads that one object a second time, and a path with a position from the end (`items[-1]`) counts the items of its arrays first.
- **A name that is doubled.** A path leads to the last member with the name. `Set` changes that one and leaves the others. `Remove` takes all of them out: otherwise an older value, which nobody saw, comes up in the place of the removed one. `Rename` gives all of them the new name, each in its place, and takes out only the members that had the new name before. The owner has decided this rule.
- **The spacing of an added member.** What stands between the last two members, comma and white space, and what stands around the last `:`. With one member: a comma and the white space before that member; if there is none, a space when one follows its `:`. In an empty object: compact, and the white space inside stays in front and behind.
- **An object without its last member** is `{}`: the white space inside goes, too.
- **A new value that differs from the old one only in spacing** gives no splice, as the spec says of a change.
- **A position from the end** works as in a filter: `items[-1]` is the last item.
- **`Style::of` a text without a member or item on a line of its own** is `Line`. A single value tells nothing of its document, so the caller gives the record around it.
- **A pretty text that would be larger than `TESTED_RECORD_MAX_BYTES`** is written on one line. 1 MiB of `[` with an indent for each level would take 500 GB.
- **Too large.** Above `CURRENT_SPLICES_MAX` splices, and when the different texts of added members take more than `TESTED_RECORD_MAX_BYTES` together. Members that are added with the same spacing share one text. A text that is not valid gives no splice, also when it would be too large.
- **The form of `cases.json`:** the group stands in `name` before the `:`. For `respace`, `record` is the old text, `text` the new one, `path` is `.`; `lineStart` is what stands before the old text on its line, and without it the record is a line of a file; `style` is what `Style::of` says: `"line"`, `"wide"`, or `{indent, base, lineEnd}`.

## Task 1: one value

- [x] `every_case_is_in_a_known_form`: the fields of each case, `do`, a group with a test
- [x] The groups of `cases.json`, each a test of the same name: `set_replaces_only_the_value`, `set_adds_a_member_at_the_end`, `set_goes_to_the_last_of_doubled_names`, `rename_takes_all_of_doubled_names`, `a_name_with_escapes_is_found`, `remove_takes_one_comma`, `remove_leaves_items`, `rename_drops_the_other`, `rename_to_itself_changes_nothing`, `a_path_with_brackets_takes_each_item`, `what_is_not_one_value_stays` (what is not UTF-8 stands in the test, as JSON cannot hold it)
- [x] added, the group `a_position_counts_from_both_ends` and `a_position_far_from_the_end_is_nothing`: `[0]`, `[-1]`, one too far, nested, `i64::MIN`; the item, or nothing
- [x] added, `a_name_is_written_as_json`: quotes, backslash, control characters, U+2028; read back it is the same
- [x] added, `a_set_has_at_most_so_many_splices`, the same for `a_remove`, `a_rename` and `an_object`: 1,000,000 items and one more; taken; `TooLarge`; one more in a doubled member that does not count; one more in a broken text
- [x] added, `added_members_share_their_text`: 100 objects alike; one text in memory
- [x] added, `the_texts_of_added_members_have_a_limit`: a value of 1 MiB in objects that are all spaced in another way; taken below 64 MiB, `TooLarge` above
- [x] added, `a_long_path_reads_once`: a path of 30,000 steps in a record as deep; the bytes read, counted in the walk, are those of the record
- [x] Commits `test: add the cases of edits`, `feat: edit one value of a text`

## Task 2: spacing

- [x] The groups `a_line_keeps_its_habit`, `a_pretty_text_is_indented_like_its_place`, `digits_and_escapes_stay`, `a_new_value_with_line_ends_is_one_line`, `only_spacing_is_no_change`
- [x] added, `a_new_text_must_be_json`: empty, broken, a no-break space between two tokens; the fault and its place
- [x] added, `a_deep_text_does_not_fill_the_memory`: 500,000 levels in a pretty document; one line. `a_pretty_text_has_a_largest_size`: at the limit and one byte above
- [x] Commit `feat: space a new text like its place`

## Task 3: properties

In `edits_property.rs`, 20,000 random texts each, from the generator of `scan_property.rs`.

- [x] `an_edit_is_what_a_model_does`: a model of ordered members, and a second one of maps in which the last of doubled names counts
- [x] `every_other_byte_stays`: splices in order, not overlapping, in the value; white space outside of them stays
- [x] `the_result_is_valid`
- [x] `an_edit_can_be_stopped`: a record of 32 MiB with a fault after a tenth: whoever reads so far says "nothing", and not `Cancelled`. In `walk.rs`, `nothing_is_read_after_the_stop` counts the pieces when the signal comes in the middle, and `a_piece_is_a_small_part_of_a_large_record` holds that one is less than a tenth
- [x] added, `a_space_in_a_string_is_a_change`: a space more at a random place
- [x] added, `respacing_changes_only_spacing`: random texts in random styles; the same but for space, valid, and `Style::of` the result is the style
- [x] Commit `test: compare edits with a model`

## End

- [x] Each guard taken out once, and each rule of the cases broken once: 52 changes by hand, each found by a test but two that change nothing (an array under a name was let onto the path, which goes on nowhere from it; a new line behind `:` in a style that has none)
- [x] All checks, the merge of `origin/main`, all checks again, one push, the report
