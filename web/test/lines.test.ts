// A record, its folds and its opened text as lines.
import { describe, expect, it } from 'vitest';
import * as preview from '../../design/mockup/js/lines.js';
import { RequestError } from '../src/client.ts';
import { SAMPLE_FILES, type SampleFile, type SampleList } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { utf8Length } from '../src/demo/text.ts';
import { FoldState } from '../src/folds.ts';
import {
  buildLines,
  closedTokens,
  errorLine,
  findLine,
  type Line,
  type LinesOf,
  levelAt,
  parentAt,
  stateOf,
} from '../src/lines.ts';
import type { Outline, ValuePath, ViewRecord } from '../src/protocol/index.ts';
import { told } from '../src/text.ts';
import * as records from '../src/texts/records.ts';
import type { Opened } from '../src/windows.ts';
import { connect } from './connect.ts';

const KIB = 1024;
const MIB = 1024 * KIB;

const recordOf = (text: string, facts: Partial<ViewRecord> = {}): ViewRecord => ({
  id: '7',
  at: 7,
  number: 1,
  bytes: utf8Length(text),
  valid: true,
  text,
  ...facts,
});

const whole = (text: string): Opened => ({ state: 'text', text, bytes: utf8Length(text), cut: false });

/** The lines of a record that starts open. `opened` has the texts by the JSON of their path. */
function linesOf(record: ViewRecord, change: Partial<LinesOf> & { texts?: Record<string, Opened> } = {}) {
  const { texts = {}, ...rest } = change;
  const folds = new FoldState();
  folds.setAll(true, 2);
  return buildLines({
    record,
    folds,
    opened: (path) => texts[JSON.stringify(path)] ?? whole(record.text),
    isMember: false,
    children: null,
    openWhole: MIB,
    ...rest,
  });
}

const kinds = (lines: readonly Line[]) => lines.map(({ kind }) => kind).join(' ');
const outlineOf = (parts: Outline['parts'], cut = false): Opened => ({
  state: 'outline',
  outline: { parts, cut },
  bytes: 5 * MIB,
});

describe('the lines of the preview', () => {
  const textOf = (line: { name?: string | undefined; kind: string; value?: unknown; size?: number }) => {
    const name = line.name === undefined ? '' : `${JSON.stringify(line.name)}: `;
    const list = Array.isArray(line.value);
    if (line.kind === 'open') return name + (list ? '[' : '{');
    if (line.kind === 'close') return list ? ']' : '}';
    if (line.kind === 'folded') return `${name}${list ? '[…]' : '{…}'} ${line.size}`;
    // Differs, as the spec wants: a long text is cut when the lines are made, not when they are drawn.
    if (line.kind === 'value' && typeof line.value === 'string' && line.value.length > 400) {
      return name + JSON.stringify(line.value.slice(0, 400)).slice(0, -1);
    }
    return name + JSON.stringify(line.value);
  };
  const ourTextOf = (line: Line) => {
    const name = line.name === undefined ? '' : `${line.name}: `;
    if (line.kind === 'open') return name + (line.isList ? '[' : '{');
    if (line.kind === 'close') return line.isList ? ']' : '}';
    if (line.kind === 'folded') return `${name}${line.isList ? '[…]' : '{…}'} ${line.size}`;
    return name + line.text;
  };

  // The preview notes the comma on the opening line too, but never draws it there.
  const factsOf = ({ kind, depth, key, path, comma, foldable }: Line) => ({
    ...{ kind, depth, key, path, foldable },
    comma: comma && kind !== 'open',
  });

  it.each([0, 2])('of sample file %i', (file) => {
    const list = SAMPLE_FILES[file]?.content as SampleList;
    for (let index = 0; index < 50; index++) {
      const { text, valid } = list.make(index);
      for (const depth of [1, 2, 3, Number.POSITIVE_INFINITY]) {
        for (const expanded of [true, false]) {
          const folds = new preview.FoldState();
          folds.setAll(expanded, depth);
          const theirs = preview.buildLines(index, { valid, value: JSON.parse(text) }, folds) as Parameters<
            typeof textOf
          >[0][];
          const ours = linesOf(recordOf(text), {
            folds: Object.assign(new FoldState(), { depth, expanded }),
          });
          expect(ours.map(factsOf)).toEqual(theirs.map((line) => factsOf(line as unknown as Line)));
          expect(ours.map(ourTextOf)).toEqual(theirs.map(textOf));
        }
      }
    }
  });
});

