// @vitest-environment happy-dom
// Editing in the rows, on the real data view and the demo server. A second tab is a connection
// of its own to the same server.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { Editing } from '../src/editing.ts';
import type { LineRef } from '../src/files.ts';
import { keyOf } from '../src/folds.ts';
import { bytesApart } from '../src/format.ts';
import { buildLayout } from '../src/layout.ts';
import { CHANGE_TEXT_MAX_BYTES } from '../src/limits.ts';
import { mountPanels } from '../src/panels.ts';
import type { Change, RequestMessage, ValuePath } from '../src/protocol/index.ts';
import type { RecordEditor } from '../src/recordeditor.ts';
import { Session } from '../src/session.ts';
import * as editing from '../src/texts/editing.ts';
import * as files from '../src/texts/files.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { closePages } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

const open: Session[] = [];
afterEach(() => {
  closePages();
  for (const { client } of open.splice(0)) client.close();
});

const TEXTS = [
  '{"level":"error","n":12,"ok":true,"none":null,"user":{"id":7},"tags":["a",1]}',
  ...Array.from({ length: 99 }, (_, n) => `{"n":${n},"level":"info"}`),
];

async function show(
  texts: readonly string[] | SampleFile = TEXTS,
  options: DemoOptions = {},
  prepare: (backend: TestBackend) => void = () => {},
) {
  vi.unstubAllGlobals();
  giveSizes();
  document.body.replaceChildren();
  const sample = 'content' in texts ? texts : fileOf(texts);
  const backend = new TestBackend(new DemoServer({ samples: [sample], sessions: [], ...options }));
  prepare(backend);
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
  const input = () => viewport.querySelector<HTMLInputElement>('.value-input');
  const field = () => {
    const found = input();
    if (!found) throw new Error('no field is open');
    return found;
  };
  const partOf = (row: number, path: ValuePath, at = 0) =>
    rows()[row]?.querySelectorAll<HTMLElement>(`[data-path='${keyOf(path)}']`)[at] as HTMLElement;
  const twice = async (element: Element) => {
    element.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, cancelable: true }));
    await settle();
  };
  const key = async (name: string, init: KeyboardEventInit = {}, target: Element = viewport) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(event);
    await settle();
    return event;
  };
  const type = (text: string) => {
    field().value = text;
    field().dispatchEvent(new Event('input', { bubbles: true }));
  };
  const file = session.active?.info.id ?? 0;
  const id = (row: number) => session.view.lineAt(rows()[row] as Element)?.id ?? '';
  const other = connect(backend.server);
  return {
    ...{ backend, session, viewport, rows, input, field, partOf, twice, key, type, notices, file, id, other },
    editing: session.editors?.editing as Editing,
    editor: session.editors?.editor as RecordEditor,
    note: () => viewport.querySelector<HTMLElement>('.edit-note:not([hidden])')?.textContent ?? null,
    changes: () => backend.requests('change.add').map(({ change }) => change),
    line: (row: number) => session.view.lineAt(rows()[row] as Element) as LineRef,
    textOf: (row: number) => rows()[row]?.querySelector('.code')?.textContent,
    /** A field on a value of the first record. */
    edit: async (path: ValuePath) => twice(partOf(0, path)),
    fromOther: async (change: Change) => {
      await other.ask('change.add', { file, change });
      await settle();
    },
    wheel: async (deltaY: number) => {
      const event = new WheelEvent('wheel', { deltaY, bubbles: true, cancelable: true });
      Object.defineProperty(event, 'ctrlKey', { value: false });
      viewport.dispatchEvent(event);
      await settle();
    },
  };
}
type Page = Awaited<ReturnType<typeof show>>;

const setOf = (page: Page, path: ValuePath, text: string): Change => ({
  ...{ kind: 'set', container: [], id: page.id(0), path, text },
});

it('a new record goes into a list without one', async () => {
  const page = await show();
  page.editing.insertAbove(null);
  await settle();
  expect(page.session.place?.editor).toMatchObject({ id: null, isNew: true });
});

