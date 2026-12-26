// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe */
export const nothingPiped: Text = /* @__PURE__ */ made(`Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe`);

/** help: Use this port */
export const port: Text = /* @__PURE__ */ made(`Use this port`);

/** error: Port {port:plain} is in use. Choose another with --port. */
export const portInUse = (port: number): Text => made(`Port ${port} is in use. Choose another with --port.`);
