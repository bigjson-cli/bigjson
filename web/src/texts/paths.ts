// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reason: item {number:plain} must be a path, or an object with "path" and, if wanted, "as": "json" or "jsonl" */
export const badEntry = (number: number): Text => made(`item ${number} must be a path, or an object with "path" and, if wanted, "as": "json" or "jsonl"`);

/** reason: it is larger than {limit:bytes} */
export const listTooLarge = (limit: number): Text => made(`it is larger than ${formatBytes(limit)}`);

/** reason: it names no files */
export const namesNoFiles: Text = /* @__PURE__ */ made(`it names no files`);

/** error: The path does not end with the name of a file */
export const noFileName: Text = /* @__PURE__ */ made(`The path does not end with the name of a file`);

/** error: No JSON or JSONL files in {path} */
export const noJsonFiles = (path: string): Text => made(`No JSON or JSONL files in ${path}`);

/** reason: it is not a file */
export const notAFile: Text = /* @__PURE__ */ made(`it is not a file`);

/** error: {path} is not a folder */
export const notAFolder = (path: string): Text => made(`${path} is not a folder`);

/** error: The piped data is not a list of paths: {reason:system} */
export const notAList = (reason: string): Text => made(`The piped data is not a list of paths: ${reason}`);

/** error: {path} is not a manifest: {reason:system} */
export const notAManifest = (path: string, reason: string): Text => made(`${path} is not a manifest: ${reason}`);

/** reason: it is not an array */
export const notAnArray: Text = /* @__PURE__ */ made(`it is not an array`);

/** reason: it is not JSON ({error:system}) */
export const notJson = (error: string): Text => made(`it is not JSON (${error})`);

/** reason: it is not UTF-8 */
export const notUtf8: Text = /* @__PURE__ */ made(`it is not UTF-8`);

/** error: {path} is outside the folders given with --root */
export const outsideRoot = (path: string): Text => made(`${path} is outside the folders given with --root`);

/** error: The path is too long */
export const tooLong: Text = /* @__PURE__ */ made(`The path is too long`);
