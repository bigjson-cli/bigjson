// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: Missing closing "`" */
export const missingBackquote: Text = /* @__PURE__ */ made(`Missing closing "\`"`);

/** error: Missing closing "* /" */
export const missingCommentEnd: Text = /* @__PURE__ */ made(`Missing closing "*/"`);

/** error: Missing closing quote */
export const missingQuote: Text = /* @__PURE__ */ made(`Missing closing quote`);

/** error: Missing closing "/" */
export const missingSlash: Text = /* @__PURE__ */ made(`Missing closing "/"`);

/** error: "{run}" is not a number. Write it as JSON does: 1, 0.5, 1e3 */
export const notANumber = (run: string): Text => made(`"${run}" is not a number. Write it as JSON does: 1, 0.5, 1e3`);

/** error: "{number}" is too large for a number */
export const numberTooLarge = (number: string): Text => made(`"${number}" is too large for a number`);

/** error: This regular expression is too large */
export const patternTooLarge: Text = /* @__PURE__ */ made(`This regular expression is too large`);

/** error: A text in quotes ends with its line. Write \n, or use backquotes */
export const textEndsWithLine: Text = /* @__PURE__ */ made(`A text in quotes ends with its line. Write \\n, or use backquotes`);

/** error: This query has more than {max:plain} regular expressions */
export const tooManyPatterns = (max: number): Text => made(`This query has more than ${max} regular expressions`);

/** error: Unexpected "{sign}" */
export const unexpected = (sign: string): Text => made(`Unexpected "${sign}"`);

/** error: This text has an escape that is not known */
export const unknownEscape: Text = /* @__PURE__ */ made(`This text has an escape that is not known`);
