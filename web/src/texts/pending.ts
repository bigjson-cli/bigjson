// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, formatPercent, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** status: {here:text} · {count:number} out of view */
export const andOutOfView = (count: number, here: Text): Text => made(`${here} · ${formatCount(count)} out of view`);

/** reader: Pending changes */
export const bar: Text = /* @__PURE__ */ made(`Pending changes`);

/** status: {count:change} */
export const barCount = (count: number): Text => made(`${plural(count, 'pending change', 'pending changes')}`);

/** status: {file:data} · {state:text} */
export const barOf = (file: string, state: Text): Text => made(`${file} · ${state}`);

/** label: Delete {count:record} where */
export const bulkDelete = (count: number): Text => made(`Delete ${plural(count, 'record', 'records')} where`);

/** label: Remove {path:apart} from {count:record} where */
export const bulkRemove = (count: number, path: string): Text => made(`Remove ${`\u2068${path}\u2069`} from ${plural(count, 'record', 'records')} where`);

/** label: Rename {path:apart} to {name:apart} in {count:record} where */
export const bulkRename = (count: number, name: string, path: string): Text => made(`Rename ${`\u2068${path}\u2069`} to ${`\u2068${name}\u2069`} in ${plural(count, 'record', 'records')} where`);

/** label: Set {path:apart} to {value:apart} in {count:record} where */
export const bulkSet = (count: number, path: string, value: string): Text => made(`Set ${`\u2068${path}\u2069`} to ${`\u2068${value}\u2069`} in ${plural(count, 'record', 'records')} where`);

/** warning: This file changed on the disk. Its pending changes cannot be applied to it. */
export const cannotBeApplied: Text = /* @__PURE__ */ made(`This file changed on the disk. Its pending changes cannot be applied to it.`);

/** action: Changes */
export const changes: Text = /* @__PURE__ */ made(`Changes`);

/** status: {count:number} change in {file:apart} | {count:number} changes in {file:apart} */
export const changesInFile = (count: number, file: string): Text => count === 1 ? made(`${formatCount(count)} change in ${`\u2068${file}\u2069`}`) : made(`${formatCount(count)} changes in ${`\u2068${file}\u2069`}`);

/** status: {count:number} changes in {files:file} */
export const changesInFiles = (count: number, files: number): Text => made(`${formatCount(count)} changes in ${plural(files, 'file', 'files')}`);

/** question: Close {file:apart}? */
export const closeFile = (file: string): Text => made(`Close ${`\u2068${file}\u2069`}?`);

/** question: Close {files:file}? */
export const closeFiles = (files: number): Text => made(`Close ${plural(files, 'file', 'files')}?`);

/** action: Close without saving */
export const closeWithoutSaving: Text = /* @__PURE__ */ made(`Close without saving`);

/** notification: {file:apart} is no longer open. Check whether it was saved. */
export const closedWhileSaving = (file: string): Text => made(`${`\u2068${file}\u2069`} is no longer open. Check whether it was saved.`);

/** warning: After the save, bigjson deletes its copy of the piped data */
export const deletesCopy: Text = /* @__PURE__ */ made(`After the save, bigjson deletes its copy of the piped data`);

/** notification: The file was saved or read again. Open the dialog again. */
export const dialogClosed: Text = /* @__PURE__ */ made(`The file was saved or read again. Open the dialog again.`);

/** notification: The records were opened again. Open the dialog again. */
export const dialogOutdated: Text = /* @__PURE__ */ made(`The records were opened again. Open the dialog again.`);

/** action: Discard all */
export const discardAll: Text = /* @__PURE__ */ made(`Discard all`);

/** action: Discard changes and reload */
export const discardAndReload: Text = /* @__PURE__ */ made(`Discard changes and reload`);

/** action: Discard changes and switch */
export const discardAndSwitch: Text = /* @__PURE__ */ made(`Discard changes and switch`);

/** warning: This discards {count:change} in {files:file}. The files on the disk stay as they are. */
export const discardInFiles = (count: number, files: number): Text => made(`This discards ${plural(count, 'pending change', 'pending changes')} in ${plural(files, 'file', 'files')}. The files on the disk stay as they are.`);

