// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: The download cannot be offered: {reason:system} */
export const downloadNotOffered = (reason: string): Text => made(`The download cannot be offered: ${reason}`);

/** error: The download cannot be written: {error:system} */
export const downloadNotWritten = (error: string): Text => made(`The download cannot be written: ${error}`);

/** label: download */
export const fileName: Text = /* @__PURE__ */ made(`download`);

/** reason: its folder is a link */
export const folderIsLink: Text = /* @__PURE__ */ made(`its folder is a link`);

/** reason: its name is taken */
export const nameTaken: Text = /* @__PURE__ */ made(`its name is taken`);

/** error: There is not enough space for the download */
export const noSpaceForDownload: Text = /* @__PURE__ */ made(`There is not enough space for the download`);

/** reason: the file is not in its folder */
export const notInFolder: Text = /* @__PURE__ */ made(`the file is not in its folder`);

/** reason: bigjson has stopped */
export const stopped: Text = /* @__PURE__ */ made(`bigjson has stopped`);

/** error: {max:plain} downloads are waiting already. Try again in a minute. */
export const tooManyDownloads = (max: number): Text => made(`${max} downloads are waiting already. Try again in a minute.`);
