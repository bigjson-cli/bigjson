// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: Another program has this file open */
export const locked: Text = /* @__PURE__ */ made(`Another program has this file open`);

/** error: Saving needs about {needed:plain} bytes, and {free:plain} are free */
export const tooLittleSpace = (free: number, needed: number): Text => made(`Saving needs about ${needed} bytes, and ${free} are free`);
