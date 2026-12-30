// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reader: About record {number:number} */
export const aboutRecord = (number: number): Text => made(`About record ${formatCount(number)}`);

/** reader: {name:text}, end */
export const end = (name: Text): Text => made(`${name}, end`);

/** reader: {name:text}, collapsed */
export const folded = (name: Text): Text => made(`${name}, collapsed`);

/** reader: {name:text}, collapsed, {count:item} */
export const foldedItems = (count: number, name: Text): Text => made(`${name}, collapsed, ${plural(count, 'item', 'items')}`);

/** reader: {name:text}, collapsed, {count:key} */
export const foldedKeys = (count: number, name: Text): Text => made(`${name}, collapsed, ${plural(count, 'key', 'keys')}`);

/** reader: {file:data}, {line:text} */
export const inFile = (file: string, line: Text): Text => made(`${file}, ${line}`);

/** reader: {name:text}, a text of {size:bytes} */
export const longText = (name: Text, size: number): Text => made(`${name}, a text of ${formatBytes(size)}`);

/** reader: {record:text}, not valid JSON */
export const notJson = (record: Text): Text => made(`${record}, not valid JSON`);

/** reader: {record:text}, not valid JSON: {reason:text} */
export const notJsonBecause = (reason: Text, record: Text): Text => made(`${record}, not valid JSON: ${reason}`);

/** reader: Record {number:number} */
export const record = (number: number): Text => made(`Record ${formatCount(number)}`);

/** reader: {record:text}, {key} */
export const recordWithKey = (key: string, record: Text): Text => made(`${record}, ${key}`);

/** reader: Record */
export const recordWithoutNumber: Text = /* @__PURE__ */ made(`Record`);

/** reader: {name:text}, expanded */
export const unfolded = (name: Text): Text => made(`${name}, expanded`);

/** reader: {name:text}, expanded, {count:item} */
export const unfoldedItems = (count: number, name: Text): Text => made(`${name}, expanded, ${plural(count, 'item', 'items')}`);

/** reader: {name:text}, expanded, {count:key} */
export const unfoldedKeys = (count: number, name: Text): Text => made(`${name}, expanded, ${plural(count, 'key', 'keys')}`);

/** reader: {name:text}: {value} */
export const value = (name: Text, value: string): Text => made(`${name}: ${value}`);
