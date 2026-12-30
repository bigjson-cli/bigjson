// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** warning: {name:apart} changed on the disk. Reload it to see the new content. */
export const changed = (name: string): Text => made(`${`\u2068${name}\u2069`} changed on the disk. Reload it to see the new content.`);

/** action: Close */
export const close: Text = /* @__PURE__ */ made(`Close`);

/** status: Connecting again… */
export const connecting: Text = /* @__PURE__ */ made(`Connecting again…`);

/** warning: {name:apart} was deleted. bigjson still shows what it had open. */
export const deleted = (name: string): Text => made(`${`\u2068${name}\u2069`} was deleted. bigjson still shows what it had open.`);

/** empty: This file has no records */
export const fileEmpty: Text = /* @__PURE__ */ made(`This file has no records`);

/** warning: {count:file} was not opened: a link leads out of the project now | {count:file} were not opened: each has a link that leads out of the project now */
export const linksLeadOut = (count: number): Text => count === 1 ? made(`${plural(count, 'file', 'files')} was not opened: a link leads out of the project now`) : made(`${plural(count, 'file', 'files')} were not opened: each has a link that leads out of the project now`);

/** empty: This list is empty */
export const listEmpty: Text = /* @__PURE__ */ made(`This list is empty`);

/** warning: This session was made by somebody else. {count:file} was not opened. | This session was made by somebody else. {count:file} were not opened. */
export const madeByAnother = (count: number): Text => count === 1 ? made(`This session was made by somebody else. ${plural(count, 'file', 'files')} was not opened.`) : made(`This session was made by somebody else. ${plural(count, 'file', 'files')} were not opened.`);

/** title: Files that were not opened */
export const notOpenedTitle: Text = /* @__PURE__ */ made(`Files that were not opened`);

/** empty: This object has no keys */
export const objectEmpty: Text = /* @__PURE__ */ made(`This object has no keys`);

/** notification: {file}: {notification:text} */
export const ofFile = (file: string, notification: Text): Text => made(`${file}: ${notification}`);

/** action: Open them all */
export const openAll: Text = /* @__PURE__ */ made(`Open them all`);

/** notification: {count:record} was added | {count:record} were added */
export const recordsAdded = (count: number): Text => count === 1 ? made(`${plural(count, 'record', 'records')} was added`) : made(`${plural(count, 'record', 'records')} were added`);

/** notification: Records were added */
export const recordsAddedUnknown: Text = /* @__PURE__ */ made(`Records were added`);

/** action: Reload */
export const reload: Text = /* @__PURE__ */ made(`Reload`);

/** action: Show them */
export const showThem: Text = /* @__PURE__ */ made(`Show them`);

/** hint: This file changed since the session was used. The place can differ. */
export const sinceSession: Text = /* @__PURE__ */ made(`This file changed since the session was used. The place can differ.`);

/** hint: Start it again:  */
export const startAgain: Text = /* @__PURE__ */ made(`Start it again: `);

/** hint: Start it again with this session */
export const startWithSession: Text = /* @__PURE__ */ made(`Start it again with this session`);

/** error: bigjson has stopped */
export const stopped: Text = /* @__PURE__ */ made(`bigjson has stopped`);
