// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, formatPercent, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** label: All records */
export const allRecords: Text = /* @__PURE__ */ made(`All records`);

/** help: also >= < <= */
export const alsoComparisons: Text = /* @__PURE__ */ made(`also >= < <=`);

/** help: also endswith */
export const alsoEndswith: Text = /* @__PURE__ */ made(`also endswith`);

/** help: also exists(…) */
export const alsoExists: Text = /* @__PURE__ */ made(`also exists(…)`);

/** help: also ipv4, json, int */
export const alsoIpv4: Text = /* @__PURE__ */ made(`also ipv4, json, int`);

/** help: also uuid, date-time, url */
export const alsoUuid: Text = /* @__PURE__ */ made(`also uuid, date-time, url`);

/** help: any item */
export const anyElement: Text = /* @__PURE__ */ made(`any item`);

/** help: anywhere in the record */
export const anywhere: Text = /* @__PURE__ */ made(`anywhere in the record`);

/** status: Applying… */
export const applying: Text = /* @__PURE__ */ made(`Applying…`);

/** help: Arrays */
export const arrays: Text = /* @__PURE__ */ made(`Arrays`);

/** error: {message} (column {column:plain}) */
export const atColumn = (column: number, message: string): Text => made(`${message} (column ${column})`);

/** error: {message} (line {line:plain}, column {column:plain}) */
export const atLineColumn = (column: number, line: number, message: string): Text => made(`${message} (line ${line}, column ${column})`);

/** help: broken records */
export const brokenLines: Text = /* @__PURE__ */ made(`broken records`);

/** help: Calculate and names */
export const calculateAndNames: Text = /* @__PURE__ */ made(`Calculate and names`);

/** action: Clear history */
export const clearHistory: Text = /* @__PURE__ */ made(`Clear history`);

/** hint: Click to use it. Shift click to add it with "and". */
export const clickToUse: Text = /* @__PURE__ */ made(`Click to use it. Shift click to add it with "and".`);

/** help: Combine */
export const combine: Text = /* @__PURE__ */ made(`Combine`);

/** help: Compare */
export const compare: Text = /* @__PURE__ */ made(`Compare`);

/** status: … */
export const countUnknown: Text = /* @__PURE__ */ made(`…`);

/** help: dates need no quotes */
export const datesNeedNoQuotes: Text = /* @__PURE__ */ made(`dates need no quotes`);

/** status: Editing  */
export const editing: Text = /* @__PURE__ */ made(`Editing `);

/** status:  · Enter changes it, Esc leaves it */
export const editingKeys: Text = /* @__PURE__ */ made(` · Enter changes it, Esc leaves it`);

/** help: either */
export const either: Text = /* @__PURE__ */ made(`either`);

/** hint: Enter to apply */
export const enterToApply: Text = /* @__PURE__ */ made(`Enter to apply`);

/** help: equals */
export const equals: Text = /* @__PURE__ */ made(`equals`);

/** help: Existence and types */
export const existenceAndTypes: Text = /* @__PURE__ */ made(`Existence and types`);

/** help: Formats */
export const formats: Text = /* @__PURE__ */ made(`Formats`);

/** help: group */
export const grouped: Text = /* @__PURE__ */ made(`group`);

/** empty: Filters you use appear here */
export const historyEmpty: Text = /* @__PURE__ */ made(`Filters you use appear here`);

/** help: holds this value */
export const holdsThisValue: Text = /* @__PURE__ */ made(`holds this value`);

/** help: how many items */
export const howManyElements: Text = /* @__PURE__ */ made(`how many items`);

/** help: icontains ignores case */
export const icontainsIgnoresCase: Text = /* @__PURE__ */ made(`icontains ignores case`);

/** help: is not, or is missing */
export const isNotOrMissing: Text = /* @__PURE__ */ made(`is not, or is missing`);

/** hint: Keep at the top */
export const keepAtTop: Text = /* @__PURE__ */ made(`Keep at the top`);

/** hint: Make this filter a stage (N) */
export const makeStage: Text = /* @__PURE__ */ made(`Make this filter a stage (N)`);

/** status: {count:match} · {share:percent2} */
export const matches = (count: number, share: number): Text => made(`${plural(count, 'match', 'matches')} · ${formatPercent(share, 2)}`);

