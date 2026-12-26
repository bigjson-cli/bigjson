// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** reason: control character in a string */
export const control: Text = /* @__PURE__ */ made(`control character in a string`);

/** reason: empty line */
export const empty: Text = /* @__PURE__ */ made(`empty line`);

/** reason: escape that JSON does not allow */
export const escape: Text = /* @__PURE__ */ made(`escape that JSON does not allow`);

/** reason: the value is not complete */
export const incomplete: Text = /* @__PURE__ */ made(`the value is not complete`);

/** reason: not valid UTF-8 */
export const notUtf8: Text = /* @__PURE__ */ made(`not valid UTF-8`);

/** reason: text after the end of the value */
export const trailing: Text = /* @__PURE__ */ made(`text after the end of the value`);

/** reason: unexpected character */
export const unexpected: Text = /* @__PURE__ */ made(`unexpected character`);
