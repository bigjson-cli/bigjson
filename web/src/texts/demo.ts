// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: The demo server failed on `{op}`: {error:system} */
export const failedOn = (error: string, op: string): Text => made(`The demo server failed on \`${op}\`: ${error}`);

/** error: The demo server keeps no copies. */
export const noCopies: Text = /* @__PURE__ */ made(`The demo server keeps no copies.`);

/** error: The demo server has no handler for `{op}`. */
export const noHandler = (op: string): Text => made(`The demo server has no handler for \`${op}\`.`);

/** error: The demo server reads `{name}` only as {kind}. */
export const readsOnlyAs = (kind: string, name: string): Text => made(`The demo server reads \`${name}\` only as ${kind}.`);
