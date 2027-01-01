// @vitest-environment happy-dom
// A click on a line does what its arrow does, and a double click edits the value of the first click.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import { keyOf } from '../src/folds.ts';
import { buildLayout } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
import type { ValuePath } from '../src/protocol/index.ts';
import { Session } from '../src/session.ts';
import * as editing from '../src/texts/editing.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

const open: Session[] = [];
afterEach(() => {
  getSelection()?.removeAllRanges();
  closePages();
  for (const { client } of open.splice(0)) client.close();
});

const TEXTS = [
  '{"level":"error","n":12,"user":{"id":7,"at":{"x":{"y":5}}},"tags":["a",1],"none":[]}',
  '{"n":1,"level":"info"}',
  '17',
  '{"a":1,"b":2,"a":3}',
  ...Array.from({ length: 60 }, (_, n) => `{"n":${n},"level":"info"}`),
];

async function show(texts: readonly string[] | SampleFile[] = TEXTS, options: DemoOptions = {}) {
  vi.unstubAllGlobals();
  giveSizes();
  document.body.replaceChildren();
  const samples = typeof texts[0] === 'string' ? [fileOf(texts as string[])] : (texts as SampleFile[]);
  const backend = new TestBackend(new DemoServer({ samples, sessions: [], ...options }));
  buildLayout(document.body);
  const session = new Session(testClient(backend));
  open.push(session);
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  const notices: (string | null)[] = [];
  session.on('notice', () => notices.push(session.notice));
  await session.start();
  const viewport = $('viewport');
  const rows = () => [...viewport.querySelectorAll<HTMLElement>('.flow .row')];
  await until(() => rows().length > 0, 'the rows');
  await settle();
  const fire = (type: string, element: Element, init: MouseEventInit = {}) =>
    element.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, detail: 1, ...init }));
  /** One press of a series, as the browser tells of it. */
  const press = (element: Element, detail = 1, init: MouseEventInit = {}) => {
    for (const type of ['mousedown', 'mouseup', 'click']) fire(type, element, { detail, ...init });
    if (detail === 2) fire('dblclick', element, { detail, ...init });
  };
  const textOf = (row: number) => rows()[row]?.querySelector('.code')?.textContent;
  return {
    ...{ session, backend, viewport, rows, fire, press, textOf, notices },
    row: (at: number) => rows()[at] as HTMLElement,
    part: (row: number, path: ValuePath, at = 0) =>
      rows()[row]?.querySelectorAll<HTMLElement>(`[data-path='${keyOf(path)}']`)[at] as HTMLElement,
    num: (row: number) => rows()[row]?.querySelector('.num') as HTMLElement,
    current: () => viewport.querySelector('.flow .row.current .code')?.textContent,
    currentLine: () => session.place?.current,
    input: () => viewport.querySelector<HTMLInputElement>('.value-input'),
    /** Two presses at one place: under the second one stands `second`. */
    twice: async (first: Element, second: () => Element) => {
      press(first);
      await settle();
      press(second(), 2);
      await settle();
    },
    click: async (element: Element, init: MouseEventInit = {}) => {
      press(element, 1, init);
      await settle();
    },
  };
}

