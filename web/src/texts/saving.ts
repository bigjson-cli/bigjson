// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** error: The folder of this file takes no new file. Use Save as. */
export const closedFolder: Text = /* @__PURE__ */ made(`The folder of this file takes no new file. Use Save as.`);

/** error: This is a copy of piped data that is still arriving. Use Save as. */
export const copyArriving: Text = /* @__PURE__ */ made(`This is a copy of piped data that is still arriving. Use Save as.`);

/** error: This copy will be deleted, because the session has a copy of its own. Use Save as. */
export const copyBesideSession: Text = /* @__PURE__ */ made(`This copy will be deleted, because the session has a copy of its own. Use Save as.`);

/** error: This is a copy of a dropped file. After {count:day}, the next start of bigjson deletes it. Use Save as. */
export const copyDropped = (count: number): Text => made(`This is a copy of a dropped file. After ${plural(count, 'day', 'days')}, the next start of bigjson deletes it. Use Save as.`);

/** error: This is a copy of a dropped file, and it is deleted when you close the file. Use Save as. */
export const copyInSession: Text = /* @__PURE__ */ made(`This is a copy of a dropped file, and it is deleted when you close the file. Use Save as.`);

/** error: This is a copy of piped data, and it is deleted when bigjson ends. Use Save as. */
export const copyPiped: Text = /* @__PURE__ */ made(`This is a copy of piped data, and it is deleted when bigjson ends. Use Save as.`);

/** error: This file has {count:name}, and saving would change only one of them. Use Save as. */
export const hasNames = (count: number): Text => made(`This file has ${plural(count, 'name', 'names')}, and saving would change only one of them. Use Save as.`);

/** error: Another program has this file open */
export const locked: Text = /* @__PURE__ */ made(`Another program has this file open`);

/** error: On Windows, bigjson cannot save in place yet. Use Save as. */
export const neverTried: Text = /* @__PURE__ */ made(`On Windows, bigjson cannot save in place yet. Use Save as.`);

/** error: This is not a regular file. Use Save as. */
export const notRegular: Text = /* @__PURE__ */ made(`This is not a regular file. Use Save as.`);

/** error: You are not allowed to write to this file. Use Save as. */
export const notWritable: Text = /* @__PURE__ */ made(`You are not allowed to write to this file. Use Save as.`);

/** error: This file can only be read. Use Save as. */
export const onlyRead: Text = /* @__PURE__ */ made(`This file can only be read. Use Save as.`);

/** error: This file is in a folder of bigjson. Use Save as. */
export const ownFolder: Text = /* @__PURE__ */ made(`This file is in a folder of bigjson. Use Save as.`);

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