it('repeated names have their own keys', () => {
  expect(linesOf(recordOf('{"a":1,"a":2}')).map(({ key }) => key)).toEqual(['[]', '["a"]', '["a"]#2', '[]/']);
  const nested = linesOf(recordOf('{"a":{"x":1},"b":0,"a":{"x":2,"y":3},"a":[]}'));
  expect(nested.map(({ key }) => key)).toEqual([
    '[]',
    ...['["a"]', '["a","x"]', '["a"]/'],
    '["b"]',
    ...['["a"]#2', '["a","x"]#2', '["a","y"]', '["a"]#2/'],
    '["a"]#3',
    '[]/',
  ]);
  expect(nested.every(({ path, key }) => key.startsWith(JSON.stringify(path)))).toBe(true);
});

it('a large list is lazy', async () => {
  const { ask } = connect(new DemoServer({ samples: [SAMPLE_FILES[1] as SampleFile] }));
  const { view } = await ask('view.open', { file: 1, container: [], spec: null });
  const from = { fraction: 0 };
  const fields = { view: view.id, from, dir: 1, count: 3, inclusive: true } as const;
  const { records } = await ask('view.window', fields);
  const [, meta, orders] = records as [ViewRecord, ViewRecord, ViewRecord];
  const closed = { isMember: true, folds: new FoldState() };

  const lazy = {
    kind: 'lazy',
    size: 250_000,
    name: '"orders"',
    isList: true,
    foldable: true,
    action: 'zoom',
  };
  expect(linesOf(orders, { ...closed, children: 250_000 })).toMatchObject([lazy]);
  // Also while its end is not known, and before the profile has told how many there are.
  expect(linesOf({ ...orders, bytes: null }, closed)).toMatchObject([{ ...lazy, size: null }]);
  expect(kinds(linesOf(meta, closed))).toBe('compact');
  // A large list in a list opens in parts.
  expect(kinds(linesOf(orders, { folds: new FoldState() }))).toBe('compact');
});

