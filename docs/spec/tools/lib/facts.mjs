// What the code says: the only source of the names that a map and a flow may use.
import { index, moduleOf } from './functions.mjs';
import { lexRust, lexTs, pairs } from './lex.mjs';
import { parseRust, unquote } from './rust.mjs';

const TEXTS = 'crates/bigjson-text/texts/';
const CLI = 'crates/bigjson/src/cli.rs';
const REQUESTS = 'crates/bigjson/src/protocol/requests.rs';

/** The messages of one file of the catalogue: `[id]`, then `key = "…"` or `key = '…'`. */
function textsOf(area, text, into) {
  let entry = null;
  for (const line of text.split('\n')) {
    const table = /^\[([\w-]+)\]\s*$/.exec(line);
    if (table) {
      entry = { area, id: table[1], forms: [], code: null, kind: null };
      into.set(`${area}.${table[1]}`, entry);
      continue;
    }
    const pair = /^(\w+)\s*=\s*(?:"((?:[^"\\]|\\.)*)"|'([^']*)')\s*(?:#.*)?$/.exec(line.trimEnd());
    if (!entry || !pair) continue;
    const value = pair[2] === undefined ? pair[3] : unquote(`"${pair[2]}"`);
    if (['text', 'one', 'other'].includes(pair[1])) entry.forms.push(value);
    else if (pair[1] === 'code' || pair[1] === 'kind') entry[pair[1]] = value;
  }
}

/** The options of the command line, from the fields that have `#[arg(long…)]`. */
function optionsOf(text) {
  const options = new Set(['--help', '--version', '-h', '-V']);
  const tokens = lexRust(text);
  const match = pairs(tokens);
  for (let i = 0; i < tokens.length; i++) {
    if (!(tokens[i].v === '#' && tokens[i + 1]?.v === '[' && tokens[i + 2]?.v === 'arg')) continue;
    const inside = tokens.slice(i + 4, match[i + 3]);
    let at = match[i + 1] + 1;
    while (tokens[at]?.v === '#') at = match[at + 1] + 1;
    if (tokens[at]?.v === 'pub') at = tokens[at + 1].v === '(' ? match[at + 1] + 1 : at + 1;
    const field = tokens[at]?.v;
    const long = inside.findIndex((t) => t.v === 'long');
    if (long >= 0) {
      const given = inside[long + 1]?.v === '=' ? unquote(inside[long + 2].v) : field.replaceAll('_', '-');
      options.add(`--${given}`);
    }
    if (inside.some((t, k) => t.v === 'short' && inside[k + 1]?.v !== '=')) options.add(`-${field[0]}`);
  }
  return options;
}

/** The table of requests: `Body "name" => Answer;`. */
function requestsOf(text) {
  const tokens = lexRust(text);
  const requests = new Map();
  for (let i = 1; i < tokens.length - 2; i++) {
    if (tokens[i].t === 'str' && tokens[i + 1].v === '=>' && tokens[i - 1].t === 'id' && tokens[i + 2].t === 'id') {
      requests.set(unquote(tokens[i].v), tokens[i + 2].v);
    }
  }
  return requests;
}

/** `const UPPER_CASE = …;` at the top of a file of the page: its name and its value. */
function topConstants(tokens) {
  const found = [];
  const match = pairs(tokens);
  for (let i = 0; i < tokens.length; i++) {
    if (match[i] > i) i = match[i];
    else if (tokens[i].v === 'const' && /^[A-Z][A-Z0-9_]+$/.test(tokens[i + 1]?.v)) {
      let end = i + 2;
      while (end < tokens.length && tokens[end].v !== ';') end = match[end] > end ? match[end] + 1 : end + 1;
      found.push([tokens[i + 1].v, tokens.slice(i + 2, end).map((t) => t.v).join(' ')]);
      i = end;
    }
  }
  return found;
}

