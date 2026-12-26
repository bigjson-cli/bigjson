// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: There is no record or value at {place} */
export const badId = (place: string): Text => made(`There is no record or value at ${place}`);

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

/** error: {path} is a folder */
export const isFolder = (path: string): Text => made(`${path} is a folder`);

/** error: This list is no longer there */
export const listGone: Text = /* @__PURE__ */ made(`This list is no longer there`);

/** error: This list is not open */
export const listNotOpen: Text = /* @__PURE__ */ made(`This list is not open`);

/** error: You may not read {path} */
export const noPermission = (path: string): Text => made(`You may not read ${path}`);

/** error: There is not enough space for {path} */
export const noSpace = (path: string): Text => made(`There is not enough space for ${path}`);

/** error: No file at {path} */
export const notFound = (path: string): Text => made(`No file at ${path}`);

/** error: This {what} is not open */
export const notOpen = (what: string): Text => made(`This ${what} is not open`);

/** reason: it has no key and value */
export const settingNoKey: Text = /* @__PURE__ */ made(`it has no key and value`);

/** reason: it cannot be written as JSON */
export const settingNotJson: Text = /* @__PURE__ */ made(`it cannot be written as JSON`);

/** error: The setting could not be stored: {reason:text} */
export const settingNotStored = (reason: Text): Text => made(`The setting could not be stored: ${reason}`);

/** warning: Your settings cannot be read, so the defaults are used: {reason:system} */
export const settingsUnreadable = (reason: string): Text => made(`Your settings cannot be read, so the defaults are used: ${reason}`);

/** error: This was cancelled */
export const stopped: Text = /* @__PURE__ */ made(`This was cancelled`);

/** error: This tab is not open */
export const tabNotOpen: Text = /* @__PURE__ */ made(`This tab is not open`);

/** error: This has {bytes:plain} bytes. The limit is {limit:plain} bytes. */
export const tooLarge = (bytes: number, limit: number): Text => made(`This has ${bytes} bytes. The limit is ${limit} bytes.`);
