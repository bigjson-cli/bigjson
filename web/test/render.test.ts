// @vitest-environment happy-dom
// Lines as elements.
import { describe, expect, it } from 'vitest';
import { FoldState } from '../src/folds.ts';
import { buildLines, errorLine, type Line } from '../src/lines.ts';
import { Marks } from '../src/marks.ts';
import type { ValuePath, ViewRecord } from '../src/protocol/index.ts';
import { renderLine } from '../src/render.ts';
import source from '../src/render.ts?raw';
import type { SearchIn } from '../src/searchfield.ts';
import * as records from '../src/texts/records.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import type { Opened } from '../src/windows.ts';

const recordOf = (text: string, facts: Partial<ViewRecord> = {}): ViewRecord => ({
  id: '7',
  at: 7,
  number: 1_204_331,
  bytes: text.length,
  valid: true,
  text,
  ...facts,
});

function rowsOf(
  record: ViewRecord,
  isOpen: boolean,
  opened?: Opened,
  folds = new FoldState(),
): HTMLElement[] {
  folds.expanded = isOpen;
  const text: Opened = { state: 'text', text: record.text, bytes: record.text.length, cut: false };
  const lines = buildLines({
    ...{ record, folds, isMember: record.key !== undefined, children: 12, openWhole: 1_000 },
    opened: () => opened ?? text,
  });
  return lines.map((line) => rowOf(line, record));
}
const rowOf = (line: Line, record: ViewRecord | null = null) => renderLine(line, record, false);

const codeOf = (row: Element | undefined) => row?.querySelector('.code')?.textContent;
/** What stands behind a text that is cut at the edge of the view. */
const behindOf = (row: Element | undefined) => row?.querySelector('.behind')?.textContent;
const numberOf = (row: Element | undefined) => row?.querySelector('.num')?.textContent;
const actionsOf = (row: Element | undefined) =>
  [...(row?.querySelectorAll<HTMLElement>('[data-act]') ?? [])].map(({ dataset }) => dataset.act);

/** The classes and tags that `render` makes. */
const OURS = new Set(['DIV', 'SPAN', 'I', 'BUTTON', 'svg', 'use']);

it('text stays text', () => {
  const evil = [
    '<img src=x onerror=alert(1)>',
    '</script><script>alert(1)</script>',
    '&amp;',
    '<style>*{}</style>',
  ];
  for (const text of evil) {
    const json = `{${JSON.stringify(text)}:${JSON.stringify(text)}}`;
    const records: [ViewRecord, string[]][] = [
      [recordOf(json), [json]],
      [recordOf(json, { key: text }), [`${JSON.stringify(text)}: ${json}`]],
      [recordOf(text, { valid: false, reason: text }), [text]],
    ];
    const string = JSON.stringify(text);
    const rows = records.flatMap(([record, texts]) => {
      const closed = rowsOf(record, false);
      expect(closed.map(codeOf)).toEqual(texts);
      return closed;
    });
    const open = rowsOf(recordOf(json), true);
    expect(open.map(codeOf)).toEqual(['{', `${string}: ${string}`, '}']);
    const error = rowOf(errorLine('7', { offset: 1, reason: text, context: text }, true));
    expect(error.textContent).toContain(text);

    for (const row of [...rows, ...open, error]) {
      for (const element of [row, ...row.querySelectorAll('*')]) {
        expect(OURS).toContain(element.tagName);
        expect(element.getAttributeNames().filter((name) => name.startsWith('on') || name === 'src')).toEqual(
          [],
        );
      }
    }
  }
});

