// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reader: {count:number} found */
export const found = (count: number): Text => made(`${formatCount(count)} found`);

/** reader: Go to */
export const goTo: Text = /* @__PURE__ */ made(`Go to`);

/** title: Calculate */
export const groupCalculate: Text = /* @__PURE__ */ made(`Calculate`);

/** title: Combine */
export const groupCombine: Text = /* @__PURE__ */ made(`Combine`);

/** title: Compare */
export const groupCompare: Text = /* @__PURE__ */ made(`Compare`);

/** title: Dates */
export const groupDates: Text = /* @__PURE__ */ made(`Dates`);

/** title: Lists */
export const groupLists: Text = /* @__PURE__ */ made(`Lists`);

/** title: Missing and types */
export const groupMissingAndTypes: Text = /* @__PURE__ */ made(`Missing and types`);

/** title: Text */
export const groupText: Text = /* @__PURE__ */ made(`Text`);

/** title: The record */
export const groupTheRecord: Text = /* @__PURE__ */ made(`The record`);

/** empty: Nothing found for “{typed:data}” */
export const nothing = (typed: string): Text => made(`Nothing found for “${typed}”`);

/** placeholder: Search, e.g. date, list, missing */
export const search: Text = /* @__PURE__ */ made(`Search, e.g. date, list, missing`);

/** reader: Search the syntax */
export const searchName: Text = /* @__PURE__ */ made(`Search the syntax`);

/** label: Does not match */
export const thisDoesNot: Text = /* @__PURE__ */ made(`Does not match`);

/** label: Matches */
export const thisMatches: Text = /* @__PURE__ */ made(`Matches`);

/** help: a day, without quotes */
export const wordADay: Text = /* @__PURE__ */ made(`a day, without quotes`);

/** help: This finds everything on that day. */
export const wordADayNote: Text = /* @__PURE__ */ made(`This finds everything on that day.`);

/** help: a time on a day */
export const wordATime: Text = /* @__PURE__ */ made(`a time on a day`);

/** help: Without a zone at the end it is UTC. */
export const wordATimeNote: Text = /* @__PURE__ */ made(`Without a zone at the end it is UTC.`);

/** help: every item passes */
export const wordAll: Text = /* @__PURE__ */ made(`every item passes`);

/** help: An empty list passes, too. */
export const wordAllNote: Text = /* @__PURE__ */ made(`An empty list passes, too.`);

/** help: one item passes all of this */
export const wordAny: Text = /* @__PURE__ */ made(`one item passes all of this`);

/** help: is anywhere in the record */
export const wordAnywhere: Text = /* @__PURE__ */ made(`is anywhere in the record`);

/** help: both must pass */
export const wordBoth: Text = /* @__PURE__ */ made(`both must pass`);

/** help: its size in bytes */
export const wordBytes: Text = /* @__PURE__ */ made(`its size in bytes`);

/** help: Shows the records that take more than 900 bytes in the file. */
export const wordBytesNote: Text = /* @__PURE__ */ made(`Shows the records that take more than 900 bytes in the file.`);

/** help: calculate with numbers */
export const wordCalculate: Text = /* @__PURE__ */ made(`calculate with numbers`);

/** help: Put a space before and after the minus. % gives the rest. */
export const wordCalculateNote: Text = /* @__PURE__ */ made(`Put a space before and after the minus. % gives the rest.`);

/** help: has this text in it */
export const wordContains: Text = /* @__PURE__ */ made(`has this text in it`);

/** help: has this value */
export const wordContainsItem: Text = /* @__PURE__ */ made(`has this value`);

/** help: Upper and lower case count. */
export const wordContainsNote: Text = /* @__PURE__ */ made(`Upper and lower case count.`);

/** help: how many items pass */
export const wordCount: Text = /* @__PURE__ */ made(`how many items pass`);

/** help: at least one item */
export const wordEachItem: Text = /* @__PURE__ */ made(`at least one item`);

/** help: one is enough */
export const wordEither: Text = /* @__PURE__ */ made(`one is enough`);

/** help: and goes before or. */
export const wordEitherNote: Text = /* @__PURE__ */ made(`and goes before or.`);

/** help: ends with */
export const wordEndswith: Text = /* @__PURE__ */ made(`ends with`);

/** help: equals */
export const wordEqual: Text = /* @__PURE__ */ made(`equals`);

/** help: Upper and lower case count. */
export const wordEqualNote: Text = /* @__PURE__ */ made(`Upper and lower case count.`);