describe('a large record', () => {
  const stub = (kind: 'array' | 'object' | 'string', bytes: number, children: number | null) => ({
    path: ['b'],
    kind,
    bytes,
    children,
  });
  const large = recordOf('{"a":1,"b":[1,1', { bytes: 5 * MIB, cut: true, valid: null });
  const open = (parts: Outline['parts'], cut = false, more: Record<string, Opened> = {}) =>
    linesOf(large, { texts: { '[]': outlineOf(parts, cut), ...more } });

  it('an outline shows stubs', () => {
    const text = { ...stub('string', 400_000, null), path: ['c', 0] };
    const lines = open(['{"a":1,"b":', stub('array', 300_000, 7), ',"c":[', text, ',2]}']);
    expect(kinds(lines)).toBe('open value stub open stub value close close');
    expect(lines[2]).toMatchObject({
      name: '"b"',
      path: ['b'],
      size: 7,
      bytes: 300_000,
      isList: true,
      comma: true,
    });
    expect(lines[4]).toMatchObject({ path: ['c', 0], size: null, bytes: 400_000, comma: true });
    expect(lines[4]?.name).toBeUndefined();
  });

  it('a stub opens or zooms', () => {
    const stubs = [stub('array', 300 * KIB, 7), stub('array', 2 * MIB, 7)];
    const texts = [stub('string', 300 * KIB, null), stub('string', 2 * MIB, null)];
    const actions = [...stubs, ...texts].map((one) => open(['{"b":', one, '}'])[1]?.action);
    expect(actions).toEqual(['open', 'zoom', 'open', 'open']);
  });

  it('an opened stub shows its members', () => {
    const folds = new FoldState();
    folds.setAll(true, 1);
    folds.showInFull('7', ['b']);
    folds.setOpen('7', ['b'], true);
    const parts = ['{"b":', stub('array', 300 * KIB, 2), ',"c":1}'];
    const lines = (b: Opened) => linesOf(large, { folds, texts: { '[]': outlineOf(parts), '["b"]': b } });

    const ready = lines(whole('[1,{"x":2}]'));
    expect(kinds(ready)).toBe('open open value folded close value close');
    expect(ready.map(({ key }) => key)).toEqual([
      '[]',
      '["b"]',
      '["b",0]',
      '["b",1]',
      '["b"]/',
      '["c"]',
      '[]/',
    ]);
    expect(ready[1]).toMatchObject({ name: '"b"', comma: false });
    expect(ready[4]).toMatchObject({ comma: true });

    const waiting = lines({ state: 'pending' });
    expect(kinds(waiting)).toBe('open open waiting value close');
    expect(new Set(waiting.map(({ key }) => key)).size).toBe(5);

    folds.setOpen('7', ['b'], false);
    expect(kinds(lines(whole('[1,{"x":2}]')))).toBe('open folded value close');
  });

  it('a text that is too large to show', () => {
    const start = `"${'x'.repeat(4 * KIB - 1)}`;
    const cut: Opened = { state: 'text', text: start, bytes: 2 * MIB, cut: true };
    const folds = new FoldState();
    folds.setAll(true, 2);
    folds.showInFull('7', ['b']);
    const parts = ['{"b":', stub('string', 2 * MIB, null), '}'];
    const [, line] = linesOf(large, { folds, texts: { '[]': outlineOf(parts), '["b"]': cut } });
    expect(line).toMatchObject({ kind: 'value', text: start, bytes: 2 * MIB, action: 'copy', path: ['b'] });
    expect(line?.reason).toBeUndefined();

    const reason = 'unexpected character';
    const broken = { ...large, valid: false, reason };
    const bad: Opened = { state: 'text', text: '{"a" 1', bytes: 2 * MIB, cut: true };
    expect(linesOf(broken, { texts: { '[]': bad } })).toMatchObject([
      { kind: 'raw', text: '{"a" 1', bytes: 2 * MIB, action: 'copy', reason, foldable: true, isOpen: true },
    ]);
  });

  it('an outline that was cut', () => {
    const lines = open(['{"a":1,"b":[2,3'], true);
    expect(kinds(lines)).toBe('open value open value value more');
    expect(lines.at(-1)).toMatchObject({ key: '[]+', path: [], text: records.zoomToSeeAll, action: 'zoom' });
  });

  it('a text that is on its way', () => {
    const lines = linesOf(large, { texts: { '[]': { state: 'pending' } } });
    expect(lines).toMatchObject([
      { kind: 'open', key: '[]', isList: false, foldable: true },
      { kind: 'waiting', depth: 1, text: records.reading },
    ]);
  });

  it('a text that cannot be read', () => {
    const error = new RequestError('read_failed', told('The file cannot be read: gone.'));
    const lines = linesOf(large, { texts: { '[]': { state: 'failed', error } } });
    expect(lines).toMatchObject([{ kind: 'open' }, { kind: 'waiting', reason: error.message }]);
  });
});

it('a broken record', () => {
  const record = recordOf('{"a":1', { valid: false, reason: 'the value is not complete' });
  expect(linesOf(record)).toMatchObject([
    { kind: 'raw', key: '[]', text: '{"a":1', reason: 'the value is not complete', foldable: false },
  ]);
});

it('a document that ends with an error', () => {
  const error = { offset: 1234, reason: 'unexpected character', context: '}}\n  "x"' };
  expect(errorLine('7', error, true)).toMatchObject({
    id: '7',
    kind: 'syntax-error',
    text: '}} "x"',
    reason: 'Syntax error at byte 1,234: unexpected character', // literal: the separator is held here
    action: 'reopen',
  });
  expect(errorLine('7', error, false).action).toBeNull();
});

