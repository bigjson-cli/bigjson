//! Every number that the design spec fixes: sizes, counts and times.
//!
//! No other Rust file of the workspace repeats one of these numbers. "Spec"
//! means `docs/superpowers/specs/2026-12-23-bigjson-design.md`, "Conditions
//! reference", "Queries reference" and "UI reference" the documents beside it.
//!
//! Sizes are in bytes and typed `u64`, like file offsets. Counts are `usize`
//! where they are the length of a list in memory, otherwise `u64`. "At most"
//! and "or fewer" include the number itself; "above" does not.
//!
//! The performance targets of spec section 18 are goals to measure, not
//! limits, so they are not here.

use std::time::Duration;

/// 1 KiB in bytes: a power of 1,024 (spec, "Words used here").
pub const KIB: u64 = 1024;
/// 1 MiB in bytes (spec, "Words used here").
pub const MIB: u64 = 1024 * KIB;
/// 1 GiB in bytes (spec, "Words used here").
pub const GIB: u64 = 1024 * MIB;

// ------------------------------------------------- opening a file, section 6

/// The first and the last part of a file that its identity hashes, each this
/// long. For a shorter file both hashes cover the whole file (spec section 6,
/// "Bytes and identity"). The page hashes the same parts of a dropped file
/// (spec section 14).
pub const IDENTITY_PART_BYTES: u64 = 64 * KIB;

/// The first bytes of a file that show a UTF-16 or UTF-32 file (spec section
/// 6, "Encoding and kind", step 1).
pub const ENCODING_PROBE_BYTES: u64 = 4;

/// How far from the start of a file the end of its first line is looked for,
/// to decide whether it is JSONL (spec section 6, "Encoding and kind").
pub const KIND_PROBE_BYTES: u64 = 64 * MIB;

// ------------------------------------------------------- the index, section 6

/// Size of one chunk of a JSONL file, and the least size of one chunk of a
/// container in a document (spec section 6, "JSONL index" and "Single JSON
/// document").
pub const CHUNK_BYTES: u64 = 4 * MIB;

/// The index keeps the offset of every record whose place is a multiple of
/// this (spec section 6, "JSONL index" and "Single JSON document").
pub const INDEX_STEP: u64 = 64;

/// A container inside a value that is larger than this is indexed by any pass
/// that reads the value (spec section 6, "Single JSON document").
pub const NESTED_INDEX_ABOVE_BYTES: u64 = 64 * MIB;

/// Files of this size or more have their index saved in the cache folder
/// (spec section 6, "Index cache").
pub const CACHED_INDEX_MIN_FILE_BYTES: u64 = 256 * MIB;

/// Most bytes that all saved indexes take together (spec section 6, "Index
/// cache").
pub const INDEX_CACHE_MAX_BYTES: u64 = GIB;

// --------------------------------------- how much of a record is sent, section 6

/// Longest one-line text of a record (spec section 6, "How much of a record is
/// sent").
pub const ONE_LINE_MAX_BYTES: u64 = 4 * KIB;

/// Largest record or value that is sent whole when it is opened (spec section
/// 6, "How much of a record is sent").
pub const WHOLE_TEXT_MAX_BYTES: u64 = MIB;

/// A value inside an opened record that is larger than this is sent as a stub
/// (spec section 6, "How much of a record is sent").
pub const STUB_ABOVE_BYTES: u64 = 256 * KIB;

/// Longest outline (spec section 6, "How much of a record is sent").
pub const OUTLINE_MAX_BYTES: u64 = MIB;

/// How much is shown of a text value that is too large to open (spec section
/// 6, "How much of a record is sent").
pub const BEGINNING_BYTES: u64 = 4 * KIB;

/// Largest record that is checked for validity just to draw it (spec section
/// 6, "How much of a record is sent").
pub const DRAW_CHECK_MAX_BYTES: u64 = MIB;

/// How many bytes after a syntax error in a document are shown (spec section
/// 6, "Broken records").
pub const SYNTAX_ERROR_CONTEXT_BYTES: u64 = 200;

// ----------------------------------------------------------- windows, section 7

/// Most records in one window (spec section 7).
pub const WINDOW_MAX_RECORDS: usize = 200;

/// A window is cut after this much text (spec section 7).
pub const WINDOW_MAX_TEXT_BYTES: u64 = 4 * MIB;

/// The UI asks for the next window when fewer than this many screens of
/// records are left on one side (spec section 7).
pub const UI_PREFETCH_SCREENS: usize = 2;