describe('a click on a line', () => {
  it('expands a closed record and collapses an open one, and makes it the current line', async () => {
    const page = await show();
    await page.click(page.num(1));
    expect([0, 1, 2, 3].map(page.textOf)).toEqual([
      TEXTS[0]?.replaceAll(' ', ''),
      '{',
      '"n": 1,',
      '"level": "info"',
    ]);
    expect(page.current()).toBe('{');
    await page.click(page.row(1));
    expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
    expect(page.current()).toBe('{"n":1,"level":"info"}');
  });

  it('does it for a list or an object inside of a record, too', async () => {
    const page = await show();
    await page.click(page.num(0));
    const at = page.rows().findIndex((row) => row.textContent?.includes('"at"'));
    expect(page.textOf(at)).toBe('"at": {…}1 key');
    await page.click(page.row(at).querySelector('.k') as Element);
    expect(page.textOf(at)).toBe('"at": {');
    expect(page.current()).toBe('"at": {');
    await page.click(page.row(at));
    expect(page.textOf(at)).toBe('"at": {…}1 key');
  });

  it('only makes a line without an arrow the current one', async () => {
    const page = await show();
    await page.click(page.num(1));
    const before = page.rows().map((row) => row.textContent);
    for (const at of [2, 4, 5]) {
      await page.click(page.row(at));
      expect(page.currentLine()?.key).toBe(page.session.view.lineAt(page.row(at))?.key);
      expect(page.rows().map((row) => row.textContent)).toEqual(before);
    }
  });

  it('with Alt expands nothing: that is for the arrow alone', async () => {
    const page = await show();
    await page.click(page.num(1), { altKey: true });
    expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
    expect(page.current()).toBe('{"n":1,"level":"info"}');
  });

  it('does nothing twice on the arrow', async () => {
    const page = await show();
    await page.click(page.row(1).querySelector('.fold') as Element);
    expect(page.textOf(1)).toBe('{');
    await page.click(page.row(1).querySelector('.fold') as Element);
    expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
  });

  it('zooms into a list that is too large to expand in its place', async () => {
    const big = `{"small":1,"big":[${Array.from({ length: 40_000 }, (_, n) => `"item number ${n} of them"`).join()}]}`;
    const sample: SampleFile = { ...fileOf([big]), kind: 'json', name: 'one.json' };
    const page = await show([sample]);
    const line = () =>
      page.rows().find((row) => row.classList.contains('k-lazy') || row.classList.contains('k-stub'));
    if (!line()) await page.click(page.num(0));
    await until(() => line() !== undefined, 'the large list');
    await page.click(line()?.querySelector('.k') as Element);
    await until(() => page.session.place?.path.length !== 0, 'the list');
    expect(page.session.place?.path).toContain('big');
  });
});

describe('the current line after a click on a value of a closed record', () => {
  it.each<[string, ValuePath, string]>([
    ['a value', ['n'], '"n": 12,'],
    ['a value inside', ['user', 'id'], '"id": 7,'],
    ['an item', ['tags', 1], '1'],
    ['the bracket of a list', ['tags'], '"tags": ['],
    ['a value that is not among the lines', ['user', 'at', 'x', 'y'], '{'],
  ])('is that of %s', async (_, path, text) => {
    const page = await show();
    await page.click(page.part(0, path));
    expect(page.textOf(0)).toBe('{');
    expect(page.current()).toBe(text);
  });

  it('is that of the one that was clicked, when a name is there twice', async () => {
    const page = await show();
    await page.click(page.part(3, ['a'], 0));
    expect(page.current()).toBe('"a": 1,');
    await page.click(page.row(3));
    await page.click(page.part(3, ['a'], 1));
    expect(page.current()).toBe('"a": 3');
  });

  it('is the head when that line is below the screen, and nothing is scrolled', async () => {
    const long = `{${Array.from({ length: 50 }, (_, n) => `"f${n}":${n}`).join()}}`;
    const page = await show([TEXTS[1] as string, long, ...TEXTS]);
    await page.click(page.part(1, ['f40']));
    expect(page.textOf(0)).toBe(TEXTS[1]);
    expect(page.current()).toBe('{');
    // Also when its row is drawn already, just below the screen of 20 lines.
    await page.click(page.row(1));
    await page.click(page.part(1, ['f19']));
    expect(page.rows().some((row) => row.textContent?.includes('"f19": 19'))).toBe(true);
    expect(page.current()).toBe('{');
  });
});

