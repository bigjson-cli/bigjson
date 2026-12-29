// What a Rust file declares: functions, structs, enums, constants of text. Items of tests are left out.
import { lexRust, pairs } from './lex.mjs';

const MODIFIERS = new Set(['pub', 'async', 'const', 'unsafe', 'extern', 'default']);

/** A string literal as the text it stands for. */
export function unquote(literal) {
  const raw = /^[bc]?r(#*)"([\s\S]*)"\1$/.exec(literal);
  if (raw) return raw[2];
  const body = literal.replace(/^[bc]?"/, '').replace(/"$/, '');
  return body
    .replace(/\\\r?\n\s*/g, '')
    .replace(/\\u\{([0-9a-fA-F_]+)\}|\\x([0-9a-fA-F]{2})|\\(.)/g, (_, u, x, one) => {
      if (u ?? x) return String.fromCodePoint(parseInt((u ?? x).replaceAll('_', ''), 16));
      return { n: '\n', t: '\t', r: '\r', 0: '\0' }[one] ?? one;
    });
}

/** `key` or `key = "value"` of every `#[serde(…)]` among the attributes. */
function serde(attributes) {
  const found = {};
  for (const attribute of attributes) {
    if (attribute[0]?.v !== 'serde') continue;
    for (let i = 2; i < attribute.length; i++) {
      if (attribute[i].t !== 'id') continue;
      const value = attribute[i + 1]?.v === '=' ? unquote(attribute[i + 2].v) : true;
      found[attribute[i].v] = value;
      if (value !== true) i += 2;
    }
  }
  return found;
}

const words = (name) => name.replace(/([a-z0-9])(?=[A-Z])/g, '$1_').toLowerCase().split('_').filter(Boolean);
const capital = (part) => part[0].toUpperCase() + part.slice(1);

/** A name as `rename_all` writes it. */
export function renamed(name, rule) {
  const parts = words(name);
  switch (rule) {
    case 'lowercase': return name.toLowerCase();
    case 'UPPERCASE': return name.toUpperCase();
    case 'camelCase': return parts[0] + parts.slice(1).map(capital).join('');
    case 'PascalCase': return parts.map(capital).join('');
    case 'snake_case': return parts.join('_');
    case 'kebab-case': return parts.join('-');
    case 'SCREAMING_SNAKE_CASE': return parts.join('_').toUpperCase();
    default: return name;
  }
}

export function parseRust(text, modules = []) {
  const tokens = lexRust(text);
  const match = pairs(tokens);
  const out = { functions: [], structs: [], enums: [], constants: [], joins: [] };
  /** The places of the tests, as [first token, last token]. */
  const tests = [];
  const v = (i) => tokens[i]?.v;

  /** After `<`, the place behind the `>` that closes it. */
  const angles = (i) => {
    let depth = 0;
    for (; i < tokens.length; i++) {
      if (match[i] > i) i = match[i];
      else if (v(i) === '<') depth++;
      else if (v(i) === '>' && --depth === 0) return i + 1;
    }
    return i;
  };
  /** The first `{` or `;` at depth 0 from `i`. */
  const bodyAt = (i) => {
    for (; i < tokens.length; i++) {
      if (v(i) === '{' || v(i) === ';') return i;
      if (match[i] > i) i = match[i];
    }
    return i;
  };
  /** The parts of a bracket, separated by commas of its own level. */
  const parts = (open) => {
    const found = [];
    let part = [];
    let angle = 0;
    for (let i = open + 1; i < match[open]; i++) {
      if (match[i] > i) {
        part.push(...Array.from({ length: match[i] - i + 1 }, (_, k) => i + k));
        i = match[i];
        continue;
      }
      if (v(i) === '<') angle++;
      if (v(i) === '>') angle--;
      if (v(i) === ',' && angle === 0) {
        found.push(part);
        part = [];
      } else part.push(i);
    }
    found.push(part);
    return found.filter((p) => p.length > 0);
  };
  /** Takes the attributes and visibility off the front of a part. */
  const head = (part) => {
    const attributes = [];
    let k = 0;
    while (v(part[k]) === '#') {
      const open = part[k + 1];
      attributes.push(tokens.slice(open + 1, match[open]));
      k = part.indexOf(match[open]) + 1;
    }
    if (v(part[k]) === 'pub') k++;
    if (v(part[k]) === '(') k = part.indexOf(match[part[k]]) + 1;
    return { attributes, rest: part.slice(k) };
  };
  const fieldsOf = (open, rule) =>
    parts(open).flatMap((part) => {
      const { attributes, rest } = head(part);
      if (v(rest[1]) !== ':') return [];
      const name = v(rest[0]).replace(/^r#/, '');
      const s = serde(attributes);
      if (s.skip) return [];
      return [{
        name,
        wire: typeof s.rename === 'string' ? s.rename : renamed(name, rule),
        flatten: s.flatten === true,
        types: rest.slice(2).filter((i) => tokens[i].t === 'id').map(v),
        start: tokens[rest[0]].start,
      }];
    });

  function implName(from, to) {
    let i = v(from) === '<' ? angles(from) : from;
    let name = null;
    for (; i < to; i++) {
      if (v(i) === 'where') break;
      if (v(i) === 'for') { name = null; continue; }
      if (v(i) === '<') { i = angles(i) - 1; continue; }
      if (match[i] > i) { i = match[i]; continue; }
      if (tokens[i].t === 'id' && !['dyn', 'mut'].includes(v(i))) name = v(i);
    }
    return name;
  }

  function items(from, to, path, type) {
    let attributes = [];
    let modifiers = -1;
    for (let i = from; i < to; i++) {
      const word = v(i);
      if (word === '#') {
        const open = v(i + 1) === '!' ? i + 2 : i + 1;
        if (v(open) === '[' && match[open] > 0) {
          attributes.push(tokens.slice(open + 1, match[open]));
          i = match[open];
          continue;
        }
      }
      if (MODIFIERS.has(word) && !(word === 'const' && v(i + 2) === ':')) {
        if (modifiers < 0) modifiers = i;
        if (word === 'pub' && v(i + 1) === '(') i = match[i + 1];
        if (word === 'extern' && tokens[i + 1]?.t === 'str') i++;
        continue;
      }
      const start = modifiers < 0 ? i : modifiers;
      const isTest = attributes.some((a) => {
        const written = a.map((t) => t.v).join('');
        return written === 'test' || written === 'cfg(test)' || written.endsWith('::test') || written.startsWith('tokio::test');
      });
      const taken = attributes;
      attributes = [];
      modifiers = -1;
      const next = tokens[i + 1];
      if (isTest || (word === 'mod' && next?.v === 'tests')) {
        const at = bodyAt(i);
        const end = v(at) === '{' ? match[at] : at;
        tests.push([i, end]);
        i = end;
        continue;
      }
      if (word === 'mod' && next?.t === 'id' && v(i + 2) === '{') {
        items(i + 3, match[i + 2], [...path, next.v], null);
        i = match[i + 2];
      } else if (word === 'impl' || (word === 'trait' && next?.t === 'id')) {
        const at = bodyAt(i + 1);
        if (v(at) !== '{') continue;
        const name = word === 'impl' ? implName(i + 1, at) : next.v;
        items(at + 1, match[at], path, name);
        i = match[at];
      } else if (word === 'fn' && next?.t === 'id') {
        const at = bodyAt(i + 2);
        if (v(at) !== '{') { i = at; continue; }
        const name = next.v.replace(/^r#/, '');
        out.functions.push({
          name: [...path, ...(type ? [type] : []), name].join('::'),
          start: tokens[start].start,
          end: tokens[match[at]].end,
          tokens: tokens.slice(start, match[at] + 1),
          nested: false,
        });
        const before = out.functions.length;
        items(at + 1, match[at], path, null);
        for (const inner of out.functions.slice(before)) inner.nested = true;
        i = match[at];
      } else if ((word === 'struct' || word === 'union') && next?.t === 'id') {
        let at = i + 2;
        if (v(at) === '<') at = angles(at);
        while (at < to && !['{', ';', '('].includes(v(at))) at++;
        const s = serde(taken);
        const fields = v(at) === '{' ? fieldsOf(at, s.rename_all) : [];
        out.structs.push({ name: next.v, fields, start: tokens[i].start });
        i = v(at) === ';' ? at : match[at];
      } else if (word === 'enum' && next?.t === 'id') {
        const at = bodyAt(i + 2);
        const s = serde(taken);
        const variants = parts(at).map((part) => {
          const { attributes: own, rest } = head(part);
          const name = v(rest[0]);
          const mine = serde(own);
          const body = v(rest[1]) === '{' ? fieldsOf(rest[1], mine.rename_all ?? s.rename_all_fields) : [];
          return {
            name,
            wire: typeof mine.rename === 'string' ? mine.rename : renamed(name, s.rename_all),
            fields: body,
            start: tokens[rest[0]].start,
          };
        });
        out.enums.push({ name: next.v, variants, start: tokens[i].start });
        i = match[at];
      } else if ((word === 'const' || word === 'static') && next?.t === 'id' && v(i + 2) === ':') {
        let at = i + 3;
        while (at < to && v(at) !== '=' && v(at) !== ';') at = match[at] > at ? match[at] + 1 : at + 1;
        const type_ = tokens.slice(i + 3, at).map((t) => t.v).join('');
        if (v(at) === '=' && /^&('static)?str$/.test(type_) && tokens[at + 1]?.t === 'str') {
          out.constants.push({ name: next.v, value: unquote(v(at + 1)), start: tokens[i].start });
        }
        for (; at < to && v(at) !== ';'; at++) {
          if (match[at] <= at) continue;
          // Not inside of a function, so it keeps its name.
          items(at + 1, match[at], path, type);
          at = match[at];
        }
        i = at;
      }
    }
  }
  items(0, tokens.length, modules, null);
  // The texts that are given to `.join("…")`, the names that are put onto a path.
  for (let i = 1; i + 3 < tokens.length; i++) {
    if (v(i) !== 'join' || v(i - 1) !== '.' || v(i + 1) !== '(' || tokens[i + 2].t !== 'str' || v(i + 3) !== ')') continue;
    if (!tests.some(([from, to]) => i >= from && i <= to)) out.joins.push(unquote(v(i + 2)));
  }
  return out;
}