/** action: … */
export const middleStages: Text = /* @__PURE__ */ made(`…`);

/** reader: {count:number} more stages */
export const moreStages = (count: number): Text => made(`${formatCount(count)} more stages`);

/** help: the key, in an object */
export const nameInObject: Text = /* @__PURE__ */ made(`the key, in an object`);

/** help: none of these */
export const noneOfThese: Text = /* @__PURE__ */ made(`none of these`);

/** error: The filter was not applied: the connection to bigjson was lost */
export const notAppliedLost: Text = /* @__PURE__ */ made(`The filter was not applied: the connection to bigjson was lost`);

/** error: The filter was not applied, because the records were opened again. Press Enter to apply it. */
export const notAppliedReopened: Text = /* @__PURE__ */ made(`The filter was not applied, because the records were opened again. Press Enter to apply it.`);

/** error: The filter was not removed: the connection to bigjson was lost */
export const notRemovedLost: Text = /* @__PURE__ */ made(`The filter was not removed: the connection to bigjson was lost`);

/** error: The filter was not removed, because the records were opened again. Press Enter to remove it. */
export const notRemovedReopened: Text = /* @__PURE__ */ made(`The filter was not removed, because the records were opened again. Press Enter to remove it.`);

/** help: numbers, with spaces around the minus */
export const numbersWithMinus: Text = /* @__PURE__ */ made(`numbers, with spaces around the minus`);

/** help: one item, both */
export const oneElementBoth: Text = /* @__PURE__ */ made(`one item, both`);

/** help: one of these */
export const oneOfThese: Text = /* @__PURE__ */ made(`one of these`);

/** help: opposite */
export const opposite: Text = /* @__PURE__ */ made(`opposite`);

/** placeholder: Filter records, such as level == "error" and latency_ms > 500 */
export const placeholder: Text = /* @__PURE__ */ made(`Filter records, such as level == "error" and latency_ms > 500`);

/** help: present, but null */
export const presentButNull: Text = /* @__PURE__ */ made(`present, but null`);

/** label: Query */
export const queryLabel: Text = /* @__PURE__ */ made(`Query`);

/** placeholder: Optional: what to make of each record, such as $.filter(level == "error").map(r => r.id) */
export const queryPlaceholder: Text = /* @__PURE__ */ made(`Optional: what to make of each record, such as $.filter(level == "error").map(r => r.id)`);

/** help: the raw text */
export const rawText: Text = /* @__PURE__ */ made(`the raw text`);

/** reader: Recent filters */
export const recentFilters: Text = /* @__PURE__ */ made(`Recent filters`);

/** help: Record info */
export const recordInfo: Text = /* @__PURE__ */ made(`Record info`);

/** help: record number */
export const recordNumber: Text = /* @__PURE__ */ made(`record number`);

/** help: regular expression */
export const regularExpression: Text = /* @__PURE__ */ made(`regular expression`);

/** action: Remove star */
export const removeStar: Text = /* @__PURE__ */ made(`Remove star`);

/** hint: The rest of {filter} */
export const restOf = (filter: string): Text => made(`The rest of ${filter}`);

/** help: Sets */
export const sets: Text = /* @__PURE__ */ made(`Sets`);

/** help: size of the record */
export const sizeOfRecord: Text = /* @__PURE__ */ made(`size of the record`);

/** status: {count:number} so far */
export const soFar = (count: number): Text => made(`${formatCount(count)} so far`);

/** reader: Stages between */
export const stagesBetween: Text = /* @__PURE__ */ made(`Stages between`);

/** reader: Add star */
export const star: Text = /* @__PURE__ */ made(`Add star`);

/** reader: Filter syntax */
export const syntax: Text = /* @__PURE__ */ made(`Filter syntax`);

/** help: Text */
export const textGroup: Text = /* @__PURE__ */ made(`Text`);

/** help: type as text */
export const typeAsText: Text = /* @__PURE__ */ made(`type as text`);

/** help: type of the value */
export const typeOfValue: Text = /* @__PURE__ */ made(`type of the value`);

/** help: length */
export const valueLength: Text = /* @__PURE__ */ made(`length`);
