// @vitest-environment happy-dom
// Lines as elements.
import { expect, it } from 'vitest';
import { FoldState } from '../src/folds.ts';
import { buildLines, errorLine, type Line } from '../src/lines.ts';
import { Marks } from '../src/marks.ts';
import type { ViewRecord } from '../src/protocol/index.ts';
import { renderLine } from '../src/render.ts';
import source from '../src/render.ts?raw';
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
  expect(codeOf(open[2])).toBe(`"b": "${'x'.repeat(400)}… +100 BShow more`);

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
  expect(codeOf(parts[4])).toBe('Zoom in to see all');

  const cut: Opened = { state: 'text', text: '{"a', bytes: 2_000_000, cut: true };
  const broken = rowsOf(
    recordOf('{"a', { valid: false, reason: 'the value is not complete', cut: true }),
    true,
    cut,
  );
  expect(broken.map(actionsOf)).toEqual([['fold', 'copy']]);
  expect(codeOf(broken[0])).toBe('{"a…2.0 MBCopy value');
  expect(broken[0]?.querySelector('.why')?.textContent).toBe('the value is not complete');

  const error = { offset: 1_234, reason: 'unexpected character', context: '}}' };
  const row = rowOf(errorLine('7', error, true));
  expect(actionsOf(row)).toEqual(['reopen']);
  expect(codeOf(row)).toBe('Syntax error at byte 1,234: unexpected characterReopen as JSONL}}');
});

/** The rows of a record with a filter that looks for these texts. */
function markedRows(record: ViewRecord, isOpen: boolean, ...texts: string[]): HTMLElement[] {
  const highlights = texts.map((text) => ({ kind: 'text', text, ignoreCase: false }) as const);
  const marks = new Marks({ text: 'a filter', highlights, unindexed: [] });
  const folds = new FoldState();
  folds.expanded = isOpen;
  const opened: Opened = { state: 'text', text: record.text, bytes: 1, cut: false };
  const source = { record, folds, isMember: false, children: null, openWhole: 1_000, opened: () => opened };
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
