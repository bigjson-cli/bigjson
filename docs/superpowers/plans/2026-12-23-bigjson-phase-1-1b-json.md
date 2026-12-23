# Package 1b: JSON and documents — Task list

The section "Package 1b" of [the phase 1 plan](2026-12-23-bigjson-phase-1-viewer.md) says what to build. This file says in which order and how. Every test named there keeps its name; tests marked "added" are not in the plan.

## Files

| File | Holds |
|---|---|
| `crates/bigjson-core/src/scan.rs` | The public items: `validate`, `Children`, `Picker`, `one_line` |
| `crates/bigjson-core/src/scan/machine.rs` | The JSON parser that can stop and go on at any byte |
| `crates/bigjson-core/src/scan/pick.rs` | The tree of paths behind `Picker` |
| `crates/bigjson-core/src/scan/text.rs` | `decode_string`, `one_line`, comparing names, cutting between characters |
| `crates/bigjson-core/src/doc.rs` | The public items: `detect_kind`, `Containers`, `draw`, `read_value` |
| `crates/bigjson-core/src/doc/stream.rs` | The parser over a `ReadAt`, piece by piece |
| `crates/bigjson-core/src/doc/marks.rs` | The finished or growing index of one container |
| `crates/bigjson-core/src/doc/pass.rs` | The pass that builds an index, and those of large inner containers |
| `crates/bigjson-core/src/doc/value.rs` | The `Container` for a value: `index`, `records` |
| `crates/bigjson-core/src/doc/locate.rs` | From a value, one step to a value inside it |
| `crates/bigjson-core/src/doc/show.rs` | `draw`, `read_value`, the outline |
| `crates/bigjson-core/tests/scan_property.rs`, `tests/doc_property.rs` | The tests of the plan |
| `crates/bigjson-core/tests/generated/mod.rs` | Generators of JSON texts, shared by both |

## Tasks

Each task: switch on or write the tests, see them fail, write the code, see them pass, run the checks, commit.

### Task 1: checking a value

- [ ] Switch on `check_a_record`.
- [ ] `tests/scan_property.rs`: `agrees_with_serde_json`, `agrees_with_serde_json_on_damaged_text`, `each_fault_has_its_place`, `half_a_surrogate_is_valid`, `deep_nesting_needs_no_stack`, `numbers_follow_the_standard`, with input and result as in the plan.
- [ ] Added, in `machine.rs`: `pieces_change_nothing` (property): a text, damaged or not, given in pieces of 8 to 40 bytes, gives the same tokens and the same fault as in one piece.
- [ ] `scan/machine.rs`, `validate`, `decode_string`. Commit: `feat: check JSON texts`.

### Task 2: fields, children, one line

- [ ] Switch on `pick_fields_in_one_pass`, `walk_through_the_children`, `make_the_one_line_text`.
- [ ] `tests/scan_property.rs`: `picking_equals_reading_the_value`, `the_last_of_two_names_counts`, `names_are_compared_decoded`, `children_cover_the_text`, `one_line_is_cut_between_characters`, `one_line_equals_compact_json`.
- [ ] Added: `children_end_with_the_fault`: `[1, 2 x]` gives one child, then the fault at offset 6, then nothing. `2` is given only when what follows it fits; see the decisions.
- [ ] Commit: `feat: pick fields, list children and make one-line texts`.

### Task 3: the kind of a file and documents

- [ ] Switch on `decide_the_kind_of_a_file`, `a_syntax_error_ends_the_document`.
- [ ] `tests/doc_property.rs`: `a_document_equals_its_parsed_value`, `every_error_ends_after_the_records_before_it`, `records_are_there_before_the_end`, `the_member_that_is_being_read_is_listed`, `text_after_the_root_is_an_error`, `a_scalar_root_is_one_record`, `a_bad_byte_in_a_string_breaks_one_record`, `a_bad_byte_in_a_member_name_breaks_nothing`. The parts of them that need `draw` or `open` follow in tasks 4 and 5.
- [ ] Added: `an_index_goes_on_after_a_cancel`: cancelled in the middle, called again, the result is that of one run. `an_answer_stops_after_a_chunk`: records of 1 MiB; an answer covers just over `CHUNK_BYTES`, in both directions.
- [ ] Commit: `feat: open a document as a list of records`.

### Task 4: zoom

- [ ] Switch on `open_a_document_and_zoom`.
- [ ] `tests/doc_property.rs`: `every_path_leads_to_its_value`, `a_path_to_nothing_is_gone`, `an_unknown_record_is_a_bad_id`, `the_same_container_is_shared`, `a_large_inner_list_is_indexed_on_the_way`.
- [ ] Added: `a_container_in_a_line_ends_with_the_line`: a broken line `{"a":[1,2` before a good one; the list has two records and the fault `Incomplete` at the end of its line.
- [ ] Commit: `feat: zoom into arrays and objects`.

### Task 5: rows and opened records

- [ ] Switch on `draw_rows`, `open_a_record_or_a_value_inside_it`, `open_a_large_record_in_parts`, `the_size_of_an_opened_record_is_its_size_in_the_file`, `a_name_that_occurs_twice_depends_on_the_size_of_the_object` (it needs zoom and `read_value`).
- [ ] `tests/doc_property.rs`: `drawing_reads_at_most_1_mib`, `an_outline_joined_is_the_text`, `an_outline_is_cut_after_a_member`, `copying_has_a_limit`, `a_large_broken_record_shows_its_beginning`, `reading_can_be_cancelled`.
- [ ] Added: `a_long_name_is_cut`: a name of 5,000 letters is drawn with 4,096 of them and `…`.
- [ ] Commit: `feat: draw rows and open records`.

## Decisions left to the package

**The form of the parser state.** The parser is asked for the next token. Its state is one small enum, the offset of the next byte, and one bit for each open bracket (array or object). It may leave the last bytes of a piece unread, when they are the start of an escape, a word or a character; the next piece then starts there. So a piece has at least 8 bytes, unless it is the last one.

**How a container that is being read is told apart from a finished one.** The state behind the container holds the finished records, and the one record that the pass is inside of. That record has a start and no end. The end of the container is unknown until its closing bracket was read. `index` keeps the paused pass, so a later call goes on from there.

**When the index of a large inner container is dropped.** With the `Containers` it belongs to, that is, when the file is closed or read again. It costs about 8 bytes for 64 records, and it cannot go out of date as long as the file is the same.

**Further decisions**

- Beside every 64th record, the index keeps the start of a record that lies 1 MiB or more after the last kept one, and both ends of every record above 256 KiB. Reason: otherwise one step in a list of large records reads up to 64 of them.
- Inner containers are watched down to 1,024 levels. A larger one that lies deeper is indexed when it is opened. Reason: memory for a file of nothing but brackets.
- A text that ends inside a character of several bytes is `Incomplete`, not `NotUtf8`: more text could make it valid. The property test of cut documents asks for the same.
- A letter, a digit, `.`, `+`, `-` or `_` straight after a number or a word is `Unexpected`, also after the root value: `01`, `truex`. Anything else after the root value is `Trailing`.
- When a document ends in an error, the record that holds the error is not a record of the container. A number at the end of a text that breaks off counts as complete.
- After a syntax error the extent of the container ends at the error, and that end is known.
- A path into a broken record takes the last member with the name before the fault.
