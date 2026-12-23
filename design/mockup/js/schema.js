// Schema check: infers a JSON Schema (draft 2020-12 vocabulary) from a field
// profile and validates values against the subset the preview supports.
import { deepEqual, FORMATS, isObject, typeName } from './formats.js';
import { ELEMENT } from './profile.js';
import { formatPath } from './query-parse.js';

export const SUPPORTED = 'type, required, properties, items, enum, const, format, minimum, maximum, minLength, maxLength, pattern';

const COMMON = 0.99; // a rule must hold for this share of the sample
const ENUM_LIMIT = 8;
const JSON_TYPES = { str: 'string', num: 'number', int: 'integer', bool: 'boolean', arr: 'array', obj: 'object', null: 'null' };
const SCHEMA_FORMATS = new Set(['email', 'uuid', 'date-time']);

// ---------------------------------------------------------------- inference

export function infer(profile) {
  return { $schema: 'https://json-schema.org/draft/2020-12/schema', ...inferNode(profile.tree) };
}

function inferNode(node) {
  const shares = Object.entries(node.types);
  const main = shares.find(([, share]) => share >= COMMON);
  const types = (main ? [main] : shares).map(([type]) => JSON_TYPES[type]);
  const schema = { type: types.length === 1 ? types[0] : types };
  const values = enumOf(node, types);
  if (values) schema.enum = values;
  else if (node.format?.share >= COMMON && SCHEMA_FORMATS.has(node.format.name)) schema.format = node.format.name;
  const members = node.children.filter((child) => child.name !== ELEMENT);
  if (members.length) {
    schema.properties = Object.fromEntries(members.map((child) => [child.name, inferNode(child)]));
    const required = members.filter((child) => child.within >= COMMON).map((child) => child.name);
    if (required.length) schema.required = required;
  }
  const element = node.children.find((child) => child.name === ELEMENT);
  if (element) schema.items = inferNode(element);
  return schema;
}

/** The allowed values of a field with few distinct ones; booleans need no list. */
function enumOf(node, types) {
  const isBoolean = types.every((type) => type === 'boolean' || type === 'null');
  if (!node.distinct || node.distinct > ENUM_LIMIT || isBoolean) return null;
  const values = node.top.map(({ value }) => value).filter((value) => types.some((type) => hasType(value, type)));
  return values.length ? values : null;
}

// --------------------------------------------------------------- validation

const hasType = (value, type) => (type === 'integer' ? Number.isInteger(value) : typeName(value) === type);

/**
 * Checks a value. Unknown keywords are ignored.
 * @returns {{ at: (string|number)[], path: string, field: string, keyword: string, message: string }[]}
 *          `at` leads to the line to blame, `path` names the exact place,
 *          `field` is the path without array positions
 */
export function validate(schema, value) {
  const errors = [];
  check(schema, value, [], errors);
  return errors;
}

function check(schema, value, at, errors) {
  if (!isObject(schema)) return;
  const fail = (keyword, message, steps = at) => {
    errors.push({ at, path: formatPath(steps), field: formatPath(steps, { positions: false }), keyword, message });
  };
  const types = schema.type === undefined ? null : [].concat(schema.type);
  if (types && !types.some((type) => hasType(value, type))) {
    fail('type', `expected ${types.join(' or ')}, got ${typeName(value)}`);
    return; // every other rule would only repeat the same problem
  }
  if (Array.isArray(schema.enum) && !schema.enum.some((item) => deepEqual(item, value))) {
    const listed = schema.enum.slice(0, 5).map((item) => JSON.stringify(item)).join(', ');
    fail('enum', `not one of ${listed}${schema.enum.length > 5 ? ', …' : ''}`);
  }
  if ('const' in schema && !deepEqual(schema.const, value)) fail('const', `expected ${JSON.stringify(schema.const)}`);
  if (typeof value === 'string') checkString(schema, value, fail);
  if (typeof value === 'number') checkNumber(schema, value, fail);
  if (isObject(value)) checkObject(schema, value, at, errors, fail);
  if (Array.isArray(value) && isObject(schema.items)) value.forEach((item, i) => check(schema.items, item, [...at, i], errors));
}

function checkString(schema, value, fail) {
  if (SCHEMA_FORMATS.has(schema.format) && !FORMATS[schema.format](value)) fail('format', `not a valid ${schema.format}`);
  if (value.length < schema.minLength) fail('minLength', `shorter than ${schema.minLength} characters`);
  if (value.length > schema.maxLength) fail('maxLength', `longer than ${schema.maxLength} characters`);
  if (typeof schema.pattern === 'string' && !patternOf(schema.pattern)?.test(value)) fail('pattern', `does not match ${schema.pattern}`);
}

function checkNumber(schema, value, fail) {
  if (value < schema.minimum) fail('minimum', `less than ${schema.minimum}`);
  if (value > schema.maximum) fail('maximum', `more than ${schema.maximum}`);
}

function checkObject(schema, value, at, errors, fail) {
  for (const name of Array.isArray(schema.required) ? schema.required : []) {
    if (!Object.hasOwn(value, name)) fail('required', `missing ${JSON.stringify(name)}`, [...at, name]);
  }
  if (!isObject(schema.properties)) return;
  for (const name of Object.keys(schema.properties)) {
    if (Object.hasOwn(value, name)) check(schema.properties[name], value[name], [...at, name], errors);
  }
}

const patterns = new Map();

function patternOf(source) {
  if (!patterns.has(source)) {
    let regex = null;
    try {
      regex = new RegExp(source, 'u');
    } catch {
      // An invalid pattern cannot match anything, so every string is reported.
    }
    patterns.set(source, regex);
  }
  return patterns.get(source);
}

// ------------------------------------------------------- records and kinds

const BROKEN = { at: [], path: '', field: '', keyword: 'json', message: 'not valid JSON' };

/** Violations of one record; a broken line is a violation of its own kind. */
export const recordErrors = (schema, rec) => (rec.valid ? validate(schema, rec.value) : [BROKEN]);

/** The group a violation is listed under, such as `user.email · format`. */
export const violationKind = (error) => (error.keyword === 'json' ? error.message : `${error.field} · ${error.keyword}`);
