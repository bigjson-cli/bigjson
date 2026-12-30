import type { Limits } from '../protocol/index.ts';

// The numbers of the design spec that the demo server keeps to. The names in the
// comments are those of `crates/bigjson-core/src/limits.rs`.
const KIB = 1024;
const MIB = 1024 * KIB;

/** What `hello` tells the page. */
export const LIMITS: Limits = {
  windowRecords: 200, // WINDOW_MAX_RECORDS
  openWhole: MIB, // WHOLE_TEXT_MAX_BYTES
  copy: 16 * MIB, // COPY_MAX_BYTES
  rawEdit: MIB, // RAW_EDIT_MAX_BYTES
  duplicate: 16 * MIB, // DUPLICATE_MAX_BYTES
  keepIds: 1_000, // KEPT_IDS_MAX
  hash: 64 * KIB, // IDENTITY_PART_BYTES
  message: 40 * MIB, // MESSAGE_MAX_BYTES
};

/** Parts of a container in which matches are counted: DENSITY_PARTS. */
export const DENSITY_PARTS = 1_024;

/** Most events of one kind in a second: PROGRESS_EVENTS_PER_SECOND. */
export const PROGRESS_EVENTS_PER_SECOND = 10;

/** Filters that the history keeps, starred ones not counted: FILTER_HISTORY_MAX. */
export const FILTER_HISTORY_MAX = 200;

/** Deepest nesting of parentheses, calls and `not` in a condition: CONDITION_MAX_DEPTH. */
export const CONDITION_DEPTH = 200;

/**
 * Longest regular expression in a condition, between its slashes, unless it is made of plain
 * characters and `|` alone: CONDITION_PATTERN_MAX_BYTES.
 */
export const CONDITION_PATTERN_MAX_BYTES = 8 * KIB;

/** Fields that are offered behind a comparison, after the values: COMPLETED_FIELDS_MAX. */
export const COMPLETED_FIELDS = 50;

/** Nodes of the tree of a filter. A longer one has none: FORM_NODES_MAX. */
export const FORM_NODES = 500;

/** Longest text of a filter: FILTER_MAX_BYTES in `crates/bigjson/src/prefs.rs`. */
export const FILTER_BYTES = MIB;

/** Most that the texts of the history take together: HISTORY_MAX_BYTES, in the same file. */
export const FILTER_HISTORY_BYTES = 4 * MIB;

/** Longest one-line text: ONE_LINE_MAX_BYTES. */
export const ONE_LINE_BYTES = 4 * KIB;

/** A window is cut after this much text: WINDOW_MAX_TEXT_BYTES. */
export const WINDOW_TEXT_BYTES = 4 * MIB;

/** Largest record that is checked for validity just to draw it: DRAW_CHECK_MAX_BYTES. */
export const DRAW_CHECK_BYTES = MIB;

/** Largest record that filters and queries read: TESTED_RECORD_MAX_BYTES. */
export const TESTED_BYTES = 64 * MIB;

/** Smallest container whose fields can be indexed: FIELD_INDEX_MIN_BYTES. */
export const FIELD_INDEX_BYTES = 256 * MIB;

/** Most indexed fields of one container: FIELD_INDEXES_MAX. */
export const FIELD_INDEXES = 16;

/** Most bytes that all indexes on fields take together: FIELD_INDEXES_MAX_BYTES. */
export const FIELD_INDEXES_BYTES = 50_000_000_000;

/** Fields that a view names in `unindexed`: UNINDEXED_FIELDS_MAX. */
export const UNINDEXED_FIELDS = 4;

/** Smallest file whose record index is kept in a session: SESSION_INDEX_MIN_FILE_BYTES. */
export const SESSION_INDEX_FILE_BYTES = MIB;

/** Longest name of a session, in characters: SESSION_NAME_MAX_CHARS. */
export const SESSION_NAME_CHARS = 64;

/** A session that was not opened for so many milliseconds has unused indexes: SESSION_UNUSED_AGE. */
export const SESSION_UNUSED_AGE = 30 * 24 * 60 * 60 * 1_000;

/** Longest text of a query: QUERY_MAX_BYTES. */
export const QUERY_BYTES = 256 * KIB;

