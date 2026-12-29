// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** label: record ≈{number:number} */
export const about = (number: number): Text => made(`record ≈${formatCount(number)}`);

/** action: Back to  */
export const backTo: Text = /* @__PURE__ */ made(`Back to `);

/** part: clears the filter */
export const clearsFilter: Text = /* @__PURE__ */ made(`clears the filter`);

/** empty: Click on a value in the record to filter by it. */
export const clickValue: Text = /* @__PURE__ */ made(`Click on a value in the record to filter by it.`);

/** action: Copy path */
export const copyPath: Text = /* @__PURE__ */ made(`Copy path`);

/** action: Copy record as JSON */
export const copyRecord: Text = /* @__PURE__ */ made(`Copy record as JSON`);

/** error: The browser did not allow copying */
export const copyRefused: Text = /* @__PURE__ */ made(`The browser did not allow copying`);

/** action: Copy value */
export const copyValue: Text = /* @__PURE__ */ made(`Copy value`);

/** part: {count:text} · {size:bytes} */
export const countAndSize = (count: Text, size: number): Text => made(`${count} · ${formatBytes(size)}`);

/** reader: Filter by this */
export const filterByThis: Text = /* @__PURE__ */ made(`Filter by this`);

/** part: {count:item} */
export const itemCount = (count: number): Text => made(`${plural(count, 'item', 'items')}`);

/** part: {count:key} */
export const keyCount = (count: number): Text => made(`${plural(count, 'key', 'keys')}`);

/** reader: Actions for this line */
export const lineActions: Text = /* @__PURE__ */ made(`Actions for this line`);

/** part: … +{size:bytes} */
export const moreBytes = (size: number): Text => made(`… +${formatBytes(size)}`);

/** error: No file is open. */
export const noFileOpen: Text = /* @__PURE__ */ made(`No file is open.`);

/** empty: No record matches the filter */
export const noMatch: Text = /* @__PURE__ */ made(`No record matches the filter`);

/** empty: No records are left at this stage */
export const noRecordsLeft: Text = /* @__PURE__ */ made(`No records are left at this stage`);

/** error: These records are not open. */
export const notOpen: Text = /* @__PURE__ */ made(`These records are not open.`);

/** notification: This part is shown as soon as the file has been read so far. */
export const notReadYet: Text = /* @__PURE__ */ made(`This part is shown as soon as the file has been read so far.`);

/** error: This can be opened as soon as the number of the record is known. */
export const numberUnknown: Text = /* @__PURE__ */ made(`This can be opened as soon as the number of the record is known.`);

/** label: record {number:number} */
export const numbered = (number: number): Text => made(`record ${formatCount(number)}`);

/** error: Only an array or an object can be opened on its own. */
export const onlyContainer: Text = /* @__PURE__ */ made(`Only an array or an object can be opened on its own.`);

/** error: This part of the file is gone. */
export const partGone: Text = /* @__PURE__ */ made(`This part of the file is gone.`);

/** part: reading… */
export const reading: Text = /* @__PURE__ */ made(`reading…`);

/** status: reading the file… */
export const readingFile: Text = /* @__PURE__ */ made(`reading the file…`);

/** hint: record {number} · {share} */
export const scrollTip = (number: string, share: string): Text => made(`record ${number} · ${share}`);

/** action: Search on */
export const searchOn: Text = /* @__PURE__ */ made(`Search on`);

/** status: search stopped */
export const searchStopped: Text = /* @__PURE__ */ made(`search stopped`);

/** status: search stopped · {count:number} records checked */
export const searchStoppedChecked = (count: number): Text => made(`search stopped · ${formatCount(count)} records checked`);

/** status: searching… */
export const searching: Text = /* @__PURE__ */ made(`searching…`);

/** status: searching… {count:number} records checked */
export const searchingChecked = (count: number): Text => made(`searching… ${formatCount(count)} records checked`);

/** action: Show in context */
export const showInContext: Text = /* @__PURE__ */ made(`Show in context`);

/** action: Show more */
export const showMore: Text = /* @__PURE__ */ made(`Show more`);

/** part: shows the stage above */
export const stageAbove: Text = /* @__PURE__ */ made(`shows the stage above`);

/** error: Syntax error at byte {offset:number}: {reason} */
export const syntaxError = (offset: number, reason: string): Text => made(`Syntax error at byte ${formatCount(offset)}: ${reason}`);

/** action: Unfold fully */
export const unfoldFully: Text = /* @__PURE__ */ made(`Unfold fully`);

/** label: record */
export const unnumbered: Text = /* @__PURE__ */ made(`record`);

/** error: Zoom in to copy from this list */
export const zoomToCopy: Text = /* @__PURE__ */ made(`Zoom in to copy from this list`);

/** action: Zoom in to see all */
export const zoomToSeeAll: Text = /* @__PURE__ */ made(`Zoom in to see all`);