describe('long texts', () => {
  const rest = 2_500;
  const text = JSON.stringify({ a: 'x'.repeat(401), b: 'x'.repeat(400), c: 'x'.repeat(400 + rest) });

  it('are cut at 400 characters', () => {
    const [, a, b, c] = linesOf(recordOf(text));
    expect(a).toMatchObject({ text: `"${'x'.repeat(400)}`, rest: 1, action: 'more' });
    expect(b).toMatchObject({ text: `"${'x'.repeat(400)}"`, rest: 0, action: null });
    expect(c).toMatchObject({ text: `"${'x'.repeat(400)}`, rest, action: 'more' });
  });

  it('are shown in full when that was asked for', () => {
    const folds = new FoldState();
    folds.setAll(true);
    folds.showInFull('7', ['a']);
    expect(linesOf(recordOf(text), { folds })[1]).toMatchObject({ rest: 0, action: null });
  });

  it('are never cut inside an escape or a character', () => {
    const odd = `{"a":"${'x'.repeat(399)}\\u00e9zz","b":"${'x'.repeat(399)}\ud83d\ude00zz"}`;
    const [, a, b] = linesOf(recordOf(odd));
    expect(a?.text).toBe(`"${'x'.repeat(399)}\\u00e9`);
    expect(b?.text).toBe(`"${'x'.repeat(399)}\ud83d\ude00`);
    expect(b?.rest).toBe(2);
  });

  it('a record that is a long text opens in the same way', () => {
    const start = recordOf(`"${'x'.repeat(4_000)}`, { bytes: 10_002, cut: true });
    const folds = new FoldState();
    expect(linesOf(start, { folds })).toMatchObject([{ kind: 'value', rest: 10_002 - 401, action: 'more' }]);
    folds.showInFull('7', []);
    const all = `"${'x'.repeat(10_000)}"`;
    expect(linesOf(start, { folds, texts: { '[]': whole(all) } })).toMatchObject([{ text: all, rest: 0 }]);
    expect(kinds(linesOf(start, { folds, texts: { '[]': { state: 'pending' } } }))).toBe('value waiting');
    // After a failure it can be asked for again.
    const error = new RequestError('read_failed', told('gone'));
    const failed = linesOf(start, { folds, texts: { '[]': { state: 'failed', error } } });
    expect(failed).toMatchObject([{ action: 'more' }, { reason: 'gone' }]);
  });
});

it('the length of a closed record', () => {
  const long = `{"a": "${'x'.repeat(7_000 - 8)}"}`.slice(0, 7_000);
  const read = (text: string, isCut: boolean, wrap: boolean) =>
    closedTokens(text, isCut, wrap)
      .map((token) => token.text)
      .join('');
  // The blank after the colon is not drawn, so it does not count.
  const dense = long.replace(' ', '');
  expect(read(long, false, false)).toBe(`${dense.slice(0, 700)}…`);
  expect(read(long, false, true)).toBe(`${dense.slice(0, 6_000)}…`);
  expect(read('[1, 2]', false, false)).toBe('[1,2]');
  expect(read('[1, 2', true, false)).toBe('[1,2…');
  expect(read(`"${'x'.repeat(698)}"`, false, false)).toHaveLength(700); // exactly as long: nothing is left out
});

it('a line is found again', () => {
  const folds = new FoldState();
  folds.setAll(true, 9);
  const record = recordOf('{"a":{"b":{"c":1}},"d":2}');
  const deep = linesOf(record, { folds }).find(({ key }) => key === '["a","b","c"]') as Line;
  const end = linesOf(record, { folds }).at(-1) as Line;
  expect(findLine(linesOf(record, { folds }), deep)).toBe(3);
  folds.setAll(true, 1);
  expect(findLine(linesOf(record, { folds }), deep)).toBe(1);
  folds.setAll(false);
  expect(findLine(linesOf(record, { folds }), deep)).toBe(0);
  expect(findLine(linesOf(record, { folds }), end)).toBe(0);
});

it('very deep records open in part', () => {
  const folds = new FoldState();
  folds.openFully('7');
  const lines = linesOf(recordOf('['.repeat(100_000) + ']'.repeat(100_000)), { folds });
  const at = lines.findIndex(({ kind }) => kind === 'lazy');
  expect(lines[at]).toMatchObject({ depth: 500, size: 1, action: 'zoom' });
  expect(lines[at]?.path).toHaveLength(500);
  expect(kinds(lines.slice(at + 1))).toBe(Array(500).fill('close').join(' '));
});

it('a record that is not there', () => {
  const folds = new FoldState();
  const path: ValuePath = [];
  expect(linesOf(null as never, { folds, record: null, id: '9' })).toMatchObject([
    { id: '9', kind: 'gone', path },
  ]);
});