/** help: the field is there */
export const wordExists: Text = /* @__PURE__ */ made(`the field is there`);

/** help: is larger */
export const wordGreater: Text = /* @__PURE__ */ made(`is larger`);

/** help: Compares two numbers, two texts, or dates. */
export const wordGreaterNote: Text = /* @__PURE__ */ made(`Compares two numbers, two texts, or dates.`);

/** help: is larger or equal */
export const wordGreaterOrEqual: Text = /* @__PURE__ */ made(`is larger or equal`);

/** help: this goes first */
export const wordGrouped: Text = /* @__PURE__ */ made(`this goes first`);

/** help: has another one, or is missing */
export const wordHasOtherType: Text = /* @__PURE__ */ made(`has another one, or is missing`);

/** help: has this type or format */
export const wordHasType: Text = /* @__PURE__ */ made(`has this type or format`);

/** help: the same, in any case */
export const wordIcontains: Text = /* @__PURE__ */ made(`the same, in any case`);

/** help: the value is null */
export const wordIsNull: Text = /* @__PURE__ */ made(`the value is null`);

/** help: the item at this place */
export const wordItemAt: Text = /* @__PURE__ */ made(`the item at this place`);

/** help: [0] is the first, [1] the second, [-1] the last. */
export const wordItemAtNote: Text = /* @__PURE__ */ made(`[0] is the first, [1] the second, [-1] the last.`);

/** help: the JSON inside a text */
export const wordJson: Text = /* @__PURE__ */ made(`the JSON inside a text`);

/** help: how long the list is */
export const wordLen: Text = /* @__PURE__ */ made(`how long the list is`);

/** help: For a text it is the number of characters, for an object the number of fields. */
export const wordLenNote: Text = /* @__PURE__ */ made(`For a text it is the number of characters, for an object the number of fields.`);

/** help: is smaller */
export const wordLess: Text = /* @__PURE__ */ made(`is smaller`);

/** help: is smaller or equal */
export const wordLessOrEqual: Text = /* @__PURE__ */ made(`is smaller or equal`);

/** help: its number in the file */
export const wordLine: Text = /* @__PURE__ */ made(`its number in the file`);

/** help: Shows every record after number 1,000. */
export const wordLineNote: Text = /* @__PURE__ */ made(`Shows every record after number 1,000.`);

/** help: the text in lower case */
export const wordLower: Text = /* @__PURE__ */ made(`the text in lower case`);

/** help: fits a regular expression */
export const wordMatches: Text = /* @__PURE__ */ made(`fits a regular expression`);

/** help: A regular expression. The i at the end means any case. */
export const wordMatchesNote: Text = /* @__PURE__ */ made(`A regular expression. The i at the end means any case.`);

/** help: the field is not there */
export const wordMissing: Text = /* @__PURE__ */ made(`the field is not there`);

/** help: is none of these, or missing */
export const wordNoneOf: Text = /* @__PURE__ */ made(`is none of these, or missing`);

/** help: is not equal, or missing */
export const wordNotEqual: Text = /* @__PURE__ */ made(`is not equal, or missing`);

/** help: a text as a number */
export const wordNumber: Text = /* @__PURE__ */ made(`a text as a number`);

/** help: is one of these */
export const wordOneOf: Text = /* @__PURE__ */ made(`is one of these`);

/** help: the opposite */
export const wordOpposite: Text = /* @__PURE__ */ made(`the opposite`);

/** help: its text as it is in the file */
export const wordRaw: Text = /* @__PURE__ */ made(`its text as it is in the file`);

/** help: the whole record, inside any() and so on */
export const wordRecord: Text = /* @__PURE__ */ made(`the whole record, inside any() and so on`);

/** help: begins with */
export const wordStartswith: Text = /* @__PURE__ */ made(`begins with`);

/** help: adds up all items */
export const wordSum: Text = /* @__PURE__ */ made(`adds up all items`);

/** help: a value as text */
export const wordText: Text = /* @__PURE__ */ made(`a value as text`);

/** help: the type as text */
export const wordTypeOf: Text = /* @__PURE__ */ made(`the type as text`);

/** help: the text in upper case */
export const wordUpper: Text = /* @__PURE__ */ made(`the text in upper case`);

/** help: whether it is valid JSON */
export const wordValid: Text = /* @__PURE__ */ made(`whether it is valid JSON`);
