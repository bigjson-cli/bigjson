// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** warning: It also deletes its copies. For data that came through a pipe there is no other copy. */
export const copiesMaybeOfPipe: Text = /* @__PURE__ */ made(`It also deletes its copies. For data that came through a pipe there is no other copy.`);

/** warning: It also deletes {count:plain} copy of data that came through a pipe. There is no other copy. | It also deletes {count:plain} copies of data that came through a pipe. There is no other copy. */
export const copiesOfPipe = (count: number): Text => count === 1 ? made(`It also deletes ${count} copy of data that came through a pipe. There is no other copy.`) : made(`It also deletes ${count} copies of data that came through a pipe. There is no other copy.`);

/** label: {name} copy */
export const copyName = (name: string): Text => made(`${name} copy`);

/** status: Copying {count:file}… */
export const copying = (count: number): Text => made(`Copying ${plural(count, 'file', 'files')}…`);

/** status: {count:day} */
export const daysAgo = (count: number): Text => made(`${plural(count, 'day', 'days')}`);

/** warning: This deletes the session, its filters, indexes and copies ({size:bytes}). Your files stay as they are. */
export const deleteText = (size: number): Text => made(`This deletes the session, its filters, indexes and copies (${formatBytes(size)}). Your files stay as they are.`);

/** question: Delete {name}? */
export const deleteTitle = (name: string): Text => made(`Delete ${name}?`);

/** notification: Deleted {name} */
export const deleted = (name: string): Text => made(`Deleted ${name}`);

/** action: Duplicate… */
export const duplicateAsk: Text = /* @__PURE__ */ made(`Duplicate…`);

/** title: Duplicate session */
export const duplicateTitle: Text = /* @__PURE__ */ made(`Duplicate session`);

/** title: An export is running */
export const exportRuns: Text = /* @__PURE__ */ made(`An export is running`);

/** warning: Opening another session stops it. */
export const exportStops: Text = /* @__PURE__ */ made(`Opening another session stops it.`);

/** label: Find a session */
export const find: Text = /* @__PURE__ */ made(`Find a session`);

/** action: Switch */
export const goOver: Text = /* @__PURE__ */ made(`Switch`);

/** status: {count:hour} */
export const hoursAgo = (count: number): Text => made(`${plural(count, 'hour', 'hours')}`);

/** hint: Indexes are built again when it is opened. */
export const indexesAgain: Text = /* @__PURE__ */ made(`Indexes are built again when it is opened.`);

/** warning: What was piped in is deleted. It cannot be opened again. */
export const inputDeleted: Text = /* @__PURE__ */ made(`What was piped in is deleted. It cannot be opened again.`);

/** title: Standard input is open */
export const inputOpen: Text = /* @__PURE__ */ made(`Standard input is open`);

/** label: Keep the open file */
export const keepFile: Text = /* @__PURE__ */ made(`Keep the open file`);

/** label: Keep the {count:number} open files */
export const keepFiles = (count: number): Text => made(`Keep the ${formatCount(count)} open files`);

/** action: Leave the session */
export const leave: Text = /* @__PURE__ */ made(`Leave the session`);

/** hint: leave it first */
export const leaveFirst: Text = /* @__PURE__ */ made(`leave it first`);

/** notification: Left {name}. */
export const left = (name: string): Text => made(`Left ${name}.`);

/** notification: Left {name}. Everything in it is saved. */
export const leftSaved = (name: string): Text => made(`Left ${name}. Everything in it is saved.`);

/** status: {count:minute} */
export const minutesAgo = (count: number): Text => made(`${plural(count, 'minute', 'minutes')}`);

/** status: {names}, … */
export const namesAndMore = (names: string): Text => made(`${names}, …`);

/** action: New session… */
export const newSession: Text = /* @__PURE__ */ made(`New session…`);

/** title: New session */
export const newTitle: Text = /* @__PURE__ */ made(`New session`);

/** empty: No matching session */
export const noMatch: Text = /* @__PURE__ */ made(`No matching session`);

/** label: No session */
export const noSession: Text = /* @__PURE__ */ made(`No session`);

/** empty: No sessions yet. A session remembers files, filters, places and indexes. */
export const noSessions: Text = /* @__PURE__ */ made(`No sessions yet. A session remembers files, filters, places and indexes.`);

/** title: The session cannot be saved */
export const notSavable: Text = /* @__PURE__ */ made(`The session cannot be saved`);

/** status: now */
export const now: Text = /* @__PURE__ */ made(`now`);

/** status: Opening {name}… */
export const opening = (name: string): Text => made(`Opening ${name}…`);

/** question: Data is still coming through the pipe. Save without it? */
export const pipeQuestion: Text = /* @__PURE__ */ made(`Data is still coming through the pipe. Save without it?`);

/** warning: Opening another session ends the reading. */
export const readingEnds: Text = /* @__PURE__ */ made(`Opening another session ends the reading.`);

/** hint: Remembers the open files, their filters and places. */
export const remembers: Text = /* @__PURE__ */ made(`Remembers the open files, their filters and places.`);

/** action: Rename… */
export const renameAsk: Text = /* @__PURE__ */ made(`Rename…`);

/** title: Rename session */
export const renameTitle: Text = /* @__PURE__ */ made(`Rename session`);

/** notification: Renamed to {name} */
export const renamedTo = (name: string): Text => made(`Renamed to ${name}`);

/** action: Save as session… */
export const saveAsSession: Text = /* @__PURE__ */ made(`Save as session…`);

/** title: Save as session */
export const saveAsTitle: Text = /* @__PURE__ */ made(`Save as session`);

/** action: Save without it */
export const saveWithout: Text = /* @__PURE__ */ made(`Save without it`);

/** reader: Session */
export const session: Text = /* @__PURE__ */ made(`Session`);

/** reader: Session: {name} */
export const sessionNamed = (name: string): Text => made(`Session: ${name}`);

/** label: Start empty */
export const startEmpty: Text = /* @__PURE__ */ made(`Start empty`);

/** part: cannot be read */
export const stateDamaged: Text = /* @__PURE__ */ made(`cannot be read`);

/** part: open elsewhere */
export const stateElsewhere: Text = /* @__PURE__ */ made(`open elsewhere`);

/** part: open */
export const stateOpen: Text = /* @__PURE__ */ made(`open`);

/** action: Stop it and switch */
export const stopAndSwitch: Text = /* @__PURE__ */ made(`Stop it and switch`);

/** action: Storage… */
export const storage: Text = /* @__PURE__ */ made(`Storage…`);

/** notification: Session {name} was saved */
export const wasSaved = (name: string): Text => made(`Session ${name} was saved`);

/** status: {count:week} */
export const weeksAgo = (count: number): Text => made(`${plural(count, 'week', 'weeks')}`);
