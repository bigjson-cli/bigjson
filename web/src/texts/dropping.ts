// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatBytes, formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** error: The connection to bigjson was lost during the copy */
export const connectionLost: Text = /* @__PURE__ */ made(`The connection to bigjson was lost during the copy`);

/** hint: Changes go to the copy, not to your file */
export const copyNote: Text = /* @__PURE__ */ made(`Changes go to the copy, not to your file`);

/** error: The copy was stopped */
export const copyStopped: Text = /* @__PURE__ */ made(`The copy was stopped`);

/** status: Copying… */
export const copying: Text = /* @__PURE__ */ made(`Copying…`);

/** action: Done */
export const done: Text = /* @__PURE__ */ made(`Done`);

/** status: Found:  */
export const found: Text = /* @__PURE__ */ made(`Found: `);

/** reader: Full path */
export const fullPath: Text = /* @__PURE__ */ made(`Full path`);

/** status: Locating {name} on the disk… */
export const locating = (name: string): Text => made(`Locating ${name} on the disk…`);

/** action: None of these */
export const noneOfThese: Text = /* @__PURE__ */ made(`None of these`);

/** error: This file cannot be found. Browsers do not reveal where a dropped file lives. */
export const notFound: Text = /* @__PURE__ */ made(`This file cannot be found. Browsers do not reveal where a dropped file lives.`);

/** action: Not this file */
export const notThisFile: Text = /* @__PURE__ */ made(`Not this file`);

/** action: Open a copy (needs {size:bytes} free) */
export const openCopy = (size: number): Text => made(`Open a copy (needs ${formatBytes(size)} free)`);

/** action: Open */
export const openFile: Text = /* @__PURE__ */ made(`Open`);

/** title: Opening the dropped file */
export const openingDroppedFile: Text = /* @__PURE__ */ made(`Opening the dropped file`);

/** title: Opening {count:number} dropped files */
export const openingDroppedFiles = (count: number): Text => made(`Opening ${formatCount(count)} dropped files`);

/** status: Opening {path}… */
export const openingPath = (path: string): Text => made(`Opening ${path}…`);

/** placeholder: Paste its full path */
export const pathPlaceholder: Text = /* @__PURE__ */ made(`Paste its full path`);

/** error: bigjson refused the copy (status {status:plain}) */
export const refused = (status: number): Text => made(`bigjson refused the copy (status ${status})`);

/** question: Several files fit. Which one is it? */
export const severalFit: Text = /* @__PURE__ */ made(`Several files fit. Which one is it?`);
