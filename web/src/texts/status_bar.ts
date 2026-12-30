// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, formatPercent, formatSeconds, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** notification: Copied */
export const copied: Text = /* @__PURE__ */ made(`Copied`);

/** part: counted in {elapsed:seconds} */
export const countedIn = (elapsed: number): Text => made(`counted in ${formatSeconds(elapsed)}`);

/** status: Counting… {percent:plain}% */
export const counting = (percent: number): Text => made(`Counting… ${percent}%`);

/** hint: Answered from the index on {fields} */
export const fromIndexOn = (fields: string): Text => made(`Answered from the index on ${fields}`);

/** hint: Answered from indexes */
export const fromIndexes: Text = /* @__PURE__ */ made(`Answered from indexes`);

/** hint: Answered from the indexes on {fields} */
export const fromIndexesOn = (fields: string): Text => made(`Answered from the indexes on ${fields}`);

/** error: Enter a number, a percentage, first or last */
export const goBad: Text = /* @__PURE__ */ made(`Enter a number, a percentage, first or last`);

/** hint: A record number, a percentage, first or last */
export const goHint: Text = /* @__PURE__ */ made(`A record number, a percentage, first or last`);

/** hint: A record number up to {count:number} in {file:data}, or a percentage, first or last of these {files:number} files */
export const goHintInFiles = (count: number, file: string, files: number): Text => made(`A record number up to ${formatCount(count)} in ${file}, or a percentage, first or last of these ${formatCount(files)} files`);

/** hint: A record number in {file:data}, or a percentage, first or last of these {files:number} files */
export const goHintInFilesUnread = (file: string, files: number): Text => made(`A record number in ${file}, or a percentage, first or last of these ${formatCount(files)} files`);

/** hint: A record number up to {count:number}, a percentage, first or last */
export const goHintUpTo = (count: number): Text => made(`A record number up to ${formatCount(count)}, a percentage, first or last`);

/** placeholder: 1204331, 60%, first or last */
export const goPlaceholder: Text = /* @__PURE__ */ made(`1204331, 60%, first or last`);

/** reader: Go to */
export const goTo: Text = /* @__PURE__ */ made(`Go to`);

/** reader: Go to record */
export const goToRecord: Text = /* @__PURE__ */ made(`Go to record`);

/** action: Index {field} */
export const indexField = (field: string): Text => made(`Index ${field}`);

/** action: Index {count:number} fields */
export const indexFields = (count: number): Text => made(`Index ${formatCount(count)} fields`);

/** status: · index */
export const indexMark: Text = /* @__PURE__ */ made(`· index`);

/** part: indexed */
export const indexed: Text = /* @__PURE__ */ made(`indexed`);

/** part: indexing */
export const indexing: Text = /* @__PURE__ */ made(`indexing`);

/** part: indexing {percent:plain}% */
export const indexingPercent = (percent: number): Text => made(`indexing ${percent}%`);

/** status: Looking for record {number:number}… */
export const lookingFor = (number: number): Text => made(`Looking for record ${formatCount(number)}…`);

/** status: {count:match} */
export const matches = (count: number): Text => made(`${plural(count, 'match', 'matches')}`);

/** status: Key number ≈{number:number} · {share:percent} */
export const memberAbout = (number: number, share: number): Text => made(`Key number ≈${formatCount(number)} · ${formatPercent(share)}`);

/** status: Key number {number:number} · {share:percent} */
export const memberAt = (number: number, share: number): Text => made(`Key number ${formatCount(number)} · ${formatPercent(share)}`);

/** status: {count:key} */
export const members = (count: number): Text => made(`${plural(count, 'key', 'keys')}`);

/** status: Record ≈{number:number} · {share:percent} */
export const recordAbout = (number: number, share: number): Text => made(`Record ≈${formatCount(number)} · ${formatPercent(share)}`);

/** status: Record {number:number} · {share:percent} */
export const recordAt = (number: number, share: number): Text => made(`Record ${formatCount(number)} · ${formatPercent(share)}`);

/** status: {count:record} */
export const records = (count: number): Text => made(`${plural(count, 'record', 'records')}`);

/** notification: Session {name} was opened in another tab */
export const sessionElsewhere = (name: string): Text => made(`Session ${name} was opened in another tab`);

/** status: Counting stopped at {share:percent0} */
export const stoppedAt = (share: number): Text => made(`Counting stopped at ${formatPercent(share, 0)}`);

/** status: {count:record} untested */
export const tooLarge = (count: number): Text => made(`${plural(count, 'record', 'records')} untested`);

/** status: Some matches are not marked */
export const unmarked: Text = /* @__PURE__ */ made(`Some matches are not marked`);
