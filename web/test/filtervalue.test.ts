// What a box of the tree says: from the box to the text, and back.
import { expect, it } from 'vitest';
import { levelOf, type Row, rowsOf, writtenOf } from '../src/filtertext.ts';
import { rightOf, shownRight, switchOf, typesOf } from '../src/filtervalue.ts';
import type { FilterValue, FilterValueKind, ValueType } from '../src/protocol/index.ts';
import { answerFor, known, randomFilters } from './filters.ts';
import { randomFrom } from './queries/filters.ts';

const TEXTS: ValueType[] = ['string', 'null'];
const NUMBERS: ValueType[] = ['integer', 'number'];
const BOTH: ValueType[] = ['string', 'integer'];
const SEEN: ValueType[][] = [TEXTS, ['string'], NUMBERS, BOTH, []];

const rowIn = (text: string): Row => rowsOf(levelOf(answerFor(text).tree as never))[0] as Row;
const texts = (right: readonly FilterValue[]) => right.map(({ text }) => text);
const equal = { op: '==', rightIs: 'value' } as const;
const list = { op: 'in', rightIs: 'value' } as const;

/** What the program makes of the row that a box gives. */
function readAgain(op: string, right: readonly FilterValue[], rightIs: Row['rightIs'] = 'value'): Row {
  const text = writtenOf({
    not: false,
    join: 'and',
    nodes: [{ not: false, field: 'a', op, right, rightIs }],
  });
  expect(answerFor(text).error, text).toBeNull();
  return rowIn(text);
}

it.each<[typed: string, seen: ValueType[], is: FilterValueKind, text: string]>([
  // 1. Text in quotes as it stands.
  ['"error"', NUMBERS, 'text', '"error"'],
  ["'it\\'s'", [], 'text', "'it\\'s'"],
  ['"200"', BOTH, 'text', '"200"'],
  // 2. `null`, also in a field that has only texts.
  ['null', TEXTS, 'null', 'null'],
  ['NULL', [], 'null', 'NULL'],
  // 3. A date, with a time or without.
  ['2026-12-15', TEXTS, 'date', '2026-12-15'],
  ['2026-12-15T10:00', [], 'date', '2026-12-15T10:00'],
  ['2026-12-15t10:00:00.5+02:00', BOTH, 'date', '2026-12-15t10:00:00.5+02:00'],
  // 4. What it looks like, unless the field has only texts.
  ['TRUE', BOTH, 'bool', 'TRUE'],
  ['false', [], 'bool', 'false'],
  ['true', TEXTS, 'text', '"true"'],
  ['200', NUMBERS, 'number', '200'],
  ['200', BOTH, 'number', '200'],
  ['200', [], 'number', '200'],
  ['200', ['null'], 'number', '200'],
  ['200', TEXTS, 'text', '"200"'],
  ['- 5', [], 'number', '- 5'],
  ['1.50e+2', NUMBERS, 'number', '1.50e+2'],
  // 5. Everything else.
  ['error', [], 'text', '"error"'],
  ['say "hi"', NUMBERS, 'text', '"say \\"hi\\""'],
  ['"a" or "b"', NUMBERS, 'text', '"\\"a\\" or \\"b\\""'],
  ["O'Brien", [], 'text', '"O\'Brien"'],
  ['C:\\new', [], 'text', '"C:\\\\new"'],
  ['2026-12-15 10:00', [], 'text', '"2026-12-15 10:00"'],
  ['1 or b', [], 'text', '"1 or b"'],
  ['5.', [], 'text', '"5."'],
  ['  a, b  ', [], 'text', '"a, b"'],
])('each value both ways: %s in %j', (typed, seen, is, text) => {
  const right = rightOf(equal, typed, seen);
  expect(right).toMatchObject([{ is, text }]);
  // The program reads the same, and what it gives is shown so that it gives the same again.
  const { right: again } = readAgain('==', right);
  expect(again).toMatchObject([{ is, text }]);
  for (const one of [right, again]) {
    const shown = shownRight({ op: '==', right: one }, seen);
    expect(texts(rightOf(equal, shown, seen))).toEqual([text]);
  }
});

