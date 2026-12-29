// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** error: The folder of this file takes no new file. Use Save as. */
export const closedFolder: Text = /* @__PURE__ */ made(`The folder of this file takes no new file. Use Save as.`);

/** error: This file has {count:name}, and saving would change only one of them. Use Save as. */
export const hasNames = (count: number): Text => made(`This file has ${plural(count, 'name', 'names')}, and saving would change only one of them. Use Save as.`);

/** error: Another program has this file open */
export const locked: Text = /* @__PURE__ */ made(`Another program has this file open`);

/** error: Saving in place was never tried on Windows. Use Save as. */
export const neverTried: Text = /* @__PURE__ */ made(`Saving in place was never tried on Windows. Use Save as.`);

/** error: This is not a regular file. Use Save as. */
export const notRegular: Text = /* @__PURE__ */ made(`This is not a regular file. Use Save as.`);

/** error: You are not allowed to write to this file. Use Save as. */
export const notWritable: Text = /* @__PURE__ */ made(`You are not allowed to write to this file. Use Save as.`);

/** error: This file can only be read. Use Save as. */
export const onlyRead: Text = /* @__PURE__ */ made(`This file can only be read. Use Save as.`);

/** error: This is the file that you are saving. Choose another name. */
export const ownName: Text = /* @__PURE__ */ made(`This is the file that you are saving. Choose another name.`);

/** error: {file} is still being written to. What is added after the save is lost if that program keeps the file open. */
export const stillGrowing = (file: string): Text => made(`${file} is still being written to. What is added after the save is lost if that program keeps the file open.`);

/** error: bigjson keeps its own files in this folder and deletes some of them. Choose another folder. */
export const targetInOwnFolder: Text = /* @__PURE__ */ made(`bigjson keeps its own files in this folder and deletes some of them. Choose another folder.`);

/** error: {file} is open here. Choose another name. */
export const targetIsOpen = (file: string): Text => made(`${file} is open here. Choose another name.`);

/** error: Saving needs about {needed:bytes}, and {free:bytes} are free */
export const tooLittleSpace = (free: number, needed: number): Text => made(`Saving needs about ${formatBytes(needed)}, and ${formatBytes(free)} are free`);
