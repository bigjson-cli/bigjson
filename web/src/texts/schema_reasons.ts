// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reason: more than {number} */
export const aboveMaximum = (number: string): Text => made(`more than ${number}`);

/** reason: not less than {number} */
export const atLeastMaximum = (number: string): Text => made(`not less than ${number}`);

/** reason: not more than {number} */
export const atMostMinimum = (number: string): Text => made(`not more than ${number}`);

/** reason: less than {number} */
export const belowMinimum = (number: string): Text => made(`less than ${number}`);

/** part: {one} or {other} */
export const either = (one: string, other: string): Text => made(`${one} or ${other}`);

/** reason: fits none of the schemas in "anyOf" */
export const fitsNoneOfAny: Text = /* @__PURE__ */ made(`fits none of the schemas in "anyOf"`);

/** reason: fits none of the schemas in "oneOf" */
export const fitsNoneOfOne: Text = /* @__PURE__ */ made(`fits none of the schemas in "oneOf"`);

/** reason: fits the schema in "not" */
export const fitsNot: Text = /* @__PURE__ */ made(`fits the schema in "not"`);

/** reason: fits more than one of the schemas in "oneOf" */
export const fitsSeveral: Text = /* @__PURE__ */ made(`fits more than one of the schemas in "oneOf"`);

/** reason: the key {key} is not allowed */
export const keyNotAllowed = (key: string): Text => made(`the key ${key} is not allowed`);

/** reason: missing key {key} */
export const missingKey = (key: string): Text => made(`missing key ${key}`);

/** reason: missing key {key}, because there is the key {other} */
export const missingKeyBeside = (key: string, other: string): Text => made(`missing key ${key}, because there is the key ${other}`);

/** reason: does not match the regular expression {expression} */
export const noMatch = (expression: string): Text => made(`does not match the regular expression ${expression}`);

/** reason: not a multiple of {number} */
export const noMultiple = (number: string): Text => made(`not a multiple of ${number}`);

/** reason: not one of {values} */
export const noneOf = (values: string): Text => made(`not one of ${values}`);

/** reason: nothing is allowed here */
export const nothingAllowed: Text = /* @__PURE__ */ made(`nothing is allowed here`);

/** reason: expected {value} */
export const otherValue = (value: string): Text => made(`expected ${value}`);

/** reason: two items are the same */
export const sameItems: Text = /* @__PURE__ */ made(`two items are the same`);

/** reason: fewer than {count:item} fits "contains" | fewer than {count:item} fit "contains" */
export const tooFewFit = (count: number): Text => count === 1 ? made(`fewer than ${plural(count, 'item', 'items')} fits "contains"`) : made(`fewer than ${plural(count, 'item', 'items')} fit "contains"`);

/** reason: fewer than {count:item} */
export const tooFewItems = (count: number): Text => made(`fewer than ${plural(count, 'item', 'items')}`);

/** reason: fewer than {count:key} */
export const tooFewKeys = (count: number): Text => made(`fewer than ${plural(count, 'key', 'keys')}`);

/** reason: longer than {count:character} */
export const tooLong = (count: number): Text => made(`longer than ${plural(count, 'character', 'characters')}`);

/** reason: more than {count:item} fits "contains" | more than {count:item} fit "contains" */
export const tooManyFit = (count: number): Text => count === 1 ? made(`more than ${plural(count, 'item', 'items')} fits "contains"`) : made(`more than ${plural(count, 'item', 'items')} fit "contains"`);

/** reason: more than {count:item} */
export const tooManyItems = (count: number): Text => made(`more than ${plural(count, 'item', 'items')}`);

/** reason: more than {count:key} */
export const tooManyKeys = (count: number): Text => made(`more than ${plural(count, 'key', 'keys')}`);

/** reason: shorter than {count:character} */
export const tooShort = (count: number): Text => made(`shorter than ${plural(count, 'character', 'characters')}`);

/** reason: unexpected item */
export const unexpectedItem: Text = /* @__PURE__ */ made(`unexpected item`);

/** reason: unexpected key {key} */
export const unexpectedKey = (key: string): Text => made(`unexpected key ${key}`);

/** reason: does not fit the format {name} */
export const wrongFormat = (name: string): Text => made(`does not fit the format ${name}`);

/** reason: expected {types}, got {actual} */
export const wrongType = (actual: string, types: string): Text => made(`expected ${types}, got ${actual}`);
