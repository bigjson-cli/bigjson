// The functions of a TypeScript file that have a name: declarations, constants that hold a
// function, and the methods of classes. Methods of object literals and callbacks have none.
import { lexTs, pairs } from './lex.mjs';

const MEMBER_MODIFIERS = new Set([
  'public', 'private', 'protected', 'static', 'readonly', 'abstract', 'override', 'async', 'get',
  'set', 'declare', 'accessor', '*',
]);

export function parseTs(text) {
  const tokens = lexTs(text);
  const match = pairs(tokens);
  const out = [];
  const v = (i) => tokens[i]?.v;
  const jump = (i) => (match[i] > i ? match[i] : i);

  const angles = (i) => {
    let depth = 0;
    for (; i < tokens.length; i++) {
      if (match[i] > i) i = match[i];
      else if (v(i) === '<') depth++;
      else if (/^>+$/.test(v(i)) && (depth -= v(i).length) <= 0) return i + 1;
    }
    return i;
  };
  /** The place behind the type that begins at `i`. */
  function type(i) {
    for (;;) {
      while (['|', '&', 'keyof', 'typeof', 'readonly', 'unique', 'infer', 'new', 'asserts'].includes(v(i))) i++;
      if (v(i) === '<') i = angles(i);
      if (v(i) === '(') {
        i = match[i] + 1;
        if (v(i) === '=>') return type(i + 1);
      } else if (v(i) === '{' || v(i) === '[') i = match[i] + 1;
      else i++;
      for (;;) {
        if (v(i) === '.') i += 2;
        else if (v(i) === '<') i = angles(i);
        else if (v(i) === '[') i = match[i] + 1;
        else break;
      }
      if (['|', '&', 'is', 'extends', '?', ':'].includes(v(i))) {
        // `?` and `:` belong to a conditional type only after `extends`.
        if ((v(i) === '?' || v(i) === ':') && !tokens.slice(Math.max(0, i - 8), i).some((t) => t.v === 'extends')) return i;
        i++;
        continue;
      }
      return i;
    }
  }
  /** The last token of an expression that begins at `i`. */
  const expressionEnd = (i, to) => {
    for (; i < to; i++) {
      if (v(i) === ';' || v(i) === ',') return i - 1;
      i = jump(i);
    }
    return to - 1;
  };
  /** Whether a function begins at `i`, behind a `=`: the first and last token of its body. */
  function arrow(i, to) {
    if (v(i) === 'async' && v(i + 1) !== '=>') i++;
    if (v(i) === 'function') {
      while (i < to && v(i) !== '(') i++;
      i = match[i] + 1;
      if (v(i) === ':') i = type(i + 1);
      return v(i) === '{' ? { open: i, end: match[i] } : null;
    }
    if (v(i) === '<') i = angles(i);
    if (v(i) === '(') {
      i = match[i] + 1;
      if (v(i) === ':') i = type(i + 1);
    } else if (tokens[i]?.t === 'id') i++;
    else return null;
    if (v(i) !== '=>') return null;
    return v(i + 1) === '{' ? { open: i + 1, end: match[i + 1] } : { open: -1, end: expressionEnd(i + 1, to) };
  }
  function add(name, start, end, nested) {
    out.push({
      name,
      start: tokens[start].start,
      end: tokens[end].end,
      tokens: tokens.slice(start, end + 1),
      nested,
    });
  }
  const withModifiers = (i) => {
    while (['export', 'default', 'async', 'declare'].includes(v(i - 1))) i--;
    return i;
  };

  function statements(from, to, nested) {
    for (let i = from; i < to; i++) {
      const word = v(i);
      const next = tokens[i + 1];
      const after = v(i - 1) !== '.';
      if (word === 'interface' && next?.t === 'id' && after) {
        while (i < to && v(i) !== '{') i++;
        i = jump(i);
      } else if (word === 'type' && next?.t === 'id' && (v(i + 2) === '=' || v(i + 2) === '<') && after) {
        let at = v(i + 2) === '<' ? angles(i + 2) : i + 2;
        i = type(at + 1) - 1;
      } else if (word === 'class' && after && (next?.t === 'id' || next?.v === '{')) {
        const name = next.v === '{' || next.v === 'extends' ? null : next.v;
        let at = i + 1;
        while (at < to && v(at) !== '{') at = v(at) === '<' ? angles(at) : v(at) === '(' ? match[at] + 1 : at + 1;
        members(at + 1, match[at], name, nested);
        i = match[at];
      } else if (word === 'function' && after && (next?.t === 'id' || next?.v === '(' || next?.v === '*')) {
        let at = v(i + 1) === '*' ? i + 2 : i + 1;
        const name = tokens[at]?.t === 'id' ? v(at) : null;
        while (at < to && v(at) !== '(') at = v(at) === '<' ? angles(at) : at + 1;
        statements(at + 1, match[at], true);
        at = match[at] + 1;
        if (v(at) === ':') at = type(at + 1);
        if (v(at) !== '{') { i = at - 1; continue; }
        if (name) add(name, withModifiers(i), match[at], nested);
        statements(at + 1, match[at], true);
        i = match[at];
      } else if ((word === 'const' || word === 'let' || word === 'var') && next?.t === 'id' && after) {
        let at = i + 2;
        if (v(at) === ':') at = type(at + 1);
        if (v(at) !== '=') continue;
        const body = arrow(at + 1, to);
        if (body) add(next.v, withModifiers(i), body.end, nested);
        i = at;
      } else if (word === '{') {
        statements(i + 1, match[i], true);
        i = jump(i);
      }
    }
  }

  function members(from, to, className, nested) {
    for (let i = from; i < to; i++) {
      if (v(i) === ';') continue;
      const start = i;
      while (v(i) === '@') i = v(i + 2) === '(' ? match[i + 2] + 1 : i + 2;
      while (MEMBER_MODIFIERS.has(v(i)) && !['(', '=', ':', ';', '<', '?', '!'].includes(v(i + 1))) i++;
      if (v(i) === '{') { statements(i + 1, match[i], true); i = match[i]; continue; }
      if (v(i) === '[') i = match[i];
      const name = tokens[i]?.t === 'id' ? v(i) : null;
      const full = name && className ? `${className}.${name}` : null;
      let at = i + 1;
      while (v(at) === '?' || v(at) === '!') at++;
      if (v(at) === '<') at = angles(at);
      if (v(at) === '(') {
        statements(at + 1, match[at], true);
        at = match[at] + 1;
        if (v(at) === ':') at = type(at + 1);
        if (v(at) !== '{') { i = at; continue; }
        if (full) add(full, start, match[at], nested);
        statements(at + 1, match[at], true);
        i = match[at];
        continue;
      }
      if (v(at) === ':') at = type(at + 1);
      if (v(at) === '=') {
        const body = arrow(at + 1, to);
        const end = expressionEnd(at + 1, to);
        if (body && full) add(full, start, body.end, nested);
        statements(at + 1, end + 1, true);
        i = end + 1;
        continue;
      }
      i = at - 1 > i ? at - 1 : i;
    }
  }
  statements(0, tokens.length, false);
  return out;
}