describe('a value becomes a field', () => {
  it('by a double-click', async () => {
    const page = await show();
    const values: [ValuePath, string][] = [
      [['level'], '"error"'],
      [['n'], '12'],
      [['ok'], 'true'],
      [['none'], 'null'],
      [['user', 'id'], '7'],
      [['tags', 0], '"a"'],
    ];
    for (const [path, text] of values) {
      await page.edit(path);
      const { value, selectionStart, selectionEnd } = page.field();
      expect([value, selectionStart, selectionEnd]).toEqual([text, 0, text.length]);
      expect(document.activeElement).toBe(page.field());
      expect(page.field().getAttribute('aria-label')).toBe('New value as JSON');
      expect(page.partOf(0, path).classList.contains('covered')).toBe(true);
      expect(page.viewport.querySelectorAll('.value-input')).toHaveLength(1);
    }
    expect(page.changes()).toEqual([]);
    // A bracket, a name and the number are no values.
    await page.key('Escape', {}, page.field());
    const opened = vi.spyOn(page.editor, 'open');
    for (const element of [
      page.partOf(0, ['user']),
      page.rows()[0]?.querySelector('.k'),
      page.rows()[0]?.querySelector('.num'),
    ]) {
      await page.twice(element as Element);
      expect(page.input()).toBeNull();
    }
    expect(opened).not.toHaveBeenCalled();
  });

  it('by Enter and by the button', async () => {
    const page = await show();
    page.viewport.focus();
    await page.key('ArrowDown');
    await page.key('ArrowRight');
    for (let i = 0; i < 2; i++) await page.key('ArrowDown');
    expect((await page.key('Enter')).defaultPrevented).toBe(true);
    expect(page.field().value).toBe('12');
    await page.key('Escape', {}, page.field());
    expect(page.input()).toBeNull();
    document.querySelector<HTMLElement>('.row-actions [aria-label="Edit"]')?.click();
    await settle();
    expect(page.field().value).toBe('12');
    // A record that is a plain value.
    const plain = await show(['5']);
    plain.viewport.focus();
    await plain.key('ArrowDown');
    await plain.key('Enter');
    plain.type('6');
    await plain.key('Enter', {}, plain.field());
    expect(plain.changes()).toEqual([setOf(plain, [], '6')]);
    expect(plain.textOf(0)).toBe('6');
  });

  it('Enter that is held opens it, and does not close it', async () => {
    const page = await show(['5']);
    page.viewport.focus();
    await page.key('ArrowDown');
    await page.key('Enter');
    for (let i = 0; i < 3; i++) await page.key('Enter', { repeat: true }, page.field());
    expect(page.field().value).toBe('5');
  });

  it('not in rows that are out of date', async () => {
    const page = await show();
    page.viewport.focus();
    await page.key('ArrowDown');
    await page.key('.');
    page.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    page.session.goTo({ fraction: 0.9 });
    await until(() => page.session.view.waiting, 'the rows to be out of date');
    await page.key('Enter');
    await page.edit(['n']);
    expect(page.input()).toBeNull();
  });

  it('a picked value', async () => {
    const page = await show();
    page.viewport.focus();
    await page.key('ArrowDown');
    await page.key('.');
    await page.key('.');
    await page.key('Enter', { repeat: true });
    expect(page.input()).toBeNull();
    await page.key('Enter');
    expect(page.field().value).toBe('12');
  });

  it('it is as wide as its text, from 8 to 80 characters', async () => {
    const page = await show();
    await page.edit(['n']);
    const width = () => Number(/calc\((\d+)ch/.exec(page.field().style.width)?.[1]);
    expect(width()).toBe(8);
    page.type('1234567');
    expect(width()).toBe(9);
    page.type('1'.repeat(78));
    expect(width()).toBe(80);
    page.type('1'.repeat(79));
    expect(width()).toBe(80);
  });

  it('not with --read-only', async () => {
    const page = await show(TEXTS, {}, (backend) => {
      const connected = backend.connect.bind(backend);
      vi.spyOn(backend, 'connect').mockImplementation(() => {
        const transport = connected();
        const listen = transport.onMessage.bind(transport);
        transport.onMessage = (listener) =>
          listen((message) => listener('limits' in message ? { ...message, readOnly: true } : message));
        return transport;
      });
    });
    expect(page.session.readOnly).toBe(true);
    // The word that a double-click selects stays selected.
    const unselect = vi.spyOn(Selection.prototype, 'removeAllRanges');
    await page.edit(['n']);
    expect(unselect).not.toHaveBeenCalled();
    page.viewport.focus();
    await page.key('ArrowDown');
    await page.key('Enter');
    expect(page.input()).toBeNull();
    const open = vi.spyOn(page.editor, 'open');
    page.editing.edit(page.line(0), []);
    page.editing.edit(page.line(0), ['n']);
    await settle();
    expect([page.input(), open.mock.calls, page.notices]).toEqual([null, [], []]);
    expect(document.querySelector<HTMLElement>('.row-actions [aria-label="Edit"]')?.hidden).toBe(true);
  });
});

it('Enter commits, Esc does not', async () => {
  const page = await show();
  await page.edit(['level']);
  page.type(' "warn" ');
  await page.key('Enter', {}, page.field());
  expect(page.changes()).toEqual([setOf(page, ['level'], '"warn"')]);
  expect(page.input()).toBeNull();
  expect(document.activeElement).toBe(page.viewport);
  expect(page.textOf(0)).toContain('"level":"warn"');
  expect(page.rows()[0]?.querySelector('.bar.edited')).not.toBeNull();
  expect(page.session.active?.pending.count).toBe(1);

  await page.edit(['level']);
  page.type('info');
  expect(page.note()).toBeNull(); // not before `Enter`
  await page.key('Enter', {}, page.field());
  expect(page.note()).toBe('Not valid JSON. Text needs double quotes, as in "warn".');
  expect(page.field().getAttribute('aria-invalid')).toBe('true');
  page.type('"info');
  expect(page.note()).not.toBeNull();
  page.type('"info"');
  expect(page.note()).toBeNull();
  expect(page.field().hasAttribute('aria-invalid')).toBe(false);
  await page.key('Escape', {}, page.field());
  expect([page.input(), document.activeElement]).toEqual([null, page.viewport]);
  expect(page.viewport.querySelector('.covered, .edit-note')).toBeNull();

  for (const text of ['"warn"', ' "warn"']) {
    await page.edit(['level']);
    page.type(text);
    await page.key('Enter', {}, page.field());
    expect(page.input()).toBeNull();
  }
  expect(page.changes()).toHaveLength(1);
  // While a word is being composed, the keys belong to it.
  await page.edit(['level']);
  await page.key('Enter', { isComposing: true }, page.field());
  await page.key('Escape', { isComposing: true }, page.field());
  expect(page.input()).not.toBeNull();
});

it('a value is on its way once, and stays when it is refused', async () => {
  const page = await show();
  await page.edit(['n']);
  page.type('13');
  page.backend.reply = ({ op }) => (op === 'change.add' ? 'hold' : undefined);
  await page.key('Enter', {}, page.field());
  await page.key('Enter', {}, page.field());
  await page.key('Escape', {}, page.field());
  expect([page.field().value, page.field().readOnly, page.changes().length]).toEqual(['13', true, 1]);
  page.backend.release();
  await until(() => page.input() === null, 'the end of the field');
  await settle();

  await page.edit(['n']);
  page.type('14');
  page.backend.reply = ({ op }) =>
    op === 'change.add' ? { ev: 'error', code: 'change_refused', message: editing.noRoom } : undefined;
  await page.key('Enter', {}, page.field());
  expect([page.field().value, page.field().readOnly, page.note()]).toEqual(['14', false, editing.noRoom]);
  expect(document.activeElement).toBe(page.field());
  page.type('15');
  expect(page.note()).toBeNull();
});

describe('leaving the field', () => {
  it('a valid value is committed, an invalid one dropped', async () => {
    const page = await show();
    await page.edit(['n']);
    page.type('13');
    $('search').focus();
    await settle();
    expect(page.changes()).toEqual([setOf(page, ['n'], '13')]);
    expect([page.input(), document.activeElement]).toEqual([null, $('search')]);
    await page.edit(['n']);
    page.type('1x');
    $('search').focus();
    await settle();
    expect([page.input(), page.changes().length]).toEqual([null, 1]);
    await page.edit(['n']);
    $('search').focus();
    await settle();
    expect([page.input(), page.changes().length, page.notices]).toEqual([null, 1, []]);
    // Another value: the first one is left.
    await page.edit(['n']);
    page.type('14');
    await page.edit(['level']);
    expect(page.field().value).toBe('"error"');
    expect(page.changes().at(-1)).toEqual(setOf(page, ['n'], '14'));
  });

  it('the window loses the focus', async () => {
    const page = await show();
    await page.edit(['n']);
    page.type('13');
    // The browser tells the field, which stays the active element.
    page.field().dispatchEvent(new FocusEvent('blur'));
    await settle();
    expect([page.field().value, page.changes()]).toEqual(['13', []]);
  });

  it('a refusal is told', async () => {
    const page = await show();
    await page.edit(['n']);
    page.type('13');
    page.backend.reply = ({ op }) =>
      op === 'change.add' ? { ev: 'error', code: 'saving', message: editing.waitForSave } : undefined;
    $('search').focus();
    await settle();
    expect([page.input(), page.notices]).toEqual([null, [editing.waitForSave]]);
  });
});

describe('a row that is drawn again keeps the field', () => {
  /** A field with half a word in it, the cursor inside. */
  async function typing(page: Page) {
    await page.edit(['level']);
    page.type('"warnin');
    page.field().setSelectionRange(3, 5);
    const element = page.field();
    const blurred = vi.fn();
    element.addEventListener('blur', blurred);
    return () => {
      expect(page.field()).toBe(element);
      expect(document.activeElement).toBe(element);
      expect([element.value, element.selectionStart, element.selectionEnd]).toEqual(['"warnin', 3, 5]);
      expect(blurred).not.toHaveBeenCalled();
      expect(page.changes()).toEqual([]);
      expect(page.notices).toEqual([]);
    };
  }

  it('an event of another tab, and a window that comes late', async () => {
    const page = await show();
    const isSame = await typing(page);
    const before = page.rows()[0];
    await page.fromOther(setOf(page, ['n'], '99'));
    expect(page.textOf(0)).toContain('"n":99');
    expect(page.rows()[0]).not.toBe(before);
    isSame();
    expect(page.partOf(0, ['level']).classList.contains('covered')).toBe(true);
    // Its own value, too: the text that is typed counts.
    await page.fromOther(setOf(page, ['level'], '"debug"'));
    expect(page.textOf(0)).toContain('"debug"');
    isSame();
    page.backend.keepsBack = (message) => 're' in message && 'records' in message;
    await page.fromOther({ kind: 'insert', container: [], after: null, text: '{"new":1}' });
    await page.fromOther({ kind: 'duplicate', container: [], id: page.id(5) });
    page.backend.letIn();
    await settle();
    isSame();
    expect(page.rows().findIndex((row) => row.querySelector('.covered'))).toBeGreaterThan(-1);
    page.session.toggleLook('wrap');
    await settle();
    isSame();
  });

  it('scrolling away and back', async () => {
    const page = await show();
    const isSame = await typing(page);
    await page.wheel(1_500);
    expect(page.rows().some((row) => row.querySelector('.covered'))).toBe(false);
    expect(page.field().classList.contains('away')).toBe(true);
    isSame();
    await page.wheel(-1_500);
    expect(page.field().classList.contains('away')).toBe(false);
    expect(page.partOf(0, ['level']).classList.contains('covered')).toBe(true);
    isSame();
    // Typing brings the row back.
    await page.wheel(1_500);
    page.type('"warning"');
    await settle();
    expect(page.field().classList.contains('away')).toBe(false);
    // Off the screen it is saved like any other.
    await page.wheel(1_500);
    expect(await page.editing.commit()).toBe(true);
    expect(page.changes()).toEqual([setOf({ ...page, id: () => '0' }, ['level'], '"warning"')]);
  });

  it('a lost connection', async () => {
    const page = await show();
    const isSame = await typing(page);
    const windows = page.session.place?.windows;
    page.backend.lose();
    await settle();
    await until(() => page.session.place?.windows !== windows && Boolean(page.session.place?.windows));
    await settle();
    isSame();
    // The next view is another matter: somebody has read the file again.
    const reloaded = page.session.place?.windows;
    await page.other.ask('file.reload', { file: page.file });
    await until(() => page.session.place?.windows !== reloaded, 'the next view');
    await settle();
    expect([page.input(), page.notices.at(-1)]).toEqual([null, editing.draftLost]);
  });
});

describe('a record that goes away', () => {
  const typed = async (page: Page, row = 0) => {
    await page.twice(page.partOf(row, ['level']));
    page.type('"typed"');
  };
  const isGone = (page: Page, reason: string = editing.draftLost) => {
    expect(page.input()).toBeNull();
    expect(page.notices).toEqual([reason]);
    expect(page.changes()).toEqual([]);
    expect(document.activeElement).toBe(page.viewport);
  };

  it('another tab deletes it', async () => {
    const page = await show();
    await typed(page);
    await page.fromOther({ kind: 'delete', container: [], id: page.id(0) });
    isGone(page, editing.draftGone);
  });

  it('it was a new one, and all is discarded', async () => {
    const page = await show();
    await page.fromOther({ kind: 'duplicate', container: [], id: page.id(0) });
    await typed(page, 1);
    await page.other.ask('change.discard', { file: page.file });
    await settle();
    isGone(page, editing.draftGone);
  });

  it('it was a new one far away from the screen', async () => {
    const page = await show();
    await page.fromOther({ kind: 'duplicate', container: [], id: page.id(0) });
    await typed(page, 1);
    await page.wheel(1_500);
    await page.other.ask('change.undo', { file: page.file });
    await settle();
    isGone(page, editing.draftGone);
  });

  it('a record of the file outlives a discard', async () => {
    const page = await show();
    await page.fromOther(setOf(page, ['n'], '1'));
    await typed(page);
    await page.other.ask('change.discard', { file: page.file });
    await settle();
    expect([page.field().value, page.notices]).toEqual(['"typed"', []]);
  });

  it('another tab saves', async () => {
    const page = await show();
    await page.fromOther(setOf(page, ['n'], '1'));
    await typed(page);
    await page.other.ask('save', { file: page.file });
    await settle();
    isGone(page);
  });

  it('another tab saves while the connection is lost', async () => {
    const page = await show();
    await page.fromOther(setOf(page, ['n'], '1'));
    await typed(page);
    const windows = page.session.place?.windows;
    page.backend.lose();
    // A line above it is gone, so its id leads elsewhere.
    await page.other.ask('save', { file: page.file });
    await until(
      () => page.session.place?.windows !== windows && page.input() === null,
      'the end of the field',
    );
    expect(page.notices).toContain(editing.draftLost);
    expect(page.changes()).toEqual([]);
  });

  it('another tab closes the file', async () => {
    const page = await show();
    await typed(page);
    await page.other.ask('file.close', { file: page.file });
    await settle();
    expect([page.input(), page.notices]).toEqual([null, [editing.draftGone]]);
  });

  it.each(['', 'the screen is far away', 'the connection is lost'])(
    'the user opens another list %s',
    async (how) => {
      const page = await show();
      await typed(page, 1);
      if (how.includes('far')) await page.wheel(1_500);
      if (how.includes('lost')) {
        page.backend.lose();
        await until(() => page.session.place?.windows === null, 'the end of the view');
      }
      page.session.zoomTo(['0', 'tags']);
      await until(() => page.input() === null, 'the end of the field');
      expect(page.notices.filter((notice) => notice?.includes('your text'))).toEqual([editing.draftLeft]);
      expect(page.changes()).toEqual([]);
    },
  );

  it.each(['delete', 'replace'] as const)('in a list whose record another tab does: %s', async (kind) => {
    const page = await show(['{"items":[{"level":1},{"level":2}]}', '{"n":1}']);
    const id = page.id(0);
    page.session.zoomTo([id, 'items']);
    await until(() => page.textOf(0) === '{"level":1}', 'the list');
    await settle();
    await typed(page);
    await page.fromOther({
      kind,
      container: [],
      id,
      ...(kind === 'replace' && { text: '{"n":2}' }),
    } as Change);
    await until(() => page.input() === null, 'the end of the field');
    expect(page.session.place?.path).toEqual([]);
    expect(page.notices.filter((notice) => notice?.includes('your text'))).toEqual([editing.draftGone]);
  });

  it('another tab replaces the record, and the value is not there', async () => {
    const page = await show();
    await typed(page);
    await page.fromOther({ kind: 'replace', container: [], id: page.id(0), text: '{"n":1}' });
    isGone(page, editing.valueGone);
  });
});

describe('save commits first', () => {
  it('without a field, and with each kind of text', async () => {
    const page = await show();
    expect(await page.editing.commit()).toBe(true);
    await page.edit(['n']);
    expect(await page.editing.commit()).toBe(true); // nothing was typed
    expect(page.input()).toBeNull();

    await page.edit(['n']);
    page.type('13');
    page.backend.reply = ({ op }) => (op === 'change.add' ? 'hold' : undefined);
    let answer: boolean | null = null;
    const done = page.editing.commit().then((isMade) => {
      answer = isMade;
    });
    await settle();
    expect(answer).toBeNull();
    page.backend.release();
    await done;
    expect([answer, page.input()]).toEqual([true, null]);
    await settle();

    await page.edit(['n']);
    page.type('1x');
    expect(await page.editing.commit()).toBe(false);
    expect([page.field().value, page.note()]).toEqual(['1x', editing.noValue]);
    page.type('14');
    page.backend.reply = ({ op }) =>
      op === 'change.add' ? { ev: 'error', code: 'change_refused', message: editing.noRoom } : undefined;
    expect(await page.editing.commit()).toBe(false);
    expect([page.field().value, page.note()]).toEqual(['14', editing.noRoom]);
  });

  it('a value that was left a moment ago', async () => {
    const page = await show();
    for (const [code, isMade] of [
      [null, true],
      ['change_refused', false],
    ] as const) {
      await page.edit(['n']);
      page.type(`2${code ? 1 : 0}`);
      page.backend.reply = ({ op }: RequestMessage) => {
        if (op !== 'change.add') return undefined;
        return code ? { ev: 'error', code, message: 'no' } : 'hold';
      };
      $('search').focus();
      const saved = page.editing.commit();
      if (!code) page.backend.release();
      expect(await saved).toBe(isMade);
      page.backend.reply = () => undefined;
      await settle();
      expect(await page.editing.commit()).toBe(true); // it is told once
    }
  });

  it('a field off the screen comes back with its note', async () => {
    const page = await show();
    await page.edit(['n']);
    page.type('1x');
    await page.wheel(1_500);
    expect(await page.editing.commit()).toBe(false);
    await settle();
    expect([page.field().classList.contains('away'), page.note()]).toEqual([false, editing.noValue]);
  });
});

it('what is not a scalar opens the editor', async () => {
  const page = await show();
  const opened = vi.spyOn(page.editor, 'open').mockImplementation(() => {});
  const { editing: rows } = page;
  const line = page.line(0);
  for (const path of [[], ['user'], ['tags']]) rows.edit(line, path);
  const seen = { ...line, rev: 0 };
  expect(opened.mock.calls).toEqual([[seen], [seen], [seen]]);
  page.viewport.focus();
  await page.key('ArrowDown');
  await page.key('Enter');
  expect(opened).toHaveBeenCalledTimes(4);
  // From each line of an open one, its last one too.
  await page.key('ArrowRight');
  for (let i = 0; i < 8; i++) await page.key('ArrowDown');
  expect(page.session.place?.current?.path).toEqual(['tags']);
  await page.key('Enter');
  expect(opened.mock.lastCall?.[0]).toMatchObject({ id: '0', path: ['tags'] });
  expect(page.input()).toBeNull();

  const broken = await show(fileOf(['{"a":'], false));
  const raw = vi.spyOn(broken.editor, 'open').mockImplementation(() => {});
  broken.viewport.focus();
  await broken.key('ArrowDown');
  await broken.key('Enter');
  expect(raw).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ kind: 'raw' }));
});

