// Field profile of a container, estimated from a sample, and the conditions
// suggested from it. Plain data in and out: it runs in the worker.
import { FORMATS } from './formats.js';
import { formatPath } from './query-parse.js';
import { utf8Length } from './record.js';

const SAMPLE_HALF = 20_000; // the first records, plus as many spread over the rest
const MAX_DISTINCT = 50;
const TOP_VALUES = 12;
const PROFILE_FORMATS = ['email', 'uuid', 'date-time', 'url', 'int'];
const FORMAT_TRIAL = 500; // strings to see before dropping unlikely formats

/** Name of the array-element step in the profile tree. */
export const ELEMENT = '[]';

// ------------------------------------------------------------- collecting

class Node {
  constructor(name, parent) {
    this.name = name;
    this.parent = parent;
    this.children = new Map();
    this.seen = 0;
    this.types = {};
    this.distinct = new Map(); // null once there are too many
    this.numbers = [];
    this.strings = 0;
    this.formats = Object.fromEntries(PROFILE_FORMATS.map((format) => [format, 0]));
    this.empty = 0;
  }

  child(name) {
    let node = this.children.get(name);
    if (!node) this.children.set(name, (node = new Node(name, this)));
    return node;
  }

  add(value) {
    this.seen++;
    const type = shortType(value);
    this.types[type] = (this.types[type] ?? 0) + 1;
    if (type === 'obj') {
      const keys = Object.keys(value);
      if (!keys.length) this.empty++;
      for (const key of keys) this.child(key).add(value[key]);
    } else if (type === 'arr') {
      if (!value.length) this.empty++;
      for (const item of value) this.child(ELEMENT).add(item);
    } else {
      this.addScalar(value, type);
    }
  }

  addScalar(value, type) {
    if (type === 'num' || type === 'int') this.numbers.push(value);
    if (type === 'str') this.addString(value);
    if (!this.distinct) return;
    this.distinct.set(value, (this.distinct.get(value) ?? 0) + 1);
    if (this.distinct.size > MAX_DISTINCT) this.distinct = null;
  }

  addString(value) {
    this.strings++;
    if (!value) this.empty++;
    for (const format in this.formats) if (FORMATS[format](value)) this.formats[format]++;
    if (this.strings !== FORMAT_TRIAL) return;
    for (const format in this.formats) if (this.formats[format] < FORMAT_TRIAL / 2) delete this.formats[format];
  }
}

function shortType(value) {
  if (value === null) return 'null';
  if (Array.isArray(value)) return 'arr';
  if (typeof value === 'number') return Number.isInteger(value) ? 'int' : 'num';
  return { string: 'str', boolean: 'bool', object: 'obj' }[typeof value];
}

/** Sample ids: the head of the container plus an even spread over all of it. */
export function sampleIds(total) {
  if (total <= 2 * SAMPLE_HALF) return Array.from({ length: total }, (_, i) => i);
  const step = (total - SAMPLE_HALF) / SAMPLE_HALF;
  return Array.from({ length: 2 * SAMPLE_HALF }, (_, i) => (i < SAMPLE_HALF ? i : Math.floor(SAMPLE_HALF + (i - SAMPLE_HALF) * step)));
}

/** Profile of an object: its members with their types. There is nothing to estimate. */
export function memberProfile(container) {
  const members = Array.from({ length: container.count }, (_, id) => ({ id, rec: container.get(id) }));
  return {
    total: container.count,
    fields: members.map(({ id, rec }) => ({ id, name: rec.key, path: formatPath([rec.key]), presence: 1, types: { [shortType(rec.value)]: 1 }, lazy: rec.lazy })),
  };
}

/**
 * @param container  { count, get(i) }
 * @returns {{ total, sampled, broken, bytesP99, tree, fields }} all shares are estimates
 */
export function profileContainer(container) {
  const root = new Node('', null);
  const sizes = [];
  const ids = sampleIds(container.count);
  let broken = 0;
  ids.forEach((id, i) => {
    const rec = container.get(id);
    if (i % 4 === 0) sizes.push(utf8Length(rec.text));
    if (rec.valid) root.add(rec.value);
    else broken++;
  });
  const tree = summarise(root, [], Math.max(1, root.seen));
  return {
    total: container.count,
    sampled: ids.length,
    broken: broken / Math.max(1, ids.length),
    bytesP99: quantile(sizes.sort((a, b) => a - b), 0.99),
    tree,
    fields: flatten(tree),
  };
}

// ------------------------------------------------------------ summarising

const quantile = (sorted, q) => sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];

function summarise(node, names, records) {
  const inArray = names.includes(ELEMENT);
  const siblings = node.parent ? node.parent.types.obj || node.seen : records;
  // Inside arrays a share per record means little, so it is a share per element.
  const base = inArray ? siblings : records;
  const isElement = node.name === ELEMENT;
  return {
    name: node.name,
    path: names.length ? pathOf(names) : '.',
    inArray,
    presence: isElement ? 1 : node.seen / base,
    within: isElement ? 1 : node.seen / siblings, // share of the parent objects that have it
    types: typeShares(node),
    top: topValues(node, base),
    distinct: node.distinct?.size ?? null,
    numbers: numberStats(node.numbers, base),
    format: bestFormat(node),
    strings: node.seen ? node.strings / node.seen : 0,
    empty: node.empty / base,
    children: [...node.children.values()].map((child) => summarise(child, [...names, child.name], records)),
  };
}