/// Most records that the UI keeps in its window cache (spec section 7).
pub const UI_WINDOW_CACHE_RECORDS: usize = 3_000;

// ---------------------------------------- conditions and the pass, section 8

/// A record above this size is not read by a filter or a schema check (spec
/// section 8, "Testing one record").
pub const TESTED_RECORD_MAX_BYTES: u64 = 64 * MIB;

/// Records above this size are tested one at a time (spec section 8, "Testing
/// one record").
pub const TESTED_ALONE_ABOVE_BYTES: u64 = 16 * MIB;

/// A record above this size is long: the filters hold only [`LONG_RECORDS_AT_ONCE`] of them
/// at one time, and so does an export, whatever the number of threads (spec section 8,
/// "Testing one record").
pub const LONG_RECORD_ABOVE_BYTES: u64 = CHUNK_BYTES;

/// See [`LONG_RECORD_ABOVE_BYTES`]. All large ones ([`TESTED_ALONE_ABOVE_BYTES`]) are
/// long too, so there is one of those and up to three others.
pub const LONG_RECORDS_AT_ONCE: usize = 4;

/// Processor cores that a pass leaves free. It uses at least one (spec
/// section 4).
pub const PASS_SPARE_CORES: usize = 1;

/// Equal parts of a container's bytes in which the density of matches is
/// counted (spec section 8, "The pass").
pub const DENSITY_PARTS: usize = 1_024;

/// Earlier results that are kept for each container, besides the current one
/// (spec section 8, "The pass").
pub const KEPT_EARLIER_RESULTS: usize = 2;

/// Memory for the kept results of all files together (spec section 8, "The
/// pass"). The spec writes MB, so this is decimal.
pub const KEPT_RESULTS_MAX_BYTES: u64 = 256_000_000;

/// Deepest nesting of parentheses, calls, `not` and unary minus in a condition
/// (Conditions reference, section 14.6).
pub const CONDITION_MAX_DEPTH: usize = 200;

/// Longest regular expression in a condition, between its slashes, unless it is made of
/// plain characters and `|` alone. As in a query. The limit for the compiled one does not
/// bound what is built before it (Conditions reference, section 14.6).
pub const CONDITION_PATTERN_MAX_BYTES: u64 = QUERY_PATTERN_MAX_BYTES;

/// Largest edit distance at which an error message still suggests a known word
/// (Conditions reference, section 12.3).
pub const HINT_MAX_DISTANCE: usize = 2;

// -------------------------------------------------- the field profile, section 8

/// Evenly spaced places at which a container is sampled (spec section 8,
/// "Field profile and suggestions").
pub const SAMPLE_PLACES: u64 = 200;

/// Most records read at one place (spec section 8, "Field profile and
/// suggestions").
pub const SAMPLE_RECORDS_PER_PLACE: usize = 100;

/// A place ends after this many bytes (spec section 8, "Field profile and
/// suggestions").
pub const SAMPLE_PLACE_MAX_BYTES: u64 = MIB;

/// A container under this size is indexed before its profile is taken (spec
/// section 8, "Field profile and suggestions").
pub const SAMPLE_AFTER_INDEX_UNDER_BYTES: u64 = 64 * MIB;

/// Most records in a sample. A small container with this many records or fewer
/// is read whole; the first sample of a large document has this many (spec
/// section 8, "Field profile and suggestions").
pub const SAMPLE_MAX_RECORDS: u64 = 20_000;

/// Values of one record that a profile looks at (spec section 8, "Field profile and
/// suggestions").
pub const SAMPLE_RECORD_MAX_VALUES: u64 = 100_000;

/// The high percentile of the numbers of a field (spec section 8, "Field
/// profile and suggestions").
pub const NUMBERS_PERCENTILE: f64 = 0.95;

/// The percentile of record sizes above which a record counts as very large
/// (spec section 8, "Field profile and suggestions").
pub const LARGE_RECORD_PERCENTILE: f64 = 0.99;

/// An object with this many members or fewer reports its members in the
/// profile (spec section 8, "Object containers").
pub const LISTED_MEMBERS_MAX: usize = 1_000;

/// Most frequent values that the profile lists for a field (Conditions
/// reference, section 13.3).
pub const TOP_VALUES_MAX: usize = 12;

/// Most fields that the completion offers behind a comparison (Conditions reference,
/// section 13.3).
pub const COMPLETED_FIELDS_MAX: usize = 50;

