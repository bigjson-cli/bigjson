// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: Back-references such as \1 are not supported */
export const backReferences: Text = /* @__PURE__ */ made(`Back-references such as \\1 are not supported`);

/** error: This text has an escape that JSON does not allow */
export const badEscape: Text = /* @__PURE__ */ made(`This text has an escape that JSON does not allow`);

/** error: Expected "and" or "or" before {source} */
export const expectedAndOrBefore = (source: string): Text => made(`Expected "and" or "or" before ${source}`);

/** error: Expected "and" or "or" before "{source}" */
export const expectedAndOrBeforeQuoted = (source: string): Text => made(`Expected "and" or "or" before "${source}"`);

/** error: Expected a field name after "." */
export const expectedFieldName: Text = /* @__PURE__ */ made(`Expected a field name after "."`);

/** error: Expected a field or a value */
export const expectedFieldOrValue: Text = /* @__PURE__ */ made(`Expected a field or a value`);

/** error: Expected a field path such as user.email */
export const expectedFieldPath: Text = /* @__PURE__ */ made(`Expected a field path such as user.email`);

/** error: Expected a type or format after "{after}" */
export const expectedKindAfter = (after: string): Text => made(`Expected a type or format after "${after}"`);

/** error: Expected a list such as ["a", "b"] after "in" */
export const expectedList: Text = /* @__PURE__ */ made(`Expected a list such as ["a", "b"] after "in"`);

/** error: Expected a position such as [0], or [*] */
export const expectedPosition: Text = /* @__PURE__ */ made(`Expected a position such as [0], or [*]`);

/** error: Expected a value after "{before}" */
export const expectedValueAfter = (before: string): Text => made(`Expected a value after "${before}"`);

/** error: Expected a value in the list */
export const expectedValueInList: Text = /* @__PURE__ */ made(`Expected a value in the list`);

/** error: The flag "{flag}" is not supported. Use i, m, s or x */
export const flagNotSupported = (flag: string): Text => made(`The flag "${flag}" is not supported. Use i, m, s or x`);

/** error: "{name}" is written {signature} */
export const functionSignature = (name: string, signature: string): Text => made(`"${name}" is written ${signature}`);

/** error: The filter history is full. Remove a starred filter first. */
export const historyFull: Text = /* @__PURE__ */ made(`The filter history is full. Remove a starred filter first.`);

/** error: Write ."{run}" for a field with a hyphen in its name, or put spaces around "-" to subtract */
export const hyphenInName = (run: string): Text => made(`Write ."${run}" for a field with a hyphen in its name, or put spaces around "-" to subtract`);

/** error: Look-around such as (?=…) is not supported */
export const lookAround: Text = /* @__PURE__ */ made(`Look-around such as (?=…) is not supported`);

/** error: "matches" needs a pattern such as /time ?out/i */
export const matchesNeedsPattern: Text = /* @__PURE__ */ made(`"matches" needs a pattern such as /time ?out/i`);

/** error: Missing "{sign}" */
export const missing = (sign: string): Text => made(`Missing "${sign}"`);

/** error: Missing closing quote */
export const missingQuote: Text = /* @__PURE__ */ made(`Missing closing quote`);

/** error: Missing closing "/" */
export const missingSlash: Text = /* @__PURE__ */ made(`Missing closing "/"`);

/** error: "{name}" needs a field name */
export const needsFieldName = (name: string): Text => made(`"${name}" needs a field name`);

/** error: "{name}" needs text, use "matches" for a pattern */
export const needsTextNotPattern = (name: string): Text => made(`"${name}" needs text, use "matches" for a pattern`);

/** error: This filter needs too much memory. Use fewer or simpler regular expressions. */
export const needsTooMuchMemory: Text = /* @__PURE__ */ made(`This filter needs too much memory. Use fewer or simpler regular expressions.`);

/** error: This condition is nested too deeply */
export const nestedTooDeeply: Text = /* @__PURE__ */ made(`This condition is nested too deeply`);

/** error: The open filters need too much memory. Clear one of them first. */
export const noRoom: Text = /* @__PURE__ */ made(`The open filters need too much memory. Clear one of them first.`);

/** error: "{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract */
export const notADateOrNumber = (run: string): Text => made(`"${run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract`);

/** error: "{source}" is not a real date */
export const notARealDate = (source: string): Text => made(`"${source}" is not a real date`);

/** error: This regular expression is not valid */
export const patternNotValid: Text = /* @__PURE__ */ made(`This regular expression is not valid`);

/** error: This regular expression is too large */
export const patternTooLarge: Text = /* @__PURE__ */ made(`This regular expression is too large`);

/** error: This filter is too long */
export const tooLong: Text = /* @__PURE__ */ made(`This filter is too long`);

/** error: This filter has more than {max:plain} regular expressions */
export const tooManyPatterns = (max: number): Text => made(`This filter has more than ${max} regular expressions`);

/** error: These stages have more than {max:plain} regular expressions */
export const tooManyStagePatterns = (max: number): Text => made(`These stages have more than ${max} regular expressions`);

/** error: Unexpected "{sign}" */
export const unexpected = (sign: string): Text => made(`Unexpected "${sign}"`);

/** error: Unknown field "{source}". Use {known} */
export const unknownField = (known: string, source: string): Text => made(`Unknown field "${source}". Use ${known}`);

/** error: Unknown function "{source}". */
export const unknownFunction = (source: string): Text => made(`Unknown function "${source}".`);

/** error: Unknown function "{source}". Did you mean "{meant}"? */
export const unknownFunctionMeant = (meant: string, source: string): Text => made(`Unknown function "${source}". Did you mean "${meant}"?`);

/** error: Unknown operator "{source}". */
export const unknownOperator = (source: string): Text => made(`Unknown operator "${source}".`);

/** error: Unknown operator "{source}". Did you mean "{meant}"? */
export const unknownOperatorMeant = (meant: string, source: string): Text => made(`Unknown operator "${source}". Did you mean "${meant}"?`);

/** error: Unknown type "{name}". */
export const unknownType = (name: string): Text => made(`Unknown type "${name}".`);

/** error: Unknown type "{name}". Did you mean "{meant}"? */
export const unknownTypeMeant = (meant: string, name: string): Text => made(`Unknown type "${name}". Did you mean "${meant}"?`);

/** error: This ")" has no matching "(" */
export const unmatchedParenthesis: Text = /* @__PURE__ */ made(`This ")" has no matching "("`);