function numberStats(numbers, base) {
  if (!numbers.length) return null;
  numbers.sort((a, b) => a - b);
  const p95 = quantile(numbers, 0.95);
  const share = (test) => numbers.filter(test).length / base;
  return {
    min: numbers[0],
    median: quantile(numbers, 0.5),
    p95,
    max: numbers.at(-1),
    zeros: share((n) => n === 0),
    negatives: share((n) => n < 0),
    above: share((n) => n > p95),
  };
}

function pathOf(names) {
  return names.reduce((out, name) => {
    if (name === ELEMENT) return out + ELEMENT;
    const text = formatPath([name]);
    return out && !text.startsWith('.') ? `${out}.${text}` : out + text;
  }, '');
}

function typeShares(node) {
  const { int, num, ...counts } = node.types;
  if (num) counts.num = num + (int ?? 0); // 12 and 12.5 are one type
  else if (int) counts.int = int;
  const sorted = Object.entries(counts).sort((a, b) => b[1] - a[1]);
  return Object.fromEntries(sorted.map(([type, count]) => [type, count / node.seen]));
}

function topValues(node, base) {
  if (!node.distinct) return [];
  return [...node.distinct].sort((a, b) => b[1] - a[1]).slice(0, TOP_VALUES).map(([value, count]) => ({ value, share: count / base }));
}

function bestFormat(node) {
  const [best] = Object.entries(node.formats).sort((a, b) => b[1] - a[1]);
  const share = best && node.strings ? best[1] / node.strings : 0;
  return share >= 0.9 ? { name: best[0], share } : null;
}

/** Depth-first list of the fields; `items[]` itself is left out when it only holds others. */
function flatten(node, out = []) {
  for (const child of node.children) {
    if (child.name !== ELEMENT || !child.children.length) out.push(child);
    flatten(child, out);
  }
  return out;
}

// ------------------------------------------------------------- suggestions

export const GROUPS = ['Values', 'Missing fields', 'Type outliers', 'Format outliers', 'Numbers', 'Nulls and empties', 'Broken lines', 'Large records'];

const TYPE_KINDS = { str: 'string', num: 'number', int: 'number', bool: 'boolean', arr: 'array', obj: 'object' };
const VALUES_PER_FIELD = 4;

/** Conditions worth trying on this field: [{ group, text, share }]. */
export function suggestForField(field) {
  const { path, types, numbers, format } = field;
  const out = [];
  const add = (group, text, share) => share > 0 && out.push({ group, text, share });
  if (field.inArray) return out;
  if (field.distinct > 1 && field.distinct <= TOP_VALUES) {
    const rarestFirst = field.top.filter(({ value }) => value !== null && value !== '').reverse();
    for (const { value, share } of rarestFirst.slice(0, VALUES_PER_FIELD)) add('Values', `${path} == ${JSON.stringify(value)}`, share);
  }
  if (field.presence > 0.005 && field.presence < 0.995) add('Missing fields', `missing(${path})`, 1 - field.presence);
  const real = Object.entries(types).filter(([type]) => type !== 'null');
  for (const [type, share] of real.slice(1)) add('Type outliers', `${path} is ${TYPE_KINDS[type]}`, share * field.presence);
  if (format && format.share < 1 && real.length === 1) {
    add('Format outliers', `not (${path} is ${format.name})`, 1 - field.presence * format.share * field.strings);
  }
  if (numbers && field.distinct === null && !/(^|_)id$/.test(field.name)) {
    add('Numbers', `${path} > ${numbers.p95}`, numbers.above);
    add('Numbers', `${path} == 0`, numbers.zeros);
    add('Numbers', `${path} < 0`, numbers.negatives);
  }
  add('Nulls and empties', `${path} == null`, (types.null ?? 0) * field.presence);
  if (types.arr) add('Nulls and empties', `len(${path}) == 0`, field.empty);
  else if (types.str) add('Nulls and empties', `${path} == ""`, field.empty);
  return out;
}

/** All suggestions, in the order of GROUPS. */
export function suggest(profile) {
  const all = profile.fields.flatMap(suggestForField);
  if (profile.broken > 0) all.push({ group: 'Broken lines', text: '$valid == false', share: profile.broken });
  if (profile.sampled > 100) all.push({ group: 'Large records', text: `$bytes > ${profile.bytesP99}`, share: 0.01 });
  return GROUPS.flatMap((group) => all.filter((item) => item.group === group));
}

/** A varied pick for the strip: one of each group in turn. */
export function pickForStrip(suggestions, limit = 14) {
  const queues = GROUPS.map((group) => suggestions.filter((item) => item.group === group));
  const out = [];
  while (out.length < limit && queues.some((queue) => queue.length)) {
    for (const queue of queues) if (queue.length && out.length < limit) out.push(queue.shift());
  }
  return out;
}