it('a long run of blanks is read in one go', () => {
  const blanks = ' '.repeat(MIB);
  const record = recordOf(`{"a"${blanks}x`, { valid: false, reason: 'unexpected character' });
  const start = performance.now();
  expect(linesOf(record)[0]?.text).toBe(`{"a"${blanks}x`);
  expect(errorLine('7', { offset: 1, reason: '', context: `${blanks}x` }, false).text).toBe(`${blanks}x`);
  expect(performance.now() - start).toBeLessThan(1_000);
  // Line breaks still become one blank, with the blanks around them.
  const text = (context: string) => errorLine('7', { offset: 1, reason: '', context }, false).text;
  expect(['a \r\n \n b\n', '\n  a  b', ' \n '].map(text)).toEqual(['a b ', ' a  b', ' ']);
}, 60_000);

it('a line is found fast in a large and deep record', () => {
  const [levels, items] = [400, 200_000];
  const text = `${'['.repeat(levels)}${'1,'.repeat(items)}1${']'.repeat(levels)}`;
  const folds = new FoldState();
  folds.openFully('7');
  const inside = Array<number>(levels - 1).fill(0);
  const refTo = (path: number[], suffix = '') => ({
    ...{ id: '7', path, key: JSON.stringify(path) + suffix },
    kind: 'value' as const,
  });
  const lines = linesOf(recordOf(text), { folds });
  const start = performance.now();
  expect(findLine(lines, refTo([...inside, items]))).toBe(levels + items);
  expect(findLine(lines, refTo([...inside, items, 5]))).toBe(levels + items); // the value around it
  expect(findLine(lines, refTo(inside, '/'))).toBe(levels + items + 1);
  expect(findLine(lines, refTo([1, 2, 3]))).toBe(0);
  expect(performance.now() - start).toBeLessThan(500);
}, 60_000);

it('a record in a list of several files is open under its own id, not under the name of its row', () => {
  const record = recordOf('{"a":{"b":[1]},"c":2}');
  const folds = new FoldState();
  const kindsNow = () => kinds(linesOf(record, { folds, name: '3/7' }));
  expect(kindsNow()).toBe('compact');
  folds.setOpen('7', [], true);
  folds.setOpen('7', ['a'], true);
  folds.setOpen('7', ['a', 'b'], false);
  expect(kindsNow()).toBe('open open folded close value close');
  folds.setOpen('7', ['a'], false);
  expect(kindsNow()).toBe('open folded value close');
  expect(linesOf(record, { folds, name: '3/7' }).every(({ id }) => id === '3/7')).toBe(true);
});

describe('what a line says of the changes of its record', () => {
  const record = recordOf('{"a":{"b":[1,{"c":2}]},"d":3}');
  const statesOf = (facts: Partial<ViewRecord>) =>
    linesOf(record, {
      folds: Object.assign(new FoldState(), { expanded: true, depth: 9 }),
    }).map((line) => [line.key, stateOf(line, { ...record, ...facts })]);
  const marked = (changed: ValuePath[]) =>
    statesOf({ state: 'edited', changed })
      .filter(([, state]) => state === 'edited')
      .map(([key]) => key);

  it('a line is under a path', () => {
    expect(marked([])).toEqual(['[]']);
    expect(marked([['d']])).toEqual(['[]', '["d"]']);
    expect(marked([['a', 'b', 1]])).toEqual(['[]', '["a","b",1]', '["a","b",1,"c"]', '["a","b",1]/']);
    expect(marked([['a', 'b', 0], ['d']])).toEqual(['[]', '["a","b",0]', '["d"]']);
    expect(marked([['a', 'c'], ['b'], ['a', 'b', '1']])).toEqual(['[]']);
    expect(marked([[]])).toHaveLength(11);
  });

  it('all lines of a new or deleted record', () => {
    for (const state of ['inserted', 'deleted'] as const) {
      expect(statesOf({ state, changed: [['d']] }).map(([, own]) => own)).toEqual(Array(11).fill(state));
    }
    expect(statesOf({}).map(([, own]) => own)).toEqual(Array(11).fill(null));
  });

  it('the row of a syntax error is none of its lines', () => {
    const line = errorLine('7', { offset: 1, reason: 'x', context: 'y' }, true);
    expect(stateOf(line, { ...record, state: 'deleted' })).toBeNull();
  });
});

