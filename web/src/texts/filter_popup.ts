// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { made, type Text } from '../text.ts';

/** action: + Filter */
export const addFilter: Text = /* @__PURE__ */ made(`+ Filter`);

/** action: + and/or level */
export const addLevel: Text = /* @__PURE__ */ made(`+ and/or level`);

/** action: Add to the filter */
export const addToFilter: Text = /* @__PURE__ */ made(`Add to the filter`);

/** part: all must pass */
export const allMustPass: Text = /* @__PURE__ */ made(`all must pass`);

/** status: Applied */
export const applied: Text = /* @__PURE__ */ made(`Applied`);

/** action: Apply */
export const apply: Text = /* @__PURE__ */ made(`Apply`);

/** reader: Filter as code */
export const asCode: Text = /* @__PURE__ */ made(`Filter as code`);

/** error: Choose a field for this value */
export const chooseField: Text = /* @__PURE__ */ made(`Choose a field for this value`);

/** error: Choose a field to compare with {field:data} */
export const chooseOther = (field: string): Text => made(`Choose a field to compare with ${field}`);

/** error: Choose a value for {field:data} */
export const chooseValue = (field: string): Text => made(`Choose a value for ${field}`);

/** action: Clear */
export const clear: Text = /* @__PURE__ */ made(`Clear`);

/** hint: Click to add it to your filter */
export const clickToAdd: Text = /* @__PURE__ */ made(`Click to add it to your filter`);

/** action: Code */
export const code: Text = /* @__PURE__ */ made(`Code`);

/** reader: Comparison */
export const comparison: Text = /* @__PURE__ */ made(`Comparison`);

/** placeholder: Field */
export const field: Text = /* @__PURE__ */ made(`Field`);

/** reader: Field to compare with */
export const fieldToCompare: Text = /* @__PURE__ */ made(`Field to compare with`);

/** action: Go to the code */
export const goToCode: Text = /* @__PURE__ */ made(`Go to the code`);

/** empty: The tree can show the filter once its text has no error */
export const hasError: Text = /* @__PURE__ */ made(`The tree can show the filter once its text has no error`);

/** hint: Put into a new level */
export const intoLevel: Text = /* @__PURE__ */ made(`Put into a new level`);

/** part: field */
export const isField: Text = /* @__PURE__ */ made(`field`);

/** part: f */
export const isFieldShort: Text = /* @__PURE__ */ made(`f`);

/** part: value */
export const isValue: Text = /* @__PURE__ */ made(`value`);

/** part: v */
export const isValueShort: Text = /* @__PURE__ */ made(`v`);

/** reader: How these filters join */
export const join: Text = /* @__PURE__ */ made(`How these filters join`);

/** hint: The filter has an error */
export const mendFirst: Text = /* @__PURE__ */ made(`The filter has an error`);

/** error: This is not a field name */
export const noFieldName: Text = /* @__PURE__ */ made(`This is not a field name`);

/** status: No filter */
export const noFilter: Text = /* @__PURE__ */ made(`No filter`);

/** part: none passes */
export const noOneMayPass: Text = /* @__PURE__ */ made(`none passes`);

/** part: not all pass */
export const noneMayPass: Text = /* @__PURE__ */ made(`not all pass`);

/** status: Not applied yet */
export const notAppliedYet: Text = /* @__PURE__ */ made(`Not applied yet`);

/** part: one is enough */
export const oneIsEnough: Text = /* @__PURE__ */ made(`one is enough`);

/** status: Reading the filter… */
export const reading: Text = /* @__PURE__ */ made(`Reading the filter…`);

/** action: Recent */
export const recent: Text = /* @__PURE__ */ made(`Recent`);

/** reader: Remove this empty filter */
export const removeEmpty: Text = /* @__PURE__ */ made(`Remove this empty filter`);

/** action: Remove this level */
export const removeLevel: Text = /* @__PURE__ */ made(`Remove this level`);

/** reader: Remove the filter on {field:data} */
export const removeRow = (field: string): Text => made(`Remove the filter on ${field}`);

/** hint: This filter has no single field and value, so it stays text */
export const staysText: Text = /* @__PURE__ */ made(`This filter has no single field and value, so it stays text`);

/** action: Suggested */
export const suggested: Text = /* @__PURE__ */ made(`Suggested`);

/** action: Syntax */
export const syntax: Text = /* @__PURE__ */ made(`Syntax`);

/** hint: Lay the text out again */
export const tidyHint: Text = /* @__PURE__ */ made(`Lay the text out again`);

/** action: Tidy up */
export const tidyUp: Text = /* @__PURE__ */ made(`Tidy up`);

/** hint: Compares with a value. Click for another field. */
export const toField: Text = /* @__PURE__ */ made(`Compares with a value. Click for another field.`);

/** hint: Compares with another field. Click for a value. */
export const toValue: Text = /* @__PURE__ */ made(`Compares with another field. Click for a value.`);

/** empty: This filter is too long for the tree */
export const tooLong: Text = /* @__PURE__ */ made(`This filter is too long for the tree`);

/** action: Tree */
export const tree: Text = /* @__PURE__ */ made(`Tree`);

/** hint: Turn the result of this level around */
export const turnLevel: Text = /* @__PURE__ */ made(`Turn the result of this level around`);

/** placeholder: Value */
export const value: Text = /* @__PURE__ */ made(`Value`);

/** placeholder: Values, with commas */
export const values: Text = /* @__PURE__ */ made(`Values, with commas`);

/** reader: How the filter is shown */
export const view: Text = /* @__PURE__ */ made(`How the filter is shown`);