/// A field with more distinct sampled values than this lists none (UI
/// reference, section 5, "Suggestions").
pub const DISTINCT_VALUES_MAX: usize = 50;

/// Least share of a field's texts that fit a format for the profile to name it
/// (UI reference, section 5, "Suggestions").
pub const PROFILE_FORMAT_MIN_SHARE: f64 = 0.9;

// ------------------------------------------------------ schema check, section 9

/// Violation kinds that are counted separately (spec section 9).
pub const VIOLATION_KINDS_MAX: usize = 1_000;

/// Longest text of a schema, as of a filter (spec section 20).
pub const SCHEMA_MAX_BYTES: u64 = MIB;

/// Most regular expressions in a schema, as in a filter (spec section 20).
pub const SCHEMA_PATTERNS_MAX: usize = 100;

/// Longest regular expression in a schema. The limit for the compiled one does not bound
/// what is built before it (Schema reference, "Limits").
pub const SCHEMA_PATTERN_MAX_BYTES: u64 = 8 * KIB;

/// Most bytes of all regular expressions of a schema together: they stay in memory, compiled.
pub const SCHEMA_PATTERNS_MAX_BYTES: u64 = 16 * KIB;

/// What a value in the text of a schema takes at most in memory, as a guess for the room that
/// a schema needs before it is read.
pub const SCHEMA_VALUE_BYTES: u64 = 384;

/// Most steps of work on one record, beside [`SCHEMA_STEPS_PER_VALUE`] (spec section 20).
pub const SCHEMA_MAX_STEPS: u64 = 10_000_000;

/// So many more steps for each value of the record.
pub const SCHEMA_STEPS_PER_VALUE: u64 = 10;

/// Most work of all searches with regular expressions in one record, in units of its own beside
/// the steps (Schema reference, "Limits").
pub const SCHEMA_SEARCH_MAX_UNITS: u64 = 100_000_000;

/// So many steps is a text that is compiled for the format `regex` (Schema reference,
/// "Formats").
pub const SCHEMA_REGEX_FORMAT_STEPS: u64 = 1_000_000;

/// Most values in a record that is checked: texts, numbers, lists and so on (spec section
/// 20). Each takes 24 bytes while it is checked.
pub const SCHEMA_VALUES_MAX: usize = 4_000_000;

/// Deepest that schemas are applied inside each other (Schema reference, "Limits").
pub const SCHEMA_CHECK_MAX_DEPTH: usize = 1_000;

/// Longest name of a kind that is counted separately, in bytes (Schema reference, "Kinds").
pub const VIOLATION_KIND_MAX_BYTES: usize = 256;

/// Longest kind that a request or a state may name: the longest name of a kind, and its
/// keyword behind it.
pub const VIOLATION_KIND_ASKED_MAX_BYTES: usize = 512;

/// Most kinds that are noted for one record. The others count as "other kinds".
pub const KINDS_PER_RECORD_MAX: usize = VIOLATION_KINDS_MAX;

/// Longest message of a violation, in characters (Schema reference, "Messages").
pub const VIOLATION_MESSAGE_MAX_CHARS: usize = 400;

/// Longest path of a violation that is sent, as the bytes of its names. A longer one ends
/// earlier (spec section 12).
pub const VIOLATION_PATH_MAX_BYTES: usize = 4 * 1_024;

/// Most violations listed for one record (spec section 12, "Requests").
pub const VIOLATIONS_PER_RECORD_MAX: usize = 20;

/// Most bytes of records that a window reads again to say why they break the schema
/// (spec section 12, "Rules for windows").
pub const EXPLAINED_MAX_BYTES: u64 = 32 * MIB;

/// Most steps of that work for all rows of a window together.
pub const EXPLAINED_MAX_STEPS: u64 = 100_000_000;

/// Least share of the sampled values that have a type for an inferred schema
/// to name that type alone (spec section 9).
pub const INFERRED_TYPE_MIN_SHARE: f64 = 0.99;

/// Most distinct sampled texts for an inferred `enum` (spec section 9).
pub const INFERRED_ENUM_MAX_VALUES: usize = 12;

/// Longest text in an inferred `enum`, in characters (Schema reference, section 12).
pub const INFERRED_TEXT_MAX_CHARS: usize = 200;

/// Least share of the sampled values that fit a format for an inferred
/// `format` (spec section 9).
pub const INFERRED_FORMAT_MIN_SHARE: f64 = 0.99;