/** warning: This discards {count:change} to {file:apart}. The file on the disk stays as it is. */
export const discardText = (count: number, file: string): Text => made(`This discards ${plural(count, 'pending change', 'pending changes')} to ${`\u2068${file}\u2069`}. The file on the disk stays as it is.`);

/** question: Discard all changes? */
export const discardTitle: Text = /* @__PURE__ */ made(`Discard all changes?`);

/** notification: Nothing was saved. First apply the record that you are editing. */
export const draftNotSaved: Text = /* @__PURE__ */ made(`Nothing was saved. First apply the record that you are editing.`);

/** warning: What is added while the file is saved, or after that, is lost. bigjson stops reading the piped data. */
export const endsReading: Text = /* @__PURE__ */ made(`What is added while the file is saved, or after that, is lost. bigjson stops reading the piped data.`);

/** action: Export pending changes */
export const exportChanges: Text = /* @__PURE__ */ made(`Export pending changes`);

/** notification: The export was stopped. Start it again. */
export const exportStopped: Text = /* @__PURE__ */ made(`The export was stopped. Start it again.`);

/** hint: The files on the disk stay as they are */
export const filesStay: Text = /* @__PURE__ */ made(`The files on the disk stay as they are`);

/** hint: Go to this record */
export const goToRecord: Text = /* @__PURE__ */ made(`Go to this record`);

/** hint: Has pending changes */
export const hasChanges: Text = /* @__PURE__ */ made(`Has pending changes`);

/** part: {path:apart} renamed */
export const keyRenamed = (path: string): Text => made(`${`\u2068${path}\u2069`} renamed`);

/** warning: Another program still writes to the old {file:apart}. What it writes is not in the saved file. */
export const lateChanges = (file: string): Text => made(`Another program still writes to the old ${`\u2068${file}\u2069`}. What it writes is not in the saved file.`);

/** warning: It has {count:change}. It will be lost. The file on the disk stays as it is. | It has {count:change}. They will be lost. The file on the disk stays as it is. */
export const lostButNotTheFile = (count: number): Text => count === 1 ? made(`It has ${plural(count, 'pending change', 'pending changes')}. It will be lost. The file on the disk stays as it is.`) : made(`It has ${plural(count, 'pending change', 'pending changes')}. They will be lost. The file on the disk stays as it is.`);

/** warning: {count:change} in {files:file} will be lost */
export const lostInFiles = (count: number, files: number): Text => made(`${plural(count, 'pending change', 'pending changes')} in ${plural(files, 'file', 'files')} will be lost`);

/** part: and {count:number} more */
export const moreFiles = (count: number): Text => made(`and ${formatCount(count)} more`);

/** status: {count:number} more change in a file out of view | {count:number} more changes in files out of view */
export const moreOutOfView = (count: number): Text => count === 1 ? made(`${formatCount(count)} more change in a file out of view`) : made(`${formatCount(count)} more changes in files out of view`);

/** label: New record */
export const newRecord: Text = /* @__PURE__ */ made(`New record`);

/** label: New record after {number:number} */
export const newRecordAfter = (number: number): Text => made(`New record after ${formatCount(number)}`);

/** label: New record at the start */
export const newRecordFirst: Text = /* @__PURE__ */ made(`New record at the start`);

/** reader: {step:text}, nothing is pending */
export const noneLeft = (step: Text): Text => made(`${step}, nothing is pending`);

/** title: {file:apart} was not saved */
export const notSaved = (file: string): Text => made(`${`\u2068${file}\u2069`} was not saved`);

/** empty: No pending changes. Double-click a value to edit it. */
export const nothing: Text = /* @__PURE__ */ made(`No pending changes. Double-click a value to edit it.`);

/** status: {count:number} change in a file out of view | {count:number} changes in files out of view */
export const outOfView = (count: number): Text => count === 1 ? made(`${formatCount(count)} change in a file out of view`) : made(`${formatCount(count)} changes in files out of view`);

/** label: Path */
export const path: Text = /* @__PURE__ */ made(`Path`);

/** error: Type a path */
export const pathMissing: Text = /* @__PURE__ */ made(`Type a path`);

/** question: Read {file:apart} again? */
export const readAgain = (file: string): Text => made(`Read ${`\u2068${file}\u2069`} again?`);

/** part: deleted */
export const recordDeleted: Text = /* @__PURE__ */ made(`deleted`);

