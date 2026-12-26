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

/** reason: the name of a copy is not one of bigjson */
export const foreignCopyName: Text = /* @__PURE__ */ made(`the name of a copy is not one of bigjson`);

/** reason: the key of a file is not one of bigjson */
export const foreignKey: Text = /* @__PURE__ */ made(`the key of a file is not one of bigjson`);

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

/** reason: it has more than {max:plain} files */
export const moreFilesThan = (max: number): Text => made(`it has more than ${max} files`);

/** error: A name has 1 to {max:plain} characters, without / and \ */
export const nameLength = (max: number): Text => made(`A name has 1 to ${max} characters, without / and \\`);

/** reason: its name is not allowed */
export const nameNotAllowed: Text = /* @__PURE__ */ made(`its name is not allowed`);

/** error: There is a session {name} already */
export const nameTaken = (name: string): Text => made(`There is a session ${name} already`);

/** reason: it was made by a newer version of bigjson */
export const newerVersion: Text = /* @__PURE__ */ made(`it was made by a newer version of bigjson`);

/** reason: it does not say its format */
export const noFormat: Text = /* @__PURE__ */ made(`it does not say its format`);

/** reason: it does not say where a file came from */
export const noOrigin: Text = /* @__PURE__ */ made(`it does not say where a file came from`);

/** reason: it has no key of its own */
export const noOwnKey: Text = /* @__PURE__ */ made(`it has no key of its own`);

/** reason: a file has no path, or two */
export const noPathOrTwo: Text = /* @__PURE__ */ made(`a file has no path, or two`);

/** error: The session has no room for this name. Remove a file or a starred filter first. */
export const noRoomForName: Text = /* @__PURE__ */ made(`The session has no room for this name. Remove a file or a starred filter first.`);

/** error: The session has no room for the stages of {lists:plain} list in {file}. They are gone when you close the file, leave the session or end bigjson. | The session has no room for the stages of {lists:plain} lists in {file}. They are gone when you close the file, leave the session or end bigjson. */
export const noRoomForStages = (file: string, lists: number): Text => lists === 1 ? made(`The session has no room for the stages of ${lists} list in ${file}. They are gone when you close the file, leave the session or end bigjson.`) : made(`The session has no room for the stages of ${lists} lists in ${file}. They are gone when you close the file, leave the session or end bigjson.`);

/** error: There is no such session */
export const noSuchSession: Text = /* @__PURE__ */ made(`There is no such session`);

/** reason: it is not as expected: {error:system} */
export const notAsExpected = (error: string): Text => made(`it is not as expected: ${error}`);

/** error: The session cannot be deleted: {error:system} */
export const notDeleted = (error: string): Text => made(`The session cannot be deleted: ${error}`);

/** error: The session {name} cannot be locked: {error:system} */
export const notLocked = (error: string, name: string): Text => made(`The session ${name} cannot be locked: ${error}`);

/** reason: it is not a copy of bigjson */
export const notOwnCopy: Text = /* @__PURE__ */ made(`it is not a copy of bigjson`);

/** error: The session does not remember {name}: {reason:text} */
export const notRemembered = (name: string, reason: Text): Text => made(`The session does not remember ${name}: ${reason}`);

/** error: The session cannot be saved: {reason:system} */
export const notSaved = (reason: string): Text => made(`The session cannot be saved: ${reason}`);

/** reason: it is not UTF-8: {error:system} */
export const notUtf8 = (error: string): Text => made(`it is not UTF-8: ${error}`);

/** error: The session {name} is open in another bigjson. */
export const openElsewhere = (name: string): Text => made(`The session ${name} is open in another bigjson.`);

/** error: Another session was opened meanwhile, so this file was not opened */
export const openedMeanwhile: Text = /* @__PURE__ */ made(`Another session was opened meanwhile, so this file was not opened`);

/** reason: its path is not a full one */
export const pathNotFull: Text = /* @__PURE__ */ made(`its path is not a full one`);

/** reason: its path is not valid UTF-8 */
export const pathNotUtf8: Text = /* @__PURE__ */ made(`its path is not valid UTF-8`);

/** reason: a session has room for {max:plain} MiB */
export const roomInMib = (max: number): Text => made(`a session has room for ${max} MiB`);

/** reason: a session has room for {max:plain} values */
export const roomInValues = (max: number): Text => made(`a session has room for ${max} values`);

/** reason: two files have the same key */
export const sameKey: Text = /* @__PURE__ */ made(`two files have the same key`);

/** reason: its filters and queries with a star take too much room */
export const starsTooLarge: Text = /* @__PURE__ */ made(`its filters and queries with a star take too much room`);

/** reason: its state has more than {max:plain} MiB */
export const stateTooLarge = (max: number): Text => made(`its state has more than ${max} MiB`);

/** reason: a session has at most {max:plain} files */
export const tooManyFiles = (max: number): Text => made(`a session has at most ${max} files`);

/** reason: it has more than {max:plain} values */
export const tooManyValues = (max: number): Text => made(`it has more than ${max} values`);
