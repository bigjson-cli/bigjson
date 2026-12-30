// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** part: a value of each item, added */
export const addsUp: Text = /* @__PURE__ */ made(`a value of each item, added`);

/** error: Back-references such as \1 are not supported */
export const backReferences: Text = /* @__PURE__ */ made(`Back-references such as \\1 are not supported`);

/** error: This text has an escape that JSON does not allow */
export const badEscape: Text = /* @__PURE__ */ made(`This text has an escape that JSON does not allow`);

/** part: both must pass */
export const bothMustPass: Text = /* @__PURE__ */ made(`both must pass`);

/** part: either may pass */
export const eitherMayPass: Text = /* @__PURE__ */ made(`either may pass`);

/** part: every item passes */
export const everyElement: Text = /* @__PURE__ */ made(`every item passes`);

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

/** part: false for broken records */
export const falseForBroken: Text = /* @__PURE__ */ made(`false for broken records`);

/** part: the field is absent */
export const fieldAbsent: Text = /* @__PURE__ */ made(`the field is absent`);

/** part: the field is present */
export const fieldPresent: Text = /* @__PURE__ */ made(`the field is present`);

/** error: The flag "{flag}" is not supported. Use i, m, s or x. */
export const flagNotSupported = (flag: string): Text => made(`The flag "${flag}" is not supported. Use i, m, s or x.`);

/** error: "{name}" is written {signature} */
export const functionSignature = (name: string, signature: string): Text => made(`"${name}" is written ${signature}`);

/** error: The filter history is full. Remove a starred filter first. */
export const historyFull: Text = /* @__PURE__ */ made(`The filter history is full. Remove a starred filter first.`);

/** part: how many items pass */
export const howManyElements: Text = /* @__PURE__ */ made(`how many items pass`);

/** error: Write ."{run}" for a field with a hyphen in its name, or put spaces around "-" to subtract */
export const hyphenInName = (run: string): Text => made(`Write ."${run}" for a field with a hyphen in its name, or put spaces around "-" to subtract`);

/** part: the JSON inside a text */
export const jsonInText: Text = /* @__PURE__ */ made(`the JSON inside a text`);

/** part: JSON type name */
export const jsonTypeName: Text = /* @__PURE__ */ made(`JSON type name`);

/** part: length of text, array, object */
export const lengthOf: Text = /* @__PURE__ */ made(`length of text, array, object`);

/** error: Look-around such as (?=…) is not supported */
export const lookAround: Text = /* @__PURE__ */ made(`Look-around such as (?=…) is not supported`);

/** part: text in lower case */
export const lowerCase: Text = /* @__PURE__ */ made(`text in lower case`);

/** error: "matches" needs a regular expression such as /time ?out/i */
export const matchesNeedsPattern: Text = /* @__PURE__ */ made(`"matches" needs a regular expression such as /time ?out/i`);

/** part: maximum */
export const maximum: Text = /* @__PURE__ */ made(`maximum`);

/** part: median */
export const median: Text = /* @__PURE__ */ made(`median`);

/** part: the key, in an object */
export const memberName: Text = /* @__PURE__ */ made(`the key, in an object`);

/** part: minimum */
export const minimum: Text = /* @__PURE__ */ made(`minimum`);

/** error: Missing "{sign}" */
export const missing = (sign: string): Text => made(`Missing "${sign}"`);

/** error: Missing closing quote */
export const missingQuote: Text = /* @__PURE__ */ made(`Missing closing quote`);

/** error: Missing closing "/" */
export const missingSlash: Text = /* @__PURE__ */ made(`Missing closing "/"`);

/** error: "{name}" needs a field name */
export const needsFieldName = (name: string): Text => made(`"${name}" needs a field name`);

/** error: "{name}" needs a text. Use "matches" for a regular expression. */
export const needsTextNotPattern = (name: string): Text => made(`"${name}" needs a text. Use "matches" for a regular expression.`);

/** error: This filter needs too much memory. Use fewer or simpler regular expressions. */
export const needsTooMuchMemory: Text = /* @__PURE__ */ made(`This filter needs too much memory. Use fewer or simpler regular expressions.`);

/** error: This filter has too many levels */
export const nestedTooDeeply: Text = /* @__PURE__ */ made(`This filter has too many levels`);

/** error: The open filters need too much memory. Clear one of them first. */
export const noRoom: Text = /* @__PURE__ */ made(`The open filters need too much memory. Clear one of them first.`);

/** error: "{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract. */
export const notADateOrNumber = (run: string): Text => made(`"${run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract.`);

/** error: "{source}" is not a real date */
export const notARealDate = (source: string): Text => made(`"${source}" is not a real date`);

/** error: "{name}" stands only inside {functions} and {last} */
export const onlyInItems = (functions: string, last: string, name: string): Text => made(`"${name}" stands only inside ${functions} and ${last}`);