/** Deepest nesting of a query: QUERY_MAX_DEPTH. */
export const QUERY_DEPTH = 200;

/** Most regular expressions in a query: QUERY_PATTERNS_MAX. */
export const QUERY_PATTERNS = 16;

/** Longest regular expression of a query, between its slashes: QUERY_PATTERN_MAX_BYTES. */
export const QUERY_PATTERN_BYTES = 8 * KIB;

/** Most columns of a table: QUERY_COLUMNS_MAX. */
export const QUERY_COLUMNS = 10_000;

/** Most that the names of all columns of a table take together: QUERY_COLUMN_NAMES_MAX_BYTES. */
export const QUERY_COLUMN_NAMES_BYTES = 4 * MIB;

/** Most steps of work on one record: QUERY_MAX_STEPS. */
export const QUERY_STEPS = 10_000_000;

/** Most bytes that the outputs of one record take: QUERY_OUTPUT_MAX_BYTES. */
export const QUERY_OUTPUT_BYTES = 64 * MIB;

/** Deepest nesting of a value that a query makes: QUERY_VALUE_MAX_DEPTH. */
export const QUERY_VALUE_DEPTH = 1_000;

/** Most fields in a query that is made from the field profile: QUERY_FIELDS_MAX. */
export const QUERY_FIELDS = 1_000;

/** Queries that the history keeps, starred ones not counted: QUERY_HISTORY_MAX. */
export const QUERY_HISTORY_MAX = 200;

/**
 * Most that the texts of that history take together (design spec, section 12). Less than for
 * filters, so that both fit into a message when every character needs an escape.
 */
export const QUERY_HISTORY_BYTES = 2 * MIB;

/** Records of a view that a preview looks at: PREVIEW_RECORDS_MAX. */
export const PREVIEW_RECORDS = 1_000;

/** Outputs that a preview shows: PREVIEW_OUTPUTS_MAX. */
export const PREVIEW_OUTPUTS = 20;

/** Longest text of a preview: PREVIEW_TEXT_MAX_BYTES. */
export const PREVIEW_TEXT_BYTES = 64 * KIB;

/** Most stages in a chain: STAGE_DEPTH_MAX. */
export const STAGE_DEPTH = 20;

/** Most lists of a file that have stages: TREES_MAX. */
export const STAGE_LISTS = 100;

/** Most stages in the tree of a container: STAGES_MAX. */
export const STAGES = 500;

/** Most that the filters and names of a tree take together: STAGE_TEXTS_MAX_BYTES. */
export const STAGE_TEXTS_BYTES = MIB;

/** Longest name of a stage, in characters: STAGE_NAME_MAX_CHARS. */
export const STAGE_NAME_CHARS = SESSION_NAME_CHARS;

/** Longest JSON text or name in a change, except for a duplicate: CHANGE_TEXT_MAX_BYTES. */
export const CHANGE_TEXT_BYTES = LIMITS.rawEdit;

/** Most pending changes of a file: PENDING_CHANGES_MAX. */
export const PENDING_CHANGES = 100_000;

/** Most bulk changes that are pending in a file: BULK_CHANGES_MAX. */
export const BULK_CHANGES = 1_000;

/** Most memory for the pending changes of all files together: PENDING_MAX_BYTES. */
export const PENDING_BYTES = 512 * MIB;

/** Most entries in an answer to `change.list`: CHANGE_LIST_MAX. */
export const CHANGE_LIST = 1_000;

/** Most ids in `touched` of `changes.updated`: TOUCHED_IDS_MAX. */
export const TOUCHED_IDS = 1_000;

/** Most paths in `changed` of a record: CHANGED_PATHS_MAX. */
export const CHANGED_PATHS = 1_000;

/** Characters of `before` and `after` in a list of changes: CHANGE_TEXT_MAX_CHARS. */
export const CHANGE_TEXT_CHARS = 400;

/** Records that the preview of a bulk change shows: BULK_PREVIEW_RECORDS. */
export const BULK_PREVIEW = 3;

/** Most files that one tally names: TALLY_FILES_MAX. */
export const TALLY_FILES = 500;

/** Files of a tally that are counted at once: TALLY_FILES_AT_ONCE. */
export const TALLY_FILES_AT_ONCE = 8;
