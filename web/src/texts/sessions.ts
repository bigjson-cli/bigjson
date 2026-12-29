// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** reason: an object */
export const anObject: Text = /* @__PURE__ */ made(`an object`);

/** question: {first}, and the {unsaved}. {question:text} */
export const andUnsaved = (first: string, question: Text, unsaved: string): Text => made(`${first}, and the ${unsaved}. ${question}`);

/** error: Another session was opened */
export const anotherOpened: Text = /* @__PURE__ */ made(`Another session was opened`);

/** error: The session {name} cannot be read: {reason:text} */
export const cannotBeRead = (name: string, reason: Text): Text => made(`The session ${name} cannot be read: ${reason}`);

/** reason: its folder for copies is a link or a file */
export const copiesIsNoFolder: Text = /* @__PURE__ */ made(`its folder for copies is a link or a file`);

/** question: Data is still coming through the pipe. Save without it? */
export const dataStillComing: Text = /* @__PURE__ */ made(`Data is still coming through the pipe. Save without it?`);

/** part: {count:plain} day ago | {count:plain} days ago */
export const daysAgo = (count: number): Text => count === 1 ? made(`${count} day ago`) : made(`${count} days ago`);

/** warning: The disk does not answer, so bigjson ends without waiting for it. The last changes of the session may be missing. */
export const endsWithoutDisk: Text = /* @__PURE__ */ made(`The disk does not answer, so bigjson ends without waiting for it. The last changes of the session may be missing.`);

/** question: An export is running. Stop it and switch? */
export const exportRunning: Text = /* @__PURE__ */ made(`An export is running. Stop it and switch?`);

/** reason: the field {name} is missing */
export const fieldMissing = (name: string): Text => made(`the field ${name} is missing`);

/** reason: {name} is not as expected: {error:system} */
export const fieldNotAsExpected = (error: string, name: string): Text => made(`${name} is not as expected: ${error}`);

/** reason: a field is there twice */
export const fieldTwice: Text = /* @__PURE__ */ made(`a field is there twice`);

/** part: {count:plain} file | {count:plain} files */
export const fileCount = (count: number): Text => count === 1 ? made(`${count} file`) : made(`${count} files`);

/** error: The folder of sessions, {path}, cannot be used: {reason:system} */
export const folderOfSessionsUnusable = (path: string, reason: string): Text => made(`The folder of sessions, ${path}, cannot be used: ${reason}`);

/** error: The folder {path} cannot be used for sessions: {error:system} */
export const folderUnusable = (error: string, path: string): Text => made(`The folder ${path} cannot be used for sessions: ${error}`);

/** reason: the name of a copy is not one of bigjson */
export const foreignCopyName: Text = /* @__PURE__ */ made(`the name of a copy is not one of bigjson`);

/** reason: the key of a file is not one of bigjson */
export const foreignKey: Text = /* @__PURE__ */ made(`the key of a file is not one of bigjson`);

/** question: Go on without it, and lose what changed? */
export const goOnAndLose: Text = /* @__PURE__ */ made(`Go on without it, and lose what changed?`);

/** part: {count:plain} hour ago | {count:plain} hours ago */
export const hoursAgo = (count: number): Text => count === 1 ? made(`${count} hour ago`) : made(`${count} hours ago`);

/** question: Standard input is still open. Stop reading it and switch? */
export const inputOpen: Text = /* @__PURE__ */ made(`Standard input is still open. Stop reading it and switch?`);

/** error: The session {name} is open */
export const isOpen = (name: string): Text => made(`The session ${name} is open`);

/** reason: a path in it leads outside of its project */
export const leadsOutside: Text = /* @__PURE__ */ made(`a path in it leads outside of its project`);

/** reason: {name} in its folder is a link, or of another kind */
export const linkInFolder = (name: string): Text => made(`${name} in its folder is a link, or of another kind`);

/** reason: it is a link or a file */
export const linkOrFile: Text = /* @__PURE__ */ made(`it is a link or a file`);

/** warning: The list {name} in {file} was not found in time, so its place is not restored. */
export const listNotFound = (file: string, name: string): Text => made(`The list ${name} in ${file} was not found in time, so its place is not restored.`);

/** warning: Whether the lists in {file} are still where they were was not found out in time. Their places stay as they are, and the next start looks again. */
export const listsUnsure = (file: string): Text => made(`Whether the lists in ${file} are still where they were was not found out in time. Their places stay as they are, and the next start looks again.`);

/** reason: its lock is a link or a folder */
export const lockIsNoFile: Text = /* @__PURE__ */ made(`its lock is a link or a folder`);

/** question: Switch, and lose both? */
export const loseBoth: Text = /* @__PURE__ */ made(`Switch, and lose both?`);

/** error: This needs a message of {bytes:plain} bytes. The limit is {max:plain} bytes. */
export const messageTooLarge = (bytes: number, max: number): Text => made(`This needs a message of ${bytes} bytes. The limit is ${max} bytes.`);

