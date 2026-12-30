// Numbers of the design spec that the page needs. The names are those of
// `crates/bigjson-core/src/limits.rs`, and a test compares the values. Times are
// in milliseconds. What `hello` sends is not here, except for the two texts of a change.

/** The next window is asked for when fewer than this many screens of records are left on a side. */
export const UI_PREFETCH_SCREENS = 2;
/** Most records in the window cache. */
export const UI_WINDOW_CACHE_RECORDS = 3_000;
/** Characters of a closed record that are drawn without Wrap. */
export const UI_ONE_LINE_CHARS = 700;
/** The same with Wrap. */
export const UI_ONE_LINE_CHARS_WRAPPED = 6_000;
/** Time between two attempts to connect again. */
export const RECONNECT_INTERVAL = 1_000;
/** How long the page tries to connect again. */
export const RECONNECT_TIME_MAX = 5_000;
/** The first and the last part of a file that are hashed, each this many bytes long. */
export const IDENTITY_PART_BYTES = 64 * 1024;
/** The page sends what it shows to the session this long after the last change … */
export const SESSION_VIEW_DELAY = 2_000;
/** … but it leaves at least this time between two messages. */
export const SESSION_VIEW_INTERVAL = 5_000;
/** Containers of one file whose place a session remembers. */
export const SESSION_PLACES_MAX = 20;
/** Longest text of a query, in bytes. */
export const QUERY_MAX_BYTES = 256 * 1024;
/** Longest JSON text or name in a change, in bytes, except for a duplicate: `rawEdit` of `hello`. */
export const CHANGE_TEXT_MAX_BYTES = 1024 * 1024;
/** Largest record that can be duplicated, in bytes: `duplicate` of `hello`. */
export const DUPLICATE_MAX_BYTES = 16 * 1024 * 1024;
/** Largest record that filters, queries and bulk changes read, in bytes. */
export const TESTED_RECORD_MAX_BYTES = 64 * 1024 * 1024;
/** Most changes in an answer to `change.list`, the newest ones. */
export const CHANGE_LIST_MAX = 1_000;
