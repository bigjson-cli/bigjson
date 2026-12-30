// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount } from '../format.ts';
import { made, type Text } from '../text.ts';

/** part: a change is being made */
export const aChangeRuns: Text = /* @__PURE__ */ made(`a change is being made`);

/** part: an export is running */
export const anExportRuns: Text = /* @__PURE__ */ made(`an export is running`);

/** part: {before}, and {last:text} */
export const andLast = (before: string, last: Text): Text => made(`${before}, and ${last}`);

/** part: {files:text} are being saved */
export const areSaved = (files: Text): Text => made(`${files} are being saved`);

/** warning: {lost:text}. {question:text} */
export const asked = (lost: Text, question: Text): Text => made(`${lost}. ${question}`);

/** status: A change is being made */
export const changeRuns: Text = /* @__PURE__ */ made(`A change is being made`);

/** status: Piped data is still arriving */
export const dataComes: Text = /* @__PURE__ */ made(`Piped data is still arriving`);

/** status: The piped data is in no session */
export const dataInNoSession: Text = /* @__PURE__ */ made(`The piped data is in no session`);

/** part: piped data is still arriving */
export const dataStillComes: Text = /* @__PURE__ */ made(`piped data is still arriving`);

/** warning: Press Ctrl+C again to end bigjson and lose all of it */
export const endAndLoseAll: Text = /* @__PURE__ */ made(`Press Ctrl+C again to end bigjson and lose all of it`);

/** warning: Press Ctrl+C again to end bigjson without it */
export const endWithoutChange: Text = /* @__PURE__ */ made(`Press Ctrl+C again to end bigjson without it`);

/** warning: Press Ctrl+C again to end bigjson without saving them */
export const endWithoutSaving: Text = /* @__PURE__ */ made(`Press Ctrl+C again to end bigjson without saving them`);

/** status: An export is running */
export const exportRuns: Text = /* @__PURE__ */ made(`An export is running`);

/** part: {file} has pending changes */
export const hasChanges = (file: string): Text => made(`${file} has pending changes`);

/** part: {files:text} have pending changes */
export const haveChanges = (files: Text): Text => made(`${files} have pending changes`);

/** warning: {lost:text}. {how:text}. */
export const inTerminal = (how: Text, lost: Text): Text => made(`${lost}. ${how}.`);

/** part: {file} is being saved */
export const isSaved = (file: string): Text => made(`${file} is being saved`);

/** part: it is in no session */
export const itInNoSession: Text = /* @__PURE__ */ made(`it is in no session`);

/** part: {before}, {next:text} */
export const listed = (before: string, next: Text): Text => made(`${before}, ${next}`);

/** question: Switch, and lose all of it? */
export const loseAll: Text = /* @__PURE__ */ made(`Switch, and lose all of it?`);

/** part: {file} and {others:number} other file | {file} and {others:number} other files */
export const nameAndOthers = (file: string, others: number): Text => others === 1 ? made(`${file} and ${formatCount(others)} other file`) : made(`${file} and ${formatCount(others)} other files`);

/** part: {files} and {last} */
export const names = (files: string, last: string): Text => made(`${files} and ${last}`);

/** part: {files} and {more:number} more */
export const namesAndMore = (files: string, more: number): Text => made(`${files} and ${formatCount(more)} more`);

/** part: the piped data is in no session */
export const pipedInNoSession: Text = /* @__PURE__ */ made(`the piped data is in no session`);

/** question: {files:text} are being saved. Stop the save, discard the changes and switch? */
export const stopAllAndSwitch = (files: Text): Text => made(`${files} are being saved. Stop the save, discard the changes and switch?`);

/** question: Stop the save and switch? */
export const stopAndSwitch: Text = /* @__PURE__ */ made(`Stop the save and switch?`);

/** question: A change is being made. Stop it and switch? */
export const stopChangeAndSwitch: Text = /* @__PURE__ */ made(`A change is being made. Stop it and switch?`);

/** warning: Press Ctrl+C again to stop the save and end bigjson */
export const stopSaveAndEnd: Text = /* @__PURE__ */ made(`Press Ctrl+C again to stop the save and end bigjson`);