/** The constants of the page, and which of them each file of the page uses. */
function constantsOf(code) {
  const files = code
    .filter(([path]) => path.startsWith('web/src/') && !/^web\/src\/(demo|texts)\//.test(path))
    .map(([path, text]) => [path.slice('web/src/'.length, -'.ts'.length), lexTs(text)]);
  const values = new Map();
  for (const [, tokens] of files) for (const [name, value] of topConstants(tokens)) values.set(name, `${values.get(name) ?? ''}${value}\n`);
  const used = new Map(files.map(([file, tokens]) => [file, new Set(tokens.filter((t) => t.t === 'id' && values.has(t.v)).map((t) => t.v))]));
  return { pageConstants: values, used };
}

const add = (map, key, values) => map.set(key, [...(map.get(key) ?? []), ...values]);

export function factsOf(source) {
  const paths = source.list();
  const code = [];
  const texts = new Map();
  /** Fields of a struct or an enum by its name; two of one name count together. */
  const types = new Map();
  const variants = new Map();
  const constants = new Set();
  const words = new Set();
  for (const path of paths) {
    if (path.startsWith(TEXTS) && path.endsWith('.toml')) {
      textsOf(path.slice(TEXTS.length, -5), source.read(path), texts);
      continue;
    }
    const isPage = path.startsWith('web/src/') && path.endsWith('.ts');
    if (!isPage && !moduleOf(path)) continue;
    const text = source.read(path);
    code.push([path, text]);
    if (isPage) continue;
    const parsed = parseRust(text);
    for (const s of parsed.structs) add(types, s.name, s.fields);
    for (const e of parsed.enums) {
      add(types, e.name, e.variants.flatMap((v) => v.fields));
      add(variants, e.name, e.variants);
    }
    for (const c of parsed.constants) constants.add(c.value);
    for (const name of parsed.joins) constants.add(name);
  }
  const fields = new Set([...types.values()].flat().map((f) => f.wire));
  for (const list of variants.values()) for (const v of list) words.add(v.wire);
  for (const f of fields) words.add(f);

  const requests = requestsOf(source.read(REQUESTS) ?? '');
  const events = new Set((variants.get('ServerEvent') ?? []).map((v) => v.wire));
  const codes = new Set((variants.get('ErrorCode') ?? []).map((v) => v.wire));
  const messages = new Set([...texts.values()].flatMap((t) => t.forms));

  /** Every field that a value of the type can hold, at any depth. */
  const reach = (name, seen = new Set(), found = new Set()) => {
    if (seen.has(name)) return found;
    seen.add(name);
    for (const field of types.get(name) ?? []) {
      found.add(field.wire);
      for (const inner of field.types) reach(inner, seen, found);
    }
    return found;
  };

  return {
    ...constantsOf(code),
    functions: index(code),
    texts,
    messages,
    types,
    variants,
    constants,
    words,
    fields,
    requests,
    events,
    codes,
    options: optionsOf(source.read(CLI) ?? ''),
    reach,
  };
}

/** The features whose statuses stand in an enum of another name. */
const OTHER_ENUMS = {
  opening: { name: 'InputState', singular: 'input' },
  'file-changes': { name: 'FileChange', singular: 'change' },
};

/** `sessions` has its statuses in `SessionState`, `indexes` in `IndexState`. */
export function statusEnum(facts, feature) {
  const other = OTHER_ENUMS[feature];
  if (other && facts.variants.has(other.name)) return { ...other, codes: facts.variants.get(other.name).map((v) => v.wire) };
  const singulars = [feature.replace(/(?<=x|ch|ss)es$/, ''), feature.replace(/s$/, ''), feature];
  for (const singular of singulars) {
    for (const end of ['State', 'Status']) {
      const name = singular[0].toUpperCase() + singular.slice(1) + end;
      if (facts.variants.has(name)) return { name, singular, codes: facts.variants.get(name).map((v) => v.wire) };
    }
  }
  return null;
}
