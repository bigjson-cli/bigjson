// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: The connection was lost during the copy */
export const connectionLost: Text = /* @__PURE__ */ made(`The connection was lost during the copy`);

/** error: The file could not be copied: {error:system} */
export const copyFailed = (error: string): Text => made(`The file could not be copied: ${error}`);

/** error: The session cannot be saved: a copy cannot be copied: {error:system} */
export const copyNotSaved = (error: string): Text => made(`The session cannot be saved: a copy cannot be copied: ${error}`);

/** error: This file cannot be copied into the session: {error:system} */
export const fileNotCopied = (error: string): Text => made(`This file cannot be copied into the session: ${error}`);

/** reason: the folder for copies is a link or a file, so it is left alone */
export const folderLeftAlone: Text = /* @__PURE__ */ made(`the folder for copies is a link or a file, so it is left alone`);

/** error: The name of the file cannot be read */
export const nameUnreadable: Text = /* @__PURE__ */ made(`The name of the file cannot be read`);

/** error: There is not enough space to copy the copies into the session */
export const noSpaceForCopies: Text = /* @__PURE__ */ made(`There is not enough space to copy the copies into the session`);

/** error: There is not enough space to copy this file into the session */
export const noSpaceForFile: Text = /* @__PURE__ */ made(`There is not enough space to copy this file into the session`);

/** error: There is not enough space for the rest of standard input. What came until then stays open. */
export const noSpaceForRest: Text = /* @__PURE__ */ made(`There is not enough space for the rest of standard input. What came until then stays open.`);

/** error: There is not enough space to store standard input */
export const noSpaceForStdin: Text = /* @__PURE__ */ made(`There is not enough space to store standard input`);

/** error: Another session was opened during the copy. Drop the file again. */
export const otherSession: Text = /* @__PURE__ */ made(`Another session was opened during the copy. Drop the file again.`);

/** error: The rest of standard input cannot be stored: {error:system}. What came until then stays open. */
export const restNotStored = (error: string): Text => made(`The rest of standard input cannot be stored: ${error}. What came until then stays open.`);

/** error: The copy was stopped, because nothing more of the file came */
export const stalled: Text = /* @__PURE__ */ made(`The copy was stopped, because nothing more of the file came`);

/** label: stdin */
export const stdinName: Text = /* @__PURE__ */ made(`stdin`);

/** error: Standard input cannot be stored: {error:system} */
export const stdinNotStored = (error: string): Text => made(`Standard input cannot be stored: ${error}`);

/** error: Standard input cannot be read any further: {error:system}. What came until then stays open. */
export const stdinReadNoFurther = (error: string): Text => made(`Standard input cannot be read any further: ${error}. What came until then stays open.`);

/** error: Standard input cannot be read: {error:system} */
export const stdinUnreadable = (error: string): Text => made(`Standard input cannot be read: ${error}`);

/** reason: bigjson has stopped */
export const stopped: Text = /* @__PURE__ */ made(`bigjson has stopped`);
