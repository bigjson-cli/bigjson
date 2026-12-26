// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: The path does not end with the name of a file */
export const noFileName: Text = /* @__PURE__ */ made(`The path does not end with the name of a file`);

/** error: {path} is outside the folders given with --root */
export const outsideRoot = (path: string): Text => made(`${path} is outside the folders given with --root`);

/** error: The path is too long */
export const tooLong: Text = /* @__PURE__ */ made(`The path is too long`);
