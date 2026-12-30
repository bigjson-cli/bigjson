// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reader: About {field} */
export const about = (field: string): Text => made(`About ${field}`);

/** label: All files */
export const allFiles: Text = /* @__PURE__ */ made(`All files`);

/** status: {billions:plain} billion records · {size:bytes} */
export const billionsAndSize = (billions: number, size: number): Text => made(`${billions} billion records · ${formatBytes(size)}`);

/** action: Close and delete */
export const closeAndDelete: Text = /* @__PURE__ */ made(`Close and delete`);

/** question: Close {name}? */
export const closeFile = (name: string): Text => made(`Close ${name}?`);

/** question: Close {name} and {count:number} other file? | Close {name} and {count:number} other files? */
export const closeFileAndOthers = (count: number, name: string): Text => count === 1 ? made(`Close ${name} and ${formatCount(count)} other file?`) : made(`Close ${name} and ${formatCount(count)} other files?`);

/** action: Close {count:file} */
export const closeFiles = (count: number): Text => made(`Close ${plural(count, 'file', 'files')}`);

/** reader: Close {name} */
export const closeNamed = (name: string): Text => made(`Close ${name}`);

/** action: Close the others */
export const closeOthers: Text = /* @__PURE__ */ made(`Close the others`);

/** question: Close {count:number} files with piped data? */
export const closePiped = (count: number): Text => made(`Close ${formatCount(count)} files with piped data?`);

/** question: Close {count:number} files with piped data and {others:number} other file? | Close {count:number} files with piped data and {others:number} other files? */
export const closePipedAndOthers = (count: number, others: number): Text => others === 1 ? made(`Close ${formatCount(count)} files with piped data and ${formatCount(others)} other file?`) : made(`Close ${formatCount(count)} files with piped data and ${formatCount(others)} other files?`);

/** label: Filters */
export const conditions: Text = /* @__PURE__ */ made(`Filters`);

/** warning: Their copies are deleted. The piped data cannot be opened again. */
export const copiesGone: Text = /* @__PURE__ */ made(`Their copies are deleted. The piped data cannot be opened again.`);

/** warning: The copy is deleted too, and the file that you dropped stays as it is */
export const copyDeletedToo: Text = /* @__PURE__ */ made(`The copy is deleted too, and the file that you dropped stays as it is`);

/** warning: The copy of {name} is deleted. The piped data cannot be opened again. */
export const copyGone = (name: string): Text => made(`The copy of ${name} is deleted. The piped data cannot be opened again.`);

/** warning: Its {count:number} indexes ({size:bytes}) are deleted. {after:text}. */
export const countIndexesAndAfter = (after: Text, count: number, size: number): Text => made(`Its ${formatCount(count)} indexes (${formatBytes(size)}) are deleted. ${after}.`);

/** hint: The file stays as it is */
export const fileStays: Text = /* @__PURE__ */ made(`The file stays as it is`);

/** reader: Files */
export const files: Text = /* @__PURE__ */ made(`Files`);

/** warning: {sentence:text}. The files stay as they are. */
export const filesStay = (sentence: Text): Text => made(`${sentence}. The files stay as they are.`);

/** action: Find it… */
export const findIt: Text = /* @__PURE__ */ made(`Find it…`);

/** hint: Only the first {count:number} files and folders are shown */
export const firstEntries = (count: number): Text => made(`Only the first ${formatCount(count)} files and folders are shown`);

/** reader: Folder */
export const folder: Text = /* @__PURE__ */ made(`Folder`);

/** label: In numbers */
export const inNumbers: Text = /* @__PURE__ */ made(`In numbers`);

/** warning: Its index ({size:bytes}) is deleted. {after:text}. */
export const indexAndAfter = (after: Text, size: number): Text => made(`Its index (${formatBytes(size)}) is deleted. ${after}.`);

/** action: Indexes… */
export const indexes: Text = /* @__PURE__ */ made(`Indexes…`);

/** warning: Its indexes ({size:bytes}) are deleted. {after:text}. */
export const indexesAndAfter = (after: Text, size: number): Text => made(`Its indexes (${formatBytes(size)}) are deleted. ${after}.`);

/** warning: Its indexes ({size:bytes}) are deleted */
export const indexesOfFile = (size: number): Text => made(`Its indexes (${formatBytes(size)}) are deleted`);

