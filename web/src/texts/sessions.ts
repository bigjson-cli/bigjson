// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** reason: an object */
export const anObject: Text = /* @__PURE__ */ made(`an object`);

/** error: The session {name} cannot be read: {reason:text} */
export const cannotBeRead = (name: string, reason: Text): Text => made(`The session ${name} cannot be read: ${reason}`);

/** reason: its folder for copies is a link or a file */
export const copiesIsNoFolder: Text = /* @__PURE__ */ made(`its folder for copies is a link or a file`);

/** reason: the field {name} is missing */
export const fieldMissing = (name: string): Text => made(`the field ${name} is missing`);

/** reason: {name} is not as expected: {error:system} */
export const fieldNotAsExpected = (error: string, name: string): Text => made(`${name} is not as expected: ${error}`);

/** reason: a field is there twice */
export const fieldTwice: Text = /* @__PURE__ */ made(`a field is there twice`);

/** error: The folder of sessions, {path}, cannot be used: {reason:system} */
export const folderOfSessionsUnusable = (path: string, reason: string): Text => made(`The folder of sessions, ${path}, cannot be used: ${reason}`);

/** error: The folder {path} cannot be used for sessions: {error:system} */
export const folderUnusable = (error: string, path: string): Text => made(`The folder ${path} cannot be used for sessions: ${error}`);

/** error: The session {name} is open */
export const isOpen = (name: string): Text => made(`The session ${name} is open`);

/** reason: a path in it leads outside of its project */
export const leadsOutside: Text = /* @__PURE__ */ made(`a path in it leads outside of its project`);

/** reason: {name} in its folder is a link, or of another kind */
export const linkInFolder = (name: string): Text => made(`${name} in its folder is a link, or of another kind`);

/** reason: it is a link or a file */
export const linkOrFile: Text = /* @__PURE__ */ made(`it is a link or a file`);

/** reason: its lock is a link or a folder */
export const lockIsNoFile: Text = /* @__PURE__ */ made(`its lock is a link or a folder`);

/** error: A name has 1 to {max:plain} characters, without / and \ */
export const nameLength = (max: number): Text => made(`A name has 1 to ${max} characters, without / and \\`);

/** error: There is a session {name} already */
export const nameTaken = (name: string): Text => made(`There is a session ${name} already`);

/** error: There is no such session */
export const noSuchSession: Text = /* @__PURE__ */ made(`There is no such session`);

/** reason: it is not as expected: {error:system} */
export const notAsExpected = (error: string): Text => made(`it is not as expected: ${error}`);

/** error: The session cannot be deleted: {error:system} */
export const notDeleted = (error: string): Text => made(`The session cannot be deleted: ${error}`);

/** error: The session {name} cannot be locked: {error:system} */
export const notLocked = (error: string, name: string): Text => made(`The session ${name} cannot be locked: ${error}`);

/** error: The session {name} is open in another bigjson. */
export const openElsewhere = (name: string): Text => made(`The session ${name} is open in another bigjson.`);

/** reason: its state has more than {max:plain} MiB */
export const stateTooLarge = (max: number): Text => made(`its state has more than ${max} MiB`);
