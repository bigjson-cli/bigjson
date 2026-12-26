// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reader: About record {number:number} */
export const aboutRecord = (number: number): Text => made(`About record ${formatCount(number)}`);

/** reader: {name:text}, end */
export const end = (name: Text): Text => made(`${name}, end`);

/** reader: {name:text}, folded */
export const folded = (name: Text): Text => made(`${name}, folded`);

/** reader: {name:text}, folded, {count:item} */
export const foldedItems = (count: number, name: Text): Text => made(`${name}, folded, ${plural(count, 'item', 'items')}`);

/** reader: {name:text}, folded, {count:key} */
export const foldedKeys = (count: number, name: Text): Text => made(`${name}, folded, ${plural(count, 'key', 'keys')}`);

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

/** reader: {name:text}, unfolded */
export const unfolded = (name: Text): Text => made(`${name}, unfolded`);

/** reader: {name:text}, unfolded, {count:item} */
export const unfoldedItems = (count: number, name: Text): Text => made(`${name}, unfolded, ${plural(count, 'item', 'items')}`);

/** reader: {name:text}, unfolded, {count:key} */
export const unfoldedKeys = (count: number, name: Text): Text => made(`${name}, unfolded, ${plural(count, 'key', 'keys')}`);

/** reader: {name:text}: {value} */
export const value = (name: Text, value: string): Text => made(`${name}: ${value}`);
