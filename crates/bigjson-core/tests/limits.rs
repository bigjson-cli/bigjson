//! Relations between limits that must hold.
//!
//! The limits are constants, so the compiler checks these relations: when one
//! does not hold, this file does not compile, and the message shows which.

use bigjson_core::limits::*;

/// JSON writes a control character as six bytes, such as `\u0001`. Nothing
/// grows more than that when it is put into a message.
const WORST_GROWTH: u64 = 6;

/// Room for the other fields of one record in a window: ids, numbers, names
/// of fields, a reason.
const FIELDS_OF_A_RECORD: u64 = 4 * KIB;

#[test]
fn a_full_window_fits_in_one_message() {
    const {
        let text = WINDOW_MAX_TEXT_BYTES * WORST_GROWTH;
        let fields = WINDOW_MAX_RECORDS as u64 * FIELDS_OF_A_RECORD;
        assert!(text + fields <= MESSAGE_MAX_BYTES);
    }
}

#[test]
fn a_window_holds_all_its_records_as_one_line_texts() {
    const { assert!(WINDOW_MAX_RECORDS as u64 * ONE_LINE_MAX_BYTES <= WINDOW_MAX_TEXT_BYTES) }
}

#[test]
fn a_window_holds_at_least_one_whole_record() {
    const { assert!(WHOLE_TEXT_MAX_BYTES <= WINDOW_MAX_TEXT_BYTES) }
}

#[test]
fn a_copied_record_of_quotes_only_fits_in_one_message() {
    const { assert!(COPY_MAX_BYTES * 2 + FIELDS_OF_A_RECORD <= MESSAGE_MAX_BYTES) }
}

#[test]
fn an_outline_and_a_whole_record_fit_in_one_message() {
    const {
        assert!(OUTLINE_MAX_BYTES * WORST_GROWTH <= MESSAGE_MAX_BYTES);
        assert!(WHOLE_TEXT_MAX_BYTES * WORST_GROWTH <= MESSAGE_MAX_BYTES);
    }
}

#[test]
fn a_stub_is_smaller_than_what_is_sent_whole() {
    const {
        assert!(STUB_ABOVE_BYTES < WHOLE_TEXT_MAX_BYTES);
        assert!(BEGINNING_BYTES < STUB_ABOVE_BYTES);
    }
}

#[test]
fn whatever_is_opened_whole_can_be_checked_edited_and_copied() {
    const {
        assert!(WHOLE_TEXT_MAX_BYTES <= DRAW_CHECK_MAX_BYTES);
        assert!(WHOLE_TEXT_MAX_BYTES <= RAW_EDIT_MAX_BYTES);
        assert!(RAW_EDIT_MAX_BYTES <= COPY_MAX_BYTES);
        assert!(COPY_MAX_BYTES <= TESTED_RECORD_MAX_BYTES);
        assert!(TESTED_ALONE_ABOVE_BYTES < TESTED_RECORD_MAX_BYTES);
    }
}

#[test]
fn a_filter_never_reads_an_object_in_which_a_path_takes_the_first_name() {
    // See `path::PathStep::Key`.
    const { assert!(TESTED_RECORD_MAX_BYTES <= NESTED_INDEX_ABOVE_BYTES) }
}

#[test]
fn a_record_that_is_tested_alone_is_long_too() {
    // So whoever tests one alone has a place among the long ones already.
    const {
        assert!(LONG_RECORD_ABOVE_BYTES >= CHUNK_BYTES);
        assert!(LONG_RECORD_ABOVE_BYTES < TESTED_ALONE_ABOVE_BYTES);
    }
}

#[test]
fn the_long_records_of_a_filter_leave_room_in_its_memory() {
    /// The target of spec section 18 for the whole program.
    const TARGET_BYTES: u64 = 300_000_000;
    /// What the program holds beside them.
    const REST_BYTES: u64 = 70_000_000;
    const {
        // More than one, or a long record would stop every other thread.
        assert!(LONG_RECORDS_AT_ONCE > 1);
        // One is tested alone; the buffer of another can be twice as long as its record.
        let others = (LONG_RECORDS_AT_ONCE as u64 - 1) * 2 * TESTED_ALONE_ABOVE_BYTES;
        assert!(TESTED_RECORD_MAX_BYTES + others + REST_BYTES < TARGET_BYTES);
    }
}

#[test]
fn a_pattern_can_go_from_a_filter_into_a_query() {
    const {
        assert!(CONDITION_PATTERN_MAX_BYTES <= QUERY_PATTERN_MAX_BYTES);
        assert!(QUERY_PATTERN_MAX_BYTES < QUERY_MAX_BYTES);
    }
}

#[test]
fn a_profile_looks_at_every_listed_member() {
    const { assert!(SAMPLE_RECORD_MAX_VALUES > LISTED_MEMBERS_MAX as u64) }
}

#[test]
fn the_even_sample_is_as_large_as_the_largest_sample() {
    const { assert!(SAMPLE_PLACES * SAMPLE_RECORDS_PER_PLACE as u64 == SAMPLE_MAX_RECORDS) }
}