// ---------------------------------------------------------- editing, section 10

/// Largest record that can be edited as raw text (spec section 10, "The
/// overlay").
pub const RAW_EDIT_MAX_BYTES: u64 = MIB;

/// Largest record that can be duplicated (spec section 10, "The overlay").
pub const DUPLICATE_MAX_BYTES: u64 = 16 * MIB;

/// Records shown before and after in the dialog of a bulk change (spec section
/// 10, "Bulk changes").
pub const BULK_PREVIEW_RECORDS: usize = 3;

/// Longest JSON text or name in a change, except for a duplicate: as a raw edit.
pub const CHANGE_TEXT_MAX_BYTES: u64 = RAW_EDIT_MAX_BYTES;

/// Most pending changes of a file. A bulk change is one.
pub const PENDING_CHANGES_MAX: usize = 100_000;

/// Most bulk changes that are pending in a file.
pub const BULK_CHANGES_MAX: usize = 1_000;

/// Most bytes around a change that a save compares with those of the moment at which the
/// change was made.
pub const SEEN_MAX_BYTES: u64 = 4 * KIB;

/// Most memory for the pending changes of all files together, those for undo and redo
/// included.
pub const PENDING_MAX_BYTES: u64 = 512 * MIB;

/// Most entries in an answer to `change.list`, the newest ones.
pub const CHANGE_LIST_MAX: usize = 1_000;

/// Most ids in `touched` of `changes.updated`. With more it is `null`.
pub const TOUCHED_IDS_MAX: usize = 1_000;

/// Most paths in `changed` of a record. With more, the record as a whole counts as changed.
pub const CHANGED_PATHS_MAX: usize = 1_000;

/// A record with more changed places inside can be shown as a row, and not opened.
pub const CURRENT_SPLICES_MAX: usize = 1_000_000;

// ---------------------------------------------- server and protocol, section 12

/// First port that is tried without `--port` (spec section 12, "Start"). Not 4190: Firefox
/// and Safari refuse it.
pub const FIRST_PORT: u16 = 4191;

/// Last port that is tried without `--port` (spec section 12, "Start").
pub const LAST_PORT: u16 = 4290;

/// Length of the random access token: 128 bits (spec section 12, "Access").
pub const TOKEN_BYTES: usize = 16;

/// Longest message on the WebSocket (spec section 12, "Transport").
pub const MESSAGE_MAX_BYTES: u64 = 40 * MIB;

/// How long the link of a download works (spec section 12, "Transport").
pub const DOWNLOAD_LIFETIME: Duration = Duration::from_secs(60);

/// Most paths in an answer to `fs.complete` (spec section 12, "Requests").
pub const PATH_COMPLETIONS_MAX: usize = 20;

/// Most entries in an answer to `fs.list` (spec section 12, "Requests").
pub const FOLDER_ENTRIES_MAX: usize = 10_000;

/// Most record ids in `keep` of a `view.hint` (spec section 12, "Requests").
pub const KEPT_IDS_MAX: usize = 1_000;

/// Largest record or value that is sent whole for copying (spec section 12,
/// "Requests", `full`; section 15, "Other rules").
pub const COPY_MAX_BYTES: u64 = 16 * MIB;

/// `before` and `after` in `change.list` are cut after this many characters
/// (spec section 12, "Requests").
pub const CHANGE_TEXT_MAX_CHARS: usize = 400;

/// Most events of one kind in a second, for `index.progress` and `view.count`
/// (spec section 12, "Events").
pub const PROGRESS_EVENTS_PER_SECOND: u32 = 10;

/// Recent files that are remembered (spec section 12, "Preferences").
pub const RECENT_FILES_MAX: usize = 20;

/// Filters that the history keeps, starred ones not counted (spec section 12,
/// "Preferences").
pub const FILTER_HISTORY_MAX: usize = 200;

// ---------------------------------------------------- opening files, section 14

/// How long the server looks for a dropped file (spec section 14).
pub const LOCATE_TIME_MAX: Duration = Duration::from_secs(2);

/// Folder levels searched below the folder in which bigjson was started (spec
/// section 14).
pub const LOCATE_DEPTH_START_FOLDER: usize = 4;

/// Folder levels searched below Downloads, Desktop and Documents (spec section
/// 14).
pub const LOCATE_DEPTH_USER_FOLDERS: usize = 3;