describe('a double click', () => {
  it('on a value of a closed record edits it in its own line, whatever stands under the pointer then', async () => {
    const page = await show();
    await page.twice(page.part(0, ['user', 'id']), () => page.part(1, ['level']) ?? page.row(1));
    expect(page.input()?.value).toBe('7');
    expect(page.current()).toBe('"id": 7,');
    expect(page.viewport.querySelector('.covered')?.closest('.row')).toBe(
      page.viewport.querySelector('.row.current'),
    );
  });

  it('opens what the value is in', async () => {
    const page = await show();
    await page.twice(page.part(0, ['user', 'at', 'x', 'y']), () => page.row(0));
    expect(page.input()?.value).toBe('5');
    expect(page.current()).toBe('"y": 5');
  });

  it('brings a value below the screen into sight', async () => {
    const long = `{${Array.from({ length: 50 }, (_, n) => `"f${n}":${n}`).join()}}`;
    const page = await show([long, ...TEXTS]);
    await page.twice(page.part(0, ['f40']), () => page.row(0));
    expect(page.input()?.value).toBe('40');
    expect(page.current()).toBe('"f40": 40,');
    expect(page.input()?.classList.contains('away')).toBe(false);
  });

  it('on a bracket, the number or beside the text is one click', async () => {
    const page = await show();
    for (const first of [() => page.part(1, []), () => page.num(1), () => page.row(1)]) {
      await page.twice(first(), () => page.row(1));
      expect(page.textOf(1)).toBe('{');
      expect(page.input()).toBeNull();
      await page.twice(page.row(1), () => page.part(1, ['n']));
      expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
      expect(page.input()).toBeNull();
    }
  });

  it('does not press the arrow that has come under the pointer', async () => {
    const page = await show();
    await page.twice(page.num(1), () => page.row(1).querySelector('.fold') as Element);
    expect(page.textOf(1)).toBe('{');
    await page.twice(page.part(0, ['n']), () => page.row(0).querySelector('.fold') as Element);
    expect(page.textOf(0)).toBe('{');
    expect(page.input()?.value).toBe('12');
  });

  it('edits the value of the first click also when the rows have moved by it', async () => {
    const page = await show();
    await page.click(page.num(1));
    await page.twice(page.part(2, ['n']), () => page.part(3, ['level']));
    expect(page.input()?.value).toBe('1');
  });

  it('on a value in an open record draws nothing anew before the field is there', async () => {
    const page = await show();
    await page.click(page.num(1));
    const before = page.rows();
    const value = page.part(2, ['n']);
    await page.twice(value, () => value);
    expect(page.input()?.value).toBe('1');
    expect(page.rows()).toEqual(before);
  });

  it('on a record that is a value alone edits it', async () => {
    const page = await show();
    await page.twice(page.part(2, []), () => page.part(2, []));
    expect(page.input()?.value).toBe('17');
  });

  it('of three and more clicks is the last that does something', async () => {
    const page = await show();
    await page.twice(page.part(1, ['n']), () => page.row(1));
    const shown = page.rows().map((row) => row.textContent);
    for (const detail of [3, 4, 5]) page.press(page.row(1).querySelector('.fold') as Element, detail);
    await settle();
    expect(page.rows().map((row) => row.textContent)).toEqual(shown);
    expect(page.input()?.value).toBe('1');
  });

  it('on a record whose text is still to come edits the value when it is here', async () => {
    const long = `{"first":1,"text":"${'made up '.repeat(2000)}","last":2}`;
    const page = await show([long, ...TEXTS]);
    page.press(page.part(0, ['first']));
    page.press(page.row(0), 2);
    await settle();
    await until(() => page.input() !== null, 'the field');
    expect(page.input()?.value).toBe('1');
    expect(page.current()).toBe('"first": 1,');
  });
});

