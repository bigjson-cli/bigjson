// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** error: Stages can be at most {max:plain} deep */
export const chainTooDeep = (max: number): Text => made(`Stages can be at most ${max} deep`);

/** notification: The stages of this list are gone: the file has changed */
export const fileChanged: Text = /* @__PURE__ */ made(`The stages of this list are gone: the file has changed`);

/** error: The filters of these stages are too long together. Delete some stages first. */
export const filtersTooLong: Text = /* @__PURE__ */ made(`The filters of these stages are too long together. Delete some stages first.`);

/** error: The filters of these stages are too long together */
export const filtersTooLongTogether: Text = /* @__PURE__ */ made(`The filters of these stages are too long together`);

/** error: This stage is no longer there */
export const gone: Text = /* @__PURE__ */ made(`This stage is no longer there`);

/** error: A name has 1 to {max:plain} characters */
export const nameLength = (max: number): Text => made(`A name has 1 to ${max} characters`);

/** error: A stage needs a filter */
export const needsFilter: Text = /* @__PURE__ */ made(`A stage needs a filter`);

/** error: This list cannot have more stages. Close the file and open it again. */
export const noMoreIds: Text = /* @__PURE__ */ made(`This list cannot have more stages. Close the file and open it again.`);

/** error: This file cannot have stages in more lists. Close it and open it again. */
export const noMoreLists: Text = /* @__PURE__ */ made(`This file cannot have stages in more lists. Close it and open it again.`);

/** part: the rest of {other} */
export const restOf = (other: string): Text => made(`the rest of ${other}`);

/** error: There is a stage with this filter already */
export const sameFilter: Text = /* @__PURE__ */ made(`There is a stage with this filter already`);

/** error: These stages are too long for one filter */
export const tooLongForOneFilter: Text = /* @__PURE__ */ made(`These stages are too long for one filter`);

/** error: A file has at most {max:plain} lists with stages. Delete the stages of some first. */
export const tooManyLists = (max: number): Text => made(`A file has at most ${max} lists with stages. Delete the stages of some first.`);

/** error: A list has at most {max:plain} stages. Delete some first. */
export const tooManyStages = (max: number): Text => made(`A list has at most ${max} stages. Delete some first.`);
