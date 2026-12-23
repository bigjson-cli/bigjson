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

/** Longest one-line text: ONE_LINE_MAX_BYTES. */
export const ONE_LINE_BYTES = 4 * KIB;

/** A window is cut after this much text: WINDOW_MAX_TEXT_BYTES. */
export const WINDOW_TEXT_BYTES = 4 * MIB;

/** Largest record that is checked for validity just to draw it: DRAW_CHECK_MAX_BYTES. */
export const DRAW_CHECK_BYTES = MIB;
