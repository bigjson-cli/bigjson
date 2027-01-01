// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reason: it is a folder */
export const aFolder: Text = /* @__PURE__ */ made(`it is a folder`);

/** error: This record is no longer there */
export const badId: Text = /* @__PURE__ */ made(`This record is no longer there`);

/** error: The file cannot be read: {reason:system} */
export const cannotBeRead = (reason: string): Text => made(`The file cannot be read: ${reason}`);

/** error: {path} cannot be written: {reason:system} */
export const cannotBeWritten = (path: string, reason: string): Text => made(`${path} cannot be written: ${reason}`);

/** error: The file changed since it was opened */
export const changed: Text = /* @__PURE__ */ made(`The file changed since it was opened`);

/** error: This file is {found}. bigjson reads UTF-8 only. */
export const encoding = (found: string): Text => made(`This file is ${found}. bigjson reads UTF-8 only.`);

/** error: {path} exists */
export const exists = (path: string): Text => made(`${path} exists`);

/** error: Something went wrong while filtering */
export const fault: Text = /* @__PURE__ */ made(`Something went wrong while filtering`);

/** error: This file is not open */
export const fileNotOpen: Text = /* @__PURE__ */ made(`This file is not open`);

/** error: This page is on another system than bigjson, so the folder cannot be shown here */
export const folderElsewhere: Text = /* @__PURE__ */ made(`This page is on another system than bigjson, so the folder cannot be shown here`);

/** error: The system cannot open the folder {path} */
export const folderNotOpened = (path: string): Text => made(`The system cannot open the folder ${path}`);

/** error: This file is a copy that bigjson keeps in a folder of its own */
export const folderOfCopies: Text = /* @__PURE__ */ made(`This file is a copy that bigjson keeps in a folder of its own`);

/** error: The folder does not answer. Is its disk still connected? */
export const folderSilent: Text = /* @__PURE__ */ made(`The folder does not answer. Is its disk still connected?`);

/** error: {path} is a folder */
export const isFolder = (path: string): Text => made(`${path} is a folder`);

/** reason: it leads to something that has no name */
export const leadsToNoName: Text = /* @__PURE__ */ made(`it leads to something that has no name`);

/** error: The system lets bigjson open no more files, so {count:number} of them was left out. On macOS and Linux, "ulimit -n" with a higher number before the start allows more. | The system lets bigjson open no more files, so {count:number} of them were left out. On macOS and Linux, "ulimit -n" with a higher number before the start allows more. */
export const leftOut = (count: number): Text => count === 1 ? made(`The system lets bigjson open no more files, so ${formatCount(count)} of them was left out. On macOS and Linux, "ulimit -n" with a higher number before the start allows more.`) : made(`The system lets bigjson open no more files, so ${formatCount(count)} of them were left out. On macOS and Linux, "ulimit -n" with a higher number before the start allows more.`);

/** error: Not opened: a link leads out of the project now */
export const linkLeadsOut: Text = /* @__PURE__ */ made(`Not opened: a link leads out of the project now`);

/** error: This list is no longer there */
export const listGone: Text = /* @__PURE__ */ made(`This list is no longer there`);

/** error: This list is not open */
export const listNotOpen: Text = /* @__PURE__ */ made(`This list is not open`);

/** error: Not opened: somebody else made this session */
export const madeByAnother: Text = /* @__PURE__ */ made(`Not opened: somebody else made this session`);

/** reason: another file took the place of the new one */
export const newFileDisplaced: Text = /* @__PURE__ */ made(`another file took the place of the new one`);

/** error: This system has no program that opens a folder */
export const noFolderProgram: Text = /* @__PURE__ */ made(`This system has no program that opens a folder`);

/** error: The system lets bigjson open no more files */
export const noHandles: Text = /* @__PURE__ */ made(`The system lets bigjson open no more files`);

/** error: {path} is no longer there */
export const noLongerThere = (path: string): Text => made(`${path} is no longer there`);

/** error: You are not allowed to read {path} */
export const noPermission = (path: string): Text => made(`You are not allowed to read ${path}`);

/** error: There is not enough space for {path} */
export const noSpace = (path: string): Text => made(`There is not enough space for ${path}`);

/** error: No file at {path} */
export const notFound = (path: string): Text => made(`No file at ${path}`);

/** reason: it is not a regular file */
export const notRegular: Text = /* @__PURE__ */ made(`it is not a regular file`);

/** part: not text */
export const notText: Text = /* @__PURE__ */ made(`not text`);

/** error: bigjson opens only the first {max:number} files. The others were left out. */
export const onlyFirst = (max: number): Text => made(`bigjson opens only the first ${formatCount(max)} files. The others were left out.`);

/** reason: it has no key and value */
export const settingNoKey: Text = /* @__PURE__ */ made(`it has no key and value`);

/** reason: it cannot be written as JSON */
export const settingNotJson: Text = /* @__PURE__ */ made(`it cannot be written as JSON`);

/** error: The setting cannot be saved: {reason:text} */
export const settingNotStored = (reason: Text): Text => made(`The setting cannot be saved: ${reason}`);

/** warning: Your settings cannot be read, so the defaults are used: {reason:system} */
export const settingsUnreadable = (reason: string): Text => made(`Your settings cannot be read, so the defaults are used: ${reason}`);

/** error: The request was stopped */
export const stopped: Text = /* @__PURE__ */ made(`The request was stopped`);

/** error: This tab is not open */
export const tabNotOpen: Text = /* @__PURE__ */ made(`This tab is not open`);

/** error: This is too large: {bytes:text}. The limit is {limit:text}. */
export const tooLarge = (bytes: Text, limit: Text): Text => made(`This is too large: ${bytes}. The limit is ${limit}.`);

/** error: Too many lists are open in this tab. Close some files. */
export const tooManyViews: Text = /* @__PURE__ */ made(`Too many lists are open in this tab. Close some files.`);
