// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes } from '../format.ts';
import { made, type Text } from '../text.ts';

/** error: Another program has this file open */
export const locked: Text = /* @__PURE__ */ made(`Another program has this file open`);

/** error: This file has more than one name on the disk, so it cannot be saved in its place. Use Save as. */
export const moreThanOneName: Text = /* @__PURE__ */ made(`This file has more than one name on the disk, so it cannot be saved in its place. Use Save as.`);

/** error: This is the path of the file itself. Use Save. */
export const ownPath: Text = /* @__PURE__ */ made(`This is the path of the file itself. Use Save.`);

/** error: {file} is still being written to. What is added after the save is lost if that program keeps the file open. */
export const stillGrowing = (file: string): Text => made(`${file} is still being written to. What is added after the save is lost if that program keeps the file open.`);

/** error: {file} is open in bigjson. Choose another name. */
export const targetIsOpen = (file: string): Text => made(`${file} is open in bigjson. Choose another name.`);

/** error: Saving needs about {needed:bytes}, and {free:bytes} are free */
export const tooLittleSpace = (free: number, needed: number): Text => made(`Saving needs about ${formatBytes(needed)}, and ${formatBytes(free)} are free`);
