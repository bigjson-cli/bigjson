// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** label: record ≈{number:number} */
export const about = (number: number): Text => made(`record ≈${formatCount(number)}`);

/** error: The browser did not allow copying */
export const copyRefused: Text = /* @__PURE__ */ made(`The browser did not allow copying`);

/** error: No file is open. */
export const noFileOpen: Text = /* @__PURE__ */ made(`No file is open.`);

/** error: These records are not open. */
export const notOpen: Text = /* @__PURE__ */ made(`These records are not open.`);

/** notification: This part is shown as soon as the file has been read so far. */
export const notReadYet: Text = /* @__PURE__ */ made(`This part is shown as soon as the file has been read so far.`);

/** error: This can be opened as soon as the number of the record is known. */
export const numberUnknown: Text = /* @__PURE__ */ made(`This can be opened as soon as the number of the record is known.`);

/** label: record {number:number} */
export const numbered = (number: number): Text => made(`record ${formatCount(number)}`);

/** error: Only an array or an object can be opened on its own. */
export const onlyContainer: Text = /* @__PURE__ */ made(`Only an array or an object can be opened on its own.`);

/** error: This part of the file is gone. */
export const partGone: Text = /* @__PURE__ */ made(`This part of the file is gone.`);

/** action: Unfold fully */
export const unfoldFully: Text = /* @__PURE__ */ made(`Unfold fully`);

/** label: record */
export const unnumbered: Text = /* @__PURE__ */ made(`record`);
