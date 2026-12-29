// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** error: No file is open. */
export const noFileOpen: Text = /* @__PURE__ */ made(`No file is open.`);

/** error: These records are not open. */
export const notOpen: Text = /* @__PURE__ */ made(`These records are not open.`);

/** label: record {number:number} */
export const numbered = (number: number): Text => made(`record ${formatCount(number)}`);

/** action: Unfold fully */
export const unfoldFully: Text = /* @__PURE__ */ made(`Unfold fully`);

/** label: record */
export const unnumbered: Text = /* @__PURE__ */ made(`record`);