describe('a double click in a record that is not sent whole', () => {
  const numbers = (count: number) => `[${Array.from({ length: count }, (_, n) => n + 100_000).join()}]`;
  const pad = `"pad":"${'x'.repeat(1_100_000)}"`;

  it('opens the list around the value', async () => {
    const page = await show([`{"list":${numbers(60_000)},${pad}}`, ...TEXTS]);
    await page.twice(page.part(0, ['list', 1]), () => page.row(0));
    await until(() => page.input() !== null, 'the field');
    expect(page.input()?.value).toBe('100001');
    expect(page.current()).toBe('100001,');
    expect(page.viewport.querySelectorAll('.covered')).toHaveLength(1);
  });

  it('edits what the closed record has shown, when the list can only be zoomed into', async () => {
    const page = await show([`{"list":${numbers(200_000)},${pad}}`, ...TEXTS]);
    await page.twice(page.part(0, ['list', 1]), () => page.row(0));
    await until(() => page.input() !== null, 'the field');
    expect(page.input()?.value).toBe('100001');
    expect(page.current()).toBe('{');
    expect(page.input()?.classList.contains('away')).toBe(false);
  });

  it('does so when its text cannot be read, too', async () => {
    const page = await show([`{"first":1,"text":"${'made up '.repeat(2000)}"}`, ...TEXTS]);
    page.backend.reply = ({ op }) =>
      op === 'record.get' ? { ev: 'error', code: 'internal', message: 'no' } : undefined;
    await page.twice(page.part(0, ['first']), () => page.row(0));
    await until(() => page.input() !== null, 'the field');
    expect(page.input()?.value).toBe('1');
  });

  it('opens no field when the wheel was turned before the text', async () => {
    const page = await show([`{"first":1,"text":"${'made up '.repeat(2000)}"}`, ...TEXTS]);
    page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await page.twice(page.part(0, ['first']), () => page.row(0));
    const wheel = new WheelEvent('wheel', { deltaY: 1, bubbles: true, cancelable: true });
    Object.defineProperty(wheel, 'ctrlKey', { value: false });
    page.viewport.dispatchEvent(wheel);
    page.backend.release();
    await until(() => page.rows().some((row) => row.textContent?.includes('"first": 1')), 'the text');
    await settle();
    expect(page.input()).toBeNull();
  });

  it('opens no field when a key has come before the text', async () => {
    const page = await show([`{"first":1,"text":"${'made up '.repeat(2000)}"}`, ...TEXTS]);
    page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    page.viewport.focus();
    await page.twice(page.part(0, ['first']), () => page.row(0));
    page.viewport.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    page.backend.release();
    await until(() => page.rows().some((row) => row.textContent?.includes('"first": 1')), 'the text');
    await settle();
    expect(page.input()).toBeNull();
  });
});

it('a deleted record is expanded, and not edited', async () => {
  const page = await show();
  const line = page.session.view.lineAt(page.row(1));
  await page.session.changes.add({ kind: 'delete', container: [], id: line?.id ?? '' });
  await settle();
  await page.twice(page.part(1, ['n']), () => page.row(1));
  expect(page.textOf(1)).toBe('{');
  expect(page.input()).toBeNull();
  expect(page.notices).toContain(editing.isDeleted);
});