/** notification: This record is gone, or it does not match the filter */
export const recordNotShown: Text = /* @__PURE__ */ made(`This record is gone, or it does not match the filter`);

/** part: renamed */
export const recordRenamed: Text = /* @__PURE__ */ made(`renamed`);

/** action: Redo */
export const redo: Text = /* @__PURE__ */ made(`Redo`);

/** reader: Redo is done */
export const redoDone: Text = /* @__PURE__ */ made(`Redo is done`);

/** action: Replace */
export const replace: Text = /* @__PURE__ */ made(`Replace`);

/** question: {file:apart} exists. Replace it? */
export const replaceFile = (file: string): Text => made(`${`\u2068${file}\u2069`} exists. Replace it?`);

/** hint: Its value or record is gone. Save leaves this change out. */
export const rests: Text = /* @__PURE__ */ made(`Its value or record is gone. Save leaves this change out.`);

/** action: Revert */
export const revert: Text = /* @__PURE__ */ made(`Revert`);

/** reader: Revert this change */
export const revertChange: Text = /* @__PURE__ */ made(`Revert this change`);

/** action: Save anyway */
export const saveAnyway: Text = /* @__PURE__ */ made(`Save anyway`);

/** question: Save {file:apart} anyway? */
export const saveAnywayTitle = (file: string): Text => made(`Save ${`\u2068${file}\u2069`} anyway?`);

/** action: Save as… */
export const saveAs: Text = /* @__PURE__ */ made(`Save as…`);

/** title: Save as */
export const saveAsTitle: Text = /* @__PURE__ */ made(`Save as`);

/** notification: Saved */
export const saved: Text = /* @__PURE__ */ made(`Saved`);

/** notification: Saved as {file:apart} */
export const savedAs = (file: string): Text => made(`Saved as ${`\u2068${file}\u2069`}`);

/** notification: Saved {files:file} */
export const savedFiles = (files: number): Text => made(`Saved ${plural(files, 'file', 'files')}`);

/** notification: Saved {files:file}, but not the record that you are editing. Apply it and save again. */
export const savedFilesWithoutDraft = (files: number): Text => made(`Saved ${plural(files, 'file', 'files')}, but not the record that you are editing. Apply it and save again.`);

/** notification: Saved, but not the record that you are editing. Apply it and save again. */
export const savedWithoutDraft: Text = /* @__PURE__ */ made(`Saved, but not the record that you are editing. Apply it and save again.`);

/** action: Show older */
export const showOlder: Text = /* @__PURE__ */ made(`Show older`);

/** hint: Your file is unchanged and your changes are still pending */
export const stillPending: Text = /* @__PURE__ */ made(`Your file is unchanged and your changes are still pending`);

/** action: Stop the save and switch */
export const stopAndSwitch: Text = /* @__PURE__ */ made(`Stop the save and switch`);

/** action: Switch anyway */
export const switchAnyway: Text = /* @__PURE__ */ made(`Switch anyway`);

/** question: Switch anyway? */
export const switchAnywayTitle: Text = /* @__PURE__ */ made(`Switch anyway?`);

/** question: Stop the save and switch? */
export const switchWhileSaving: Text = /* @__PURE__ */ made(`Stop the save and switch?`);

/** question: Discard the changes and switch? */
export const switchWithChanges: Text = /* @__PURE__ */ made(`Discard the changes and switch?`);

/** action: Undo */
export const undo: Text = /* @__PURE__ */ made(`Undo`);

/** reader: Undo is done */
export const undoDone: Text = /* @__PURE__ */ made(`Undo is done`);

/** label: {record:text} · {what:text} */
export const whatChanged = (record: Text, what: Text): Text => made(`${record} · ${what}`);

/** part: whole record */
export const wholeRecord: Text = /* @__PURE__ */ made(`whole record`);

/** warning: It has {count:change}. It will be lost. | It has {count:change}. They will be lost. */
export const willBeLost = (count: number): Text => count === 1 ? made(`It has ${plural(count, 'pending change', 'pending changes')}. It will be lost.`) : made(`It has ${plural(count, 'pending change', 'pending changes')}. They will be lost.`);

/** status: Writing a new copy… {share:percent0} */
export const writing = (share: number): Text => made(`Writing a new copy… ${formatPercent(share, 0)}`);