/// Age at which an uploaded copy is deleted: 7 days (spec section 14).
pub const UPLOADED_COPY_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Longest name that is kept for an uploaded copy, for display (spec section
/// 12, "Transport").
pub const COPY_NAME_MAX_BYTES: usize = 255;

// --------------------------------------- the command line, sections 13 and 14

/// Files that a manifest, folders and a list of paths may name together without
/// `--yes` (spec section 13, "Several files at once").
pub const SOURCE_FILES_UNASKED_MAX: usize = 100;

/// The same with `--yes`. Each open file keeps a handle (spec section 13).
pub const SOURCE_FILES_MAX: usize = 500;

/// Largest manifest, and largest list of paths (spec section 13).
pub const SOURCE_LIST_MAX_BYTES: u64 = 4 * MIB;

/// File handles that are kept back while the files of the command line are
/// opened (spec section 13).
pub const RESERVED_HANDLES: usize = 64;

/// Files of the command line that cannot be opened, of which the first tab is
/// told one by one (spec section 12, "Events").
pub const START_FAILURES_TOLD: usize = 3;

/// How much of standard input is read at once (spec section 14, "Standard
/// input").
pub const PIPE_PART_BYTES: u64 = 64 * KIB;

/// Longest first line of standard input that decides its kind before the end
/// (spec section 14, "Standard input").
pub const PIPE_FIRST_LINE_MAX_BYTES: u64 = 4 * MIB;

/// How long the start waits until standard input can be shown (spec section 14,
/// "Standard input").
pub const PIPE_START_WAIT: Duration = Duration::from_secs(1);

// ------------------------------------------------------- sessions, section 14a

/// A file of this size or more has its record index saved in its session, and so has
/// a container of this size in a document (spec section 6, "Index cache").
pub const SESSION_INDEX_MIN_FILE_BYTES: u64 = MIB;

/// Least time between two saves of the index of a file that keeps growing (spec
/// section 6, "Index cache").
pub const SESSION_INDEX_SAVE_INTERVAL: Duration = Duration::from_secs(60);

/// Longest name of a session, in characters (spec section 14a).
pub const SESSION_NAME_MAX_CHARS: usize = 64;

/// Most files of a session: as many as can be given at once, because each keeps a
/// handle (spec section 20).
pub const SESSION_FILES_MAX: usize = SOURCE_FILES_MAX;

/// Largest state of a session (spec section 20).
pub const SESSION_STATE_MAX_BYTES: u64 = 64 * MIB;

/// Containers of one file whose place a session remembers (spec section 14a).
pub const SESSION_PLACES_MAX: usize = 20;

/// Most time until a change of the files, the name, the indexes or the history of a
/// session is written (spec section 14a).
pub const SESSION_WRITE_DELAY: Duration = Duration::from_secs(1);

/// Least time between two writes of what is on the screen (spec section 14a).
pub const SESSION_VIEW_INTERVAL: Duration = Duration::from_secs(5);

/// The page sends what it shows this long after the last change (spec section 12).
pub const SESSION_VIEW_DELAY: Duration = Duration::from_secs(2);

/// A folder of a new session that nobody has changed for this long was left behind by a
/// crash (spec section 14a).
pub const SESSION_LEFTOVER_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// A session that was not opened for this long has unused indexes (spec section 14a).
pub const SESSION_UNUSED_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);

// --------------------------------------------------- field indexes, section 8a

/// Smallest container whose fields can be indexed (spec section 8a).
pub const FIELD_INDEX_MIN_BYTES: u64 = 256 * MIB;

/// Most indexed fields of one container (spec section 8a).
pub const FIELD_INDEXES_MAX: usize = 16;

/// Most bytes that all field indexes take together. The spec writes GB, so this is
/// decimal (spec section 8a).
pub const FIELD_INDEXES_MAX_BYTES: u64 = 50_000_000_000;

/// A longer JSON text of a value is not kept in an index (spec section 8a).
pub const FIELD_VALUE_MAX_BYTES: usize = 1_024;

/// An index that takes more than this share of the chunks it covers is given up,
/// once it covers [`FIELD_INDEX_MIN_CHUNKS`] (spec section 8a).
pub const FIELD_INDEX_MAX_SHARE: f64 = 0.5;

/// Fewest chunks after which an index can be given up for its size (spec section
/// 8a).
pub const FIELD_INDEX_MIN_CHUNKS: u64 = 64;

/// Fields that a view names in `unindexed` (spec section 12).
pub const UNINDEXED_FIELDS_MAX: usize = 4;