it('a text is shown without quotes unless it would be read as something else', () => {
  const shown = (text: string, seen: ValueType[], op = '==') =>
    shownRight({ op, right: rowIn(`a ${op} ${op === 'in' ? `[${text}]` : text}`).right }, seen);
  expect(shown('"error"', [])).toBe('error');
  expect(shown('"200"', BOTH)).toBe('"200"');
  expect(shown('"200"', TEXTS)).toBe('200');
  expect(shown('"null"', TEXTS)).toBe('"null"');
  expect(shown('"2026-12-15"', TEXTS)).toBe('"2026-12-15"');
  expect(shown("'error'", [])).toBe("'error'"); // it keeps its words
  expect(shown('""', [])).toBe('""');
  expect(shown('" x"', [])).toBe('" x"');
  expect(shown('"\\u0061"', [])).toBe('"\\u0061"');
  expect(shown('"\\"a\\""', [])).toBe('"\\"a\\""');
  expect(shown('"x, y"', [])).toBe('x, y');
  expect(shown('"x, y", 1', [], 'in')).toBe('"x, y", 1');
  expect(shown('"\\"a", "b\\""', [], 'in')).toBe('"\\"a", b"');
});

it('a row knows its right side', () => {
  expect(rowIn('a == b')).toMatchObject({ rightIs: 'field', right: [{ is: 'field', text: 'b' }] });
  const some = rowIn('c in ["x, y", 1]');
  expect(some.right).toEqual([
    { is: 'text', text: '"x, y"', plain: 'x, y' },
    { is: 'number', text: '1' },
  ]);
  expect(shownRight(some, [])).toBe('"x, y", 1');
  expect(rowIn('m matches /x/i').right).toEqual([{ is: 'pattern', text: '/x/i' }]);
  const none = rowIn('e in []');
  expect(none).toMatchObject({ right: [], isEmptyList: true, rightIs: 'value' });
  expect(shownRight(none, [])).toBe('');
});

