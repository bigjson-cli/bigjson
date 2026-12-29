// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** label: record ≈{number:number} */
export const about = (number: number): Text => made(`record ≈${formatCount(number)}`);

/** action: Back to  */
export const backTo: Text = /* @__PURE__ */ made(`Back to `);

/** error: The browser did not allow copying */
export const copyRefused: Text = /* @__PURE__ */ made(`The browser did not allow copying`);

/** action: Copy value */
export const copyValue: Text = /* @__PURE__ */ made(`Copy value`);

/** part: {count:text} · {size:bytes} */
export const countAndSize = (count: Text, size: number): Text => made(`${count} · ${formatBytes(size)}`);

/** part: {count:item} */
export const itemCount = (count: number): Text => made(`${plural(count, 'item', 'items')}`);

/** part: {count:key} */
export const keyCount = (count: number): Text => made(`${plural(count, 'key', 'keys')}`);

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

/** action: Show more */
export const showMore: Text = /* @__PURE__ */ made(`Show more`);

/** error: Syntax error at byte {offset:number}: {reason} */
export const syntaxError = (offset: number, reason: string): Text => made(`Syntax error at byte ${formatCount(offset)}: ${reason}`);

/** action: Unfold fully */
export const unfoldFully: Text = /* @__PURE__ */ made(`Unfold fully`);

/** label: record */
export const unnumbered: Text = /* @__PURE__ */ made(`record`);

/** action: Zoom in to see all */
export const zoomToSeeAll: Text = /* @__PURE__ */ made(`Zoom in to see all`);