describe('of names that occur more than once', () => {
  const DOUBLED = '{"a":1,"a":{"b":2,"b":3},"c":4,"a":5}';

  it('the one that was clicked is renamed', async () => {
    const page = await show([DOUBLED, '{"a":6}']);
    const renamed = vi.spyOn(page.editor, 'rename');
    page.viewport.focus();
    await page.key('ArrowDown');
    await page.key('ArrowRight', { shiftKey: true });
    // The lines: the bracket, a, a with b, b and its bracket, c, a, the bracket, and the next record.
    const rename = (row: number) => {
      const line = page.line(row);
      page.editing.rename(line, line.path);
      return renamed.mock.lastCall?.[0].nth;
    };
    expect(page.line(2).path).toEqual(['a']);
    expect([1, 2, 5, 6, 7].map(rename)).toEqual([1, 2, 2, undefined, 3]);
    expect(renamed.mock.lastCall).toEqual([expect.objectContaining({ id: '0', rev: 0 }), ['a']]);
    // A path cannot tell in which `a` this one is, so the record is edited.
    const opened = vi.spyOn(page.editor, 'open');
    renamed.mockClear();
    page.editing.rename(page.line(3), ['a', 'b']);
    expect([renamed.mock.calls.length, opened.mock.calls.length]).toEqual([0, 1]);
    // One name that is there once.
    page.editing.rename(page.line(9), ['a']);
    expect(renamed.mock.lastCall?.[0].nth).toBeUndefined();
    // The same of a record that is cut: the name can come once more where nobody sees it.
    const { windows } = page.session.place ?? {};
    const real = windows?.record.bind(windows);
    vi.spyOn(windows as NonNullable<typeof windows>, 'record').mockImplementation((id) => {
      const record = real?.(id) ?? null;
      return record && { ...record, cut: true };
    });
    page.editing.rename(page.line(9), ['a']);
    expect(renamed.mock.lastCall?.[0].nth).toBe(1);
  });

  it('and it is the one that has the new name then', async () => {
    const page = await show([DOUBLED]);
    page.viewport.focus();
    await page.key('ArrowDown');
    await page.key('ArrowRight', { shiftKey: true });
    // As the field for the new name does it.
    vi.spyOn(page.editor, 'rename').mockImplementation((line, path) => {
      void page.session.changes.rename(line, path, 'new');
    });
    page.editing.rename(page.line(2), ['a']);
    await settle();
    const { text } = (await page.other.ask('record.get', {
      file: page.file,
      container: [],
      record: '0',
    })) as { text: string };
    expect(text.trim()).toBe('{"a":1,"new":{"b":2,"b":3},"c":4,"a":5}');
  });
});

