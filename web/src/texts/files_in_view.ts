// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** hint: Add to the view */
export const addToView: Text = /* @__PURE__ */ made(`Add to the view`);

/** action: All files */
export const allFiles: Text = /* @__PURE__ */ made(`All files`);

/** reader: All files in view */
export const allInView: Text = /* @__PURE__ */ made(`All files in view`);

/** title: All {files:number} files */
export const allTitle = (files: number): Text => made(`All ${formatCount(files)} files`);

/** status: {here:text} · {count:number} out of view */
export const andOutOfView = (count: number, here: Text): Text => made(`${here} · ${formatCount(count)} out of view`);

/** hint: Back to the files before */
export const back: Text = /* @__PURE__ */ made(`Back to the files before`);

/** title: Fields of {files:number} files */
export const fieldsOf = (files: number): Text => made(`Fields of ${formatCount(files)} files`);

/** error: {file:data} cannot be shown: {reason:text} */
export const fileFailed = (file: string, reason: Text): Text => made(`${file} cannot be shown: ${reason}`);

/** title: File */
export const fileHeading: Text = /* @__PURE__ */ made(`File`);

/** title: {files:number} files */
export const filesTitle = (files: number): Text => made(`${formatCount(files)} files`);

/** reader: {file:data} in view */
export const inViewName = (file: string): Text => made(`${file} in view`);

/** hint: In view */
export const isInView: Text = /* @__PURE__ */ made(`In view`);

/** status: {file:data} · key number {number:number} */
export const keyOf = (file: string, number: number): Text => made(`${file} · key number ${formatCount(number)}`);

/** part: {count:number} match */
export const matched = (count: number): Text => made(`${formatCount(count)} match`);

/** part: {count:number} match · {size:bytes} */
export const matchesWithSize = (count: number, size: number): Text => made(`${formatCount(count)} match · ${formatBytes(size)}`);

/** status: {count:number} more change in a file out of view | {count:number} more changes in files out of view */
export const moreOutOfView = (count: number): Text => count === 1 ? made(`${formatCount(count)} more change in a file out of view`) : made(`${formatCount(count)} more changes in files out of view`);

/** part: cannot be counted */
export const notCounted: Text = /* @__PURE__ */ made(`cannot be counted`);

/** status: One file always stays in view */
export const oneStays: Text = /* @__PURE__ */ made(`One file always stays in view`);

/** status: {count:number} change in a file out of view | {count:number} changes in files out of view */
export const outOfView = (count: number): Text => count === 1 ? made(`${formatCount(count)} change in a file out of view`) : made(`${formatCount(count)} changes in files out of view`);

/** status: {file:data} · record {number:number} */
export const recordOf = (file: string, number: number): Text => made(`${file} · record ${formatCount(number)}`);

/** hint: Remove from the view */
export const removeFromView: Text = /* @__PURE__ */ made(`Remove from the view`);

/** hint: View all files */
export const viewAll: Text = /* @__PURE__ */ made(`View all files`);

/** hint: View only this file */
export const viewOnly: Text = /* @__PURE__ */ made(`View only this file`);
