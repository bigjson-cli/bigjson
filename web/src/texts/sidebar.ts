// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** label: All files */
export const allFiles: Text = /* @__PURE__ */ made(`All files`);

/** reader: Files */
export const files: Text = /* @__PURE__ */ made(`Files`);

/** hint: Only the first {count:plain} entries are shown. */
export const firstEntries = (count: number): Text => made(`Only the first ${count} entries are shown.`);

/** reader: Folder */
export const folder: Text = /* @__PURE__ */ made(`Folder`);

/** label: JSON files */
export const jsonFiles: Text = /* @__PURE__ */ made(`JSON files`);

/** action: Open {count:plain} files */
export const openCount = (count: number): Text => made(`Open ${count} files`);

/** action: Open file */
export const openFile: Text = /* @__PURE__ */ made(`Open file`);

/** title: Open files */
export const openTitle: Text = /* @__PURE__ */ made(`Open files`);

/** label: Recent */
export const recent: Text = /* @__PURE__ */ made(`Recent`);

/** error: bigjson is still opening this file. Try again in a moment. */
export const stillOpening: Text = /* @__PURE__ */ made(`bigjson is still opening this file. Try again in a moment.`);

/** reader: Which files */
export const whichFiles: Text = /* @__PURE__ */ made(`Which files`);