it('a name that occurs twice', async () => {
  const page = await show(['{"a":1,"a":2,"b":{"c":3},"b":{"d":4}}']);
  const opened = vi.spyOn(page.editor, 'open').mockImplementation(() => {});
  // On one line nobody can tell them apart.
  await page.twice(page.partOf(0, ['a'], 1));
  expect([page.input(), opened.mock.calls.length]).toEqual([null, 1]);
  page.session.foldAll(true, 9);
  await settle();
  const rowOf = (text: string) => page.rows().findIndex((row) => row.textContent?.includes(text));
  const twice = (text: string) =>
    page.twice(page.rows()[rowOf(text)]?.querySelector('[data-path]') as Element);
  await twice('"a": 1');
  expect([page.input(), opened.mock.calls.length]).toEqual([null, 2]);
  await twice('"a": 2');
  expect(page.field().value).toBe('2');
  await page.key('Escape', {}, page.field());
  // The way to it leads through one of two.
  await twice('"d": 4');
  expect([page.input(), opened.mock.calls.length]).toEqual([null, 3]);
});

describe('a long value', () => {
  const textOf = (bytes: number) => JSON.stringify('x'.repeat(bytes - 2));

  it.each([
    ['1 MiB', CHANGE_TEXT_MAX_BYTES, true],
    ['one byte more', CHANGE_TEXT_MAX_BYTES + 1, false],
    ['more than can be copied', 17 * 1024 * 1024, false],
  ])('%s', async (_, bytes, isAllowed) => {
    const page = await show([`{"s":${textOf(bytes)}}`]);
    page.session.foldAll(true, 9);
    await until(() => page.rows().length > 1, 'the lines');
    await settle();
    const before = page.backend.count('record.get');
    page.editing.edit(page.line(1), ['s']);
    await until(() => page.input() !== null || page.notices.length > 0, 'an end');
    const [asked] = page.backend.requests('record.get').slice(before);
    expect(asked).toMatchObject({ path: ['s'], full: true });
    if (isAllowed) expect(page.field().value).toHaveLength(bytes);
    else expect(page.notices).toEqual([files.tooLarge(...bytesApart(bytes, CHANGE_TEXT_MAX_BYTES))]);
    expect(page.input() !== null).toBe(isAllowed);
  });

  it('one that is cut on the screen', async () => {
    const page = await show([`{"s":${textOf(10_000)},"n":1}`]);
    page.session.toggleLook('wrap');
    await settle();
    await page.twice(page.partOf(0, ['s']));
    await until(() => page.input() !== null, 'the field');
    expect(page.field().value).toBe(textOf(10_000));
    await page.key('Escape', {}, page.field());
    // The user does something else before the text is there.
    for (const end of [() => $('search').focus(), () => void page.editing.commit()]) {
      page.viewport.focus();
      page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
      page.editing.edit(page.line(0), ['s']);
      end();
      page.backend.release();
      await settle();
      expect([page.input(), page.notices]).toEqual([null, []]);
    }
    page.backend.reply = ({ op }) =>
      op === 'record.get' ? { ev: 'error', code: 'internal', message: 'no' } : undefined;
    const before = page.backend.count('record.get');
    page.editing.edit(page.line(0), ['s']);
    await settle();
    expect([page.input(), page.notices]).toEqual([null, ['no']]);
    expect(page.backend.count('record.get')).toBe(before + 1);
    // It is deleted before its text is there.
    page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    page.editing.edit(page.line(0), ['s']);
    await page.fromOther({ kind: 'delete', container: [], id: page.id(0) });
    page.backend.release();
    await settle();
    expect([page.input(), page.notices]).toEqual([null, ['no', editing.isDeleted]]);
  });

  it.each(['reload', 'save'])('another tab does a %s before its text is there', async (how) => {
    const page = await show([`{"s":${textOf(10_000)},"n":1}`, '{"n":2}']);
    if (how === 'save') await page.fromOther({ kind: 'delete', container: [], id: page.id(1) });
    page.viewport.focus();
    page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    page.editing.edit(page.line(0), ['s']);
    page.backend.reply = () => undefined;
    const windows = page.session.place?.windows;
    if (how === 'save') await page.other.ask('save', { file: page.file });
    else await page.other.ask('file.reload', { file: page.file });
    await until(() => page.session.place?.windows !== windows, 'the end of the view');
    await until(() => page.rows().length > 0 && Boolean(page.session.place?.windows), 'the next rows');
    await settle();
    // It is the text of a record of before, whose id can be that of another one now.
    const asked = page.backend.requests('record.get')[0];
    page.backend.push({ re: asked?.id, rev: 0, bytes: 10_000, valid: true, text: textOf(10_000) });
    await settle();
    expect(document.activeElement).toBe(page.viewport);
    expect(page.input()).toBeNull();
  });

  it('behind the cut there is nothing to edit', async () => {
    const page = await show([`{"s":${textOf(10_000)},"n":1}`]);
    page.editing.edit(page.line(0), ['n']);
    await settle();
    expect([page.input(), page.notices, page.backend.count('record.get')]).toEqual([null, [], 0]);
  });
});