it('one function writes the right side', () => {
  const inList = (typed: string, seen: ValueType[] = []) => {
    const right = rightOf(list, typed, seen);
    if (right.length > 0) expect(texts(readAgain('in', right).right)).toEqual(texts(right));
    return texts(right);
  };
  expect(inList('a, "b, c", 5')).toEqual(['"a"', '"b, c"', '5']);
  expect(inList(', a,, ,5 ,')).toEqual(['"a"', '5']);
  expect(inList(' , ')).toEqual([]);
  expect(inList("O'Brien, D'Angelo")).toEqual(['"O\'Brien"', '"D\'Angelo"']);
  expect(inList('"a" b, 5', TEXTS)).toEqual(['"\\"a\\" b"', '"5"']);

  // One item of two was edited. The other one stays, although a new `1` would be a text here.
  const { right: before } = rowIn('a in [1, 2]');
  expect(texts(rightOf(list, '1, 3', TEXTS, before))).toEqual(['1', '"3"']);
  const { right: quoted } = rowIn('a in [\'x\', "\\u0061", "5"]');
  const shown = shownRight({ op: 'in', right: quoted }, []);
  expect(texts(rightOf(list, `${shown}, y`, [], quoted))).toEqual(["'x'", '"\\u0061"', '"5"', '"y"']);

  // Two that look the same are still two.
  const edited = (filter: string, typed: string) => {
    const { right } = rowIn(filter);
    return texts(rightOf(list, typed, TEXTS, right));
  };
  expect(shownRight(rowIn('a in [1, "1"]'), TEXTS)).toBe('1, 1');
  expect(edited('a in [1, "1"]', '1, 1, new')).toEqual(['1', '"1"', '"new"']);
  expect(edited('a in ["1", 1]', '1, 1, new')).toEqual(['"1"', '1', '"new"']);
  expect(edited('a in [true, "true"]', 'true, true, new')).toEqual(['true', '"true"', '"new"']);
  expect(edited('a in [1, "1"]', '1')).toEqual(['1']);
  expect(edited('a in [1, "1"]', '2, 1')).toEqual(['"2"', '"1"']);
  expect(edited('a in [1, "1"]', '1, new, 1')).toEqual(['1', '"new"', '"1"']);
  expect(edited('a in ["x", 1, "1", "y"]', '1, z, 1, 1')).toEqual(['1', '"z"', '"1"', '"1"']);

  // The box can show every value as it is written.
  expect(edited('a in ["1", 1, "y"]', '"1", 1, "y", new')).toEqual(['"1"', '1', '"y"', '"new"']);
  expect(edited('a in ["1", 1, "y"]', 'new, "1", 1, "y"')).toEqual(['"new"', '"1"', '1', '"y"']);
  // Two edits before the box is drawn again.
  expect(edited('a in ["1", 1, "y"]', '2, 1, z')).toEqual(['"2"', '1', '"z"']);
  // One item became two, and one went while another was changed.
  expect(edited('a in [1, "1"]', '2, 3, 1')).toEqual(['"2"', '"3"', '"1"']);
  expect(edited('a in ["x", 1, "1", "y"]', '1, 1, z')).toEqual(['1', '"1"', '"z"']);
  expect(edited('a in ["x", 1, "y"]', '1, b, c, z')).toEqual(['1', '"b"', '"c"', '"z"']);

  const pattern = (typed: string) => {
    const right = rightOf({ op: 'matches', rightIs: 'value' }, typed, []);
    expect(texts(readAgain('matches', right).right)).toEqual(texts(right));
    return texts(right)[0];
  };
  expect(pattern('a/b')).toBe('/a\\/b/');
  expect(pattern('/a/i')).toBe('/a/i');
  expect(pattern('/v1/orders')).toBe('/\\/v1\\/orders/');
  expect(pattern('a\\/b')).toBe('/a\\/b/');
  expect(pattern('/[/]/')).toBe('/[/]/');

  // A value alone keeps its words too, but not when the row asks for something else now.
  const one = rowIn('a == 1').right;
  expect(rightOf(equal, '1', TEXTS, one)).toEqual(one);
  expect(texts(rightOf(equal, '2', TEXTS, one))).toEqual(['"2"']);
  expect(rightOf(equal, 'b', [], [{ is: 'field', text: 'b' }])).toMatchObject([{ is: 'text' }]);
  expect(rightOf(list, 'date', [], [{ is: 'kind', text: 'date' }])).toMatchObject([{ is: 'text' }]);

  expect(rightOf({ op: 'is', rightIs: 'value' }, ' date-time ', [])).toEqual([
    { is: 'kind', text: 'date-time' },
  ]);
  expect(rightOf({ op: 'is not', rightIs: 'value' }, 'null', [])).toEqual([{ is: 'kind', text: 'null' }]);
  expect(rightOf({ op: '>', rightIs: 'field' }, ' len(b) ', [])).toEqual([{ is: 'field', text: 'len(b)' }]);
  expect(rightOf({ op: 'exists', rightIs: 'value' }, 'x', [])).toEqual([]);
  expect(rightOf(equal, '  ', [])).toEqual([]);
});

it('every right side that a filter has can be shown and typed again', () => {
  const rows = [...known(), ...randomFilters(3_000, 7)]
    .flatMap(({ tree }) => rowsOf(levelOf(tree)))
    .filter((node): node is Row => 'field' in node)
    // A regular expression as a value means nothing: typed again it is a text.
    .filter(({ op, right }) => op === 'matches' || right[0]?.is !== 'pattern');
  expect(rows.length).toBeGreaterThan(2_000);
  for (const row of rows) {
    for (const seen of SEEN) {
      const shown = shownRight(row, seen);
      const again = rightOf(row, shown, seen, row.right);
      expect(texts(again), `${shown} ${seen}`).toEqual(texts(row.right));
    }
  }
});

