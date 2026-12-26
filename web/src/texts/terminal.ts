// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** part: a link */
export const aLink: Text = /* @__PURE__ */ made(`a link`);

/** error: The cache cannot be emptied: {error:system} */
export const cacheNotEmptied = (error: string): Text => made(`The cache cannot be emptied: ${error}`);

/** reason: {path} is not a folder but a link or a file, so it is left as it is */
export const folderLeftAsIs = (path: string): Text => made(`${path} is not a folder but a link or a file, so it is left as it is`);

/** warning: {path} is {kind:text}, so {effect:text}. */
export const leftAlone = (effect: Text, kind: Text, path: string): Text => made(`${path} is ${kind}, so ${effect}.`);

/** part: nothing in it is used or deleted, and dropped files cannot be copied */
export const noCopies: Text = /* @__PURE__ */ made(`nothing in it is used or deleted, and dropped files cannot be copied`);

/** error: The current folder cannot be used: {error:system} */
export const noCurrentFolder = (error: string): Text => made(`The current folder cannot be used: ${error}`);

/** part: nothing in it is used or deleted, and exports cannot be downloaded */
export const noDownloads: Text = /* @__PURE__ */ made(`nothing in it is used or deleted, and exports cannot be downloaded`);

/** error: Your home folder cannot be found */
export const noHomeFolder: Text = /* @__PURE__ */ made(`Your home folder cannot be found`);

/** error: This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again. */
export const noPage: Text = /* @__PURE__ */ made(`This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again.`);

/** error: Open the link that bigjson printed in the terminal. */
export const noToken: Text = /* @__PURE__ */ made(`Open the link that bigjson printed in the terminal.`);

/** part: not a folder */
export const notAFolder: Text = /* @__PURE__ */ made(`not a folder`);

/** part: --clear-cache does not empty it */
export const notEmptied: Text = /* @__PURE__ */ made(`--clear-cache does not empty it`);

/** error: This request does not come from the page of bigjson, so it is refused. */
export const notFromPage: Text = /* @__PURE__ */ made(`This request does not come from the page of bigjson, so it is refused.`);

/** error: This is not possible here. */
export const notPossible: Text = /* @__PURE__ */ made(`This is not possible here.`);

/** error: There is nothing here. */
export const nothingHere: Text = /* @__PURE__ */ made(`There is nothing here.`);

/** error: Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe */
export const nothingPiped: Text = /* @__PURE__ */ made(`Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe`);

/** help: Use this port */
export const port: Text = /* @__PURE__ */ made(`Use this port`);

/** error: Port {port:plain} is in use. Choose another with --port. */
export const portInUse = (port: number): Text => made(`Port ${port} is in use. Choose another with --port.`);

/** reason: it is damaged. If you delete it, bigjson makes a new one, and your sessions count as made by somebody else. */
export const secretDamaged: Text = /* @__PURE__ */ made(`it is damaged. If you delete it, bigjson makes a new one, and your sessions count as made by somebody else.`);

/** error: The secret for your sessions, {path}, cannot be used: {reason:system} */
export const secretUnusable = (path: string, reason: string): Text => made(`The secret for your sessions, ${path}, cannot be used: ${reason}`);

/** error: bigjson has stopped. */
export const serverStopped: Text = /* @__PURE__ */ made(`bigjson has stopped.`);