it('of two values that were left, a save waits for the newer one', async () => {
  const page = await show();
  const answers: ((id: string | null) => void)[] = [];
  vi.spyOn(page.session.changes, 'add').mockImplementation(
    () => new Promise((resolve) => answers.push(resolve)),
  );
  for (const text of ['13', '14']) {
    await page.edit(['n']);
    page.type(text);
    $('search').focus();
  }
  answers[0]?.('');
  await settle();
  const saved = page.editing.commit();
  answers[1]?.(null);
  expect(await saved).toBe(false);
});

it('a text that is not all of the value is not edited', async () => {
  const page = await show([`{"s":"${'x'.repeat(10_000)}"}`]);
  page.backend.reply = ({ op }) =>
    op === 'record.get' ? { rev: 0, bytes: 10_002, valid: true, text: '"xx', cut: true } : undefined;
  page.editing.edit(page.line(0), ['s']);
  await settle();
  expect([page.backend.count('record.get'), page.input()]).toEqual([1, null]);
});

it('a deleted record is not edited', async () => {
  const page = await show();
  await page.fromOther({ kind: 'delete', container: [], id: page.id(0) });
  const opened = vi.spyOn(page.editor, 'open');
  await page.edit(['n']);
  page.editing.edit(page.line(0), []);
  expect([page.input(), opened.mock.calls]).toEqual([null, []]);
  expect(page.notices).toEqual([editing.isDeleted, editing.isDeleted]);
});

