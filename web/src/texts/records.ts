// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** label: Record ≈{number:number} */
export const about = (number: number): Text => made(`Record ≈${formatCount(number)}`);

/** part: clears the search and the filter */
export const clearsBoth: Text = /* @__PURE__ */ made(`clears the search and the filter`);

/** part: clears the filter */
export const clearsFilter: Text = /* @__PURE__ */ made(`clears the filter`);

/** part: clears the search */
export const clearsSearch: Text = /* @__PURE__ */ made(`clears the search`);

/** empty: Click on a value in the record to filter by it */
export const clickValue: Text = /* @__PURE__ */ made(`Click on a value in the record to filter by it`);

/** action: Collapse {name:text} */
export const collapse = (name: Text): Text => made(`Collapse ${name}`);

/** action: Collapse new record */
export const collapseNewRecord: Text = /* @__PURE__ */ made(`Collapse new record`);

/** action: Collapse record {number:number} */
export const collapseRecord = (number: number): Text => made(`Collapse record ${formatCount(number)}`);

/** action: Collapse record */
export const collapseRecordWithoutNumber: Text = /* @__PURE__ */ made(`Collapse record`);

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

/** error: No file is open */
export const noFileOpen: Text = /* @__PURE__ */ made(`No file is open`);

/** error: These records are not open */
export const notOpen: Text = /* @__PURE__ */ made(`These records are not open`);

/** notification: This part is shown as soon as the file has been read so far */
export const notReadYet: Text = /* @__PURE__ */ made(`This part is shown as soon as the file has been read so far`);

/** error: You can zoom in as soon as the number of the record is known */
export const numberUnknown: Text = /* @__PURE__ */ made(`You can zoom in as soon as the number of the record is known`);

/** label: Record {number:number} */
export const numbered = (number: number): Text => made(`Record ${formatCount(number)}`);

/** error: You can zoom in only on a list or an object */
export const onlyContainer: Text = /* @__PURE__ */ made(`You can zoom in only on a list or an object`);

/** error: This part of the file is gone */
export const partGone: Text = /* @__PURE__ */ made(`This part of the file is gone`);

/** part: reading… */
export const reading: Text = /* @__PURE__ */ made(`reading…`);

/** status: Reading the file… */
export const readingFile: Text = /* @__PURE__ */ made(`Reading the file…`);

/** hint: Record {number} · {share} */
export const scrollTip = (number: string, share: string): Text => made(`Record ${number} · ${share}`);

/** status: Search stopped */
export const searchStopped: Text = /* @__PURE__ */ made(`Search stopped`);

/** status: Search stopped · {count:record} checked */
export const searchStoppedChecked = (count: number): Text => made(`Search stopped · ${plural(count, 'record', 'records')} checked`);

/** status: Searching… */
export const searching: Text = /* @__PURE__ */ made(`Searching…`);

/** status: Searching… {count:record} checked */
export const searchingChecked = (count: number): Text => made(`Searching… ${plural(count, 'record', 'records')} checked`);

/** action: Show in context */
export const showInContext: Text = /* @__PURE__ */ made(`Show in context`);

/** action: Show more */
export const showMore: Text = /* @__PURE__ */ made(`Show more`);

/** error: Syntax error at byte {offset:number}: {reason} */
export const syntaxError = (offset: number, reason: string): Text => made(`Syntax error at byte ${formatCount(offset)}: ${reason}`);

/** action: Expand fully */
export const unfoldFully: Text = /* @__PURE__ */ made(`Expand fully`);

/** label: Record */
export const unnumbered: Text = /* @__PURE__ */ made(`Record`);

/** error: Zoom in to copy from this list */
export const zoomToCopy: Text = /* @__PURE__ */ made(`Zoom in to copy from this list`);

/** action: Zoom in to see all */
export const zoomToSeeAll: Text = /* @__PURE__ */ made(`Zoom in to see all`);
