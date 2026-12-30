// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reason: {place} has back-references such as \1, which are not supported */
export const backReferences = (place: string): Text => made(`${place} has back-references such as \\1, which are not supported`);

/** reason: {place} leads back to itself */
export const leadsBack = (place: string): Text => made(`${place} leads back to itself`);

/** reason: {place} leads to nothing */
export const leadsToNothing = (place: string): Text => made(`${place} leads to nothing`);

/** reason: {place} has look-around such as (?=…), which is not supported */
export const lookAround = (place: string): Text => made(`${place} has look-around such as (?=…), which is not supported`);

/** reason: {place} must be a list */
export const needsList = (place: string): Text => made(`${place} must be a list`);

/** reason: {place} must be a list of schemas */
export const needsListOfSchemas = (place: string): Text => made(`${place} must be a list of schemas`);

/** reason: {place} must be a list of texts */
export const needsListOfTexts = (place: string): Text => made(`${place} must be a list of texts`);

/** reason: {place} must be a number */
export const needsNumber = (place: string): Text => made(`${place} must be a number`);

/** reason: {place} must be a number above 0 */
export const needsNumberAboveZero = (place: string): Text => made(`${place} must be a number above 0`);

/** reason: {place} must be an object */
export const needsObject = (place: string): Text => made(`${place} must be an object`);

/** reason: {place} must be an object of schemas */
export const needsObjectOfSchemas = (place: string): Text => made(`${place} must be an object of schemas`);

/** reason: {place} must be a schema */
export const needsSchema = (place: string): Text => made(`${place} must be a schema`);

/** reason: {place} must be a text */
export const needsText = (place: string): Text => made(`${place} must be a text`);

/** reason: {place} must be {yes} or {no} */
export const needsTrueOrFalse = (no: string, place: string, yes: string): Text => made(`${place} must be ${yes} or ${no}`);

/** reason: {place} must be the name of a type or a list of such names */
export const needsType = (place: string): Text => made(`${place} must be the name of a type or a list of such names`);

/** reason: {place} must be a whole number from 0 */
export const needsWholeNumber = (place: string): Text => made(`${place} must be a whole number from 0`);

/** error: Not a valid schema: {reason:text} */
export const notASchema = (reason: Text): Text => made(`Not a valid schema: ${reason}`);

/** reason: a schema is a JSON object */
export const notAnObject: Text = /* @__PURE__ */ made(`a schema is a JSON object`);

/** error: Not valid JSON: {reason:text} (line {line:plain}, column {column:plain}) */
export const notJson = (column: number, line: number, reason: Text): Text => made(`Not valid JSON: ${reason} (line ${line}, column ${column})`);

/** error: References to other files or URLs are not followed: {reference} */
export const outside = (reference: string): Text => made(`References to other files or URLs are not followed: ${reference}`);

/** reason: {place} is not a valid regular expression */
export const patternNotValid = (place: string): Text => made(`${place} is not a valid regular expression`);

/** reason: {place} is a regular expression that is too large */
export const patternTooLarge = (place: string): Text => made(`${place} is a regular expression that is too large`);

/** reason: {place} is one regular expression too many: together they have at most {max:number} bytes */
export const patternsTooLong = (max: number, place: string): Text => made(`${place} is one regular expression too many: together they have at most ${formatCount(max)} bytes`);

/** reason: a schema has at most {max:number} bytes */
export const tooLong = (max: number): Text => made(`a schema has at most ${formatCount(max)} bytes`);

/** reason: {place} is one regular expression too many: a schema has at most {max:number} */
export const tooManyPatterns = (max: number, place: string): Text => made(`${place} is one regular expression too many: a schema has at most ${formatCount(max)}`);

/** reason: {place} names the unknown type {name} */
export const unknownType = (name: string, place: string): Text => made(`${place} names the unknown type ${name}`);