it('values that look alike keep their types through one or two edits', () => {
  const from = randomFrom(11);
  const random = (below: number) => Math.floor(from() * below);
  const alike = ['1', '"1"', 'true', '"true"', 'null', '"null"', '"x"', '2026-12-15', '"2026-12-15"'];
  for (let round = 0; round < 4_000; round++) {
    const values = Array.from({ length: 1 + random(6) }, () => alike[random(alike.length)] as string);
    const { right } = rowIn(`a in [${values.join(', ')}]`);
    const seen = [TEXTS, BOTH, []][random(3)] as ValueType[];
    const isWritten = random(2) === 0;
    const items = right.map((value) =>
      isWritten ? value.text : shownRight({ op: 'in', right: [value] }, seen),
    );
    const expected = texts(right);
    // One edit adds or changes an item; two of them change one each. No new item looks like another.
    const edits = 1 + random(2);
    const isMore = edits === 1 && random(2) === 0;
    for (let edit = 0; edit < edits; edit++) {
      const at = random(items.length + (isMore ? 1 : 0));
      items.splice(at, isMore ? 0 : 1, `new ${edit}`);
      expected.splice(at, isMore ? 0 : 1, `"new ${edit}"`);
    }
    const typed = items.join(', ');
    expect(texts(rightOf(list, typed, seen, right)), `${values} -> ${typed}`).toEqual(expected);
  }
});

it('whatever is typed is one value', () => {
  const from = randomFrom(5);
  const random = (below: number) => Math.floor(from() * below);
  const parts = [
    'a',
    '"',
    "'",
    '\\',
    '/',
    ',',
    ' ',
    '-',
    '5',
    '.',
    'null',
    'true',
    '(',
    ')',
    '[',
    ']',
    ' or ',
    '\n',
    '😀',
    '\u2028',
    'e1',
  ];
  for (let round = 0; round < 3_000; round++) {
    const typed = Array.from({ length: 1 + random(6) }, () => parts[random(parts.length)]).join('');
    for (const seen of [TEXTS, []]) {
      const right = rightOf(equal, typed, seen);
      if (right.length > 0) {
        const answer = answerFor(`a == ${right[0]?.text}`);
        // A text in quotes is the user's: only there an escape can be wrong.
        if (/^["']/.test(typed.trim()) && answer.error) continue;
        expect(answer.tree, typed).toMatchObject({ nodes: [{ kind: 'row', right: [{ is: right[0]?.is }] }] });
      }
      const items = rightOf(list, typed, seen);
      const { tree, error } = answerFor(`a in [${texts(items).join(', ')}]`);
      if (/["']/.test(typed) && error) continue;
      expect((tree as { nodes?: { right: unknown[] }[] }).nodes?.[0]?.right, typed).toHaveLength(
        items.length,
      );
    }
  }
});

it('the types of a field, and its switch', () => {
  const type = (name: ValueType) => ({ type: name, share: 1 });
  expect(typesOf(undefined)).toEqual([]);
  expect(typesOf({ types: [type('string'), type('null')] } as never)).toEqual(['string', 'null']);
  for (const op of ['==', '!=', '>', '>=', '<', '<=', 'contains', 'icontains', 'startswith', 'endswith']) {
    expect(switchOf({ op, rightIs: 'field' })).toBe('field');
    expect(switchOf({ op, rightIs: 'value' })).toBe('value');
  }
  for (const op of ['in', 'not in', 'is', 'is not', 'matches', 'exists', 'missing']) {
    expect(switchOf({ op, rightIs: 'value' })).toBeNull();
  }
});