/** part: at least */
export const opAtLeast: Text = /* @__PURE__ */ made(`at least`);

/** part: at most */
export const opAtMost: Text = /* @__PURE__ */ made(`at most`);

/** part: begins with */
export const opBeginsWith: Text = /* @__PURE__ */ made(`begins with`);

/** part: ends with */
export const opEndsWith: Text = /* @__PURE__ */ made(`ends with`);

/** part: greater than */
export const opGreater: Text = /* @__PURE__ */ made(`greater than`);

/** part: holds */
export const opHolds: Text = /* @__PURE__ */ made(`holds`);

/** part: is not */
export const opIsNot: Text = /* @__PURE__ */ made(`is not`);

/** part: is null */
export const opIsNull: Text = /* @__PURE__ */ made(`is null`);

/** part: is one of */
export const opIsOneOf: Text = /* @__PURE__ */ made(`is one of`);

/** part: less than */
export const opLess: Text = /* @__PURE__ */ made(`less than`);

/** part: type or format */
export const opTypeOrFormat: Text = /* @__PURE__ */ made(`type or format`);

/** part: p95 */
export const p95: Text = /* @__PURE__ */ made(`p95`);

/** error: This regular expression is not valid */
export const patternNotValid: Text = /* @__PURE__ */ made(`This regular expression is not valid`);

/** error: This regular expression is too large */
export const patternTooLarge: Text = /* @__PURE__ */ made(`This regular expression is too large`);

/** part: position, from 0 */
export const positionFrom0: Text = /* @__PURE__ */ made(`position, from 0`);

/** part: readable records */
export const readableRecords: Text = /* @__PURE__ */ made(`readable records`);

/** part: some item passes */
export const someElement: Text = /* @__PURE__ */ made(`some item passes`);

/** part: a text as a number */
export const textAsNumber: Text = /* @__PURE__ */ made(`a text as a number`);

/** error: This filter is too long */
export const tooLong: Text = /* @__PURE__ */ made(`This filter is too long`);

/** error: This filter has more than {max:number} regular expressions */
export const tooManyPatterns = (max: number): Text => made(`This filter has more than ${formatCount(max)} regular expressions`);

/** error: These stages have more than {max:number} regular expressions */
export const tooManyStagePatterns = (max: number): Text => made(`These stages have more than ${formatCount(max)} regular expressions`);

/** part: arr */
export const typeArr: Text = /* @__PURE__ */ made(`arr`);

/** part: bool */
export const typeBool: Text = /* @__PURE__ */ made(`bool`);

/** part: int */
export const typeInt: Text = /* @__PURE__ */ made(`int`);

/** part: mix */
export const typeMix: Text = /* @__PURE__ */ made(`mix`);

/** part: null */
export const typeNull: Text = /* @__PURE__ */ made(`null`);

/** part: num */
export const typeNum: Text = /* @__PURE__ */ made(`num`);

/** part: obj */
export const typeObj: Text = /* @__PURE__ */ made(`obj`);

/** part: str */
export const typeStr: Text = /* @__PURE__ */ made(`str`);

/** error: Unexpected "{sign}" */
export const unexpected = (sign: string): Text => made(`Unexpected "${sign}"`);

/** error: Unknown field "{source}". Use {known}. */
export const unknownField = (known: string, source: string): Text => made(`Unknown field "${source}". Use ${known}.`);

/** error: Unknown function "{source}" */
export const unknownFunction = (source: string): Text => made(`Unknown function "${source}"`);

/** error: Unknown function "{source}". Did you mean "{meant}"? */
export const unknownFunctionMeant = (meant: string, source: string): Text => made(`Unknown function "${source}". Did you mean "${meant}"?`);

/** error: Unknown operator "{source}" */
export const unknownOperator = (source: string): Text => made(`Unknown operator "${source}"`);

/** error: Unknown operator "{source}". Did you mean "{meant}"? */
export const unknownOperatorMeant = (meant: string, source: string): Text => made(`Unknown operator "${source}". Did you mean "${meant}"?`);

/** error: Unknown type "{name}" */
export const unknownType = (name: string): Text => made(`Unknown type "${name}"`);

/** error: Unknown type "{name}". Did you mean "{meant}"? */
export const unknownTypeMeant = (meant: string, name: string): Text => made(`Unknown type "${name}". Did you mean "${meant}"?`);

/** error: This ")" has no matching "(" */
export const unmatchedParenthesis: Text = /* @__PURE__ */ made(`This ")" has no matching "("`);

/** part: text in upper case */
export const upperCase: Text = /* @__PURE__ */ made(`text in upper case`);

/** part: a value as text */
export const valueAsText: Text = /* @__PURE__ */ made(`a value as text`);

/** part: the whole record */
export const wholeRecord: Text = /* @__PURE__ */ made(`the whole record`);
