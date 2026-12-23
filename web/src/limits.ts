// Numbers of the design spec that `hello` does not send. The names are those of
// `crates/bigjson-core/src/limits.rs`, and a test compares the values. Times are
// in milliseconds.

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
