// "Filter by this": the conditions that fit a value the user points at. No DOM.
import { isObject } from './formats.js';
import { formatPath } from './query-parse.js';

const SHORT_TEXT = 60; // longer strings are matched by their beginning
const SUMMARY_FIELDS = 8;

export const valueAt = (value, path) => path.reduce((owner, step) => owner?.[step], value);

/** Conditions for one value of a record: [{ text }] in the order to offer them. */
export function conditionsFor(rec, path) {
  if (!rec.valid) return ['$valid == false'];
  if (!path.length && isObject(rec.value)) return summaryConditions(rec.value);
  const value = valueAt(rec.value, path);
  const name = formatPath(path, { positions: false });
  if (Array.isArray(value)) return [`len(${name}) == ${value.length}`, `len(${name}) > ${value.length}`, ...presence(name, path)];
  if (isObject(value)) return presence(name, path);
  // `tags[]` == "a" would work too; "contains" reads better for a list of texts.
  const list = path.length > 1 && typeof path.at(-1) === 'number' ? formatPath(path.slice(0, -1), { positions: false }) : null;
  if (list) return [`${list} contains ${JSON.stringify(value)}`, `not (${list} contains ${JSON.stringify(value)})`, ...presence(list, path)];
  return [...scalarConditions(name, value), ...presence(name, path)];
}

function scalarConditions(name, value) {
  if (typeof value === 'string' && value.length > SHORT_TEXT) return [`${name} startswith ${JSON.stringify(value.slice(0, SHORT_TEXT))}`];
  const text = JSON.stringify(value);
  const out = [`${name} == ${text}`, `${name} != ${text}`];
  if (typeof value === 'number') out.push(`${name} > ${text}`, `${name} < ${text}`);
  if (typeof value === 'string' && value) out.push(`${name} contains ${text}`);
  return out;
}

const presence = (name, path) => (path.length ? [`exists(${name})`, `missing(${name})`] : []);

/** For a whole record: equality on its first few short fields. */
function summaryConditions(value) {
  return Object.entries(value)
    .filter(([, member]) => member === null || (typeof member !== 'object' && String(member).length <= SHORT_TEXT))
    .slice(0, SUMMARY_FIELDS)
    .map(([key, member]) => `${formatPath([key])} == ${JSON.stringify(member)}`);
}
