// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatPercent, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** label: All records */
export const allRecords: Text = /* @__PURE__ */ made(`All records`);

/** help: Arrays */
export const arrays: Text = /* @__PURE__ */ made(`Arrays`);

/** error: {message} (line {line:plain}, column {column:plain}) */
export const atLineColumn = (column: number, line: number, message: string): Text => made(`${message} (line ${line}, column ${column})`);

/** help: broken records */
export const brokenLines: Text = /* @__PURE__ */ made(`broken records`);

/** action: Clear history */
export const clearHistory: Text = /* @__PURE__ */ made(`Clear history`);

/** hint: Click to use it. Shift click to add it with "and". */
export const clickToUse: Text = /* @__PURE__ */ made(`Click to use it. Shift click to add it with "and".`);

/** help: Compare */
export const compare: Text = /* @__PURE__ */ made(`Compare`);

/** status: … */
export const countUnknown: Text = /* @__PURE__ */ made(`…`);

/** status: Editing  */
export const editing: Text = /* @__PURE__ */ made(`Editing `);

/** help: equals */
export const equals: Text = /* @__PURE__ */ made(`equals`);

/** help: Formats */
export const formats: Text = /* @__PURE__ */ made(`Formats`);

/** empty: Filters you use appear here */
export const historyEmpty: Text = /* @__PURE__ */ made(`Filters you use appear here`);

/** help: how many items */
export const howManyElements: Text = /* @__PURE__ */ made(`how many items`);

/** hint: Keep at the top */
export const keepAtTop: Text = /* @__PURE__ */ made(`Keep at the top`);

/** status: {count:match} · {share:percent2} */
export const matches = (count: number, share: number): Text => made(`${plural(count, 'match', 'matches')} · ${formatPercent(share, 2)}`);

/** error: The filter was not applied: the connection to bigjson was lost */
export const notAppliedLost: Text = /* @__PURE__ */ made(`The filter was not applied: the connection to bigjson was lost`);

/** error: The filter was not applied, because the records were opened again. Press Enter to apply it. */
export const notAppliedReopened: Text = /* @__PURE__ */ made(`The filter was not applied, because the records were opened again. Press Enter to apply it.`);

/** error: The filter was not removed: the connection to bigjson was lost */
export const notRemovedLost: Text = /* @__PURE__ */ made(`The filter was not removed: the connection to bigjson was lost`);

/** error: The filter was not removed, because the records were opened again. Press Enter to remove it. */
export const notRemovedReopened: Text = /* @__PURE__ */ made(`The filter was not removed, because the records were opened again. Press Enter to remove it.`);

/** placeholder: Filter records, such as level == "error" and latency_ms > 500 */
export const placeholder: Text = /* @__PURE__ */ made(`Filter records, such as level == "error" and latency_ms > 500`);

/** label: Query */
export const queryLabel: Text = /* @__PURE__ */ made(`Query`);

/** placeholder: Optional: what to make of each record, such as $.filter(level == "error").map(r => r.id) */
export const queryPlaceholder: Text = /* @__PURE__ */ made(`Optional: what to make of each record, such as $.filter(level == "error").map(r => r.id)`);

/** help: the raw text */
export const rawText: Text = /* @__PURE__ */ made(`the raw text`);

/** help: record number */
export const recordNumber: Text = /* @__PURE__ */ made(`record number`);

/** help: regular expression */
export const regularExpression: Text = /* @__PURE__ */ made(`regular expression`);

/** action: Remove star */
export const removeStar: Text = /* @__PURE__ */ made(`Remove star`);

/** hint: The rest of {filter} */
export const restOf = (filter: string): Text => made(`The rest of ${filter}`);

/** help: size of the record */
export const sizeOfRecord: Text = /* @__PURE__ */ made(`size of the record`);

/** reader: Add star */
export const star: Text = /* @__PURE__ */ made(`Add star`);