describe('a value that is gone is not added as a new one', () => {
  const LONG = 'x'.repeat(6_000);
  /** What another tab does to the value `n` of the first record, and what is told. */
  const WAYS: [string, (page: Page) => Change | 'undo', string][] = [
    [
      'renamed',
      (page) => ({ ...setOf(page, ['n'], ''), kind: 'rename', to: 'zz' }) as Change,
      editing.valueGone,
    ],
    [
      'replaced',
      (page) => ({ kind: 'replace', container: [], id: page.id(0), text: `{"s":"${LONG}","m":1}` }),
      editing.valueGone,
    ],
    ['undone', () => 'undo', editing.valueGone],
  ];

  /** The field is open on `n`, which the other tab has added when it is to be undone. */
  async function typed(isCut: boolean, how: Change | 'undo' | null) {
    const start = isCut ? `"s":"${LONG}",` : '';
    const isAdded = how === 'undo';
    const texts = [`{${start}"m":1${isAdded ? '' : ',"n":2'}}`];
    const page = await show([...texts, ...Array.from({ length: 5_000 }, (_, n) => `{"k":${n}}`)]);
    const text = `{${start}"m":1,"n":2}`;
    if (isAdded) await page.fromOther({ kind: 'replace', container: [], id: page.id(0), text });
    if (isCut) page.session.toggleFold(page.line(0));
    await settle();
    expect(page.session.place?.windows?.record(page.id(0))?.cut ?? false).toBe(isCut);
    await until(() => page.viewport.querySelector(`[data-path='["n"]']`) !== null, 'the value');
    await page.twice(page.viewport.querySelector(`[data-path='["n"]']`) as Element);
    page.type('777');
    return page;
  }
  const doOther = (page: Page, change: Change | 'undo') =>
    change === 'undo'
      ? page.other.ask('change.undo', { file: page.file })
      : page.other.ask('change.add', { file: page.file, change });

  describe.each([
    ['far away', false],
    ['on the screen, in a record that is cut', true],
  ])('%s', (_, isCut) => {
    it.each(WAYS)('%s', async (_name, change, reason) => {
      const isUndo = _name === 'undone';
      for (const how of ['Enter', 'a click', 'nothing']) {
        const page = await typed(isCut, isUndo ? 'undo' : null);
        const made = change(page);
        if (!isCut) {
          page.session.goTo({ fraction: 0.9 });
          await settle();
          page.field().focus();
        }
        // The question that follows is answered late.
        page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
        await doOther(page, made);
        await settle();
        if (how === 'Enter') await page.key('Enter', {}, page.field());
        if (how === 'a click') $('search').focus();
        await settle();
        expect(page.changes()).toEqual([]);
        page.backend.release();
        await settle();
        expect([page.input(), page.changes(), page.notices]).toEqual([null, [], [reason]]);
      }
    });
  });

  it('the lines of a record that is cut are those of before', async () => {
    const page = await typed(true, null);
    await page.key('Escape', {}, page.field());
    page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await page.fromOther({ ...setOf(page, ['n'], ''), kind: 'rename', to: 'zz' } as Change);
    await page.twice(page.viewport.querySelector(`[data-path='["n"]']`) as Element);
    page.type('777');
    page.backend.release();
    await settle();
    expect([page.input(), page.changes(), page.notices]).toEqual([null, [], [editing.valueGone]]);
  });

  it('it goes while the connection is lost', async () => {
    const page = await typed(false, null);
    page.session.goTo({ fraction: 0.9 });
    await settle();
    page.field().focus();
    const windows = page.session.place?.windows;
    page.backend.lose();
    await doOther(page, { ...setOf(page, ['n'], ''), id: '0', kind: 'rename', to: 'zz' } as Change);
    // The new view knows no change state before its first records are there.
    page.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    await until(() => Boolean(page.session.place?.windows) && page.session.place?.windows !== windows);
    if (page.input()) await page.key('Enter', {}, page.field());
    await until(() => page.input() === null, 'the end of the field');
    expect([page.changes(), page.notices.includes(editing.valueGone)]).toEqual([[], true]);
  });

  it('another tab saves while the value waits for the answer', async () => {
    const page = await typed(false, null);
    page.session.goTo({ fraction: 0.9 });
    await settle();
    page.field().focus();
    page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await doOther(page, { kind: 'set', container: [], id: '0', path: ['m'], text: '5' });
    await settle();
    $('search').focus();
    await settle();
    expect(page.input()).toBeNull();
    await page.other.ask('save', { file: page.file });
    await settle();
    page.backend.release();
    await settle();
    expect([page.changes(), page.notices]).toEqual([[], [editing.draftLost]]);
  });

  it('and the answer is that the record is not there', async () => {
    const page = await typed(false, null);
    page.session.goTo({ fraction: 0.9 });
    await settle();
    page.field().focus();
    page.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await doOther(page, { kind: 'set', container: [], id: '0', path: ['m'], text: '5' });
    $('search').focus();
    await settle();
    await page.other.ask('save', { file: page.file });
    await settle();
    page.backend.reply = ({ op }) => (op === 'record.get' ? failure('bad_id') : undefined);
    const [asked] = page.backend.requests('record.get').slice(-1);
    page.backend.push({ re: asked?.id, ...failure('bad_id') });
    await settle();
    // Of the file of now that says nothing.
    expect([page.changes(), page.notices]).toEqual([[], [editing.draftLost]]);
  });

  it('an answer that says nothing of it keeps the field, and the value is sent', async () => {
    const page = await typed(false, null);
    page.session.goTo({ fraction: 0.9 });
    await settle();
    page.field().focus();
    page.backend.reply = ({ op }) =>
      op === 'record.get' ? { ev: 'error', code: 'internal', message: 'no' } : undefined;
    await doOther(page, { kind: 'set', container: [], id: '0', path: ['m'], text: '5' });
    await settle();
    expect([page.field().value, page.notices]).toEqual(['777', []]);
    await page.key('Enter', {}, page.field());
    expect(page.changes()).toMatchObject([{ id: '0', path: ['n'], text: '777' }]);
  });

  it('before the rows of now are there', async () => {
    const page = await show(['{"n":2}', '{"k":1}']);
    await page.edit(['n']);
    page.type('777');
    page.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    await page.fromOther({ ...setOf(page, ['n'], ''), kind: 'rename', to: 'zz' } as Change);
    await page.key('Enter', {}, page.field());
    expect([page.input(), page.changes(), page.notices]).toEqual([null, [], [editing.valueGone]]);
    page.backend.release();
  });
});

