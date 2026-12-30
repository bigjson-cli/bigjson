// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** error: Unexpected "{source}" after the end of the query */
export const afterTheEnd = (source: string): Text => made(`Unexpected "${source}" after the end of the query`);

/** error: The names of these columns are too long */
export const columnNamesTooLong: Text = /* @__PURE__ */ made(`The names of these columns are too long`);

/** error: Put ( ) around one of the comparisons */
export const comparisonsNeedParentheses: Text = /* @__PURE__ */ made(`Put ( ) around one of the comparisons`);

/** error: "$" stands only at the start. Inside a function use its name, such as r. */
export const dollarOnlyAtStart: Text = /* @__PURE__ */ made(`"$" stands only at the start. Inside a function use its name, such as r.`);

/** error: Put ( ) around "??" or around "{other}" */
export const elseNeedsParentheses = (other: string): Text => made(`Put ( ) around "??" or around "${other}"`);

/** error: Expected a function such as r => r.id */
export const expectedFunction: Text = /* @__PURE__ */ made(`Expected a function such as r => r.id`);

/** error: Expected a name after "." */
export const expectedName: Text = /* @__PURE__ */ made(`Expected a name after "."`);

/** error: Expected a query such as $.map(r => r.id) */
export const expectedQuery: Text = /* @__PURE__ */ made(`Expected a query such as $.map(r => r.id)`);

/** error: Expected .filter(…), .map(…) or .flatMap(…) */
export const expectedStep: Text = /* @__PURE__ */ made(`Expected .filter(…), .map(…) or .flatMap(…)`);

/** error: Expected a value after "{before}" */
export const expectedValueAfter = (before: string): Text => made(`Expected a value after "${before}"`);

/** error: The names of these fields are too long for one query. Write a query with those that you want. */
export const fieldNamesTooLong: Text = /* @__PURE__ */ made(`The names of these fields are too long for one query. Write a query with those that you want.`);

/** error: The fields of these records are not known. Write a query that ends in {{…}} with fixed names. */
export const fieldsUnknown: Text = /* @__PURE__ */ made(`The fields of these records are not known. Write a query that ends in {…} with fixed names.`);

/** error: The names in an object are fixed. Use Object.fromEntries for others. */
export const fixedNames: Text = /* @__PURE__ */ made(`The names in an object are fixed. Use Object.fromEntries for others.`);

/** error: A function can stand only in map, flatMap and reduce */
export const functionOnlyInShaping: Text = /* @__PURE__ */ made(`A function can stand only in map, flatMap and reduce`);

/** error: "{name}" is written {signature} */
export const functionSignature = (name: string, signature: string): Text => made(`"${name}" is written ${signature}`);

/** error: The query history is full. Remove a starred query first. */
export const historyFull: Text = /* @__PURE__ */ made(`The query history is full. Remove a starred query first.`);

/** error: "is" needs a type in quotes, such as "string" */
export const isNeedsType: Text = /* @__PURE__ */ made(`"is" needs a type in quotes, such as "string"`);

/** error: "{word}" cannot be a name */
export const keptName = (word: string): Text => made(`"${word}" cannot be a name`);

/** error: Missing "{sign}" */
export const missing = (sign: string): Text => made(`Missing "${sign}"`);

/** error: Missing closing "`" */
export const missingBackquote: Text = /* @__PURE__ */ made(`Missing closing "\`"`);

/** error: Missing closing "* /" */
export const missingCommentEnd: Text = /* @__PURE__ */ made(`Missing closing "*/"`);

/** error: Missing closing quote */
export const missingQuote: Text = /* @__PURE__ */ made(`Missing closing quote`);

/** error: Missing closing "/" */
export const missingSlash: Text = /* @__PURE__ */ made(`Missing closing "/"`);

/** part: item */
export const nameItem: Text = /* @__PURE__ */ made(`item`);

/** part: position */
export const namePosition: Text = /* @__PURE__ */ made(`position`);

/** part: record */
export const nameRecord: Text = /* @__PURE__ */ made(`record`);

/** part: result so far */
export const nameResult: Text = /* @__PURE__ */ made(`result so far`);

/** error: This function has the name "{word}" twice */
export const nameTwice = (word: string): Text => made(`This function has the name "${word}" twice`);

/** error: This query is nested too deeply */
export const nestedTooDeeply: Text = /* @__PURE__ */ made(`This query is nested too deeply`);

/** error: "{name}" is no step. The steps are filter, map and flatMap, and each works on one record by itself. */
export const noStep = (name: string): Text => made(`"${name}" is no step. The steps are filter, map and flatMap, and each works on one record by itself.`);

/** error: "{run}" is not a number. Write it as JSON does: 1, 0.5 or 1e3. */
export const notANumber = (run: string): Text => made(`"${run}" is not a number. Write it as JSON does: 1, 0.5 or 1e3.`);

/** error: Nothing can be set in a query. Use == to compare. */
export const nothingIsSet: Text = /* @__PURE__ */ made(`Nothing can be set in a query. Use == to compare.`);

/** error: "{number}" is too large for a number */
export const numberTooLarge = (number: string): Text => made(`"${number}" is too large for a number`);

/** error: Put ( ) around the object: r => ({{ … }}) */
export const objectNeedsParentheses: Text = /* @__PURE__ */ made(`Put ( ) around the object: r => ({ … })`);