// --------------------------------------------------------- queries, section 11a

/// Longest text of a query (Queries reference, "Limits").
pub const QUERY_MAX_BYTES: u64 = 256 * KIB;

/// Deepest nesting of a query (Queries reference, "Limits").
pub const QUERY_MAX_DEPTH: usize = 200;

/// Most regular expressions in a query. Each can need 10 MiB (Queries reference,
/// "Limits").
pub const QUERY_PATTERNS_MAX: usize = 16;

/// Longest regular expression in a query, between its slashes (Queries reference,
/// "Limits"). The limit for the compiled one does not bound what is built before it.
pub const QUERY_PATTERN_MAX_BYTES: u64 = 8 * KIB;

/// Most steps of work on one record (spec section 11a; Queries reference, "Limits").
pub const QUERY_MAX_STEPS: u64 = 10_000_000;

/// Most bytes that the outputs of one record take, as they are written (spec section
/// 11a).
pub const QUERY_OUTPUT_MAX_BYTES: u64 = 64 * MIB;

/// Deepest nesting of a value that a query makes (Queries reference, "Limits").
pub const QUERY_VALUE_MAX_DEPTH: usize = 1_000;

/// Most fields in a query that is made from the field profile (spec section 11a,
/// "Formats").
pub const QUERY_FIELDS_MAX: usize = 1_000;

/// Most columns of a table (Queries reference, "Tables").
pub const QUERY_COLUMNS_MAX: usize = 10_000;

/// Longest names of all columns of a table together (Queries reference, "Tables").
pub const QUERY_COLUMN_NAMES_MAX_BYTES: u64 = 4 * MIB;

/// Records of a view that a preview looks at (spec section 11a, "Protocol").
pub const PREVIEW_RECORDS_MAX: u64 = 1_000;

/// Outputs that a preview shows (spec section 20).
pub const PREVIEW_OUTPUTS_MAX: u64 = 20;

/// Longest text of a preview (spec section 20).
pub const PREVIEW_TEXT_MAX_BYTES: u64 = 64 * KIB;

/// Queries that the history keeps, starred ones not counted (spec section 12,
/// "Preferences").
pub const QUERY_HISTORY_MAX: usize = FILTER_HISTORY_MAX;

// ---------------------------------------------------------- stages, section 8b

/// Most stages in a chain, from the top to the last one (spec section 8b).
pub const STAGE_DEPTH_MAX: usize = 20;

/// Most stages in the tree of one container (spec section 8b).
pub const STAGES_MAX: usize = 500;

/// Most that the filters and names of one tree take together. The spec fixes none; it is
/// as much as one filter may have, so a chain always fits into one.
pub const STAGE_TEXTS_MAX_BYTES: u64 = MIB;

/// Longest name of a stage, in characters: as that of a session.
pub const STAGE_NAME_MAX_CHARS: usize = SESSION_NAME_MAX_CHARS;

// ------------------------------------------- the simple view, plan of 2026-12-30

/// Nodes of the tree of a filter. A longer one has none.
pub const FORM_NODES_MAX: usize = 500;

/// Files that one tally names.
pub const TALLY_FILES_MAX: usize = 500;

/// Files of a tally that are counted at once. A small file is one chunk, which one thread
/// tests, so one after the other would leave the other threads without work.
pub const TALLY_FILES_AT_ONCE: usize = 8;

/// Time between two messages of one tally.
pub const TALLY_INTERVAL: Duration = Duration::from_millis(120);

/// Files in view with something in them that are opened before they are on the screen.
pub const UI_FILES_AHEAD: usize = 8;

/// Views that the page keeps for files in view. Each has up to `UI_WINDOW_CACHE_RECORDS`.
pub const UI_VIEWS_KEPT: usize = 24;

/// Steps that the draft of the filter popup can take back.
pub const UI_FILTER_STEPS: usize = 200;

// --------------------------------------------------------------- UI, section 15

/// Characters of the one-line text that the UI draws without Wrap (spec
/// section 15, "Where the product differs from the preview").
pub const UI_ONE_LINE_CHARS: usize = 700;

/// The same with Wrap (spec section 15).
pub const UI_ONE_LINE_CHARS_WRAPPED: usize = 6_000;

/// Time between two attempts of the page to connect again (spec section 15,
/// "Other rules").
pub const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);

/// How long the page tries to connect again (spec section 15, "Other rules").
pub const RECONNECT_TIME_MAX: Duration = Duration::from_secs(5);