it('the row of a new record goes after its field was opened on it', async () => {
  const page = await show();
  await page.fromOther({ kind: 'duplicate', container: [], id: page.id(0) });
  page.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
  await page.other.ask('change.undo', { file: page.file });
  await settle();
  expect(page.session.place?.windows?.isOutdated).toBe(true);
  await page.twice(page.partOf(1, ['level']));
  page.backend.release();
  await settle();
  expect([page.input(), page.notices]).toEqual([null, [editing.draftGone]]);
  expect(document.activeElement).toBe(page.viewport);
});

it('a refused value is sent again when it is corrected', async () => {
  const page = await show();
  await page.edit(['n']);
  page.type('13');
  page.backend.reply = ({ op }) =>
    op === 'change.add' ? { ev: 'error', code: 'change_refused', message: editing.noRoom } : undefined;
  await page.key('Enter', {}, page.field());
  page.backend.reply = () => undefined;
  page.type('14');
  await page.key('Enter', {}, page.field());
  expect(page.changes()).toEqual([setOf(page, ['n'], '13'), setOf(page, ['n'], '14')]);
  expect(page.input()).toBeNull();
});

it('far away nobody asks for its record without a reason', async () => {
  const page = await show(Array.from({ length: 5_000 }, (_, n) => `{"n":${n},"level":"info"}`));
  await page.edit(['level']);
  page.type('"typed"');
  const { session, backend } = page;
  const own = page.id(0);
  session.goTo({ number: 4_000 });
  await settle();
  expect(session.place?.windows?.record(own)).toBeNull();
  for (let i = 0; i < 3; i++) await page.wheel(100);
  expect(backend.count('record.get')).toBe(0);
  // Something was changed: perhaps it is gone.
  await page.fromOther({ kind: 'delete', container: [], id: page.id(3) });
  for (let i = 0; i < 3; i++) await page.wheel(100);
  expect(backend.requests('record.get').map(({ record }) => record)).toEqual([own]);
  expect([page.field().value, page.notices]).toEqual(['"typed"', []]);
});