describe('the vertical lines', () => {
  /** What each line of a row belongs to, by the key of its parent. */
  const parents = (lines: readonly Line[], index: number) => {
    const line = lines[index] as Line;
    return Array.from({ length: line.depth }, (_, level) => parentAt(lines, line, level)?.key ?? null);
  };
  const open = (text: string, change: Parameters<typeof linesOf>[1] = {}) => {
    const folds = new FoldState();
    folds.setAll(true, Number.POSITIVE_INFINITY);
    return linesOf(recordOf(text), { folds, ...change });
  };

  it('belong to the lists and objects around a row', () => {
    const lines = open('{"a":{"b":[1]},"c":2}');
    expect(kinds(lines)).toBe('open open open value close close value close');
    const all = lines.map((_, index) => parents(lines, index));
    expect(all).toEqual([
      [],
      ['[]'],
      ['[]', '["a"]'],
      ['[]', '["a"]', '["a","b"]'],
      // A closing bracket stands outside of its own line.
      ['[]', '["a"]'],
      ['[]'],
      ['[]'],
      [],
    ]);
  });

  it('beside an empty or a collapsed value are those around it', () => {
    const lines = open('{"a":{},"b":[],"c":[1]}');
    expect([parents(lines, 1), parents(lines, 2)]).toEqual([['[]'], ['[]']]);
    const folded = linesOf(recordOf('{"a":{"b":[1]}}'));
    expect(kinds(folded)).toBe('open open folded close close');
    expect(parents(folded, 2)).toEqual(['[]', '["a"]']);
  });

  it('two values with one name have lines of their own', () => {
    const lines = open('{"a":[1],"a":[2]}');
    expect([parents(lines, 2), parents(lines, 5)]).toEqual([
      ['[]', '["a"]'],
      ['[]', '["a"]#2'],
    ]);
  });

  it('a value that is still read has the line of what is opened', () => {
    const lines = open('{"a":1}', { texts: { '[]': { state: 'pending' } as Opened } });
    expect(kinds(lines)).toBe('open waiting');
    expect(parents(lines, 1)).toEqual(['[]']);
  });

  it('a text that is still read has no line to collapse', () => {
    const outline = outlineOf([
      '{"a":',
      { path: ['a'], kind: 'string', bytes: 9, children: null } as never,
      '}',
    ]);
    const folds = new FoldState();
    folds.setAll(true, 2);
    folds.showInFull('7', ['a']);
    const texts = { '[]': outline, '["a"]': { state: 'pending' } as Opened };
    const lines = linesOf(recordOf('{"a":"b"}'), { folds, texts });
    expect(kinds(lines)).toBe('open stub waiting close');
    expect(parents(lines, 2)).toEqual(['[]', null]);
  });

  it('a line of another record, or of before a change, has none', () => {
    const lines = open('{"a":[1]}');
    const before = open('{"a":[1]}');
    expect(parentAt(lines, before[2] as Line, 1)).toBeNull();
  });

  const at = (line: Line, place: number) => levelAt(line, place);

  it('are found up to one letter beside them, and never over the text', () => {
    const lines = open('{"a":{"b":1}}');
    const value = lines[2] as Line;
    // They stand at 0.5 and 2.5 letters, and the text begins at 4.
    expect([-0.6, -0.4, 0.5, 1.4, 1.6, 2.5, 3.4, 3.6, 4, 9].map((place) => at(value, place))).toEqual([
      ...[null, 0, 0, 0, 1, 1, 1, null, null, null],
    ]);
    expect(at(lines[0] as Line, 0.5)).toBeNull();
    expect(at(value, Number.NaN)).toBeNull();
  });

  it('give way to the arrow of the row itself', () => {
    const lines = open('{"a":{"b":1}}');
    expect([at(lines[1] as Line, 0.5), at(lines[3] as Line, 0.5)]).toEqual([null, 0]);
  });

  it('are at most 100', () => {
    const deep = 150;
    const lines = open(`${'['.repeat(deep)}1${']'.repeat(deep)}`);
    const value = lines[deep] as Line;
    expect([value.kind, value.depth]).toEqual(['value', deep]);
    expect([at(value, 2 * 99 + 0.5), at(value, 2 * 100 + 0.5)]).toEqual([99, null]);
    expect(parentAt(lines, value, 99)?.depth).toBe(99);
  });
});
