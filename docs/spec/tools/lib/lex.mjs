// Tokens of Rust and TypeScript: comments and white space fall away, a string stays one token.
// A token is { t: 'id' | 'str' | 'num' | 'punct' | 'life', v, start, end }.

const ID_START = /[\p{ID_Start}_$#]/u;
const ID_REST = /[\p{ID_Continue}$]/u;

function word(text, at) {
  let end = at + 1;
  while (end < text.length && ID_REST.test(text[end])) end++;
  return end;
}

function quoted(text, at, quote) {
  let i = at + 1;
  while (i < text.length && text[i] !== quote) i += text[i] === '\\' ? 2 : 1;
  return i + 1;
}

function number(text, at) {
  const found = /^[0-9](?:[0-9A-Za-z_]|\.[0-9]|(?<=[eE])[+-])*/.exec(text.slice(at, at + 80));
  return at + found[0].length;
}

export function lexRust(text) {
  const tokens = [];
  const push = (t, start, end) => tokens.push({ t, v: text.slice(start, end), start, end });
  let i = 0;
  while (i < text.length) {
    const c = text[i];
    if (/\s/.test(c)) { i++; continue; }
    if (text.startsWith('//', i)) {
      const end = text.indexOf('\n', i);
      i = end < 0 ? text.length : end;
      continue;
    }
    if (text.startsWith('/*', i)) {
      let depth = 0;
      do {
        if (text.startsWith('/*', i)) { depth++; i += 2; }
        else if (text.startsWith('*/', i)) { depth--; i += 2; }
        else i++;
      } while (depth > 0 && i < text.length);
      continue;
    }
    const raw = /^(?:br|cr|r)(#*)"/.exec(text.slice(i, i + 260));
    if (raw) {
      const close = `"${raw[1]}`;
      const found = text.indexOf(close, i + raw[0].length);
      const end = found < 0 ? text.length : found + close.length;
      push('str', i, end);
      i = end;
      continue;
    }
    if (c === '"' || ((c === 'b' || c === 'c') && text[i + 1] === '"')) {
      const end = quoted(text, c === '"' ? i : i + 1, '"');
      push('str', i, end);
      i = end;
      continue;
    }
    if (c === "'" || (c === 'b' && text[i + 1] === "'")) {
      const open = c === "'" ? i : i + 1;
      // A character has a closing quote right after one letter or one escape; else it is a lifetime.
      const one = String.fromCodePoint(text.codePointAt(open + 1) ?? 32);
      if (one === '\\' || text[open + 1 + one.length] === "'") {
        const end = quoted(text, open, "'");
        push('str', i, end);
        i = end;
      } else {
        const end = word(text, open);
        push('life', i, end);
        i = end;
      }
      continue;
    }
    if (/[0-9]/.test(c)) {
      const end = number(text, i);
      push('num', i, end);
      i = end;
      continue;
    }
    if (ID_START.test(c) && c !== '#' && c !== '$') {
      const end = text.startsWith('r#', i) ? word(text, i + 2) : word(text, i);
      push('id', i, end);
      i = end;
      continue;
    }
    const two = text.slice(i, i + 2);
    const size = two === '->' || two === '=>' || two === '::' ? 2 : 1;
    push('punct', i, i + size);
    i += size;
  }
  return tokens;
}

const BEFORE_A_REGEX = new Set([
  'return', 'typeof', 'case', 'of', 'in', 'new', 'delete', 'void', 'throw', 'instanceof', 'yield',
  'await', 'else', 'do',
]);
const PUNCT = [
  '>>>=', '...', '===', '!==', '**=', '<<=', '>>=', '&&=', '||=', '??=', '>>>',
  '=>', '==', '!=', '<=', '>=', '&&', '||', '??', '?.', '++', '--', '+=', '-=', '*=', '/=', '%=',
  '&=', '|=', '^=', '**',
];

/** The end of a template that begins at `at`, and the code inside of its `${}`, as tokens. */
function template(text, at) {
  const inner = [];
  let i = at + 1;
  while (i < text.length && text[i] !== '`') {
    if (text[i] === '\\') i += 2;
    else if (text.startsWith('${', i)) i = scanTs(text, i + 2, inner, true) + 1;
    else i++;
  }
  return { end: i + 1, inner };
}

/** Reads tokens from `at`. With `inBraces`, ends at the `}` that closes and gives its place. */
function scanTs(text, at, tokens, inBraces) {
  const push = (t, start, end, v = text.slice(start, end)) => tokens.push({ t, v, start, end });
  let i = at;
  let depth = 0;
  const regexMayStart = () => {
    const last = tokens.at(-1);
    if (!last) return true;
    if (last.t === 'id') return BEFORE_A_REGEX.has(last.v);
    if (last.t === 'num' || last.t === 'str') return false;
    return last.v !== ')' && last.v !== ']';
  };
  while (i < text.length) {
    const c = text[i];
    if (/\s/.test(c)) { i++; continue; }
    if (text.startsWith('//', i)) {
      const end = text.indexOf('\n', i);
      i = end < 0 ? text.length : end;
      continue;
    }
    if (text.startsWith('/*', i)) {
      const end = text.indexOf('*/', i + 2);
      i = end < 0 ? text.length : end + 2;
      continue;
    }
    if (c === '"' || c === "'") {
      const end = quoted(text, i, c);
      push('str', i, end);
      i = end;
      continue;
    }
    if (c === '`') {
      const { end, inner } = template(text, i);
      // One token, of which the code inside is normalised like any code.
      let v = '';
      let from = i;
      for (const token of inner) {
        const gap = text.slice(from, token.start);
        v += from === i || gap.includes('}') ? gap.replace(/\$\{\s+/g, '${').replace(/^\s+\}/, '}') : ' ';
        v += token.v;
        from = token.end;
      }
      v += text.slice(from, end).replace(/^\s+\}/, '}');
      push('str', i, end, v);
      i = end;
      continue;
    }
    if (c === '/' && regexMayStart()) {
      let j = i + 1;
      let inClass = false;
      while (j < text.length && text[j] !== '\n' && (inClass || text[j] !== '/')) {
        if (text[j] === '\\') j++;
        else if (text[j] === '[') inClass = true;
        else if (text[j] === ']') inClass = false;
        j++;
      }
      if (text[j] === '/') {
        const end = word(text, j);
        push('str', i, end);
        i = end;
        continue;
      }
    }
    if (/[0-9]/.test(c)) {
      const end = number(text, i);
      push('num', i, end);
      i = end;
      continue;
    }
    if (ID_START.test(c)) {
      const end = word(text, i);
      push('id', i, end);
      i = end;
      continue;
    }
    if (inBraces && c === '{') depth++;
    if (inBraces && c === '}') {
      if (depth === 0) return i;
      depth--;
    }
    const punct = PUNCT.find((p) => text.startsWith(p, i)) ?? c;
    push('punct', i, i + punct.length);
    i += punct.length;
  }
  return i;
}

export function lexTs(text) {
  const tokens = [];
  scanTs(text, 0, tokens, false);
  return tokens;
}

const OPEN = { '(': ')', '[': ']', '{': '}' };
const CLOSE = new Set(Object.values(OPEN));

/** For each opening bracket the place of its end, and back. */
export function pairs(tokens) {
  const match = new Array(tokens.length).fill(-1);
  const stack = [];
  tokens.forEach((token, i) => {
    if (token.t !== 'punct') return;
    if (OPEN[token.v]) stack.push(i);
    else if (CLOSE.has(token.v)) {
      const open = stack.pop();
      if (open !== undefined && OPEN[tokens[open].v] === token.v) {
        match[open] = i;
        match[i] = open;
      }
    }
  });
  return match;
}
