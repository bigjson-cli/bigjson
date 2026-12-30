// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes } from '../format.ts';
import { made, type Text } from '../text.ts';

/** action: Add */
export const add: Text = /* @__PURE__ */ made(`Add`);

/** part: building {percent:plain}% */
export const building = (percent: number): Text => made(`building ${percent}%`);

/** status: {state:text}. The built part is used. */
export const builtPartUsed = (state: Text): Text => made(`${state}. The built part is used.`);

/** status: {count:plain} of {max:plain} */
export const count = (count: number, max: number): Text => made(`${count} of ${max}`);

/** hint: An index makes filters on its field fast, also when the file is larger than your memory. Filters that search the whole record do not use it. */
export const explanation: Text = /* @__PURE__ */ made(`An index makes filters on its field fast, also when the file is larger than your memory. Filters that search the whole record do not use it.`);

/** label: Field to index */
export const fieldToIndex: Text = /* @__PURE__ */ made(`Field to index`);

/** label: Fields */
export const fields: Text = /* @__PURE__ */ made(`Fields`);

/** action: Continue */
export const goOn: Text = /* @__PURE__ */ made(`Continue`);

/** action: Index this field */
export const indexThisField: Text = /* @__PURE__ */ made(`Index this field`);

/** status: Indexed */
export const indexed: Text = /* @__PURE__ */ made(`Indexed`);

/** status: Indexing {percent:plain}% */
export const indexingField = (percent: number): Text => made(`Indexing ${percent}%`);

/** part: indexing {path} {percent:plain}% */
export const indexingPath = (path: string, percent: number): Text => made(`indexing ${path} ${percent}%`);

/** notification: {path} is indexed */
export const isIndexed = (path: string): Text => made(`${path} is indexed`);

/** hint: {list} is indexed: {field} is a part of it */
export const listIsIndexed = (field: string, list: string): Text => made(`${list} is indexed: ${field} is a part of it`);

/** reader: More for {path} */
export const moreFor = (path: string): Text => made(`More for ${path}`);

/** error: The index was not built */
export const notBuilt: Text = /* @__PURE__ */ made(`The index was not built`);

/** part: ready */
export const ready: Text = /* @__PURE__ */ made(`ready`);

/** action: Rebuild */
export const rebuild: Text = /* @__PURE__ */ made(`Rebuild`);

/** action: Rebuild all… */
export const rebuildAll: Text = /* @__PURE__ */ made(`Rebuild all…`);

/** warning: bigjson reads the whole file again. Do this when the file was changed and its records or counts look wrong. */
export const rebuildText: Text = /* @__PURE__ */ made(`bigjson reads the whole file again. Do this when the file was changed and its records or counts look wrong.`);

/** question: Rebuild the indexes of {name}? */
export const rebuildTitle = (name: string): Text => made(`Rebuild the indexes of ${name}?`);

/** label: Where each record starts */
export const recordStarts: Text = /* @__PURE__ */ made(`Where each record starts`);

/** label: Records */
export const records: Text = /* @__PURE__ */ made(`Records`);

/** action: Stop */
export const stop: Text = /* @__PURE__ */ made(`Stop`);

/** part: stopped at {percent:plain}% */
export const stoppedAt = (percent: number): Text => made(`stopped at ${percent}%`);

/** title: Indexes */
export const title: Text = /* @__PURE__ */ made(`Indexes`);

/** part: today, {time} */
export const todayAt = (time: string): Text => made(`today, ${time}`);

/** empty: Nothing is known about the indexes yet */
export const unknown: Text = /* @__PURE__ */ made(`Nothing is known about the indexes yet`);

/** status: {used:bytes} of {max:bytes} used */
export const used = (max: number, used: number): Text => made(`${formatBytes(used)} of ${formatBytes(max)} used`);

/** part: yesterday, {time} */
export const yesterdayAt = (time: string): Text => made(`yesterday, ${time}`);