#[test]
fn one_place_of_the_sample_is_read_with_one_question() {
    // `Container::records` stops after `CHUNK_BYTES`.
    const { assert!(SAMPLE_PLACE_MAX_BYTES <= CHUNK_BYTES) }
}

#[test]
fn listed_values_are_a_part_of_the_distinct_values() {
    const {
        assert!(TOP_VALUES_MAX <= DISTINCT_VALUES_MAX);
        assert!(INFERRED_ENUM_MAX_VALUES <= TOP_VALUES_MAX);
    }
}

#[test]
fn the_ports_are_a_range_of_one_hundred() {
    const { assert!(LAST_PORT - FIRST_PORT == 99) }
}

#[test]
fn every_browser_opens_each_port() {
    /// The ports above 4000 that the Fetch standard tells browsers to refuse ("bad port").
    const REFUSED: [u16; 14] = [
        4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668, 6669, 6679, 6697, 10080,
    ];
    const { assert!(FIRST_PORT > 4000) }
    for port in REFUSED {
        assert!(!(FIRST_PORT..=LAST_PORT).contains(&port), "{port}");
    }
}

#[test]
fn what_is_shown_is_sent_before_it_is_written_again() {
    const { assert!(SESSION_VIEW_DELAY.as_nanos() < SESSION_VIEW_INTERVAL.as_nanos()) }
}

#[test]
fn an_index_is_judged_only_where_one_is_allowed() {
    // Whether a field index is too large is asked after so many chunks.
    const { assert!(FIELD_INDEX_MIN_BYTES >= FIELD_INDEX_MIN_CHUNKS * CHUNK_BYTES) }
}

#[test]
fn a_state_holds_two_filter_histories() {
    /// `HISTORY_MAX_BYTES` in `prefs.rs` of the program: the texts of a history.
    const HISTORY_TEXT_BYTES: u64 = 4 * MIB;
    /// For each filter the names of the fields, a flag and the signs around.
    const FIELDS_OF_A_FILTER: u64 = 64;
    const {
        let fields = FILTER_HISTORY_MAX as u64 * FIELDS_OF_A_FILTER;
        let history = HISTORY_TEXT_BYTES * WORST_GROWTH + fields;
        assert!(2 * history <= SESSION_STATE_MAX_BYTES);
    }
}

#[test]
fn the_longest_query_fits_in_one_message() {
    const { assert!(QUERY_MAX_BYTES < MESSAGE_MAX_BYTES / WORST_GROWTH) }
}

#[test]
fn a_whole_record_is_no_output_that_is_too_large() {
    // `r => r` never fails for its size.
    const { assert!(QUERY_OUTPUT_MAX_BYTES >= TESTED_RECORD_MAX_BYTES) }
}

#[test]
fn the_largest_record_can_be_read_through() {
    // One step for each KiB.
    const { assert!(QUERY_MAX_STEPS >= TESTED_RECORD_MAX_BYTES / KIB) }
}

#[test]
fn a_preview_fits_in_one_message() {
    const { assert!(PREVIEW_TEXT_MAX_BYTES < MESSAGE_MAX_BYTES / WORST_GROWTH) }
}

/// Spec section 20, and the plan of phase 3.
#[test]
fn the_limits_of_changes() {
    assert_eq!(CHANGE_TEXT_MAX_BYTES, 1_048_576);
    assert_eq!(CHANGE_TEXT_MAX_BYTES, RAW_EDIT_MAX_BYTES);
    assert_eq!(PENDING_CHANGES_MAX, 100_000);
    assert_eq!(BULK_CHANGES_MAX, 1_000);
    assert_eq!(SEEN_MAX_BYTES, 4_096);
    assert_eq!(PENDING_MAX_BYTES, 536_870_912);
    assert_eq!(CHANGE_LIST_MAX, 1_000);
    assert_eq!(TOUCHED_IDS_MAX, 1_000);
    assert_eq!(CHANGED_PATHS_MAX, 1_000);
    assert_eq!(CURRENT_SPLICES_MAX, 1_000_000);
}

/// Schema reference, sections 11 and 12, and the plan of phase 4.
#[test]
fn the_limits_of_a_schema_check() {
    assert_eq!(VIOLATION_KIND_ASKED_MAX_BYTES, 512);
    assert_eq!(EXPLAINED_MAX_BYTES, 33_554_432);
    assert_eq!(EXPLAINED_MAX_STEPS, 100_000_000);
    assert_eq!(INFERRED_TEXT_MAX_CHARS, 200);
}

#[test]
fn every_kind_that_has_a_name_can_be_asked_for() {
    // What stands behind the way to a value.
    const LONGEST: usize = " · unevaluatedProperties".len();
    const { assert!(VIOLATION_KIND_MAX_BYTES + LONGEST <= VIOLATION_KIND_ASKED_MAX_BYTES) }
}
