// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: The path does not end with the name of a file */
export const noFileName: Text = /* @__PURE__ */ made(`The path does not end with the name of a file`);

/** error: No JSON or JSONL files in {path} */
export const noJsonFiles = (path: string): Text => made(`No JSON or JSONL files in ${path}`);

/** error: {path} is not a folder */
export const notAFolder = (path: string): Text => made(`${path} is not a folder`);

/** error: {path} is outside the folders given with --root */
export const outsideRoot = (path: string): Text => made(`${path} is outside the folders given with --root`);

/** error: The path is too long */
export const tooLong: Text = /* @__PURE__ */ made(`The path is too long`);