describe('a selection', () => {
  const select = (from: Node, to: Node) => {
    getSelection()?.setBaseAndExtent(from, 0, to, to.textContent?.length ?? 0);
  };

  it('that was dragged toggles nothing', async () => {
    const page = await show();
    const value = page.part(1, ['level']);
    page.fire('mousedown', value);
    select(value.firstChild as Node, value.firstChild as Node);
    page.fire('mouseup', value);
    page.fire('click', value);
    await settle();
    expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
  });

  it('that a click ends toggles nothing, and the next click does', async () => {
    const page = await show();
    const value = page.part(0, ['level']).firstChild as Node;
    select(value, value);
    page.fire('mousedown', page.num(1));
    getSelection()?.removeAllRanges();
    page.fire('mouseup', page.num(1));
    page.fire('click', page.num(1));
    await settle();
    expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
    expect(page.current()).toBe('{"n":1,"level":"info"}');
    await page.click(page.num(1));
    expect(page.textOf(1)).toBe('{');
  });

  it('that the browser leaves there goes with the click', async () => {
    const page = await show();
    const value = page.part(0, ['level']).firstChild as Node;
    select(value, value);
    await page.click(page.num(1));
    expect(getSelection()?.isCollapsed).toBe(true);
    expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
    await page.click(page.num(1));
    expect(page.textOf(1)).toBe('{');
  });

  it('elsewhere on the page is no matter', async () => {
    const page = await show();
    const word = document.createElement('p');
    word.textContent = 'a word';
    document.body.append(word);
    select(word.firstChild as Node, word.firstChild as Node);
    await page.click(page.num(1));
    expect(page.textOf(1)).toBe('{');
  });

  it('a drag that has selected nothing toggles nothing', async () => {
    const page = await show();
    const row = page.num(1);
    page.fire('mousedown', row, { clientX: 10, clientY: 10 });
    page.fire('mousemove', row, { clientX: 60, clientY: 10, buttons: 1 });
    page.fire('mousemove', row, { clientX: 11, clientY: 10, buttons: 1 });
    page.fire('mouseup', row, { clientX: 11, clientY: 10 });
    page.fire('click', row, { clientX: 11, clientY: 10 });
    await settle();
    expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
  });
});

it('a value that is being typed is kept when another record is clicked', async () => {
  const page = await show();
  await page.twice(page.part(2, []), () => page.part(2, []));
  const input = page.input() as HTMLInputElement;
  input.value = '18';
  input.dispatchEvent(new Event('input', { bubbles: true }));
  await page.click(page.num(1));
  expect(page.backend.requests('change.add').map(({ change }) => change)).toMatchObject([{ text: '18' }]);
  expect(page.textOf(1)).toBe('{');
  expect(page.input()).toBeNull();
});

describe('a press whose row is drawn anew before the button is let go', () => {
  /** The browser sends no click then. */
  const hold = async (
    page: Awaited<ReturnType<typeof show>>,
    element: Element,
    init: MouseEventInit = {},
  ) => {
    page.fire('mousedown', element, init);
    page.session.emit('profile');
    page.session.toggleLook('wrap'); // every row is another element
    await settle();
    expect(element.isConnected).toBe(false);
  };

  it('is a click on the same line', async () => {
    const page = await show();
    await hold(page, page.part(0, ['n']));
    page.fire('mouseup', page.viewport);
    await settle();
    expect(page.textOf(0)).toBe('{');
    expect(page.current()).toBe('"n": 12,');
  });

  it('on an arrow is one on the arrow', async () => {
    const page = await show();
    await hold(page, page.row(1).querySelector('.fold') as Element);
    page.fire('mouseup', page.viewport);
    await settle();
    expect(page.textOf(1)).toBe('{');
    expect(page.currentLine()).toBeNull();
  });

  it('is none when the wheel was turned meanwhile', async () => {
    const page = await show();
    await hold(page, page.num(1));
    const wheel = new WheelEvent('wheel', { deltaY: 1, bubbles: true, cancelable: true });
    Object.defineProperty(wheel, 'ctrlKey', { value: false });
    page.viewport.dispatchEvent(wheel);
    page.fire('mouseup', page.viewport);
    await settle();
    expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
  });

  it.each([
    ['has moved away from the pointer', 44, '{'],
    ['stands where it was', 0, '{"n":1,"level":"info"}'],
  ])('with a click of the browser between two rows, when its row %s', async (_, top, text) => {
    const page = await show();
    const row = page.row(1);
    page.fire('mousedown', page.num(1));
    vi.spyOn(row, 'getBoundingClientRect').mockReturnValue({ top, height: 22 } as DOMRect);
    page.fire('mouseup', page.num(0));
    page.fire('click', row.parentElement as Element);
    await settle();
    expect(page.textOf(1)).toBe(text);
  });

  it('is none after a drag', async () => {
    const page = await show();
    await hold(page, page.num(1));
    page.fire('mousemove', page.viewport, { clientX: 50, buttons: 1 });
    page.fire('mouseup', page.viewport, { clientX: 50 });
    await settle();
    expect(page.textOf(1)).toBe('{"n":1,"level":"info"}');
  });

  it('is the second one of a double click', async () => {
    const page = await show();
    page.press(page.part(0, ['n']));
    await settle();
    await hold(page, page.part(1, ['level']), { detail: 2 });
    page.fire('mouseup', page.viewport, { detail: 2 });
    await settle();
    expect(page.input()?.value).toBe('12');
  });

  it('is no second click when the browser has sent one', async () => {
    const page = await show();
    page.press(page.num(1));
    await settle();
    await settle();
    expect(page.textOf(1)).toBe('{');
  });
});

