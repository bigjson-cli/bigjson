// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: This text has an escape that JSON does not allow */
export const badEscape: Text = /* @__PURE__ */ made(`This text has an escape that JSON does not allow`);

/** error: Write ."{run}" for a field with a hyphen in its name, or put spaces around "-" to subtract */
export const hyphenInName = (run: string): Text => made(`Write ."${run}" for a field with a hyphen in its name, or put spaces around "-" to subtract`);

/** error: Missing closing quote */
export const missingQuote: Text = /* @__PURE__ */ made(`Missing closing quote`);

/** error: Missing closing "/" */
export const missingSlash: Text = /* @__PURE__ */ made(`Missing closing "/"`);

/** error: "{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract */
export const notADateOrNumber = (run: string): Text => made(`"${run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract`);

/** error: This filter has more than {max:plain} regular expressions */
export const tooManyPatterns = (max: number): Text => made(`This filter has more than ${max} regular expressions`);

/** error: Unexpected "{sign}" */
export const unexpected = (sign: string): Text => made(`Unexpected "${sign}"`);
