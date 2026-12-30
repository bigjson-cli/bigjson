// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** action: All sessions… */
export const allSessions: Text = /* @__PURE__ */ made(`All sessions…`);

/** label: Continue with */
export const goOnWith: Text = /* @__PURE__ */ made(`Continue with`);

/** empty: {name} has no files yet */
export const noFiles = (name: string): Text => made(`${name} has no files yet`);

/** empty: None of the files of this session can be opened */
export const noneOpened: Text = /* @__PURE__ */ made(`None of the files of this session can be opened`);

/** status: {count:file} */
export const sessionFiles = (count: number): Text => made(`${plural(count, 'file', 'files')}`);

/** label: {name}: {state} */
export const sessionState = (name: string, state: string): Text => made(`${name}: ${state}`);

/** label: {name} · bigjson */
export const tabTitle = (name: string): Text => made(`${name} · bigjson`);