it('no style attribute in the markup', () => {
  expect(source).toContain('export function renderLine');
  expect(source).not.toMatch(/innerHTML|outerHTML|insertAdjacentHTML|setAttribute\(\s*['"`]style/);
});

it('every value of a closed record has its path', () => {
  const text = '{"a":[1,"x",{}],"b c":{"d":null,"e":true}}';
  const [row] = rowsOf(recordOf(text), false);
  const paths = [...(row?.querySelectorAll<HTMLElement>('[data-path]') ?? [])]
    .filter(({ textContent }) => !/[\]}]/.test(textContent))
    .map(({ dataset, textContent }) => [dataset.path, textContent]);
  expect(paths).toEqual([
    ['[]', '{'],
    ['["a"]', '['],
    ['["a",0]', '1'],
    ['["a",1]', '"x"'],
    ['["a",2]', '{'],
    ['["b c"]', '{'],
    ['["b c","d"]', 'null'],
    ['["b c","e"]', 'true'],
  ]);
});

it('an estimated number has its mark', () => {
  const estimated = recordOf('1', { number: null, estimate: 1_204_000 });
  expect(rowsOf(estimated, false).map(numberOf)).toEqual(['≈1,204,000']);
  expect(rowsOf(recordOf('1'), false).map(numberOf)).toEqual(['1,204,331']);
  expect(rowsOf(recordOf('[1]'), true).map(numberOf)).toEqual(['1,204,331', '', '']);
});

it('a record without a number', () => {
  expect(rowsOf(recordOf('1', { number: null }), false).map(numberOf)).toEqual(['']);
});

it('each action has its mark', () => {
  const folds = new FoldState();
  folds.depth = 1;
  const long = JSON.stringify('x'.repeat(500));
  const open = rowsOf(recordOf(`{"a":[1],"b":${long}}`), true, undefined, folds);
  expect(open.map(actionsOf)).toEqual([['fold'], ['fold', 'fold'], ['more'], []]);
  expect(codeOf(open[1])).toBe('"a": […],1 item');
  expect([codeOf(open[2]), behindOf(open[2])]).toEqual([`"b": "${'x'.repeat(400)}`, '… +100 BShow more']);

  const lazy = rowsOf(recordOf('[1,2', { key: 'k', bytes: 5_000, cut: true }), false);
  expect(lazy.map(actionsOf)).toEqual([['zoom', 'zoom']]);
  expect(codeOf(lazy[0])).toBe('"k": […]12 items');

  const stub = { path: ['a'], kind: 'object' as const, bytes: 500, children: 3 };
  const large = { ...stub, path: ['b'], bytes: 5_000 };
  const text = { ...stub, path: ['c'], kind: 'string' as const, children: null };
  const outline = { parts: ['{"a":', stub, ',"b":', large, ',"c":', text], cut: true };
  const parts = rowsOf(recordOf('{', { cut: true, bytes: 9_000 }), true, {
    state: 'outline',
    outline,
    bytes: 9_000,
  });
  expect(parts.map(actionsOf)).toEqual([
    ['fold'],
    ['open', 'open'],
    ['zoom', 'zoom'],
    ['open', 'open'],
    ['zoom'],
  ]);
  expect(codeOf(parts[1])).toBe('"a": {…},3 keys · 500 B');
  expect(codeOf(parts[3])).toBe('"c": "…"500 B');
  expect(codeOf(parts[4])).toBe(records.zoomToSeeAll);

  const cut: Opened = { state: 'text', text: '{"a', bytes: 2_000_000, cut: true };
  const broken = rowsOf(
    recordOf('{"a', { valid: false, reason: 'the value is not complete', cut: true }),
    true,
    cut,
  );
  expect(broken.map(actionsOf)).toEqual([['fold', 'copy']]);
  expect([codeOf(broken[0]), behindOf(broken[0])]).toEqual(['{"a…', '2 MBCopy value']);
  // The button, then the reason: a long one is cut itself.
  expect([...(broken[0]?.children ?? [])].map(({ className }) => className)).toEqual([
    'gut',
    'code',
    'behind',
    'why',
  ]);
  expect(broken[0]?.querySelector('.why')?.textContent).toBe('the value is not complete');

  const error = { offset: 1_234, reason: 'unexpected character', context: '}}' };
  const row = rowOf(errorLine('7', error, true));
  expect(actionsOf(row)).toEqual(['reopen']);
  expect(codeOf(row)).toBe(`${records.syntaxError(1234, 'unexpected character')}${sidebar.reopenJsonl}}}`);
});

/** The rows of a record with a filter that looks for these texts. */
function markedRows(record: ViewRecord, isOpen: boolean, ...texts: string[]): HTMLElement[] {
  const highlights = texts.map((text) => ({ kind: 'text', text, ignoreCase: false }) as const);
  return rowsWith(new Marks({ text: 'a filter', highlights, unindexed: [] }), record, isOpen);
}
/** The rows of a record with a search on. */
function searchedRows(record: ViewRecord, isOpen: boolean, search: string): HTMLElement[] {
  return rowsWith(new Marks({ text: '', search, highlights: [], unindexed: [] }), record, isOpen);
}
function rowsWith(marks: Marks, record: ViewRecord, isOpen: boolean): HTMLElement[] {
  const folds = Object.assign(new FoldState(), { expanded: isOpen, depth: 9 });
  const opened: Opened = { state: 'text', text: record.text, bytes: 1, cut: false };
  const source = {
    record,
    folds,
    isMember: record.key !== undefined,
    children: null,
    openWhole: 1_000,
    opened: () => opened,
  };
  return buildLines(source).map((line) => renderLine(line, record, false, marks));
}
const marksOf = (rows: HTMLElement[]) =>
  rows.flatMap((row) => [...row.querySelectorAll('mark')].map((mark) => mark.textContent));

it('names are not marked', () => {
  const record = recordOf('{"a":"an a","b":[1,true,null]}');
  for (const isOpen of [false, true]) {
    expect(marksOf(markedRows(record, isOpen, 'a', '1'))).toEqual(['a', 'a', '1']);
    expect(marksOf(markedRows(record, isOpen, 'true', 'null'))).toEqual(['true', 'null']);
  }
  expect(marksOf(markedRows(recordOf('{"a":', { valid: false }), false, 'a'))).toEqual(['a']);
});

it('the search marks names too', () => {
  const record = recordOf('{"a":"an a","b":[1,true,null]}');
  for (const isOpen of [false, true]) {
    expect(marksOf(searchedRows(record, isOpen, 'A'))).toEqual(['a', 'a', 'a']);
    expect(marksOf(searchedRows(record, isOpen, 'NULL'))).toEqual(['null']);
  }
  expect(marksOf(searchedRows(recordOf('{"a":', { valid: false }), false, '"A"'))).toEqual(['"a"']);
});

it('the search marks the key of a member', () => {
  const keyMarks = (rows: HTMLElement[]) => rows.map((row) => marksOf([row]).length);
  const nameOf = (rows: HTMLElement[]) => rows[0]?.querySelector('.k');
  for (const [text, facts] of [
    ['{"a":1}', {}],
    ['[1,2]', {}],
    ['"text"', {}],
    ['7', {}],
    ['{}', {}],
    ['[1,2', { cut: true, bytes: 5_000 }],
    ['{"a":', { valid: false, reason: 'cut' }],
  ] as const) {
    const record = recordOf(text, { ...facts, key: 'user_42' });
    for (const isOpen of [false, true]) {
      const rows = searchedRows(record, isOpen, 'USER_4');
      expect(keyMarks(rows).reduce((sum, one) => sum + one)).toBe(1);
      expect(nameOf(rows)?.innerHTML).toBe('"<mark>user_4</mark>2"');
      // What was found is on the screen, so the right of the row says nothing.
      expect(rows[0]?.querySelector('.found-at')).toBeNull();
    }
  }
  // As in the names inside: only the search is marked, and not the filter.
  expect(marksOf(markedRows(recordOf('1', { key: 'user_42' }), false, 'user'))).toEqual([]);
  // The key and the value, in one row.
  expect(marksOf(searchedRows(recordOf('["x user"]', { key: 'user' }), false, 'user'))).toEqual([
    'user',
    'user',
  ]);
  // A key is found as it stands on the screen, and as text.
  const evil = '<img src=x>é';
  const [row] = searchedRows(recordOf('1', { key: evil }), false, evil.toUpperCase());
  expect(marksOf([row as HTMLElement])).toEqual([evil]);
  expect(row?.querySelector('img')).toBeNull();
});

it('in a key only what the program finds there is marked', () => {
  // It reads the escapes of a key once, and the quotes are no part of it.
  for (const [key, search, marked] of [
    ['a', '"', []],
    ['a', '"a"', []],
    ['say "hi"', '"', ['\\"', '\\"']],
    ['a\nb', 'A\nB', ['a\\nb']],
    ['a\nb', '\\n', []],
    ['a\\nb', '\\n', ['\\\\n']],
    ['a\\nb', '\n', []],
    ['café', 'É', ['é']],
    ['x'.repeat(5_000), '…', []],
  ] as const) {
    const [row] = searchedRows(recordOf('1', { key }), false, search);
    expect([key, search, marksOf([row as HTMLElement])]).toEqual([key, search, marked]);
  }
});

it('blanks between the parts of a closed row move no mark', () => {
  const text = ' { "a" :\t"b, a" , "c" : [ 1 , "a" ] }';
  expect(marksOf(searchedRows(recordOf(text), false, 'a'))).toEqual(['a', 'a', 'a']);
  // The blank inside of the place is not drawn.
  expect(marksOf(searchedRows(recordOf(text), false, '1 , "a"'))).toEqual(['1', ',', '"a"']);
});

it('a list to go into says what is in it', () => {
  const facts = { key: 'k', bytes: 5_000, cut: true };
  const [lazy] = searchedRows(recordOf('[1,{"a":"it timed out","b', facts), false, 'timed');
  expect(lazy?.classList.contains('k-lazy')).toBe(true);
  expect(lazy?.querySelector('.found-at')?.textContent).toBe('[1].a: it timed out');
  expect(marksOf([lazy as HTMLElement])).toEqual(['timed']);
});

it('a long text that was asked for in full is searched to its end', () => {
  const start = `"${'x'.repeat(100)}`;
  const record = recordOf(start, { cut: true, bytes: 5_000 });
  const folds = new FoldState();
  folds.showInFull(record.id, []);
  const text = `${start} needle"`;
  const marks = new Marks({ text: '', search: 'needle', highlights: [], unindexed: [] });
  const [line] = buildLines({
    ...{ record, folds, isMember: false, children: null, openWhole: 1_000 },
    opened: () => ({ state: 'text', text, bytes: 5_000, cut: false }),
  });
  expect(marksOf([renderLine(line as Line, record, false, marks)])).toEqual(['needle']);
});

describe('a search in one field', () => {
  const text =
    '{ "red":"red", "colour" : ["red", {"red":"Red"}], "items":[{"colour":"red","title":"a red one"}] }';
  const rows = (searchIn: SearchIn, search: string, isOpen: boolean, facts: Partial<ViewRecord> = {}) => {
    const marks = new Marks({ text: '', search, searchIn, highlights: [], unindexed: [] });
    return rowsWith(marks, recordOf(text, facts), isOpen);
  };

  it.each([false, true])('marks only the value of the field, open: %s', (isOpen) => {
    // Its keys are in its value, and its own name is not.
    expect(marksOf(rows({ path: 'colour' }, 'red', isOpen))).toEqual(['red', 'red', 'Red']);
    expect(marksOf(rows({ path: 'colour' }, 'colour', isOpen))).toEqual([]);
    expect(marksOf(rows({ path: 'items[*].title' }, 'RED', isOpen))).toEqual(['red']);
    expect(marksOf(rows({ path: 'items' }, 'title', isOpen))).toEqual(['title']);
    expect(marksOf(rows({ path: 'missing' }, 'red', isOpen))).toEqual([]);
  });

  it.each([false, true])('marks all of the value of a key, open: %s', (isOpen) => {
    const at = (key: string) => marksOf(rows({ key: 'shoes' }, 'red', isOpen, { key })).length;
    expect([at('shoes'), at('hats')]).toEqual([7, 0]);
    // The key itself stands before the value.
    expect(marksOf(rows({ key: 'red' }, 'red', isOpen, { key: 'red' }))).toHaveLength(7);
    expect(marksOf(rows({ path: 'items[*].title' }, 'red', isOpen, { key: 'red' }))).toEqual(['red']);
  });

  it('a place that goes out of the field is none', () => {
    expect(marksOf(rows({ path: 'items[*].colour' }, 'red","title', false))).toEqual([]);
  });

  it('a broken record has no fields', () => {
    const marks = new Marks({
      ...{ text: 'x', search: 'red', searchIn: { path: 'colour' }, highlights: [], unindexed: [] },
    });
    expect(marksOf(rowsWith(marks, recordOf('{"colour":"red"', { valid: false }), false))).toEqual([]);
  });

  it('the filter has its marks everywhere', () => {
    const highlights = [{ kind: 'text' as const, text: 'one', ignoreCase: false }];
    const both = { text: 'x', search: 'red', searchIn: { path: 'colour' }, highlights, unindexed: [] };
    for (const isOpen of [false, true]) {
      expect(marksOf(rowsWith(new Marks(both), recordOf(text), isOpen))).toEqual([
        'red',
        'red',
        'Red',
        'one',
      ]);
    }
  });

  it('the note of a list to go into is about the field', () => {
    const facts = { key: 'k', bytes: 5_000, cut: true };
    const marks = new Marks({
      ...{ text: '', search: 'timed', searchIn: { path: '.[*].b' }, highlights: [], unindexed: [] },
    });
    const record = recordOf('[1,{"a":"timed","b":"it timed out","c', facts);
    expect(rowsWith(marks, record, false)[0]?.querySelector('.found-at')?.textContent).toBe(
      '[1].b: it timed out',
    );
  });

  it('at most 1,000 places in all of its parts', () => {
    const record = recordOf(`{"a":[${Array.from({ length: 700 }, () => '{"b":"x x"}')}]}`);
    const marks = new Marks({
      ...{ text: '', search: 'x', searchIn: { path: 'a[*].b' }, highlights: [], unindexed: [] },
    });
    expect(marks.foundIn(record.text)).toHaveLength(1_000);
  });
});

it('at most 1,000 places in a row', () => {
  const record = recordOf(`{"a":"${'x '.repeat(900)}","b":"${'x '.repeat(900)}"}`);
  const marks = new Marks({ text: '', search: 'x', highlights: [], unindexed: [] });
  const [line] = buildLines({
    ...{ record, folds: new FoldState(), isMember: false, children: null, openWhole: 1_000 },
    opened: () => ({ state: 'text', text: record.text, bytes: 1, cut: false }),
  });
  expect(marksOf([renderLine(line as Line, record, true, marks)])).toHaveLength(1_000);
});

it('marks are text', () => {
  const evil = '<img src=x>';
  const [row] = markedRows(recordOf(JSON.stringify(`x${evil}y`)), false, evil);
  expect(marksOf([row as HTMLElement])).toEqual([evil]);
  expect(codeOf(row)).toBe(`"x${evil}y"`);
  expect(row?.querySelector('img')).toBeNull();
  // The value is still one to click on.
  expect(row?.querySelector('mark')?.closest('[data-path]')?.getAttribute('data-path')).toBe('[]');
  // A text that is cut keeps its sign, also when marks come later.
  const [cut] = markedRows(recordOf('{"a', { valid: false, cut: true }), false, 'a');
  expect(codeOf(cut)).toBe('{"a…');
});

/** The colour and the label of the bar of each row, and its number. */
const barsOf = (rows: readonly HTMLElement[]) =>
  rows.map((row) => {
    const bar = row.querySelector('.gut > .bar');
    return bar ? [bar.className.replace('bar ', ''), bar.getAttribute('aria-label')] : null;
  });
const all = () => Object.assign(new FoldState(), { depth: 9 });

it('the bars of an edited record', () => {
  const text = '{"a":{"b":[1,2]},"d":3}';
  const edited = (changed: ValuePath[]) => recordOf(text, { state: 'edited', changed });
  const bar = ['edited', 'Changed'];
  // Lines: { a b 0 1 ] } d }
  const open = (changed: ValuePath[]) => barsOf(rowsOf(edited(changed), true, undefined, all()));
  expect(open([['a', 'b', 1]])).toEqual([bar, null, null, null, bar, null, null, null, null]);
  expect(open([['a', 'b']])).toEqual([bar, null, bar, bar, bar, bar, null, null, null]);
  expect(open([[]])).toEqual(Array(9).fill(bar));
  expect(barsOf(rowsOf(edited([['a', 'b', 1]]), false))).toEqual([bar]);
  const row = rowsOf(edited([['a']]), false)[0];
  expect(row?.querySelector('.bar')?.getAttribute('role')).toBe('img');
  expect([numberOf(row), row?.className]).toEqual(['1,204,331', 'row k-compact']);
  // A record that nobody has touched has none.
  expect(barsOf(rowsOf(recordOf(text), true))).not.toContainEqual(bar);
});

it('new and deleted records', () => {
  const text = '{"a":1,"b":2}';
  const inserted = recordOf(text, { state: 'inserted', number: null, changed: [] });
  const added = rowsOf(inserted, true);
  expect(barsOf(added)).toEqual(Array(4).fill(['inserted', 'New record']));
  expect(added.map(numberOf)).toEqual(['new', '', '', '']);
  const deleted = rowsOf(recordOf(text, { state: 'deleted' }), true);
  expect(barsOf(deleted)).toEqual(Array(4).fill(['deleted', 'Deleted']));
  expect(deleted.map((row) => row.classList.contains('deleted'))).toEqual(Array(4).fill(true));
  expect(numberOf(deleted[0])).toBe('1,204,331');
  expect(added.some((row) => row.classList.contains('deleted'))).toBe(false);
  // The row of a syntax error stands behind it, and is no line of it.
  const error = rowOf(
    errorLine('7', { offset: 1, reason: 'x', context: 'y' }, true),
    recordOf(text, { state: 'deleted' }),
  );
  expect([error.classList.contains('deleted'), error.querySelector('.bar')]).toEqual([false, null]);
  // A new record that a bulk change has deleted has no number either; one that is not indexed waits for it.
  const both = recordOf(text, { state: 'deleted', number: null });
  expect(numberOf(rowsOf(both, false)[0])).toBe('new');
  expect(numberOf(rowsOf(recordOf(text, { state: 'edited', number: null, estimate: 7 }), false)[0])).toBe(
    '≈7',
  );
  expect(numberOf(rowsOf(recordOf(text, { number: null }), false)[0])).toBe('');
});

it('no longer matches', () => {
  const kept = rowsOf(recordOf('{"a":1}', { state: 'edited', changed: [['a']], kept: true }), true);
  const notes = kept.map((row) => row.querySelector<HTMLElement>('.stray'));
  expect(notes.map((note) => note?.textContent)).toEqual(['no longer matches', undefined, undefined]);
  expect(notes[0]?.title).toBe('Stays listed until the filter is applied again');
  // It stands beside the fault of a broken record.
  const broken = rowsOf(recordOf('{', { valid: false, reason: 'cut', kept: true }), false)[0];
  expect([...(broken?.children ?? [])].slice(2).map(({ className }) => className)).toEqual(['why', 'stray']);
});

it('states are text', () => {
  const evil = '<img src=x onerror=alert(1)>\u202e\u2066';
  const text = JSON.stringify({ [evil]: evil });
  for (const state of ['edited', 'inserted', 'deleted'] as const) {
    const record = recordOf(text, { state, changed: [[evil]], kept: true, key: evil });
    for (const row of [...rowsOf(record, true), ...rowsOf(record, false)]) {
      for (const element of [row, ...row.querySelectorAll('*')]) {
        expect(OURS).toContain(element.tagName);
        const names = element.getAttributeNames();
        expect(names.filter((name) => name.startsWith('on') || name === 'src')).toEqual([]);
      }
      expect(row.querySelector('.bar')?.getAttribute('aria-label') ?? '').not.toContain('img');
    }
  }
});

it('what can be done about a long text is not cut away with it', () => {
  const long = recordOf(`{"b":${JSON.stringify('x'.repeat(500))},"c":1}`);
  const folds = new FoldState();
  folds.expanded = true;
  const lines = buildLines({
    ...{ record: long, folds, isMember: false, children: null, openWhole: 1_000 },
    opened: () => ({ state: 'text', text: long.text, bytes: 1, cut: false }),
  });
  const draw = (wrap: boolean) => lines.map((line) => renderLine(line, long, wrap));
  const [, cut, short] = draw(false);
  // `.code` ends at the edge of the view, and so would what stands in it.
  expect([...(cut?.children ?? [])].map(({ className }) => className)).toEqual(['gut', 'code', 'behind']);
  expect([codeOf(cut), behindOf(cut)]).toEqual([`"b": "${'x'.repeat(400)},`, '… +100 BShow more']);
  expect(short?.querySelector('.behind')).toBeNull();
  // A wrapped line shows all of it, so that it stands there as a part of the text.
  const [, wrapped] = draw(true);
  expect(wrapped?.querySelector('.behind')).toBeNull();
  expect(codeOf(wrapped)).toBe(`"b": "${'x'.repeat(400)},… +100 BShow more`);
});
