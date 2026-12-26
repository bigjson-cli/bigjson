// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** notification: Pending changes are lost */
export const changesLost: Text = /* @__PURE__ */ made(`Pending changes are lost`);

/** error: A bulk change deletes this record. Revert it in Changes. */
export const deletedInBulk: Text = /* @__PURE__ */ made(`A bulk change deletes this record. Revert it in Changes.`);

/** question: {file} and {others:number} other file have pending changes. Discard them and switch? | {file} and {others:number} other files have pending changes. Discard them and switch? */
export const discardAllAndSwitch = (file: string, others: number): Text => others === 1 ? made(`${file} and ${formatCount(others)} other file have pending changes. Discard them and switch?`) : made(`${file} and ${formatCount(others)} other files have pending changes. Discard them and switch?`);

/** question: {file} has pending changes. Discard them and switch? */
export const discardAndSwitch = (file: string): Text => made(`${file} has pending changes. Discard them and switch?`);

/** notification: The record that you were editing is gone. Your text for it is lost. */
export const draftLost: Text = /* @__PURE__ */ made(`The record that you were editing is gone. Your text for it is lost.`);

/** error: This record is not valid JSON. Edit it as a whole. */
export const isBroken: Text = /* @__PURE__ */ made(`This record is not valid JSON. Edit it as a whole.`);

/** error: Restore the record before editing it */
export const isDeleted: Text = /* @__PURE__ */ made(`Restore the record before editing it`);

/** error: A new value in an object needs a key. Edit the record around it. */
export const isObject: Text = /* @__PURE__ */ made(`A new value in an object needs a key. Edit the record around it.`);

/** error: This file holds one single value, so there is no place for another one */
export const isOneValue: Text = /* @__PURE__ */ made(`This file holds one single value, so there is no place for another one`);

/** error: This object has this key already */
export const nameTaken: Text = /* @__PURE__ */ made(`This object has this key already`);

/** error: There is no room for more pending changes. Save, or discard some. */
export const noRoom: Text = /* @__PURE__ */ made(`There is no room for more pending changes. Save, or discard some.`);

/** error: This change is no longer pending */
export const noSuchChange: Text = /* @__PURE__ */ made(`This change is no longer pending`);

/** error: This list is not in the file yet. Save to open it. */
export const notInTheFile: Text = /* @__PURE__ */ made(`This list is not in the file yet. Save to open it.`);

/** error: Not valid JSON: {reason:text} */
export const notJson = (reason: Text): Text => made(`Not valid JSON: ${reason}`);

/** error: These records are not open */
export const recordsNotOpen: Text = /* @__PURE__ */ made(`These records are not open`);

/** error: Still counting */
export const stillCounting: Text = /* @__PURE__ */ made(`Still counting`);

/** question: {file} is being saved. Stop the save, discard the changes and switch? */
export const stopSaveAndSwitch = (file: string): Text => made(`${file} is being saved. Stop the save, discard the changes and switch?`);

/** error: There are too many bulk changes. Save, or discard some. */
export const tooManyBulk: Text = /* @__PURE__ */ made(`There are too many bulk changes. Save, or discard some.`);

/** error: This changes too many places at once. The limit is {limit:number}. */
export const tooManyPlaces = (limit: number): Text => made(`This changes too many places at once. The limit is ${formatCount(limit)}.`);

/** error: Wait until the save is done */
export const waitForSave: Text = /* @__PURE__ */ made(`Wait until the save is done`);

/** error: {file} has {count:change}, which would be lost */
export const wouldBeLost = (count: number, file: string): Text => made(`${file} has ${plural(count, 'pending change', 'pending changes')}, which would be lost`);
