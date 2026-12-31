// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, formatPercent, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** action: Bulk edit */
export const bulkEdit: Text = /* @__PURE__ */ made(`Bulk edit`);

/** action: Bulk edit {count:record} */
export const bulkEditRecords = (count: number): Text => made(`Bulk edit ${plural(count, 'record', 'records')}`);

/** action: Clear the search */
export const clearSearch: Text = /* @__PURE__ */ made(`Clear the search`);

/** action: Collapse all */
export const collapseAll: Text = /* @__PURE__ */ made(`Collapse all`);

/** hint: Edit the filter */
export const editFilter: Text = /* @__PURE__ */ made(`Edit the filter`);

/** label: Expand levels */
export const expandLevels: Text = /* @__PURE__ */ made(`Expand levels`);

/** action: Export… */
export const exportDialog: Text = /* @__PURE__ */ made(`Export…`);

/** action: Export {count:record}… */
export const exportRecords = (count: number): Text => made(`Export ${plural(count, 'record', 'records')}…`);

/** action: Filter */
export const filterButton: Text = /* @__PURE__ */ made(`Filter`);

/** hint: Filter ({key:data}) */
export const filterHint = (key: string): Text => made(`Filter (${key})`);

/** label: Filter */
export const filterLine: Text = /* @__PURE__ */ made(`Filter`);

/** reader: Found at {path:data}: {value:data} */
export const foundAt = (path: string, value: string): Text => made(`Found at ${path}: ${value}`);

/** reader: Found at {path:data} */
export const foundName = (path: string): Text => made(`Found at ${path}`);

/** reader: Found: {value:data} */
export const foundNear = (value: string): Text => made(`Found: ${value}`);

/** action: Look in all files, {count:number} match */
export const lookInAll = (count: number): Text => made(`Look in all files, ${formatCount(count)} match`);

/** status: {count:number} match · {share:percent} */
export const matched = (count: number, share: number): Text => made(`${formatCount(count)} match · ${formatPercent(share)}`);

/** reader: More */
export const more: Text = /* @__PURE__ */ made(`More`);

/** part: search or filter first */
export const narrowFirst: Text = /* @__PURE__ */ made(`search or filter first`);

/** empty: No record matches in {file:data} */
export const noMatchIn = (file: string): Text => made(`No record matches in ${file}`);

/** empty: No record matches in these {files:number} files */
export const noMatchInFiles = (files: number): Text => made(`No record matches in these ${formatCount(files)} files`);

/** status: Changes not applied */
export const notApplied: Text = /* @__PURE__ */ made(`Changes not applied`);

/** title: Stages of before */
export const recentStages: Text = /* @__PURE__ */ made(`Stages of before`);

/** action: Remove the filter */
export const removeFilter: Text = /* @__PURE__ */ made(`Remove the filter`);

/** placeholder: Search the records */
export const search: Text = /* @__PURE__ */ made(`Search the records`);

/** action: Search everything */
export const searchEverything: Text = /* @__PURE__ */ made(`Search everything`);

/** action: Search in {field:data} */
export const searchIn = (field: string): Text => made(`Search in ${field}`);

/** placeholder: Search the keys and values */
export const searchInObject: Text = /* @__PURE__ */ made(`Search the keys and values`);

/** reader: Search the records */
export const searchName: Text = /* @__PURE__ */ made(`Search the records`);

/** action: Search */
export const searchRecord: Text = /* @__PURE__ */ made(`Search`);

/** notification: This search is too long */
export const searchTooLong: Text = /* @__PURE__ */ made(`This search is too long`);

/** action: Show all records */
export const showAll: Text = /* @__PURE__ */ made(`Show all records`);

/** status: {count:number} so far */
export const soFar = (count: number): Text => made(`${formatCount(count)} so far`);

/** status: The stages of this file are one filter now. The others are in Recent. */
export const stagesJoined: Text = /* @__PURE__ */ made(`The stages of this file are one filter now. The others are in Recent.`);

/** status: The stages of this file are too long for one filter. They are in Recent. */
export const stagesNotJoined: Text = /* @__PURE__ */ made(`The stages of this file are too long for one filter. They are in Recent.`);

/** part: still counting */
export const stillCounting: Text = /* @__PURE__ */ made(`still counting`);

/** label: Search: {typed:apart} */
export const wasSearched = (typed: string): Text => made(`Search: ${`\u2068${typed}\u2069`}`);

/** label: Search in {field:apart}: {typed:apart} */
export const wasSearchedIn = (field: string, typed: string): Text => made(`Search in ${`\u2068${field}\u2069`}: ${`\u2068${typed}\u2069`}`);

/** action: Wrap long lines */
export const wrapLines: Text = /* @__PURE__ */ made(`Wrap long lines`);

/** action: Zoom */
export const zoom: Text = /* @__PURE__ */ made(`Zoom`);

/** action: Zoom into a list */
export const zoomInto: Text = /* @__PURE__ */ made(`Zoom into a list`);
