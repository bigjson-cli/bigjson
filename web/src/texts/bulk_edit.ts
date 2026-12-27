// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** action: Add to pending changes */
export const add: Text = /* @__PURE__ */ made(`Add to pending changes`);

/** notification: Added to pending changes */
export const added: Text = /* @__PURE__ */ made(`Added to pending changes`);

/** status: {count:record} affected | {count:record} affected */
export const affected = (count: number): Text => count === 1 ? made(`${plural(count, 'record', 'records')} affected`) : made(`${plural(count, 'record', 'records')} affected`);

/** status: {count:record} affected, still counting | {count:record} affected, still counting */
export const affectedSoFar = (count: number): Text => count === 1 ? made(`${plural(count, 'record', 'records')} affected, still counting`) : made(`${plural(count, 'record', 'records')} affected, still counting`);

/** hint: Apply a filter first */
export const applyFirst: Text = /* @__PURE__ */ made(`Apply a filter first`);

/** status: {count:number} broken record stays as it is | {count:number} broken records stay as they are */
export const brokenStay = (count: number): Text => count === 1 ? made(`${formatCount(count)} broken record stays as it is`) : made(`${formatCount(count)} broken records stay as they are`);

/** action: Bulk edit */
export const bulkEdit: Text = /* @__PURE__ */ made(`Bulk edit`);

/** error: The count was stopped. Apply the filter again. */
export const countStopped: Text = /* @__PURE__ */ made(`The count was stopped. Apply the filter again.`);

/** action: Delete matching records… */
export const deleteMatches: Text = /* @__PURE__ */ made(`Delete matching records…`);

/** title: Delete matching records */
export const deleteTitle: Text = /* @__PURE__ */ made(`Delete matching records`);

/** action: Export matching records… */
export const exportMatches: Text = /* @__PURE__ */ made(`Export matching records…`);

/** label: Field */
export const field: Text = /* @__PURE__ */ made(`Field`);

/** title: First {count:record} | First {count:record} */
export const firstSamples = (count: number): Text => count === 1 ? made(`First ${plural(count, 'record', 'records')}`) : made(`First ${plural(count, 'record', 'records')}`);

/** part: (missing) */
export const missing: Text = /* @__PURE__ */ made(`(missing)`);

/** label: New name */
export const newName: Text = /* @__PURE__ */ made(`New name`);

/** error: The value must be JSON: text needs double quotes */
export const notJsonValue: Text = /* @__PURE__ */ made(`The value must be JSON: text needs double quotes`);

/** title: The record */
export const oneSample: Text = /* @__PURE__ */ made(`The record`);

/** error: The new name is one word, without dots or brackets */
export const oneWord: Text = /* @__PURE__ */ made(`The new name is one word, without dots or brackets`);

/** action: Remove a field… */
export const removeField: Text = /* @__PURE__ */ made(`Remove a field…`);

/** title: Remove a field */
export const removeTitle: Text = /* @__PURE__ */ made(`Remove a field`);

/** action: Rename a field… */
export const renameField: Text = /* @__PURE__ */ made(`Rename a field…`);

/** title: Rename a field */
export const renameTitle: Text = /* @__PURE__ */ made(`Rename a field`);

/** label: New record */
export const sampleNew: Text = /* @__PURE__ */ made(`New record`);

/** label: Record {number:number} */
export const sampleNumber = (number: number): Text => made(`Record ${formatCount(number)}`);

/** action: Set a field… */
export const setField: Text = /* @__PURE__ */ made(`Set a field…`);

/** title: Set a field */
export const setTitle: Text = /* @__PURE__ */ made(`Set a field`);

/** label: Value as JSON */
export const valueAsJson: Text = /* @__PURE__ */ made(`Value as JSON`);