/** error: A regular expression can stand only in /…/.test(text) */
export const patternOnlyInTest: Text = /* @__PURE__ */ made(`A regular expression can stand only in /…/.test(text)`);

/** error: This regular expression is too large */
export const patternTooLarge: Text = /* @__PURE__ */ made(`This regular expression is too large`);

/** error: A function takes plain names, such as r => r.id */
export const plainNames: Text = /* @__PURE__ */ made(`A function takes plain names, such as r => r.id`);

/** error: "{word}" needs a name here, such as {{{short}: {word}}} */
export const shortMemberNeedsName = (short: string, word: string): Text => made(`"${word}" needs a name here, such as {${short}: ${word}}`);

/** label: Start from the fields */
export const startFromFields: Text = /* @__PURE__ */ made(`Start from the fields`);

/** error: "{word}" is not part of this language: a query has no statements */
export const statement = (word: string): Text => made(`"${word}" is not part of this language: a query has no statements`);

/** error: A table needs a query that ends in {{…}} with fixed names */
export const tableNeedsObject: Text = /* @__PURE__ */ made(`A table needs a query that ends in {…} with fixed names`);

/** error: This function takes one or two names: the item and its position */
export const takesItemNames: Text = /* @__PURE__ */ made(`This function takes one or two names: the item and its position`);

/** error: This function takes one name */
export const takesOneName: Text = /* @__PURE__ */ made(`This function takes one name`);

/** error: This function takes two or three names: the result so far, the item and its position */
export const takesResultNames: Text = /* @__PURE__ */ made(`This function takes two or three names: the result so far, the item and its position`);

/** error: "test" is written /…/.test(s) */
export const testIsWritten: Text = /* @__PURE__ */ made(`"test" is written /…/.test(s)`);

/** error: A text in quotes ends with its line. Write \n, or use backquotes. */
export const textEndsWithLine: Text = /* @__PURE__ */ made(`A text in quotes ends with its line. Write \\n, or use backquotes.`);

/** error: This query is too long */
export const tooLong: Text = /* @__PURE__ */ made(`This query is too long`);

/** error: A table can have at most 10,000 columns */
export const tooManyColumns: Text = /* @__PURE__ */ made(`A table can have at most 10,000 columns`);

/** error: These records have more than 1,000 fields. Write a query with those that you want. */
export const tooManyFields: Text = /* @__PURE__ */ made(`These records have more than 1,000 fields. Write a query with those that you want.`);

/** error: This query has more than {max:number} regular expressions */
export const tooManyPatterns = (max: number): Text => made(`This query has more than ${formatCount(max)} regular expressions`);

/** error: Two columns have the name "{name}" */
export const twoColumns = (name: string): Text => made(`Two columns have the name "${name}"`);

/** error: Unexpected "{sign}" */
export const unexpected = (sign: string): Text => made(`Unexpected "${sign}"`);

/** error: This text has an escape that is not known */
export const unknownEscape: Text = /* @__PURE__ */ made(`This text has an escape that is not known`);

/** error: Unknown field "{word}". Use {known}. */
export const unknownField = (known: string, word: string): Text => made(`Unknown field "${word}". Use ${known}.`);

/** error: Unknown function "{name}" */
export const unknownFunction = (name: string): Text => made(`Unknown function "${name}"`);

/** error: Unknown function "{name}". Did you mean "{meant}"? */
export const unknownFunctionMeant = (meant: string, name: string): Text => made(`Unknown function "${name}". Did you mean "${meant}"?`);

/** error: Unknown method "{name}" */
export const unknownMethod = (name: string): Text => made(`Unknown method "${name}"`);

/** error: Unknown method "{name}". Did you mean "{meant}"? */
export const unknownMethodMeant = (meant: string, name: string): Text => made(`Unknown method "${name}". Did you mean "${meant}"?`);

/** error: Unknown name "{word}" */
export const unknownName = (word: string): Text => made(`Unknown name "${word}"`);

/** error: Unknown name "{word}". Write {value}["{name}"] for a name with a hyphen. */
export const unknownNameHyphen = (name: string, value: string, word: string): Text => made(`Unknown name "${word}". Write ${value}["${name}"] for a name with a hyphen.`);

/** error: Unknown name "{word}". Did you mean "{meant}"? */
export const unknownNameMeant = (meant: string, word: string): Text => made(`Unknown name "${word}". Did you mean "${meant}"?`);

/** error: Unknown type "{name}" */
export const unknownType = (name: string): Text => made(`Unknown type "${name}"`);

/** error: Unknown type "{name}". Did you mean "{meant}"? */
export const unknownTypeMeant = (meant: string, name: string): Text => made(`Unknown type "${name}". Did you mean "${meant}"?`);

/** error: Use is(x, "string") in place of typeof */
export const useIsNotTypeof: Text = /* @__PURE__ */ made(`Use is(x, "string") in place of typeof`);

/** error: Write a function here, such as x => Number(x) */
export const writeAFunction: Text = /* @__PURE__ */ made(`Write a function here, such as x => Number(x)`);

/** error: Write only the filter, such as .{method}(level == "error") */
export const writeOnlyCondition = (method: string): Text => made(`Write only the filter, such as .${method}(level == "error")`);

/** error: Write only the filter, without {name} =>: level for {name}.level, and . for {name} */
export const writeOnlyConditionWithout = (name: string): Text => made(`Write only the filter, without ${name} =>: level for ${name}.level, and . for ${name}`);
