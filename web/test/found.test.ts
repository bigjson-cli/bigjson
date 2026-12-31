// @vitest-environment happy-dom
// What the search finds in a record, and what a closed row says of it at its right.
import { readFile } from 'node:fs/promises';
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import { SAMPLE_FILES, type SampleList } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { AppliedFilter } from '../src/files.ts';
import { FoldState } from '../src/folds.ts';
import { around, type Found, foundIn } from '../src/found.ts';
import { buildLayout } from '../src/layout.ts';
import { buildLines, type Line } from '../src/lines.ts';
import { Marks, Search } from '../src/marks.ts';
import { mountPanels } from '../src/panels.ts';
import type { Highlight, ViewRecord } from '../src/protocol/index.ts';
import { renderLine, showFound } from '../src/render.ts';
import { Session } from '../src/session.ts';
import * as common from '../src/texts/common.ts';
import * as records from '../src/texts/records.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';
import { button } from './panels-page.ts';
import { drawn, fileOf, giveSizes, type Shown, showView } from './view.ts';

/** The parts of a text in which a search is found, as they are written. */
const partsOf = (text: string, search: string) =>
  new Search(search).placesIn(text).map(({ start, end }) => text.slice(start, end));

describe('the search', () => {
  // The table of `the_search_reads_as_the_user_does` in the core, `tests/search.rs`.
  const found: [search: string, text: string, marked: string][] = [
    ['TIMED', '{"msg":"it timed out"}', 'timed'],
    ['it TIMED', '{"msg":"it timed out"}', 'it timed'],
    ['a.c', '{"a":"xA.Cx"}', 'A.C'],
    ['(a|b)*', '{"a":"(a|b)*"}', '(a|b)*'],
    ['/x/', '{"a":"\\/x/"}', '\\/x/'],
    ['é', '{"a":"\\u00e9"}', '\\u00e9'],
    ['É', '{"a":"\\u00E9"}', '\\u00E9'],
    ['é', '{"a":"É"}', 'É'],
    ['café 😀!', '{"a":"Caf\\u00e9 \\ud83d\\ude00!"}', 'Caf\\u00e9 \\ud83d\\ude00!'],
    ['a\nb', '{"a":"a\\nb"}', 'a\\nb'],
    ['a\tB', '{"a":"a\\tb"}', 'a\\tb'],
    ['\b\f\r', '{"a":"\\b\\f\\r"}', '\\b\\f\\r'],
    ['say "hi"', '{"a":"say \\"hi\\""}', 'say \\"hi\\"'],
    ['C:\\new', '{"a":"C:\\\\new"}', 'C:\\\\new'],
    ['\ufffdx', '{"a":"\\ud83dx"}', '\\ud83dx'],
    ['a\\nb', '{"a":"a\\nb"}', 'a\\nb'],
    ['\\u00E9', '{"a":"\\u00e9"}', '\\u00e9'],
    ['12', '{"n":1234}', '12'],
    ['USER', '{"user_id":1}', 'user'],
    ['"n":1', '{"n":12}', '"n":1'],
    ['true', '{"ok":true}', 'true'],
    ['panic', 'Panic: at main.rs', 'Panic'],
    ['é', '{"a":"\\u00e9', '\\u00e9'],
    // `only_escapes_are_read`.
    ['"a\nb"', '"a\\nb"', '"a\\nb"'],
    ['\\u12\n', '\\u12\\n', '\\u12\\n'],
    ['\\users\n', '\\users\\n', '\\users\\n'],
    ['\\u12é4\n', '\\u12é4\\n', '\\u12é4\\n'],
    ['\\u+123\n', '\\u+123\\n', '\\u+123\\n'],
    ['aqb', 'a\\qb', 'a\\qb'],
    ['aéb', 'a\\éb', 'a\\éb'],
    ['a😀\n', 'a\\😀\\n', 'a\\😀\\n'],
    ['\n\\', '\\n\\', '\\n\\'],
    ['a\\nb', 'a\\\\nb', 'a\\\\nb'],
    ['a\\\nb', 'a\\\\\\nb', 'a\\\\\\nb'],
    ['\ufffd\ufffd😀\ufffd', '\\ud83d\\ud83d\\ud83d\\ude00\\ude00', '\\ud83d\\ud83d\\ud83d\\ude00\\ude00'],
    ['\ufffd\n\ufffd', '\\ud83d\\n\\ude00', '\\ud83d\\n\\ude00'],
  ];
  it.each(found)('%j is in %s', (search, text, marked) => {
    expect(partsOf(text, search)).toEqual([marked]);
  });

  it('what the program does not find is not marked', () => {
    for (const [search, text] of [
      ['a.c', '{"a":"abc"}'],
      ['msg == 1', '{"msg":1}'],
      ['/x/', '{"a":"x"}'],
      ['\\n\u00e9', '{"a":"\\n\\u00e9"}'], // not across the two texts
      ['n: 1', '{"n":1}'],
      ['a  b', '{"a":"a b"}'],
      [' b', '{"a":"ab"}'],
      ['ß', '{"a":"SS"}'],
      ['STRASSE', '{"a":"straße"}'],
      ['i', '"İ ı"'],
      ['Ã', 'a\\éb'],
      ['e', ''],
      ['  ', '{"a":"a  b"}'], // blanks alone are no search
      ['', '{"a":1}'],
    ] as const) {
      expect(partsOf(text, search)).toEqual([]);
    }
  });

  it('a search that nobody types is not looked for', () => {
    const most = 'a'.repeat(64 * 1024);
    expect(partsOf(most, most)).toEqual([most]);
    expect(partsOf(`${most}a`, `${most}a`)).toEqual([]);
  });

  it('a letter is each of its cases, as in an expression', () => {
    const wrong: string[] = [];
    let cased = 0;
    for (let code = 0x80; code <= 0x10ffff; code++) {
      if (code >= 0xd800 && code < 0xe000) continue;
      const letter = String.fromCodePoint(code);
      const lower = letter.toLowerCase();
      const upper = letter.toUpperCase();
      for (const other of new Set([lower, upper, upper.toLowerCase(), lower.toUpperCase()])) {
        if (other === letter || [...other].length !== 1) continue;
        cased += 1;
        const isSame = new RegExp(`^${other}$`, 'iu').test(letter);
        if (partsOf(letter, other).length > 0 !== isSame) wrong.push(`${letter} ${other}`);
      }
    }
    expect(cased).toBeGreaterThan(2_500);
    expect(wrong).toEqual([]);
    expect(partsOf('\u212a \u017f', 'k s')).toEqual(['\u212a \u017f']);
  }, 60_000);

  it('finds what the expression of the program finds', () => {
    // The two texts of the program, each with the place of every letter in the record.
    const read = (text: string): [letters: string[], places: number[]] => {
      const letters: string[] = [];
      const places: number[] = [];
      const parts = /\\u([\da-f]{4})|\\([^u])|(.)/gisu;
      for (const { 0: all, 1: unit, 2: sign, 3: other, index } of text.matchAll(parts)) {
        const low = letters.at(-1) ?? '';
        const letter = unit ? String.fromCharCode(Number.parseInt(unit, 16)) : (sign ?? other ?? '');
        if (/^[\udc00-\udfff]$/.test(letter) && /^[\ud800-\udbff]$/.test(low)) {
          letters[letters.length - 1] = low + letter;
        } else {
          letters.push(sign === 'n' ? '\n' : letter);
          places.push(index);
        }
        if (all === '') throw new Error('nothing was read');
      }
      const halves = letters.map((letter) => (/^[\ud800-\udfff]$/.test(letter) ? '\ufffd' : letter));
      return [halves, [...places, text.length]];
    };
    const marked = (text: string, search: string): boolean[] => {
      const pattern = search.replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&');
      const written = [...text];
      const starts = written.map((_, at) => written.slice(0, at).join('').length);
      const all = Array<boolean>(text.length).fill(false);
      for (const [letters, places] of [[written, [...starts, text.length]], read(text)] as const) {
        const joined = letters.join('');
        for (const { index, 0: hit } of joined.matchAll(new RegExp(pattern, 'giu'))) {
          const from = [...joined.slice(0, index)].length;
          all.fill(true, places[from], places[from + [...hit].length]);
        }
      }
      return all;
    };
    const pieces = [
      'a',
      'A',
      'é',
      'É',
      '\\u00e9',
      '\\n',
      '\n',
      '\\\\',
      '\\"',
      '\\ud83d\\ude00',
      '😀',
      '\\ud83d',
    ];
    let seed = 7;
    const pick = (most: number) => {
      seed = (seed * 48_271) % 2_147_483_647;
      return seed % most;
    };
    const some = (most: number) =>
      Array.from({ length: 1 + pick(most) }, () => pieces[pick(pieces.length)]).join('');
    let hits = 0;
    for (let round = 0; round < 20_000; round++) {
      const text = some(10);
      const search = pick(2) ? some(3) : read(some(3))[0].join('');
      if (search.trim() === '') continue;
      const all = Array<boolean>(text.length).fill(false);
      for (const { start, end } of new Search(search).placesIn(text)) all.fill(true, start, end);
      if (all.includes(true)) hits += 1;
      expect([text, search, all]).toEqual([text, search, marked(text, search)]);
    }
    expect(hits).toBeGreaterThan(3_500);
  }, 60_000);
});

