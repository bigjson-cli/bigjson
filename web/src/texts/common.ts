// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** action: Cancel */
export const cancel: Text = /* @__PURE__ */ made(`Cancel`);

/** action: Close */
export const close: Text = /* @__PURE__ */ made(`Close`);

/** error: The connection to bigjson was lost */
export const connectionLost: Text = /* @__PURE__ */ made(`The connection to bigjson was lost`);

/** action: Create */
export const create: Text = /* @__PURE__ */ made(`Create`);

/** action: Delete */
export const doDelete: Text = /* @__PURE__ */ made(`Delete`);

/** action: Download */
export const download: Text = /* @__PURE__ */ made(`Download`);

/** action: Duplicate */
export const duplicate: Text = /* @__PURE__ */ made(`Duplicate`);

/** action: Continue */
export const goAhead: Text = /* @__PURE__ */ made(`Continue`);

/** label: More */
export const more: Text = /* @__PURE__ */ made(`More`);

/** label: Name */
export const name: Text = /* @__PURE__ */ made(`Name`);

/** action: Open */
export const open: Text = /* @__PURE__ */ made(`Open`);

/** status: Opening {name}… */
export const opening = (name: string): Text => made(`Opening ${name}…`);

/** action: Rename */
export const rename: Text = /* @__PURE__ */ made(`Rename`);

/** action: Save */
export const save: Text = /* @__PURE__ */ made(`Save`);

/** action: Stop */
export const stop: Text = /* @__PURE__ */ made(`Stop`);

/** action: Try again */
export const tryAgain: Text = /* @__PURE__ */ made(`Try again`);