describe('with several files in view, whose records have the same ids', () => {
  const both = async (texts = TEXTS.slice(0, 2)) => {
    const two = ['a.jsonl', 'b.jsonl'].map((name) => ({ ...fileOf(texts), name }));
    const page = await show(two);
    const files = page.session.files.map(({ info }) => info.id);
    page.session.choose({ files, before: null, last: null });
    await until(() => page.rows().length === 2 * texts.length, 'both files');
    await settle();
    const sent = () => page.backend.requests('change.add').map(({ file, change }) => [file, change]);
    const type = (text: string) => {
      const input = page.input() as HTMLInputElement;
      input.value = text;
      input.dispatchEvent(new Event('input', { bubbles: true }));
    };
    return { ...page, files, sent, type };
  };

  it('a double click expands the record and edits the value, in the file of the row', async () => {
    const page = await both();
    expect(page.session.view.lineAt(page.row(3))?.id).toBe(page.session.view.lineAt(page.row(1))?.id);
    await page.twice(page.part(3, ['n']), () => page.row(3));
    expect(page.textOf(3)).toBe('{');
    expect(page.textOf(1)).toBe(TEXTS[1]);
    expect(page.input()?.value).toBe('1');
    expect(page.session.view.current).toMatchObject({ file: page.files[1], path: ['n'] });
    page.type('5');
    page.input()?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await settle();
    expect(page.sent()).toMatchObject([[page.files[1], { kind: 'set', path: ['n'], text: '5' }]]);
    expect(page.session.files.map(({ pending }) => pending.count)).toEqual([0, 1]);
    expect(page.textOf(1)).toBe(TEXTS[1]);
  });

  it('also when the text of the record is on its way', async () => {
    const long = `{"n":1,"text":"${'long '.repeat(40_000)}","last":9}`;
    const page = await both([TEXTS[1] as string, long]);
    page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await page.twice(page.part(3, ['n']), () => page.row(3));
    expect(page.input()).toBeNull();
    page.backend.release();
    await until(() => page.input() !== null, 'the field');
    await settle();
    expect(page.input()?.value).toBe('1');
    expect(page.session.view.current).toMatchObject({ file: page.files[1], path: ['n'] });
    const asked = page.backend.requests('record.get').map(({ file }) => file);
    expect(new Set(asked)).toEqual(new Set([page.files[1]]));
  });

  it('a click in another file takes the value that is typed, in the file where it was', async () => {
    const page = await both();
    await page.twice(page.part(1, ['n']), () => page.row(1));
    page.type('6');
    const other = () => page.rows().length - 1;
    await page.twice(page.part(other(), ['level']), () => page.row(other()));
    await until(() => page.sent().length === 1, 'the change');
    await settle();
    expect(page.sent()).toMatchObject([[page.files[0], { path: ['n'], text: '6' }]]);
    // And the next field stands in the other file.
    expect(page.input()?.value).toBe('"info"');
    page.type('"warn"');
    await page.click(page.num(0));
    await settle();
    expect(page.input()).toBeNull();
    expect(page.sent().slice(1)).toMatchObject([[page.files[1], { path: ['level'], text: '"warn"' }]]);
    expect(page.textOf(0)).toBe('{');
  });
});
