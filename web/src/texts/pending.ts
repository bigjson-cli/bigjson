// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** reader: Pending changes */
export const bar: Text = /* @__PURE__ */ made(`Pending changes`);

/** action: Changes */
export const changes: Text = /* @__PURE__ */ made(`Changes`);

/** action: Discard all */
export const discardAll: Text = /* @__PURE__ */ made(`Discard all`);

/** action: Redo */
export const redo: Text = /* @__PURE__ */ made(`Redo`);

/** action: Save */
export const save: Text = /* @__PURE__ */ made(`Save`);

/** action: Stop */
export const stopSaving: Text = /* @__PURE__ */ made(`Stop`);

/** action: Undo */
export const undo: Text = /* @__PURE__ */ made(`Undo`);