/** Path, value, and what is marked of it. */
const told = (found: Found | null) =>
  found && [found.path, found.value, found.place && found.value?.slice(found.place.start, found.place.end)];

describe('the first place', () => {
  it('the first place', () => {
    const text = '{ "msg": "upstream Timed out", "user_id": 4211, "tags": ["a", {"deep": [null, "timed"]}] }';
    expect(told(foundIn(text, 'timed'))).toEqual([['msg'], 'upstream Timed out', 'Timed']);
    expect(told(foundIn(text, '21'))).toEqual([['user_id'], '4211', '21']);
    expect(told(foundIn(text, 'null'))).toEqual([['tags', 1, 'deep', 0], 'null', 'null']);
    expect(told(foundIn('[[1],[2,{"a b":[true]}]]', 'tru'))).toEqual([[1, 1, 'a b', 0], 'true', 'tru']);
    // A name alone: only the path.
    expect(told(foundIn(text, 'USER'))).toEqual([['user_id'], null, null]);
    expect(told(foundIn(text, 'deep'))).toEqual([['tags', 1, 'deep'], null, null]);
    expect(foundIn(text, 'nowhere')).toBeNull();
    expect(foundIn(text, ' ')).toBeNull();
    // A record that is one value.
    expect(told(foundIn('"a long text"', 'LONG'))).toEqual([[], 'a long text', 'long']);
  });

  it('a place across several parts', () => {
    const text = '{"level":"error","n":1}';
    expect(told(foundIn(text, '"level":"err'))).toEqual([['level'], '"error"', '"err']);
    expect(told(foundIn(text, 'error"'))).toEqual([['level'], '"error"', 'error"']);
    expect(told(foundIn(text, ',"n"'))).toEqual([['n'], null, null]);
    expect(told(foundIn('{"a":{"b":1}}', 'A":{"b"'))).toEqual([['a'], null, null]);
    expect(told(foundIn('{"a":[{}]}', '}]'))).toEqual([[], '{"a":[{}]}', '}]']);
  });

  it('an escape is marked', () => {
    expect(told(foundIn('{"a":"r\\u00e9sum\\u00e9"}', 'É'))).toEqual([
      ['a'],
      'r\\u00e9sum\\u00e9',
      '\\u00e9',
    ]);
    expect(told(foundIn('{"a":"one\\ntwo"}', 'e\nt'))).toEqual([['a'], 'one\\ntwo', 'e\\nt']);
    expect(told(foundIn('{"\\u00e9t\\u00e9":1}', 'été'))).toEqual([['été'], null, null]);
  });

  it('a broken record', () => {
    const text = '{"a":"timed out';
    expect(told(foundIn(text, 'timed', true))).toEqual([[], text, 'timed']);
    // One that was cut by the server is not broken.
    expect(told(foundIn(text, 'timed'))).toEqual([['a'], 'timed out', 'timed']);
  });

  it('a text is cut around the place', () => {
    const long = `${'x'.repeat(1_000)}needle${'y'.repeat(1_000)}`;
    const cut = around(long, { start: 1_000, end: 1_006 });
    expect([cut.before, cut.marked]).toEqual(['…xxxxxxxx', 'needle']);
    expect(cut.behind).toBe(`${'y'.repeat(200)}…`);
    expect(around('a needle', { start: 2, end: 8 })).toEqual({ before: 'a ', marked: 'needle', behind: '' });
    // The sign takes the room of the one letter that it would stand for.
    expect(around('123456789needle', { start: 9, end: 15 }).before).toBe('123456789');
    // No half of a pair, on any side.
    const faces = around(`${'😀'.repeat(10)}a${'😀'.repeat(200)}`, { start: 20, end: 21 });
    expect(faces.before).toBe('…😀😀😀😀');
    expect(around(`😀😀😀😀😀😀1234567a${'b'.repeat(9)}`, { start: 19, end: 20 }).before).toBe('…😀1234567');
    expect(around(`a1${'😀'.repeat(200)}`, { start: 0, end: 1 }).behind.at(-1)).toBe('…');
    expect(around(`a1${'😀'.repeat(200)}`, { start: 0, end: 1 }).behind).not.toMatch(/[\ud800-\udbff]…$/);
    // A long place shows its start.
    const all = around('z'.repeat(1_000), { start: 0, end: 1_000 });
    expect([all.before, all.marked.length, all.behind]).toEqual(['', 200, '…']);
  });
});

