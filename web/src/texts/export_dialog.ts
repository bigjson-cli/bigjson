// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** label: Write texts as they are */
export const asTheyAre: Text = /* @__PURE__ */ made(`Write texts as they are`);

/** part:  before it was stopped */
export const beforeStopped: Text = /* @__PURE__ */ made(` before it was stopped`);

/** warning: Broken records are left out */
export const brokenAreLeftOut: Text = /* @__PURE__ */ made(`Broken records are left out`);

/** warning: {count:number} broken record is left out | {count:number} broken records are left out */
export const brokenLeftOut = (count: number): Text => count === 1 ? made(`${formatCount(count)} broken record is left out`) : made(`${formatCount(count)} broken records are left out`);

/** hint: The columns are the fields of the records. Start from the fields to choose them. */
export const columnsNote: Text = /* @__PURE__ */ made(`The columns are the fields of the records. Start from the fields to choose them.`);

/** label: CSV, a table with commas */
export const csv: Text = /* @__PURE__ */ made(`CSV, a table with commas`);

/** action: Export */
export const doExport: Text = /* @__PURE__ */ made(`Export`);

/** question: {name} exists. Replace it? */
export const exists = (name: string): Text => made(`${name} exists. Replace it?`);

/** notification: Exported {count:record} */
export const exported = (count: number): Text => made(`Exported ${plural(count, 'record', 'records')}`);

/** part: , {count:number} broken record left out | , {count:number} broken records left out */
export const exportedBroken = (count: number): Text => count === 1 ? made(`, ${formatCount(count)} broken record left out`) : made(`, ${formatCount(count)} broken records left out`);

/** part: , {count:number} not finished */
export const exportedNotFinished = (count: number): Text => made(`, ${formatCount(count)} not finished`);

/** part:  to {path} */
export const exportedTo = (path: string): Text => made(` to ${path}`);

/** status: Exporting… */
export const exporting: Text = /* @__PURE__ */ made(`Exporting…`);

/** part: : the first is record {record:number} */
export const firstNotFinished = (record: number): Text => made(`: the first is record ${formatCount(record)}`);

/** label: For Excel */
export const forExcel: Text = /* @__PURE__ */ made(`For Excel`);

/** label: Format */
export const formatLabel: Text = /* @__PURE__ */ made(`Format`);

/** status: {count:record} goes into the query | {count:record} go into the query */
export const goesIntoQuery = (count: number): Text => count === 1 ? made(`${plural(count, 'record', 'records')} goes into the query`) : made(`${plural(count, 'record', 'records')} go into the query`);

/** warning: Texts that begin with = + - @ or a tab can run as formulas in a spreadsheet */
export const guardNote: Text = /* @__PURE__ */ made(`Texts that begin with = + - @ or a tab can run as formulas in a spreadsheet`);

/** label: In  */
export const inStage: Text = /* @__PURE__ */ made(`In `);

/** label: JSON array */
export const json: Text = /* @__PURE__ */ made(`JSON array`);

/** label: JSONL, one record per line */
export const jsonl: Text = /* @__PURE__ */ made(`JSONL, one record per line`);

/** action: Leave them out */
export const leaveOut: Text = /* @__PURE__ */ made(`Leave them out`);

/** label: Values that are not there */
export const missing: Text = /* @__PURE__ */ made(`Values that are not there`);

/** error: There is not enough space for the download */
export const noSpaceDownload: Text = /* @__PURE__ */ made(`There is not enough space for the download`);

/** error: These records have too many fields for this, or too long names. Write a query with those that you want. */
export const noStart: Text = /* @__PURE__ */ made(`These records have too many fields for this, or too long names. Write a query with those that you want.`);

/** error: The value must be JSON: text needs double quotes */
export const notJson: Text = /* @__PURE__ */ made(`The value must be JSON: text needs double quotes`);

/** error: The download cannot be written */
export const notWritten: Text = /* @__PURE__ */ made(`The download cannot be written`);

/** label: Preview */
export const preview: Text = /* @__PURE__ */ made(`Preview`);

/** status: All {outputs:output} of {looked:record} */
export const previewAll = (looked: number, outputs: number): Text => made(`All ${plural(outputs, 'output', 'outputs')} of ${plural(looked, 'record', 'records')}`);

/** part:  · {count:number} broken left out */
export const previewBroken = (count: number): Text => made(` · ${formatCount(count)} broken left out`);

/** status: The first {outputs:output} of {looked:record} */
export const previewFirst = (looked: number, outputs: number): Text => made(`The first ${plural(outputs, 'output', 'outputs')} of ${plural(looked, 'record', 'records')}`);

/** status: None of the first {looked:record} gives an output */
export const previewNone = (looked: number): Text => made(`None of the first ${plural(looked, 'record', 'records')} gives an output`);

/** part:  · {count:number} not finished */
export const previewNotFinished = (count: number): Text => made(` · ${formatCount(count)} not finished`);

/** status: {outputs:output} so far, still looking for matching records */
export const previewSoFar = (outputs: number): Text => made(`${plural(outputs, 'output', 'outputs')} so far, still looking for matching records`);

/** empty: Queries you use appear here */
export const queriesEmpty: Text = /* @__PURE__ */ made(`Queries you use appear here`);

/** reader: Recent queries */
export const recentQueries: Text = /* @__PURE__ */ made(`Recent queries`);

/** question: Replace {name:apart}? */
export const replaceTitle = (name: string): Text => made(`Replace ${`\u2068${name}\u2069`}?`);

/** part:  so far */
export const soFar: Text = /* @__PURE__ */ made(` so far`);

/** hint:  They come from a sample. A field that only few records have can be missing. */
export const someFieldsNote: Text = /* @__PURE__ */ made(` They come from a sample. A field that only few records have can be missing.`);

/** status: Stopping… */
export const stopping: Text = /* @__PURE__ */ made(`Stopping…`);

/** title: Export records */
export const title: Text = /* @__PURE__ */ made(`Export records`);

/** title: Export matching records */
export const titleMatching: Text = /* @__PURE__ */ made(`Export matching records`);

/** status: {count:record} to export */
export const toExport = (count: number): Text => made(`${plural(count, 'record', 'records')} to export`);

/** label: TSV, a table with tabs */
export const tsv: Text = /* @__PURE__ */ made(`TSV, a table with tabs`);

/** reader: Value to write */
export const valueToWrite: Text = /* @__PURE__ */ made(`Value to write`);

/** label: Where  */
export const whereFilter: Text = /* @__PURE__ */ made(`Where `);

/** hint: This query needs whole records and is slower */
export const wholeNote: Text = /* @__PURE__ */ made(`This query needs whole records and is slower`);

/** action: Write null */
export const writeNull: Text = /* @__PURE__ */ made(`Write null`);

/** label: Write to */
export const writeTo: Text = /* @__PURE__ */ made(`Write to`);

/** action: Write this value */
export const writeValue: Text = /* @__PURE__ */ made(`Write this value`);
