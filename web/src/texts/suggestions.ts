// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** reader: All suggestions */
export const allSuggestions: Text = /* @__PURE__ */ made(`All suggestions`);

/** label: Broken records */
export const brokenLines: Text = /* @__PURE__ */ made(`Broken records`);

/** label: Format outliers */
export const formatOutliers: Text = /* @__PURE__ */ made(`Format outliers`);

/** hint: Hide suggestions */
export const hideSuggestions: Text = /* @__PURE__ */ made(`Hide suggestions`);

/** action: {count:item} · Zoom in */
export const itemsZoomIn = (count: number): Text => made(`${plural(count, 'item', 'items')} · Zoom in`);

/** label: Large records */
export const largeRecords: Text = /* @__PURE__ */ made(`Large records`);

/** label: Missing fields */
export const missingFields: Text = /* @__PURE__ */ made(`Missing fields`);

/** action: More… */
export const moreSuggestions: Text = /* @__PURE__ */ made(`More…`);

/** hint: {count:number} more are not listed */
export const notListed = (count: number): Text => made(`${formatCount(count)} more are not listed`);

/** label: Nulls and empties */
export const nullsAndEmpties: Text = /* @__PURE__ */ made(`Nulls and empties`);

/** label: Numbers */
export const numbers: Text = /* @__PURE__ */ made(`Numbers`);

/** status: Reading a sample… */
export const readingSample: Text = /* @__PURE__ */ made(`Reading a sample…`);

/** hint: Show suggestions */
export const showSuggestions: Text = /* @__PURE__ */ made(`Show suggestions`);

/** label: Type outliers */
export const typeOutliers: Text = /* @__PURE__ */ made(`Type outliers`);

/** label: Values */
export const values: Text = /* @__PURE__ */ made(`Values`);

/** action: Zoom in */
export const zoomIn: Text = /* @__PURE__ */ made(`Zoom in`);