/** part: {count:plain} minute ago | {count:plain} minutes ago */
export const minutesAgo = (count: number): Text => count === 1 ? made(`${count} minute ago`) : made(`${count} minutes ago`);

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

/** error: The session cannot be saved: it has no folder for copies */
export const noFolderForCopies: Text = /* @__PURE__ */ made(`The session cannot be saved: it has no folder for copies`);

/** reason: it does not say its format */
export const noFormat: Text = /* @__PURE__ */ made(`it does not say its format`);

/** warning: The folder of the session {name} knows no locks. Do not open it in another bigjson at the same time: both would lose changes. */
export const noLocks = (name: string): Text => made(`The folder of the session ${name} knows no locks. Do not open it in another bigjson at the same time: both would lose changes.`);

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

/** empty: There are no sessions in {folder} */
export const noneIn = (folder: string): Text => made(`There are no sessions in ${folder}`);

/** error: No session is open. Save the open files as a session first. */
export const noneOpen: Text = /* @__PURE__ */ made(`No session is open. Save the open files as a session first.`);

/** reason: it is not as expected: {error:system} */
export const notAsExpected = (error: string): Text => made(`it is not as expected: ${error}`);

/** error: The session cannot be deleted: {error:system} */
export const notDeleted = (error: string): Text => made(`The session cannot be deleted: ${error}`);

/** error: The session {name} cannot be locked: {error:system} */
export const notLocked = (error: string, name: string): Text => made(`The session ${name} cannot be locked: ${error}`);

/** error: One of these files is not a missing file of this session */
export const notMissing: Text = /* @__PURE__ */ made(`One of these files is not a missing file of this session`);

/** warning: {count:plain} file was not opened. {who:text} | {count:plain} files were not opened. {who:text} */
export const notOpened = (count: number, who: Text): Text => count === 1 ? made(`${count} file was not opened. ${who}`) : made(`${count} files were not opened. ${who}`);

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

/** hint: The page asks for each of them. */
export const pageAsks: Text = /* @__PURE__ */ made(`The page asks for each of them.`);

/** warning: Somebody else made this session. The page asks for each of them. */
export const pageAsksAsAnotherMadeIt: Text = /* @__PURE__ */ made(`Somebody else made this session. The page asks for each of them.`);

/** reason: its path is not a full one */
export const pathNotFull: Text = /* @__PURE__ */ made(`its path is not a full one`);

/** reason: its path is not valid UTF-8 */
export const pathNotUtf8: Text = /* @__PURE__ */ made(`its path is not valid UTF-8`);

/** reason: `path` is there only with `move`, which is for one file */
export const pathOnlyWithMove: Text = /* @__PURE__ */ made(`\`path\` is there only with \`move\`, which is for one file`);

/** question: What was piped in is in no session. Delete it and switch? */
export const pipedInNoSession: Text = /* @__PURE__ */ made(`What was piped in is in no session. Delete it and switch?`);

/** reason: a session has room for {max:plain} MiB */
export const roomInMib = (max: number): Text => made(`a session has room for ${max} MiB`);

/** reason: a session has room for {max:plain} values */
export const roomInValues = (max: number): Text => made(`a session has room for ${max} values`);

/** reason: two files have the same key */
export const sameKey: Text = /* @__PURE__ */ made(`two files have the same key`);

/** notification: {count:plain} sessions have the name {name}. The one that was used last is open. */
export const sameName = (count: number, name: string): Text => made(`${count} sessions have the name ${name}. The one that was used last is open.`);

/** reason: its filters and queries with a star take too much room */
export const starsTooLarge: Text = /* @__PURE__ */ made(`its filters and queries with a star take too much room`);

/** reason: its state has more than {max:plain} MiB */
export const stateTooLarge = (max: number): Text => made(`its state has more than ${max} MiB`);

/** error: This session was open here just now, and something still reads its files: the disk may not answer. Try again in a moment. */
export const stillHeld: Text = /* @__PURE__ */ made(`This session was open here just now, and something still reads its files: the disk may not answer. Try again in a moment.`);

/** part: The session */
export const theSession: Text = /* @__PURE__ */ made(`The session`);

/** part: session {name} */
export const theSessionNamed = (name: string): Text => made(`session ${name}`);

/** reason: a session has at most {max:plain} files */
export const tooManyFiles = (max: number): Text => made(`a session has at most ${max} files`);

/** error: Too many requests of this tab are waiting */
export const tooManyRequests: Text = /* @__PURE__ */ made(`Too many requests of this tab are waiting`);

/** reason: it has more than {max:plain} values */
export const tooManyValues = (max: number): Text => made(`it has more than ${max} values`);

/** question: The {unsaved}. Switch and lose what changed? */
export const unsavedSwitch = (unsaved: string): Text => made(`The ${unsaved}. Switch and lose what changed?`);

/** part: now */
export const usedNow: Text = /* @__PURE__ */ made(`now`);

/** part: cannot be read */
export const wordDamaged: Text = /* @__PURE__ */ made(`cannot be read`);

/** part: open in another bigjson */
export const wordElsewhere: Text = /* @__PURE__ */ made(`open in another bigjson`);