it('a value behind the first part of a large record stays', async () => {
  const page = await show([`{"s":"${'x'.repeat(10_000)}","n":1,"m":2}`]);
  page.session.foldAll(true, 9);
  await until(() => page.rows().length > 3, 'the lines');
  await settle();
  await page.twice(page.partOf(2, ['n']));
  page.type('5');
  await page.fromOther(setOf(page, ['m'], '3'));
  expect(page.textOf(3)).toBe('"m": 3');
  expect([page.field().value, page.notices]).toEqual(['5', []]);
});

it('lines that show no value are left alone', async () => {
  const page = await show();
  const opened = vi.spyOn(page.editor, 'open');
  for (const kind of ['waiting', 'more', 'gone', 'syntax-error', 'editor'] as const) {
    page.editing.edit({ ...page.line(0), kind }, []);
  }
  await settle();
  expect([opened.mock.calls, page.input(), page.notices]).toEqual([[], null, []]);
});

it('the field stays left of the scrollbar', async () => {
  const page = await show();
  // The view is 800 pixels wide.
  vi.mocked(HTMLElement.prototype.getBoundingClientRect).mockImplementation(function (this: HTMLElement) {
    const isField = this.classList.contains('value-input');
    return { top: 0, left: 0, width: isField ? 300 : 800, height: isField ? 22 : 440 } as DOMRect;
  });
  const at = (left: number) =>
    vi
      .spyOn(HTMLElement.prototype, 'getClientRects')
      .mockReturnValue([{ top: 44, left, width: 40, height: 22 }] as unknown as DOMRectList);
  at(100);
  await page.edit(['level']);
  expect([page.field().style.left, page.field().style.top]).toEqual(['95px', '44px']);
  at(700);
  page.type('"x"');
  expect(page.field().style.left).toBe('486px');
  at(2);
  page.type('"y"');
  expect(page.field().style.left).toBe('0px');
});

it('nothing is edited while a save runs', async () => {
  const step = new Stepper();
  const page = await show(TEXTS, { saving: { steps: 3, step } });
  await page.fromOther(setOf(page, ['n'], '1'));
  void page.other.ask('save', { file: page.file });
  step.next();
  await until(() => page.session.active?.pending.saving !== null, 'the save');
  await page.edit(['n']);
  expect([page.input(), page.notices]).toEqual([null, [editing.waitForSave]]);
});

it('texts are text', async () => {
  const evil = '<img src=x onerror=alert(1)>\u202e';
  const page = await show([JSON.stringify({ [evil]: evil })]);
  await page.edit([evil]);
  expect(page.field().value).toBe(JSON.stringify(evil));
  page.type(evil);
  await page.key('Enter', {}, page.field());
  expect(page.note()).toBe(editing.noValue);
  expect(document.querySelector('#viewport img')).toBeNull();
});