// ------------------------------------------------------------------ on the page

const open: Shown[] = [];
/** The letters have this width, and the marks nothing else: `Range` in happy-dom has no size. */
const LETTER = 8;
let gutter = 60;
let screenWidth = 800;

beforeEach(() => {
  giveSizes();
  screenWidth = 800;
  gutter = 60;
  const box = (left: number, right: number) => ({ left, right, width: right - left, height: 22, top: 0 });
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => screenWidth);
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(() => gutter);
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    // What stands at the right takes 45 percent, and the code what is left.
    const note = this.parentElement?.querySelector(':scope > .found-at');
    const shown = note && this.classList.contains('code') ? 0.55 * screenWidth : screenWidth;
    return box(gutter, shown) as DOMRect;
  });
  vi.spyOn(Range.prototype, 'getBoundingClientRect').mockImplementation(function (this: Range) {
    const code = this.startContainer.parentElement?.closest('.code') as Element;
    const before = document.createRange();
    before.setStart(code, 0);
    before.setEnd(this.startContainer, this.startOffset);
    const left = gutter + LETTER * before.toString().length;
    return box(left, left + LETTER * this.toString().length) as DOMRect;
  });
});
afterEach(() => {
  for (const { client } of open.splice(0)) client.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const icontains = (text: string): Highlight => ({ kind: 'text', text, ignoreCase: true });

/** The records that a search lists. With `filter` all of them, as if the server had given these highlights. */
async function searched(
  texts: string[],
  search: string,
  more: { filter?: Highlight[]; valid?: boolean; wrap?: boolean; expanded?: boolean } = {},
) {
  const { filter, valid = true, wrap = false, expanded = false } = more;
  const shown = await showView({ samples: [fileOf(texts, valid)] });
  open.push(shown);
  await drawn(shown);
  const { session, view } = shown;
  session.look.wrap = wrap;
  const place = shown.place();
  place.folds.expanded = expanded;
  const [before] = shown.rows();
  if (filter) {
    const highlights = [icontains(search), ...filter];
    Object.assign(place, { filter: { text: '', search, highlights, unindexed: [] } satisfies AppliedFilter });
    view.show(place);
  } else expect(await session.setSearch(search, { isNow: true })).toBe(true);
  await until(() => !before?.isConnected, 'the new rows');
  await drawn(shown);
  const right = (row = 0) => shown.rows()[row]?.querySelector<HTMLElement>('.found-at') ?? null;
  return {
    ...shown,
    right,
    /** The marked parts of the code of a row. */
    marks: (row = 0) =>
      [...(shown.rows()[row]?.querySelectorAll('.code mark') ?? [])].map(({ textContent }) => textContent),
  };
}

const wide = 'x'.repeat(200);

describe('in the rows', () => {
  it('names, values and signs are marked', async () => {
    const { marks, right, rows } = await searched(['{"a":7}', '{"error":"an error","n":[17]}'], 'ERROR');
    expect(rows()).toHaveLength(1);
    expect(marks()).toEqual(['error', 'error']);
    expect(right()).toBeNull();
    const across = await searched(['{"a":"b","c":1}'], '"a":"b"');
    expect(across.marks()).toEqual(['"a"', ':', '"b"']);
    // The program sends a row without the blanks around its signs, so nobody can say where this is.
    expect((await searched(['{"a": "b"}'], '"a": "b"')).marks()).toEqual([]);
  });

  it('every row that is listed says where', async () => {
    const content = SAMPLE_FILES[0]?.content as SampleList;
    const events = Array.from({ length: 500 }, (_, at) => content.make(at).text);
    for (const search of ['post', 'USERS/ME', ':5', '"level":"warn"']) {
      const shown = await showView({ samples: [fileOf(events)] });
      open.push(shown);
      await drawn(shown);
      const [before] = shown.rows();
      await shown.session.setSearch(search, { isNow: true });
      await until(() => !before?.isConnected, 'the new rows');
      await drawn(shown);
      expect(shown.rows().length).toBeGreaterThan(5);
      for (const row of shown.rows())
        expect([search, row.querySelector('mark') !== null]).toEqual([search, true]);
    }
  });

  it('an open record is marked too, and has nothing at the right', async () => {
    const record = `{"${wide}":1,"error":{"e":"\\u00e9 ERROR"}}`;
    const { rows, right } = await searched([record], 'error', { expanded: true });
    expect([...document.querySelectorAll('.code mark')].map(({ textContent }) => textContent)).toEqual([
      'error',
      'ERROR',
    ]);
    expect(rows().length).toBeGreaterThan(3);
    expect(right()).toBeNull();
    expect(document.querySelector('.found-at')).toBeNull();
  });

  it('marks of search and filter', async () => {
    const filter = [icontains('out of'), icontains('time')];
    const { marks } = await searched(['{"time":"it ran out of time \\u00e9"}'], 'ran out', { filter });
    // One over the other is one mark. The filter still leaves names alone.
    expect(marks()).toEqual(['ran out of', 'time']);
    // The text of the server for the search is not looked for in lower case: `İ` is not found.
    expect((await searched(['{"a":"İ i"}'], 'i')).marks()).toEqual(['i']);
    // One that the server does not give for the search is that of the filter.
    const only = new Marks({ text: 'a', search: 'b', highlights: [icontains('a')], unindexed: [] });
    const element = document.createElement('span');
    only.put(element, 'a b c', only.newLine());
    expect([...element.querySelectorAll('mark')].map(({ textContent }) => textContent)).toEqual(['a', 'b']);
    // The same text in the filter counts for itself.
    expect((await searched(['{"a":"İ i"}'], 'i', { filter: [icontains('i')] })).marks()).toEqual(['İ', 'i']);
    expect((await searched(['{"a":"\\u00e9"}'], 'é')).marks()).toEqual(['\\u00e9']);
  });

  it('only when it is cut away', async () => {
    const at = (letters: number) => `{"a":"${'x'.repeat(letters)}needle"}`;
    // 740 pixels of code, of which the last 56 fade: 85 letters, 6 before the text.
    const { right } = await searched([at(73), at(74), at(1_000)], 'needle');
    expect(right(0)).toBeNull();
    expect(right(1)?.textContent).toBe('a: …xxxxxxxxneedle');
    expect(right(2)?.querySelector('mark')?.textContent).toBe('needle'); // its letters are not drawn at all
  });

  it('the sign for the rest is no part of the text', async () => {
    // The 700 letters that are drawn end where the place begins.
    const { right, marks } = await searched([`{"a":"${'x'.repeat(694)}needle"}`], 'needle');
    expect(marks()).toEqual([]);
    expect(right()).not.toBeNull();
  });

  it('a long place is seen when its start is', async () => {
    // It begins 76 pixels before the fade, and goes on far behind it.
    const long = 'n'.repeat(40);
    const { right } = await searched([`{"a":"${'x'.repeat(70)}${long}"}`], long);
    expect(right()).toBeNull();
  });

  it('a broken row has no fade', async () => {
    const at = (letters: number) => `{"a":"${'x'.repeat(letters)}needle`;
    const { right } = await searched([at(78), at(80)], 'needle', { valid: false });
    expect([right(0), right(1)?.textContent]).toEqual([null, '…xxxxxxxxneedle']);
    expect((await searched([`${at(78)}"}`], 'needle')).right()).not.toBeNull();
  });

  it('wider numbers in the gutter push the code away', async () => {
    const { right, rows } = await searched([`{"a":"${'x'.repeat(70)}needle"}`], 'needle');
    expect(right()).toBeNull();
    gutter = 120;
    showFound(rows()[0]?.parentElement as HTMLElement);
    expect(right()).not.toBeNull();
  });

  it('a short value asks for no more room than it has', async () => {
    const { right } = await searched([`{"n":"${wide}","a":"ab"}`], 'ab');
    const part = right()?.querySelector<HTMLElement>('.part');
    expect(part?.style.getPropertyValue('--letters')).toBe('2');
  });

  it('a broken record that is open, and a view that is hidden', () => {
    const text = `{"a":"${wide}needle`;
    const record = { id: '1', at: 0, number: 1, bytes: 9_000, valid: false, text, cut: true } as ViewRecord;
    const marks = new Marks({ text: '', search: 'needle', highlights: [], unindexed: [] });
    const shown = (isOpen: boolean) => {
      const folds = new FoldState();
      folds.expanded = isOpen;
      const opened = () => ({ state: 'text' as const, text, bytes: 9_000, cut: false });
      const [line] = buildLines({ record, folds, isMember: false, children: null, openWhole: 1_000, opened });
      const host = document.createElement('div');
      host.append(renderLine(line as Line, record, false, marks));
      return host;
    };
    const hasRight = (host: HTMLElement) => {
      showFound(host);
      return host.querySelector('.found-at') !== null;
    };
    expect(hasRight(shown(true))).toBe(false);
    const closed = shown(false);
    screenWidth = 0;
    expect(hasRight(closed)).toBe(false);
    screenWidth = 800;
    expect(hasRight(closed)).toBe(true);
  });

  it('the first place counts, not a later one', async () => {
    const { right } = await searched([`{"needle":"${wide}needle"}`], 'needle');
    expect(right()).toBeNull();
  });

  it('the key of a member is the first place, and shows when it is cut away', () => {
    const note = (key: string, text: string, search: string) => {
      const record = { id: '1', at: 0, number: 1, bytes: 9, valid: true, text, key } as ViewRecord;
      const marks = new Marks({ text: '', search, highlights: [], unindexed: [] });
      const folds = new FoldState();
      const opened = () => ({ state: 'text' as const, text, bytes: 9, cut: false });
      const [line] = buildLines({ record, folds, isMember: true, children: null, openWhole: 1_000, opened });
      const host = document.createElement('div');
      host.append(renderLine(line as Line, record, false, marks));
      showFound(host);
      return host.querySelector<HTMLElement>('.found-at');
    };
    // The value has it too, far behind the edge. The key is to be seen.
    expect(note('needle', `{"a":"${wide}needle"}`, 'needle')).toBeNull();
    const cut = note(`${wide}needle`, '1', 'NEEDLE');
    expect(cut?.textContent).toBe('…xxxxxxxxneedle');
    expect(cut?.querySelector('mark')?.textContent).toBe('needle');
    expect(cut?.getAttribute('aria-label')).toBe('Found at …xxxxxxxxneedle');
    // In the value alone it is as in a list.
    expect(note('key', `{"a":"${wide}needle"}`, 'needle')?.textContent).toBe('a: …xxxxxxxxneedle');
  });

  it('a name alone shows the path', async () => {
    const { right } = await searched([`{"a":{"b":"${wide}","user_id":1}}`], 'USER');
    expect(right()?.textContent).toBe('a.user_id');
    expect(right()?.querySelector('mark')?.textContent).toBe('user');
    expect(right()?.getAttribute('aria-label')).toBe('Found at a.user_id');
  });

  it('of a search that stands twice in the path the end is marked', async () => {
    const { right } = await searched([`{"n":"${wide}","user":{"x":1},"user_user":1}`], 'user_user');
    expect(right()?.querySelector('mark')?.textContent).toBe('user_user');
    const twice = await searched([`{"n":"${wide}","user_user":1}`], 'user');
    expect(twice.right()?.querySelector('mark')?.previousSibling?.textContent).toBe('user_');
  });

  it('a broken record shows it beside its reason', async () => {
    const { rows, right, marks } = await searched([`{"a":"${wide}needle`], 'needle', { valid: false });
    expect(right()?.textContent).toBe('…xxxxxxxxneedle');
    expect(right()?.getAttribute('aria-label')).toBe('Found: …xxxxxxxxneedle');
    expect(marks()).toEqual(['needle']);
    const beside = [...(rows()[0]?.children ?? [])].map(({ className }) => className);
    expect(beside).toEqual(['gut', 'code', 'why found-at', 'why']);
  });

  it('a long text', async () => {
    const { right } = await searched([`"${'x'.repeat(500)}needle"`], 'needle');
    expect(right()?.textContent).toBe('…xxxxxxxxneedle');
  });

  it('the place is behind what was sent', async () => {
    const { rows, right, backend, marks } = await searched([`{"a":"${'x'.repeat(9_000)}needle"}`], 'needle');
    expect(rows()).toHaveLength(1);
    expect(marks()).toEqual([]);
    expect(right()).toBeNull();
    expect(JSON.stringify(backend.sent ?? [])).not.toContain('record.get');
  });

  it('a record of 1 MB', async () => {
    const { right } = await searched(
      [`{"a":"${'x'.repeat(2_000)}needle${'y'.repeat(1_000_000)}"}`],
      'needle',
    );
    const note = right() as HTMLElement;
    expect(note.textContent.length).toBeLessThan(300);
    expect(note.textContent.startsWith('a: …xxxxxxxxneedleyyy')).toBe(true);
    // The sign, 8 letters before it, 6 of the mark, and 2 for wide ones.
    const part = note.querySelector<HTMLElement>('.part');
    expect(part?.style.getPropertyValue('--letters')).toBe('17');
  });

  it('a long path', async () => {
    const name = 'n'.repeat(2_000);
    const { right } = await searched([`{"${name}":{"needle":1,"v":"x"}}`], 'needle');
    expect(right()?.textContent).toBe('…nnnnnnn.needle');
    const value = await searched([`{"${name}":"needle"}`], 'needle');
    expect(value.right()?.querySelector('.path')?.textContent).toHaveLength(201);
    expect(value.right()?.querySelector('mark')?.textContent).toBe('needle');
  });

  it('a view of another width', async () => {
    const { right, resize } = await searched([`{"a":"${'x'.repeat(80)}needle"}`], 'needle');
    expect(right()).not.toBeNull();
    const change = async (width: number) => {
      screenWidth = width;
      resize({});
      await vi.waitFor(() => expect(right() === null).toBe(width > 800));
    };
    await change(1_000);
    await change(700);
    await change(1_000);
    expect(document.querySelectorAll('.found-at')).toHaveLength(0);
  });

  it('a wrapped row shows all of its text', async () => {
    const { right, marks } = await searched([`{"a":"${'x'.repeat(2_000)}needle"}`], 'needle', { wrap: true });
    expect(marks()).toEqual(['needle']);
    expect(right()).toBeNull();
  });

  it('a row is measured once', async () => {
    const { session, right } = await searched([`{"a":"${wide}needle"}`, '{"a":"needle"}'], 'needle');
    expect(right()).not.toBeNull();
    const measured = vi.mocked(Range.prototype.getBoundingClientRect);
    expect(measured).toHaveBeenCalled();
    measured.mockClear();
    const { wheel } = open.at(-1) as Shown;
    wheel(5);
    session.emit('look');
    await new Promise((done) => setTimeout(done, 50));
    expect(measured).not.toHaveBeenCalled();
  });

  it('a reader hears it', async () => {
    const long = `${'x'.repeat(100)} upstream timed out`;
    const { right } = await searched([`{"n":"${wide}","msg":"upstream timed out","a":"${long}"}`], 'TIMED');
    expect([right()?.getAttribute('role'), right()?.getAttribute('aria-label')]).toEqual([
      'img',
      'Found at msg: upstream timed out',
    ]);
  });

  it('it is not copied', async () => {
    const css = await readFile('src/styles/data.css', 'utf8');
    const rule = /\n\.why \{([^}]*)\}/.exec(css)?.[1];
    expect(rule).toContain('user-select: none');
    expect(rule).toContain('max-width: 45%');
    const { right } = await searched([`{"a":"${wide}needle"}`], 'needle');
    expect(right()?.classList.contains('why')).toBe(true);
    expect(right()?.querySelector('[data-path], [data-act]')).toBeNull();
  });

  it('the menu copies the record and not the place', async () => {
    buildLayout(document.body);
    const text = `{"a":"${wide}needle"}`;
    const client = testClient(new TestBackend(new DemoServer({ samples: [fileOf([text])] })));
    onTestFinished(() => {
      client.close();
      document.body.replaceChildren();
    });
    const session = new Session(client);
    session.attach(mountDataView($('viewport'), session));
    mountPanels(session);
    await session.start();
    await session.setSearch('needle', { isNow: true });
    await until(() => document.querySelector('.found-at') !== null, 'the place');
    const copied: (string | Promise<string>)[] = [];
    vi.spyOn(session, 'copyText').mockImplementation(async (what) => void copied.push(what));
    document.querySelector<HTMLElement>('.found-at mark')?.click();
    await settle();
    button(common.more, document.querySelector('.row-actions') as HTMLElement).click();
    const items = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
    items.find((item) => item.querySelector('.text')?.textContent === records.copyRecord)?.click();
    // The demo server fills its records up with blanks.
    expect((await Promise.all(copied)).map((one) => one.trimEnd())).toEqual([text]);
  });

  it('what was found is text', async () => {
    const evil = '<img src=x onerror=alert(1)>';
    const text = JSON.stringify({ a: wide, [evil]: `${evil} needle` });
    const { right } = await searched([text], 'needle');
    expect(right()?.querySelector('img')).toBeNull();
    expect(right()?.querySelector('.path')?.textContent).toBe(`.${JSON.stringify(evil)}`);
  });
});
