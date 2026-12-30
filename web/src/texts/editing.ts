// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reader: Changed */
export const barChanged: Text = /* @__PURE__ */ made(`Changed`);

/** reader: Deleted */
export const barDeleted: Text = /* @__PURE__ */ made(`Deleted`);

/** reader: New record */
export const barNew: Text = /* @__PURE__ */ made(`New record`);

/** notification: Pending changes are lost */
export const changesLost: Text = /* @__PURE__ */ made(`Pending changes are lost`);

/** action: Delete record */
export const deleteRecord: Text = /* @__PURE__ */ made(`Delete record`);

/** error: A bulk change deletes this record. Revert it in Changes. */
export const deletedInBulk: Text = /* @__PURE__ */ made(`A bulk change deletes this record. Revert it in Changes.`);

/** question: {file} and {others:number} other file have pending changes. Discard them and switch? | {file} and {others:number} other files have pending changes. Discard them and switch? */
export const discardAllAndSwitch = (file: string, others: number): Text => others === 1 ? made(`${file} and ${formatCount(others)} other file have pending changes. Discard them and switch?`) : made(`${file} and ${formatCount(others)} other files have pending changes. Discard them and switch?`);

/** question: {file} has pending changes. Discard them and switch? */
export const discardAndSwitch = (file: string): Text => made(`${file} has pending changes. Discard them and switch?`);

/** notification: The record that you were editing is gone, and your text for it is lost */
export const draftGone: Text = /* @__PURE__ */ made(`The record that you were editing is gone, and your text for it is lost`);

/** notification: Another list was opened, and your text for a record is lost */
export const draftLeft: Text = /* @__PURE__ */ made(`Another list was opened, and your text for a record is lost`);

/** notification: The file was saved or read again, and your text for a record is lost */
export const draftLost: Text = /* @__PURE__ */ made(`The file was saved or read again, and your text for a record is lost`);

/** action: Duplicate record */
export const duplicateRecord: Text = /* @__PURE__ */ made(`Duplicate record`);

/** notification: Duplicated below */
export const duplicated: Text = /* @__PURE__ */ made(`Duplicated below`);

/** action: Edit */
export const edit: Text = /* @__PURE__ */ made(`Edit`);

/** action: Edit record as JSON */
export const editRecord: Text = /* @__PURE__ */ made(`Edit record as JSON`);

/** action: Insert record above */
export const insertAbove: Text = /* @__PURE__ */ made(`Insert record above`);

/** action: Insert record below */
export const insertBelow: Text = /* @__PURE__ */ made(`Insert record below`);

/** action: Insert record */
export const insertRecord: Text = /* @__PURE__ */ made(`Insert record`);

/** error: This record is not valid JSON. Edit it as a whole. */
export const isBroken: Text = /* @__PURE__ */ made(`This record is not valid JSON. Edit it as a whole.`);

/** error: Restore the record before editing it */
export const isDeleted: Text = /* @__PURE__ */ made(`Restore the record before editing it`);

/** error: A new value in an object needs a key. Edit the record around it. */
export const isObject: Text = /* @__PURE__ */ made(`A new value in an object needs a key. Edit the record around it.`);

/** error: This file holds one single value, so there is no place for another one */
export const isOneValue: Text = /* @__PURE__ */ made(`This file holds one single value, so there is no place for another one`);

/** notification: This menu is out of date. Open it again. */
export const menuOutdated: Text = /* @__PURE__ */ made(`This menu is out of date. Open it again.`);

/** error: This object has this key already */
export const nameTaken: Text = /* @__PURE__ */ made(`This object has this key already`);

/** part: new */
export const newNumber: Text = /* @__PURE__ */ made(`new`);

/** reader: New value as JSON */
export const newValue: Text = /* @__PURE__ */ made(`New value as JSON`);

/** part: no longer matches */
export const noLongerMatches: Text = /* @__PURE__ */ made(`no longer matches`);

/** error: There is no room for more pending changes. Save, or undo some. */
export const noRoom: Text = /* @__PURE__ */ made(`There is no room for more pending changes. Save, or undo some.`);

/** error: This change is no longer pending */
export const noSuchChange: Text = /* @__PURE__ */ made(`This change is no longer pending`);

/** error: Not valid JSON. Text needs double quotes, as in "warn". */
export const noValue: Text = /* @__PURE__ */ made(`Not valid JSON. Text needs double quotes, as in "warn".`);

/** error: This list is not in the file yet. Save to open it. */
export const notInTheFile: Text = /* @__PURE__ */ made(`This list is not in the file yet. Save to open it.`);

/** error: Not valid JSON: {reason:text} */
export const notJson = (reason: Text): Text => made(`Not valid JSON: ${reason}`);

/** error: The file was saved or read again, so nothing was changed. Try again. */
export const nothingChanged: Text = /* @__PURE__ */ made(`The file was saved or read again, so nothing was changed. Try again.`);

/** part: show one file first */
export const oneFileFirst: Text = /* @__PURE__ */ made(`show one file first`);

/** error: Show one file to edit its records */
export const oneFileToEdit: Text = /* @__PURE__ */ made(`Show one file to edit its records`);

/** error: These records are not open */
export const recordsNotOpen: Text = /* @__PURE__ */ made(`These records are not open`);

/** action: Rename key… */
export const renameKey: Text = /* @__PURE__ */ made(`Rename key…`);

/** action: Restore */
export const restore: Text = /* @__PURE__ */ made(`Restore`);

/** action: Restore record */
export const restoreRecord: Text = /* @__PURE__ */ made(`Restore record`);

/** reader: {line:text}, changed */
export const saidChanged = (line: Text): Text => made(`${line}, changed`);

/** reader: {line:text}, deleted */
export const saidDeleted = (line: Text): Text => made(`${line}, deleted`);

/** reader: {line:text}, new record */
export const saidNew = (line: Text): Text => made(`${line}, new record`);

/** reader: {line:text}, no longer matches */
export const saidNoMatch = (line: Text): Text => made(`${line}, no longer matches`);

/** hint: Stays listed until the filter is applied again */
export const staysListed: Text = /* @__PURE__ */ made(`Stays listed until the filter is applied again`);

/** error: Still counting */
export const stillCounting: Text = /* @__PURE__ */ made(`Still counting`);

/** question: {file} is being saved. Stop the save, discard the changes and switch? */
export const stopSaveAndSwitch = (file: string): Text => made(`${file} is being saved. Stop the save, discard the changes and switch?`);

/** error: There are too many bulk changes. Save, or discard some. */
export const tooManyBulk: Text = /* @__PURE__ */ made(`There are too many bulk changes. Save, or discard some.`);

/** error: This changes too many places at once. The limit is {limit:number}. */
export const tooManyPlaces = (limit: number): Text => made(`This changes too many places at once. The limit is ${formatCount(limit)}.`);

/** notification: The value that you were editing is gone. Your text for it is lost. */
export const valueGone: Text = /* @__PURE__ */ made(`The value that you were editing is gone. Your text for it is lost.`);

/** error: Wait until the save is done */
export const waitForSave: Text = /* @__PURE__ */ made(`Wait until the save is done`);

/** error: {file} has {count:change}, which would be lost */
export const wouldBeLost = (count: number, file: string): Text => made(`${file} has ${plural(count, 'pending change', 'pending changes')}, which would be lost`);

/** error: Zoom in to edit this list */
export const zoomToEdit: Text = /* @__PURE__ */ made(`Zoom in to edit this list`);
