// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** error: The index cannot be written: {reason:system} */
export const cannotBeWritten = (reason: string): Text => made(`The index cannot be written: ${reason}`);

/** error: This is a fault of bigjson */
export const fault: Text = /* @__PURE__ */ made(`This is a fault of bigjson`);

/** error: This file is small: filters on it are fast without an index */
export const fileIsSmall: Text = /* @__PURE__ */ made(`This file is small: filters on it are fast without an index`);

/** error: This file is not in the session, so its indexes have no place there */
export const fileNotInSession: Text = /* @__PURE__ */ made(`This file is not in the session, so its indexes have no place there`);

/** reason: a link or a file is in the place of its folder */
export const folderTaken: Text = /* @__PURE__ */ made(`a link or a file is in the place of its folder`);

/** error: A list inside a record cannot be indexed. Go back to the file. */
export const listInRecord: Text = /* @__PURE__ */ made(`A list inside a record cannot be indexed. Go back to the file.`);

/** error: All indexes on fields together take {used:bytes} of the {max:bytes} that they may take. Delete some of them to make room. */
export const noRoom = (max: number, used: number): Text => made(`All indexes on fields together take ${formatBytes(used)} of the ${formatBytes(max)} that they may take. Delete some of them to make room.`);

/** error: There is not enough space for the index */
export const noSpace: Text = /* @__PURE__ */ made(`There is not enough space for the index`);

/** error: {field} cannot be indexed as a field */
export const notAField = (field: string): Text => made(`${field} cannot be indexed as a field`);

/** error: The old indexes of this file cannot be deleted, so they are not built again */
export const notBuiltAgain: Text = /* @__PURE__ */ made(`The old indexes of this file cannot be deleted, so they are not built again`);

/** error: Indexes are kept in a session */
export const notInASession: Text = /* @__PURE__ */ made(`Indexes are kept in a session`);

/** error: The old indexes of this file cannot be deleted */
export const oldNotDeleted: Text = /* @__PURE__ */ made(`The old indexes of this file cannot be deleted`);

/** error: The copy in the session is another one. Reload the file first. */
export const otherCopy: Text = /* @__PURE__ */ made(`The copy in the session is another one. Reload the file first.`);

/** error: What the session knows of this file cannot be written */
export const sessionNotWritten: Text = /* @__PURE__ */ made(`What the session knows of this file cannot be written`);

/** reason: the state of the indexed file was not saved yet */
export const stateNotSaved: Text = /* @__PURE__ */ made(`the state of the indexed file was not saved yet`);

/** error: An index on {field} would take more than half as much space as the file */
export const tooLargeForFile = (field: string): Text => made(`An index on ${field} would take more than half as much space as the file`);

/** error: {max:number} fields are indexed. Delete one to add another. */
export const tooMany = (max: number): Text => made(`${formatCount(max)} fields are indexed. Delete one to add another.`);
