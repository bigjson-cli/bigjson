// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: The index cannot be written: {reason:system} */
export const cannotBeWritten = (reason: string): Text => made(`The index cannot be written: ${reason}`);

/** error: This is a fault of bigjson */
export const fault: Text = /* @__PURE__ */ made(`This is a fault of bigjson`);

/** error: This file is small: filters on it are fast without an index. */
export const fileIsSmall: Text = /* @__PURE__ */ made(`This file is small: filters on it are fast without an index.`);

/** error: This file is not in the session, so its indexes have no place there. */
export const fileNotInSession: Text = /* @__PURE__ */ made(`This file is not in the session, so its indexes have no place there.`);

/** reason: a link or a file is in the place of its folder */
export const folderTaken: Text = /* @__PURE__ */ made(`a link or a file is in the place of its folder`);

/** error: A list inside a record cannot be indexed. Go back to the file. */
export const listInRecord: Text = /* @__PURE__ */ made(`A list inside a record cannot be indexed. Go back to the file.`);

/** error: There is not enough space for the index */
export const noSpace: Text = /* @__PURE__ */ made(`There is not enough space for the index`);

/** error: Indexes are kept in a session. */
export const notInASession: Text = /* @__PURE__ */ made(`Indexes are kept in a session.`);

/** reason: the state of the indexed file was not saved yet */
export const stateNotSaved: Text = /* @__PURE__ */ made(`the state of the indexed file was not saved yet`);

/** error: {max:plain} fields are indexed. Delete one to add another. */
export const tooMany = (max: number): Text => made(`${max} fields are indexed. Delete one to add another.`);
