// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes } from '../format.ts';
import { made, type Text } from '../text.ts';

/** status: Adding up… */
export const addingUp: Text = /* @__PURE__ */ made(`Adding up…`);

/** label: Index cache of files without a session */
export const cacheWithoutSession: Text = /* @__PURE__ */ made(`Index cache of files without a session`);

/** action: Clear */
export const clear: Text = /* @__PURE__ */ made(`Clear`);

/** status: Clearing… */
export const clearing: Text = /* @__PURE__ */ made(`Clearing…`);

/** label: Copies outside of sessions */
export const copiesOutside: Text = /* @__PURE__ */ made(`Copies outside of sessions`);

/** question: Delete the copies ({size:bytes})? */
export const deleteCopiesTitle = (size: number): Text => made(`Delete the copies (${formatBytes(size)})?`);

/** warning: Copies of dropped files and of piped data are deleted. Your own files stay as they are. For piped data there is no other copy. */
export const deleteCopiesWarning: Text = /* @__PURE__ */ made(`Copies of dropped files and of piped data are deleted. Your own files stay as they are. For piped data there is no other copy.`);

/** action: Delete… */
export const deleteSession: Text = /* @__PURE__ */ made(`Delete…`);

/** label: Indexes on fields: {used:bytes} of {max:bytes} */
export const fieldIndexes = (max: number, used: number): Text => made(`Indexes on fields: ${formatBytes(used)} of ${formatBytes(max)}`);

/** notification: Freed {size:bytes} */
export const freed = (size: number): Text => made(`Freed ${formatBytes(size)}`);

/** label: In {path} */
export const inFolder = (path: string): Text => made(`In ${path}`);

/** action: Open */
export const openSession: Text = /* @__PURE__ */ made(`Open`);

/** label: Copies {size} */
export const rowCopies = (size: string): Text => made(`Copies ${size}`);

/** label: Indexes {size} */
export const rowIndexes = (size: string): Text => made(`Indexes ${size}`);

/** label: Sessions */
export const sessions: Text = /* @__PURE__ */ made(`Sessions`);

/** title: Storage */
export const title: Text = /* @__PURE__ */ made(`Storage`);

/** label: Indexes not used for 30 days */
export const unusedIndexes: Text = /* @__PURE__ */ made(`Indexes not used for 30 days`);
