// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** warning: The {count:number} stages below it are deleted too. */
export const belowMany = (count: number): Text => made(`The ${formatCount(count)} stages below it are deleted too.`);

/** warning: The stage below it is deleted too. */
export const belowOne: Text = /* @__PURE__ */ made(`The stage below it is deleted too.`);

/** error: A chain has at most {max:plain} stages */
export const chainTooDeep = (max: number): Text => made(`A chain has at most ${max} stages`);

/** action: Copy as one filter */
export const copyAsFilter: Text = /* @__PURE__ */ made(`Copy as one filter`);

/** reader: count not known */
export const countNotKnown: Text = /* @__PURE__ */ made(`count not known`);

/** action: Delete… */
export const deleteAction: Text = /* @__PURE__ */ made(`Delete…`);

/** question: Delete  */
export const deleteBefore: Text = /* @__PURE__ */ made(`Delete `);

/** question: Delete {label}? */
export const deleteTitle = (label: string): Text => made(`Delete ${label}?`);

/** notification: The stage {label:apart} was deleted in another tab */
export const deletedElsewhere = (label: string): Text => made(`The stage ${`\u2068${label}\u2069`} was deleted in another tab`);

/** action: Edit the filter */
export const editFilter: Text = /* @__PURE__ */ made(`Edit the filter`);

/** notification: The filter of this stage was changed in another tab */
export const editedElsewhere: Text = /* @__PURE__ */ made(`The filter of this stage was changed in another tab`);

/** notification: The stages of this list are gone: the file has changed. */
export const fileChanged: Text = /* @__PURE__ */ made(`The stages of this list are gone: the file has changed.`);

/** hint: The file stays as it is. */
export const fileStays: Text = /* @__PURE__ */ made(`The file stays as it is.`);

/** error: The filters of these stages are too long together. Delete some stages first. */
export const filtersTooLong: Text = /* @__PURE__ */ made(`The filters of these stages are too long together. Delete some stages first.`);

/** error: The filters of these stages are too long together */
export const filtersTooLongTogether: Text = /* @__PURE__ */ made(`The filters of these stages are too long together`);

/** error: This stage is no longer there */
export const gone: Text = /* @__PURE__ */ made(`This stage is no longer there`);

/** warning: {gone:text} The file stays as it is. */
export const goneThenFileStays = (gone: Text): Text => made(`${gone} The file stays as it is.`);

/** error: A name has 1 to {max:plain} characters */
export const nameLength = (max: number): Text => made(`A name has 1 to ${max} characters`);

/** error: A stage needs a filter */
export const needsFilter: Text = /* @__PURE__ */ made(`A stage needs a filter`);

/** error: This list cannot have more stages. Close the file and open it again. */
export const noMoreIds: Text = /* @__PURE__ */ made(`This list cannot have more stages. Close the file and open it again.`);

/** error: This file cannot have stages in more lists. Close it and open it again. */
export const noMoreLists: Text = /* @__PURE__ */ made(`This file cannot have stages in more lists. Close it and open it again.`);

/** reader: {count:record} */
export const recordCount = (count: number): Text => made(`${plural(count, 'record', 'records')}`);

/** action: Rename… */
export const renameAction: Text = /* @__PURE__ */ made(`Rename…`);

/** hint: Without a name it is shown by its filter */
export const renameHint: Text = /* @__PURE__ */ made(`Without a name it is shown by its filter`);

/** title: Rename the stage */
export const renameTitle: Text = /* @__PURE__ */ made(`Rename the stage`);

/** label: the rest of {other} */
export const restOf = (other: string): Text => made(`the rest of ${other}`);

/** reader: {label}, {known:text} */
export const rowName = (known: Text, label: string): Text => made(`${label}, ${known}`);

/** error: There is a stage with this filter already */
export const sameFilter: Text = /* @__PURE__ */ made(`There is a stage with this filter already`);

/** action: Show */
export const show: Text = /* @__PURE__ */ made(`Show`);

/** action: The rest */
export const showRest: Text = /* @__PURE__ */ made(`The rest`);

/** notification: The stage that was shown here was deleted in another tab */
export const shownGone: Text = /* @__PURE__ */ made(`The stage that was shown here was deleted in another tab`);

/** label: the rest */
export const theRest: Text = /* @__PURE__ */ made(`the rest`);

/** error: This chain is too long for one filter */
export const tooLongForOneFilter: Text = /* @__PURE__ */ made(`This chain is too long for one filter`);

/** error: A file has at most {max:plain} lists with stages. Delete the stages of some first. */
export const tooManyLists = (max: number): Text => made(`A file has at most ${max} lists with stages. Delete the stages of some first.`);

/** error: A list has at most {max:plain} stages. Delete some first. */
export const tooManyStages = (max: number): Text => made(`A list has at most ${max} stages. Delete some first.`);
