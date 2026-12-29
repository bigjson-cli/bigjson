// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes } from '../format.ts';
import { made, type Text } from '../text.ts';

/** action: Apply */
export const apply: Text = /* @__PURE__ */ made(`Apply`);

/** notification: This menu is out of date. Open it again to rename the key. */
export const menuOutdated: Text = /* @__PURE__ */ made(`This menu is out of date. Open it again to rename the key.`);

/** notification: The record may have changed, and your text for the new name is lost */
export const nameLost: Text = /* @__PURE__ */ made(`The record may have changed, and your text for the new name is lost`);

/** reader: New key */
export const newKey: Text = /* @__PURE__ */ made(`New key`);

/** error: This change cannot be made. Your text stays here. */
export const notMade: Text = /* @__PURE__ */ made(`This change cannot be made. Your text stays here.`);

/** reader: Record as JSON */
export const recordAsJson: Text = /* @__PURE__ */ made(`Record as JSON`);

/** title: Rename key */
export const renameKey: Text = /* @__PURE__ */ made(`Rename key`);

/** error: This record has {bytes:bytes}, and the limit is {limit:bytes}. Edit single values. */
export const tooLargeToEdit = (bytes: number, limit: number): Text => made(`This record has ${formatBytes(bytes)}, and the limit is ${formatBytes(limit)}. Edit single values.`);

/** status: Valid JSON */
export const validJson: Text = /* @__PURE__ */ made(`Valid JSON`);