/** warning: The indexes of {count:number} of them ({size:bytes}) are deleted */
export const indexesOfSome = (count: number, size: number): Text => made(`The indexes of ${formatCount(count)} of them (${formatBytes(size)}) are deleted`);

/** label: JSON files */
export const jsonFiles: Text = /* @__PURE__ */ made(`JSON files`);

/** status: {kind} · {state:text} */
export const kindAndState = (kind: string, state: Text): Text => made(`${kind} · ${state}`);

/** hint: {share} look like {kind} */
export const lookLike = (kind: string, share: string): Text => made(`${share} look like ${kind}`);

/** status: {count:key} · {size:bytes} */
export const membersAndSize = (count: number, size: number): Text => made(`${plural(count, 'key', 'keys')} · ${formatBytes(size)}`);

/** empty: No matching field */
export const noField: Text = /* @__PURE__ */ made(`No matching field`);

/** empty: No matching file */
export const noFile: Text = /* @__PURE__ */ made(`No matching file`);

/** status: You are not allowed to read it */
export const noPermission: Text = /* @__PURE__ */ made(`You are not allowed to read it`);

/** status: Not found */
export const notFound: Text = /* @__PURE__ */ made(`Not found`);

/** status: Not opened: somebody else made this session */
export const notOpened: Text = /* @__PURE__ */ made(`Not opened: somebody else made this session`);

/** action: Open {count:file} */
export const openCount = (count: number): Text => made(`Open ${plural(count, 'file', 'files')}`);

/** action: Open file */
export const openFile: Text = /* @__PURE__ */ made(`Open file`);

/** action: Open */
export const openMissing: Text = /* @__PURE__ */ made(`Open`);

/** title: Open files */
export const openTitle: Text = /* @__PURE__ */ made(`Open files`);

/** hint: The other file stays on the disk as it is */
export const otherStays: Text = /* @__PURE__ */ made(`The other file stays on the disk as it is`);

/** hint: The other files stay on the disk as they are */
export const othersStay: Text = /* @__PURE__ */ made(`The other files stay on the disk as they are`);

/** status: Outside the folders of --root */
export const outsideRoot: Text = /* @__PURE__ */ made(`Outside the folders of --root`);

/** hint: Only a part of the fields is listed */
export const partly: Text = /* @__PURE__ */ made(`Only a part of the fields is listed`);

/** label: Recent */
export const recent: Text = /* @__PURE__ */ made(`Recent`);

/** status: {count:record} · {size:bytes} */
export const recordsAndSize = (count: number, size: number): Text => made(`${plural(count, 'record', 'records')} · ${formatBytes(size)}`);

/** action: Reopen as JSON */
export const reopenJson: Text = /* @__PURE__ */ made(`Reopen as JSON`);

/** action: Reopen as JSONL */
export const reopenJsonl: Text = /* @__PURE__ */ made(`Reopen as JSONL`);

/** error: bigjson is still opening this file. Try again in a moment. */
export const stillOpening: Text = /* @__PURE__ */ made(`bigjson is still opening this file. Try again in a moment.`);

/** warning: bigjson stops reading the piped data. The copy of {name} is deleted. The piped data cannot be opened again. */
export const stopsAndCopyGone = (name: string): Text => made(`bigjson stops reading the piped data. The copy of ${name} is deleted. The piped data cannot be opened again.`);

/** warning: bigjson stops reading the piped data */
export const stopsReading: Text = /* @__PURE__ */ made(`bigjson stops reading the piped data`);

/** hint: {share} of the strings look like {kind} */
export const stringsLookLike = (kind: string, share: string): Text => made(`${share} of the strings look like ${kind}`);

/** action: Remove */
export const takeOut: Text = /* @__PURE__ */ made(`Remove`);

/** question: Remove {name} from the session? */
export const takeOutFile = (name: string): Text => made(`Remove ${name} from the session?`);

/** question: Remove {count:file} from the session? */
export const takeOutFiles = (count: number): Text => made(`Remove ${plural(count, 'file', 'files')} from the session?`);

/** action: Remove from the session */
export const takeOutOfSession: Text = /* @__PURE__ */ made(`Remove from the session`);

/** label: Top values */
export const topValues: Text = /* @__PURE__ */ made(`Top values`);

/** label: Types seen */
export const typesSeen: Text = /* @__PURE__ */ made(`Types seen`);

/** reader: Which files */
export const whichFiles: Text = /* @__PURE__ */ made(`Which files`);
