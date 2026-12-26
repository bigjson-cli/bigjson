// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again. */
export const noPage: Text = /* @__PURE__ */ made(`This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again.`);

/** error: Open the link that bigjson printed in the terminal. */
export const noToken: Text = /* @__PURE__ */ made(`Open the link that bigjson printed in the terminal.`);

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

/** error: bigjson has stopped. */
export const serverStopped: Text = /* @__PURE__ */ made(`bigjson has stopped.`);
