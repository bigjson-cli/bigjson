// @vitest-environment happy-dom
// The JSON editor and Rename, on the real data view and the demo server. A second tab is a
// connection of its own to the same server.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { Editing } from '../src/editing.ts';
import type { FileTab, LineRef } from '../src/files.ts';
import { keyOf } from '../src/folds.ts';
import { buildLayout } from '../src/layout.ts';
import { CHANGE_TEXT_MAX_BYTES as LIMIT } from '../src/limits.ts';
import { mountPanels } from '../src/panels.ts';
import type { Change, RecordId, ValuePath } from '../src/protocol/index.ts';
import type { RecordEditor } from '../src/recordeditor.ts';
import { Session } from '../src/session.ts';
import { data } from '../src/text.ts';
import * as editing from '../src/texts/editing.ts';
import * as recordEditor from '../src/texts/record_editor.ts';
import type { Windows } from '../src/windows.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { closePages } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

const open: Session[] = [];
afterEach(() => {
  closePages();
  for (const { client } of open.splice(0)) client.close();
});

const FIRST = '{"level":"error","n":12,"user":{"id":7},"tags":["a",1]}';
const TEXTS = [FIRST, ...Array.from({ length: 99 }, (_, n) => `{"n":${n},"level":"info"}`)];
const NEW = '{\n  \n}';

/** A document that is an object with these members. The records of `fileOf` are padded with spaces. */
const documentOf = (members: Record<string, string>): SampleFile => ({
  ...{ ...fileOf([]), name: 'a.json', kind: 'json' as const },
  content: Object.entries(members).map(([key, value]) => ({ key, value })),
});

async function show(texts: readonly string[] | SampleFile = TEXTS, options: DemoOptions = {}) {
  vi.unstubAllGlobals();
  giveSizes();
  document.body.replaceChildren();
  const sample = 'content' in texts ? texts : fileOf(texts);
  const backend = new TestBackend(
    new DemoServer({
      samples: [sample, { ...fileOf(['{"other":1}']), name: 'two.jsonl' }],
      sessions: [],
      ...options,
    }),
  );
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
  await until(() => rows().length > 0 || (Array.isArray(texts) && texts.length === 0), 'the rows');
  await settle();
  const box = () => viewport.querySelector<HTMLElement>('.flow .record-editor');
  const area = () => {
    const found = box()?.querySelector('textarea');
    if (!found) throw new Error('no editor is open');
    return found;
  };
  const button = (name: string, within: ParentNode = document.body) => {
    const found = [...within.querySelectorAll('button')].find((one) => one.textContent === name);
    if (!found) throw new Error(`no button ${name}`);
    return found;
  };
  const press = async (name: string, within?: ParentNode) => {
    button(name, within).click();
    await settle();
  };
  const key = async (name: string, init: KeyboardEventInit = {}, target: Element = area()) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(event);
    await settle();
    return event;
  };
  const type = async (text: string) => {
    area().value = text;
    area().dispatchEvent(new Event('input', { bubbles: true }));
    await settle();
  };
  const file = session.active?.info.id ?? 0;
  const id = (row: number) => session.view.lineAt(rows()[row] as Element)?.id ?? '';
  const line = (row: number) => session.view.lineAt(rows()[row] as Element) as LineRef;
  const other = connect(backend.server);
  const page = {
    ...{ backend, session, viewport, rows, box, area, button, press, key, type, notices, file, id, line },
    editing: session.editors?.editing as Editing,
    editor: session.editors?.editor as RecordEditor,
    status: () => box()?.querySelector('[role=status]')?.textContent ?? '',
    refusal: () => box()?.querySelector('[role=alert]:not([hidden])')?.textContent ?? null,
    apply: () => button(recordEditor.apply, box() as HTMLElement),
    changes: () => backend.requests('change.add').map(({ change }) => change),
    textOf: (row: number) => rows()[row]?.querySelector('.code')?.textContent ?? '',
    /** The text of a record as it looks now. */
    async recordText(row: number): Promise<string> {
      const answer = await other.ask('record.get', { file, container: [], record: page.id(row), full: true });
      return 'text' in answer ? answer.text.trimEnd() : '';
    },
    async openOn(row: number): Promise<void> {
      page.editing.edit(page.line(row), []);
      await until(() => box() !== null, 'the editor');
      await settle();
    },
    async fromOther(change: Change): Promise<void> {
      await other.ask('change.add', { file, change });
      await settle();
    },
    async step(op: 'change.discard' | 'change.undo'): Promise<void> {
      await other.ask(op, { file });
      await settle();
    },
    other,
    current: () => viewport.querySelector('.flow .row.current .code')?.textContent ?? null,
  };
  return page;
}

describe('the editor opens on the record', () => {
  it('shows the text of now, indented by two, with the focus in it', async () => {
    const page = await show();
    await page.openOn(0);
    expect(page.area().value).toBe(
      '{\n  "level": "error",\n  "n": 12,\n  "user": {\n    "id": 7\n  },\n  "tags": [\n    "a",\n    1\n  ]\n}',
    );
    expect(document.activeElement).toBe(page.area());
    expect(page.area().getAttribute('aria-label')).toBe('Record as JSON');
    expect([page.area().selectionStart, page.area().selectionEnd]).toEqual([0, 0]);
    // The editor stands in place of the record.
    expect(page.rows()[0]?.contains(page.box())).toBe(true);
    expect(page.status()).toBe('Valid JSON');
    expect(page.apply().disabled).toBe(false);
  });

  it('shows the changes that are pending', async () => {
    const page = await show();
    await page.fromOther({ kind: 'set', container: [], id: page.id(0), path: ['n'], text: '13' });
    await page.openOn(0);
    expect(page.area().value).toContain('"n": 13');
  });

  it('opens a broken record as it is', async () => {
    const page = await show(fileOf(['{"a":1,,'], false));
    await page.openOn(0);
    expect(page.area().value.trimEnd()).toBe('{"a":1,,');
    expect(page.apply().disabled).toBe(true);
    expect(page.status()).toMatch(/^Not valid JSON: ./);
  });

  it('keeps empty lists and objects on one line', async () => {
    const page = await show(['{"a":{},"b":[ ]}']);
    await page.openOn(0);
    expect(page.area().value).toBe('{\n  "a": {},\n  "b": []\n}');
  });

  it('is as high as its lines, from 5 to 22', async () => {
    const page = await show(['{"a":1}', JSON.stringify(Array.from({ length: 100 }, () => 0))]);
    await page.openOn(0);
    expect(Number(page.area().rows)).toBe(5);
    await page.press('Cancel');
    await page.openOn(1);
    expect(Number(page.area().rows)).toBe(22);
  });
});

describe('apply is one change', () => {
  it('by Ctrl Enter and by the button', async () => {
    for (const how of ['key', 'meta', 'button'] as const) {
      const page = await show();
      await page.openOn(0);
      const id = page.id(1) && page.backend.requests('record.get')[0]?.record;
      await page.type('{\n  "n": 14\n}');
      if (how === 'button') await page.press('Apply');
      else await page.key('Enter', how === 'key' ? { ctrlKey: true } : { metaKey: true });
      expect(page.changes()).toEqual([{ kind: 'replace', container: [], id, text: '{"n":14}' }]);
      expect(page.box()).toBeNull();
      expect(document.activeElement).toBe(page.viewport);
      expect(page.textOf(0)).toContain('"n":14');
      expect(page.current()).toContain('"n":14');
    }
  });

  it('a change of the spacing alone records nothing', async () => {
    const page = await show();
    await page.openOn(0);
    await page.type(`  ${page.area().value}  `);
    await page.press('Apply');
    expect(page.box()).toBeNull();
    expect(page.session.active?.pending.count).toBe(0);
  });

  it('an unchanged draft sends nothing, also after another tab has changed the record', async () => {
    const page = await show();
    await page.openOn(0);
    await page.fromOther({
      kind: 'set',
      container: [],
      id: page.backend.requests('record.get')[0]?.record as RecordId,
      path: ['n'],
      text: '99',
    });
    await page.press('Apply');
    expect(page.changes()).toEqual([]);
    expect(page.box()).toBeNull();
    expect(page.textOf(0)).toContain('"n":99');
  });

  it('is off above the limit, with the size and the limit', async () => {
    const page = await show();
    await page.openOn(0);
    const sized = (bytes: number) => JSON.stringify('a'.repeat(bytes - 2));
    await page.type(sized(LIMIT));
    expect(page.apply().disabled).toBe(false);
    await page.type(sized(LIMIT + 1));
    expect(page.apply().disabled).toBe(true);
    expect(page.status()).toBe('This is too large: 1,048,577 B. The limit is 1,048,576 B.');
    await page.key('Enter', { ctrlKey: true });
    expect(page.changes()).toEqual([]);
    // Letters of more than one byte count with all of them.
    await page.type(JSON.stringify('é'.repeat(LIMIT / 2)));
    expect(page.apply().disabled).toBe(true);
    // The indent does not count: what is sent has none.
    await page.type(`{\n  "a": ${sized(LIMIT - 6)}\n}`);
    expect(page.apply().disabled).toBe(false);
  });
});

describe('the status says what is wrong', () => {
  it('invalid, then valid', async () => {
    const page = await show();
    await page.openOn(0);
    await page.type('{"a": }');
    expect(page.status()).toMatch(/^Not valid JSON: /);
    expect(page.apply().disabled).toBe(true);
    await page.type('{"a": 1}');
    expect(page.status()).toBe('Valid JSON');
    expect(page.apply().disabled).toBe(false);
  });

  it('the message on one line, 90 characters, without marks that turn the text', async () => {
    const page = await show();
    await page.openOn(0);
    vi.spyOn(JSON, 'parse').mockImplementation(() => {
      throw new SyntaxError(`\u202e${'x'.repeat(200)}`);
    });
    await page.type('{');
    const message = page.status().slice('Not valid JSON: '.length);
    expect(message.length).toBe(91); // 90 and `…`
    expect(message.startsWith('\ufffd')).toBe(true);
    vi.mocked(JSON.parse).mockImplementation(() => {
      throw new SyntaxError('"{\n  "a": x"... is no JSON');
    });
    await page.type('{{');
    expect(page.status()).toBe('Not valid JSON: "{ "a": x"... is no JSON');
    vi.restoreAllMocks();
  });
});

it('it tells whether it has a text that was not applied', async () => {
  const page = await show();
  const file = page.session.active as FileTab;
  const hasDraft = () => page.editor.hasDraft(file);
  expect(hasDraft()).toBe(false);
  await page.openOn(0);
  const text = page.area().value;
  expect(hasDraft()).toBe(false);
  await page.type('{"n":7}');
  expect(hasDraft()).toBe(true);
  await page.type(text);
  expect(hasDraft()).toBe(false);
  // Another tab saves: the ids are others, and the draft is the same one.
  await page.type('{"n":8}');
  await page.fromOther({ kind: 'insert', container: [], after: null, text: '{"first":1}' });
  await page.other.ask('save', { file: page.file });
  await until(() => page.session.active?.pending.count === 0, 'the save');
  await settle();
  expect([page.area().value, hasDraft()]).toEqual(['{"n":8}', true]);
  await page.type(text);
  expect(hasDraft()).toBe(false);
});

it('it tells of a text in a list of the file that is not on the screen', async () => {
  const page = await show();
  const file = page.session.active as FileTab;
  await page.openOn(0);
  await page.type('{"n":7}');
  page.session.zoomTo([page.id(1), 'tags'], 'tags');
  await until(() => page.session.place?.path.length === 2, 'the list');
  await settle();
  expect(page.session.place?.editor).toBeNull();
  expect(page.editor.hasDraft(file)).toBe(true);
});

describe('Esc and Cancel drop it', () => {
  it('nothing is sent, and the focus is on the line', async () => {
    for (const how of ['Escape', 'Cancel']) {
      const page = await show();
      await page.openOn(1);
      await page.type('{"changed":true}');
      if (how === 'Cancel') await page.press('Cancel');
      else await page.key('Escape');
      expect(page.box()).toBeNull();
      expect(page.changes()).toEqual([]);
      expect(document.activeElement).toBe(page.viewport);
      expect(page.current()).toContain('"n":0');
    }
  });

  it('a key that is composing is left alone', async () => {
    const page = await show();
    await page.openOn(0);
    await page.key('Escape', { isComposing: true });
    expect(page.box()).not.toBeNull();
  });
});

describe('a refusal keeps the draft', () => {
  it('when another tab has deleted the record', async () => {
    const page = await show();
    await page.openOn(0);
    const id = page.backend.requests('record.get')[0]?.record as RecordId;
    await page.type('{"mine":1}');
    await page.fromOther({ kind: 'delete', container: [], id });
    expect(page.area().value).toBe('{"mine":1}');
    await page.press('Apply');
    expect(page.area().value).toBe('{"mine":1}');
    expect(page.refusal()).toBe(editing.isDeleted);
    expect(page.area().readOnly).toBe(false);
    expect(page.apply().disabled).toBe(false);
    // The next letter takes the sentence away.
    await page.type('{"mine":2}');
    expect(page.refusal()).toBeNull();
  });

  it('when the server refuses it', async () => {
    const page = await show();
    await page.openOn(0);
    await page.type('{"mine":1}');
    page.backend.reply = (message) =>
      message.op === 'change.add' ? { ev: 'error', code: 'change_refused', message: 'No room.' } : undefined;
    await page.press('Apply');
    expect(page.refusal()).toBe('No room.');
    expect(page.area().value).toBe('{"mine":1}');
    page.backend.reply = () => undefined;
    await page.press('Apply');
    expect(page.box()).toBeNull();
    expect(page.textOf(0)).toContain('mine');
  });

  it('cannot be changed while it is on its way', async () => {
    const page = await show();
    await page.openOn(0);
    await page.type('{"mine":1}');
    page.backend.reply = (message) => (message.op === 'change.add' ? 'hold' : undefined);
    await page.press('Apply');
    expect(page.area().readOnly).toBe(true);
    expect(page.apply().disabled).toBe(true);
    await page.key('Enter', { ctrlKey: true });
    await page.key('Escape');
    await page.press('Cancel');
    expect(page.box()).not.toBeNull();
    page.backend.release();
    await settle();
    expect(page.changes()).toHaveLength(1);
    expect(page.box()).toBeNull();
  });
});

describe('hostile and unusual texts', () => {
  const ODD =
    '{"<img src=x onerror=alert(1)>":"‮⁦ \\u0000 \\n","big":9007199254740993,"one":1.0,"huge":1e400,"neg":-0,"lone":"\\ud800 \\udc00x","same":1,"same":2,"k":0}';

  it('come back byte for byte when something else is changed', async () => {
    const page = await show([ODD, '{}']);
    await page.openOn(0);
    const draft = page.area().value;
    expect(draft).toContain('"big": 9007199254740993');
    expect(draft).toContain('"one": 1.0');
    expect(draft).toContain('"huge": 1e400');
    expect(draft).toContain('"neg": -0');
    expect(draft).toContain('‮⁦');
    expect(page.box()?.querySelector('img')).toBeNull();
    await page.type(draft.replace('"k": 0', '"k": 1'));
    await page.press('Apply');
    expect(await page.recordText(0)).toBe(ODD.replace('"k":0', '"k":1'));
  });

  it('a record of one line of 1 MiB opens', async () => {
    const text = JSON.stringify({ s: 'a'.repeat(LIMIT - 8) });
    const page = await show(documentOf({ a: text }));
    await page.openOn(0);
    expect(page.area().value).toBe(text.replace('{', '{\n  ').replace(':', ': ').replace('}', '\n}'));
    expect(page.apply().disabled).toBe(false);
  });

  it('one byte more is refused before it is asked for', async () => {
    const page = await show(documentOf({ a: JSON.stringify({ s: 'a'.repeat(LIMIT - 7) }) }));
    page.editing.edit(page.line(0), []);
    await settle();
    expect(page.box()).toBeNull();
    expect(page.backend.requests('record.get').filter((one) => one.full)).toEqual([]);
    expect(page.notices).toContain(
      'This record has 1,048,577 B, and the limit is 1,048,576 B. Edit single values.',
    );
  });

  it('a text that would grow too much by its indent stays as it is', async () => {
    const deep = `${'['.repeat(3_000)}${']'.repeat(3_000)}`;
    const page = await show([deep]);
    await page.openOn(0);
    expect(page.area().value).toBe(deep);
  });
});

describe('a record is inserted', () => {
  it('below, with the new record as the current line', async () => {
    const page = await show();
    const id = page.id(0);
    page.editing.insertBelow(page.line(0));
    await settle();
    expect(page.area().value).toBe(NEW);
    expect(page.area().selectionStart).toBe(4);
    expect(document.activeElement).toBe(page.area());
    expect(page.box()?.textContent).toContain('new');
    expect(page.apply().disabled).toBe(false);
    // The record stays, and the new one stands below it.
    expect(page.textOf(0)).toContain('"level":"error"');
    expect(page.rows()[1]?.contains(page.box())).toBe(true);
    await page.type('{"added": 1}');
    await page.press('Apply');
    expect(page.changes()).toEqual([{ kind: 'insert', container: [], after: id, text: '{"added":1}' }]);
    expect(page.current()).toContain('added');
    expect(page.textOf(1)).toContain('added');
    expect(document.activeElement).toBe(page.viewport);
  });

  it('above the first record', async () => {
    const page = await show();
    page.editing.insertAbove(page.line(0));
    await settle();
    expect(page.rows()[0]?.contains(page.box())).toBe(true);
    await page.type('{"first": 1}');
    await page.press('Apply');
    expect(page.changes()[0]).toMatchObject({ kind: 'insert', after: null });
    expect(page.textOf(0)).toContain('first');
    expect(page.current()).toContain('first');
  });

  it('after the place of its neighbor has changed, by a save of another tab', async () => {
    const page = await show();
    page.editing.insertBelow(page.line(1));
    await settle();
    await page.fromOther({ kind: 'insert', container: [], after: null, text: '{"first":1}' });
    await page.other.ask('save', { file: page.file });
    await settle();
    await until(() => page.box() !== null, 'the editor');
    await page.type('{"added":1}');
    await page.press('Apply');
    const at = () => page.rows().findIndex((row) => row.textContent?.includes('added'));
    await until(() => at() > 0, 'the new record');
    expect(page.textOf(at() - 1)).toContain('"n":0');
  });

  it('into an empty file', async () => {
    const page = await show([]);
    page.editor.insert(null, false);
    await until(() => page.box() !== null, 'the editor');
    await settle();
    await page.press('Apply');
    expect(page.changes()[0]).toMatchObject({ kind: 'insert', after: null, text: '{}' });
    expect(page.box()).toBeNull();
    // The demo server fails on a window of an empty file (`demo/containers.ts`), so the new
    // record is looked for in the list below.
    expect(page.session.active?.pending.count).toBe(1);
  });

  it('into an empty list', async () => {
    const page = await show(documentOf({ list: '[]' }));
    page.session.zoomTo([page.id(0)], 'list');
    await until(
      () => page.session.place?.path.length === 1 && Boolean(page.session.place?.windows),
      'the list',
    );
    await settle();
    page.editor.insert(null, false);
    await until(() => page.box() !== null, 'the editor');
    await settle();
    await page.press('Apply');
    await until(() => page.textOf(0) === '{}', 'the new record');
  });

  it('Esc goes back to the record before it', async () => {
    const page = await show();
    page.editing.insertBelow(page.line(2));
    await settle();
    await page.key('Escape');
    expect(page.changes()).toEqual([]);
    expect(page.current()).toContain('"n":1');
  });
});

describe('the draft survives', () => {
  const DRAFT = '{"mine": [1, 2]}';

  async function draft() {
    const page = await show();
    await page.openOn(0);
    await page.type(DRAFT);
    page.area().setSelectionRange(3, 7);
    return page;
  }
  type Page = Awaited<ReturnType<typeof draft>>;
  const expectDraft = (page: Page) => {
    expect(page.area().value).toBe(DRAFT);
    expect([page.area().selectionStart, page.area().selectionEnd]).toEqual([3, 7]);
  };
  const wheel = async (page: Page, deltaY: number) => {
    page.viewport.dispatchEvent(new WheelEvent('wheel', { deltaY, bubbles: true, cancelable: true }));
    await settle();
  };

  it('scrolling away and back', async () => {
    const page = await draft();
    await wheel(page, 1_000);
    expect(page.box()).toBeNull();
    await wheel(page, -1_000);
    expectDraft(page);
    expect(document.activeElement).toBe(page.area());
  });

  it('another file and back', async () => {
    const page = await draft();
    const [first, second] = page.session.files;
    page.session.activate(second as FileTab);
    await until(() => page.textOf(0).includes('other'), 'the other file');
    await settle();
    expect(page.box()).toBeNull();
    page.session.activate(first as FileTab);
    await until(() => page.box() !== null, 'the editor again');
    await settle();
    expectDraft(page);
  });

  it('a change of another tab, of this record and of another one', async () => {
    const page = await draft();
    const record = page.backend.requests('record.get')[0]?.record as RecordId;
    await page.fromOther({ kind: 'set', container: [], id: record, path: ['n'], text: '1' });
    await page.fromOther({ kind: 'set', container: [], id: page.id(1), path: ['n'], text: '2' });
    expectDraft(page);
    await page.step('change.discard');
    expectDraft(page);
    await page.step('change.undo');
    expectDraft(page);
  });

  it('a save of another tab, and applying then changes the same record', async () => {
    const page = await draft();
    await page.fromOther({ kind: 'set', container: [], id: page.id(1), path: ['n'], text: '500' });
    await page.other.ask('save', { file: page.file });
    await settle();
    await until(() => page.box() !== null, 'the editor');
    expect(page.area().value).toBe(DRAFT);
    await page.press('Apply');
    expect(page.textOf(0)).toBe(DRAFT.replace(/ /g, ''));
    expect(page.textOf(1)).toContain('500');
  });

  it('a lost connection that comes back', async () => {
    const page = await draft();
    page.backend.lose();
    await settle();
    await until(() => page.session.client.state === 'open', 'the connection');
    await settle();
    await until(() => page.box() !== null, 'the editor');
    expect(page.area().value).toBe(DRAFT);
    await settle();
    await page.press('Apply');
    await until(() => page.textOf(0).includes('mine'), 'the change');
  });

  it('but a file that is read again takes it, with a word', async () => {
    const page = await draft();
    await page.other.ask('file.reload', { file: page.file, drop: 1_000_000 });
    await settle();
    await until(() => page.box() === null, 'no editor');
    expect(page.notices).toContain(editing.draftLost);
    expect(document.activeElement).not.toBeNull();
  });

  it('but not an insert that another tab takes back, which is told', async () => {
    const page = await show();
    await page.fromOther({ kind: 'insert', container: [], after: page.id(0), text: '{"x":1}' });
    await page.openOn(1);
    await page.type('{"x":2}');
    await page.step('change.undo');
    await until(() => page.box() === null, 'no editor');
    expect(page.notices).toContain(editing.draftGone);
    expect(document.activeElement).toBe(page.viewport);
  });
});

describe('opening', () => {
  it('a second editor takes the place of the first, with the text of its record', async () => {
    const page = await show();
    await page.openOn(0);
    await page.type('{"mine":1}');
    await page.openOn(2);
    expect(page.area().value).toContain('"n": 1');
    expect(page.viewport.querySelectorAll('textarea')).toHaveLength(1);
  });

  it('an answer that comes after the user went to another file opens nothing', async () => {
    const page = await show();
    const [, second] = page.session.files;
    page.backend.reply = (message) => (message.op === 'record.get' && message.full ? 'hold' : undefined);
    page.editing.edit(page.line(0), []);
    await settle();
    page.session.activate(second as FileTab);
    await until(() => page.textOf(0).includes('other'), 'the other file');
    page.backend.release();
    await settle();
    expect(page.box()).toBeNull();
  });

  it('only the newest of two is opened', async () => {
    const page = await show();
    page.backend.reply = (message) => (message.op === 'record.get' && message.full ? 'hold' : undefined);
    page.editing.edit(page.line(0), []);
    page.editing.edit(page.line(2), []);
    await settle();
    page.backend.release();
    await settle();
    expect(page.area().value).toContain('"n": 1');
  });
});

describe('what happens meanwhile', () => {
  const held = (page: Awaited<ReturnType<typeof show>>, op: string) => {
    page.backend.reply = (message) => (message.op === op ? 'hold' : undefined);
  };

  it('of two records, the text of the one that was asked for last is shown', async () => {
    const page = await show();
    let first = 0;
    // The answer to the first overtakes nothing: it comes after that to the second.
    page.backend.keepsBack = (message) => {
      first ||= page.backend.requests('record.get').find((one) => one.full)?.id ?? 0;
      return !('ev' in message) && message.re === first;
    };
    page.editing.edit(page.line(0), []);
    page.editing.edit(page.line(2), []);
    await until(() => page.box() !== null, 'the editor');
    page.backend.letIn();
    await settle();
    expect(page.area().value).toBe('{\n  "n": 1,\n  "level": "info"\n}');
  });

  it('an answer to an editor that another one has followed does not close that one', async () => {
    const page = await show();
    await page.openOn(0);
    await page.type('{"mine":1}');
    held(page, 'change.add');
    await page.press('Apply');
    page.backend.reply = () => undefined;
    await page.openOn(1);
    // The one before is still on its way.
    expect(page.apply().disabled).toBe(true);
    page.backend.release();
    await settle();
    expect(page.area().value).toContain('"n": 0');
  });

  it('typing after a save of another tab is kept', async () => {
    const page = await show();
    await page.openOn(0);
    await page.fromOther({ kind: 'set', container: [], id: page.id(1), path: ['n'], text: '500' });
    await page.other.ask('save', { file: page.file });
    await settle();
    await until(() => page.box() !== null, 'the editor');
    await page.type('{"after":1}');
    const [first, second] = page.session.files;
    page.session.activate(second as FileTab);
    await until(() => page.textOf(0).includes('other'), 'the other file');
    await page.openOn(0);
    await page.press('Cancel');
    page.session.activate(first as FileTab);
    await settle();
    // The second editor has taken the place of the first, see the report.
    expect(page.box()).toBeNull();
  });

  it('the draft is the one of the place, also after a save', async () => {
    const page = await show();
    await page.openOn(0);
    await page.fromOther({ kind: 'set', container: [], id: page.id(1), path: ['n'], text: '500' });
    await page.other.ask('save', { file: page.file });
    await settle();
    await until(() => page.box() !== null, 'the editor');
    await page.type('{"after":1}');
    expect(page.session.place?.editor?.text).toBe('{"after":1}');
  });

  it('a record that was deleted while its text was asked for is not opened', async () => {
    const page = await show();
    const id = page.id(0);
    held(page, 'record.get');
    page.editing.edit(page.line(0), []);
    await settle();
    await page.fromOther({ kind: 'delete', container: [], id });
    page.backend.release();
    await settle();
    expect(page.box()).toBeNull();
    expect(page.notices).toContain(editing.isDeleted);
  });

  it('a record that another tab has made too large is not opened', async () => {
    const page = await show();
    const id = page.id(0);
    held(page, 'record.get');
    page.editing.edit(page.line(0), []);
    await settle();
    const text = JSON.stringify({ a: 'a'.repeat(LIMIT - 100), b: 'x' });
    await page.fromOther({ kind: 'replace', container: [], id, text });
    await page.fromOther({
      kind: 'set',
      container: [],
      id,
      path: ['b'],
      text: JSON.stringify('b'.repeat(200)),
    });
    page.backend.release();
    await settle();
    expect(page.box()).toBeNull();
    expect(page.notices.some((one) => one?.includes('Edit single values.'))).toBe(true);
  });

  it('a key that is held applies once', async () => {
    const page = await show();
    await page.openOn(0);
    await page.type('{"mine":1}');
    await page.key('Enter', { ctrlKey: true, repeat: true });
    expect(page.changes()).toEqual([]);
  });

  it('a text with line ends of Windows is shown with one kind of them', async () => {
    const page = await show(fileOf(['{"a":1,\r\n,'], false));
    await page.openOn(0);
    expect(page.area().value.trimEnd()).toBe('{"a":1,\n,');
  });
});

describe('a text that comes late', () => {
  const held = (page: Awaited<ReturnType<typeof show>>) => {
    page.backend.reply = (message) => (message.op === 'record.get' && message.full ? 'hold' : undefined);
  };

  it.each(['this tab', 'another tab'])('opens nothing after %s has read the file again', async (who) => {
    const page = await show();
    held(page);
    page.editing.edit(page.line(0), []);
    await settle();
    page.backend.reply = () => undefined;
    const fields = { file: page.file, drop: 1_000_000 };
    if (who === 'this tab') await page.session.client.request('file.reload', fields);
    else await page.other.ask('file.reload', fields);
    await until(() => page.rows().length > 0, 'the rows');
    await settle();
    page.backend.release();
    await settle();
    expect(page.box()).toBeNull();
  });

  it('does not take the place of a new record that is being written', async () => {
    const page = await show();
    held(page);
    page.viewport.focus();
    page.editing.edit(page.line(0), []);
    await settle();
    page.editing.insertBelow(page.line(2));
    await settle();
    await page.type('{"typed":1}');
    // Back where the focus was when the text was asked for.
    page.viewport.focus();
    page.backend.release();
    await settle();
    expect(page.area().value).toBe('{"typed":1}');
  });

  /** `Edit` by a button beside the line, which has the focus until the text is there. */
  async function editByButton() {
    const page = await show();
    held(page);
    const pencil = document.body.appendChild(document.createElement('button'));
    pencil.focus();
    page.editing.edit(page.line(0), []);
    await settle();
    return { page, pencil };
  }

  it.each([
    [
      'the wheel was turned, and the button is gone',
      async (page: Awaited<ReturnType<typeof show>>, pencil: HTMLButtonElement) => {
        page.viewport.dispatchEvent(
          new WheelEvent('wheel', { deltaY: 100, bubbles: true, cancelable: true }),
        );
        pencil.remove();
      },
    ],
    [
      'another row was clicked',
      async (page: Awaited<ReturnType<typeof show>>) => {
        page.viewport.focus();
        page
          .rows()[2]
          ?.querySelector('.code')
          ?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
      },
    ],
    [
      'a click went into nothing',
      async (_: Awaited<ReturnType<typeof show>>, pencil: HTMLButtonElement) => pencil.blur(),
    ],
  ])('opens when %s', async (_, meanwhile) => {
    const { page, pencil } = await editByButton();
    await meanwhile(page, pencil);
    await settle();
    page.backend.release();
    await until(() => page.box() !== null, 'the editor');
  });

  it.each(['input', 'textarea', 'select'])('leaves a focus in a %s alone', async (tag) => {
    const { page } = await editByButton();
    const field = document.body.appendChild(document.createElement(tag));
    field.focus();
    page.backend.release();
    await settle();
    expect(page.box()).toBeNull();
    expect(document.activeElement).toBe(field);
  });

  it('leaves an open dialog alone', async () => {
    const { page } = await editByButton();
    const dialog = document.body.appendChild(document.createElement('dialog'));
    const button = dialog.appendChild(document.createElement('button'));
    dialog.showModal();
    button.focus();
    page.backend.release();
    await settle();
    expect(page.box()).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it('an unchanged Apply of a second record undoes no change of another tab', async () => {
    const page = await show();
    await page.openOn(0);
    await page.press('Cancel');
    await page.openOn(1);
    await page.fromOther({
      kind: 'set',
      container: [],
      id: page.backend.requests('record.get').at(-1)?.record as RecordId,
      path: ['n'],
      text: '77',
    });
    await page.press('Apply');
    expect(page.changes()).toEqual([]);
    expect(page.textOf(1)).toContain('77');
  });

  it('the answer to Apply leaves the focus in another file where it is', async () => {
    const page = await show();
    const [, second] = page.session.files;
    await page.openOn(0);
    await page.type('{"mine":1}');
    page.backend.reply = (message) => (message.op === 'change.add' ? 'hold' : undefined);
    await page.press('Apply');
    page.session.activate(second as FileTab);
    await until(() => page.textOf(0).includes('other'), 'the other file');
    const elsewhere = document.body.appendChild(document.createElement('input'));
    elsewhere.focus();
    page.backend.release();
    await settle();
    expect(document.activeElement).toBe(elsewhere);
  });
});

describe('a text of many lines', () => {
  /** A list of so many numbers has two lines more than numbers once it is indented. */
  const numbers = (count: number) => `[${'0,'.repeat(count - 1)}0]`;

  it.each([
    ['10,000 lines are indented', 9_998, 10_000],
    ['one line more stays as it is', 9_999, 1],
  ])('%s', async (_, count, lines) => {
    const page = await show(documentOf({ a: numbers(count) }));
    await page.openOn(0);
    expect(page.area().value.split('\n')).toHaveLength(lines);
  });

  it('a record that has more lines already is shown in one', async () => {
    const page = await show(documentOf({ a: numbers(10_001).replaceAll(',', ',\n') }));
    await page.openOn(0);
    expect(page.area().value).toBe(numbers(10_001));
  });
});

describe('a lone surrogate', () => {
  it('typed as it is, is sent as its escape', async () => {
    const page = await show();
    await page.openOn(0);
    await page.type('{"a":"\ud800x\udc00","b":"\ud83d\ude00"}');
    await page.press('Apply');
    expect(page.changes()[0]).toMatchObject({ text: '{"a":"\\ud800x\\udc00","b":"\ud83d\ude00"}' });
  });

  it('counts with its escape against the limit', async () => {
    const page = await show();
    await page.openOn(0);
    await page.type(`"${'a'.repeat(LIMIT - 6)}\ud800"`);
    expect(page.apply().disabled).toBe(true);
  });

  it('a refusal that nothing tells has a sentence of its own, never an older one', async () => {
    const page = await show();
    page.session.tell(data('An older sentence.'));
    await page.openOn(0);
    await page.type('{"mine":1}');
    page.backend.reply = (message) =>
      message.op === 'change.add' ? { ev: 'error', code: 'bad_request', message: 'x' } : undefined;
    await page.press('Apply');
    expect(page.refusal()).toBe(recordEditor.notMade);
  });
});

describe('a key gets a new name', () => {
  const popover = () => document.querySelector<HTMLElement>('.popover');
  const input = () => popover()?.querySelector<HTMLInputElement>('input') as HTMLInputElement;
  const note = () => popover()?.querySelector('[role=alert]:not([hidden])')?.textContent ?? null;
  type Page = Awaited<ReturnType<typeof show>>;

  async function rename(page: Page, row: number, path: ValuePath, lineRow = row) {
    // An unfolded record has a line for each member.
    const line = page.line(lineRow);
    page.editing.rename(line, path);
    await settle();
    return line;
  }
  async function enter(page: Page, name: string) {
    input().value = name;
    input().dispatchEvent(new Event('input', { bubbles: true }));
    await page.key('Enter', {}, input());
  }
  const changesOf = (page: Page) => page.changes().map((one) => one.kind === 'rename' && [one.path, one.to]);

  it('of a member', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    expect(popover()?.getAttribute('aria-label')).toBe('Rename key');
    expect(input().value).toBe('level');
    expect(input().getAttribute('aria-label')).toBe('New key');
    expect(document.activeElement).toBe(input());
    await enter(page, 'severity');
    expect(changesOf(page)).toEqual([[['level'], 'severity']]);
    expect(popover()).toBeNull();
    expect(document.activeElement).toBe(page.viewport);
    expect(page.textOf(0)).toContain('"severity":"error"');
  });

  it('in an unfolded record, and its line stays the current one', async () => {
    const page = await show();
    page.session.foldAll(true, 9);
    await until(() => page.rows().length > 5, 'the lines');
    await settle();
    const rowOf = (text: string) => page.rows().findIndex((row) => row.textContent?.includes(text));
    // As the program does it: the event comes after the answer, and only then the record.
    page.backend.keepsBack = (message) => 'ev' in message && message.ev === 'changes.updated';
    await rename(page, 0, ['user', 'id'], rowOf('"id": 7'));
    await enter(page, 'number');
    page.backend.letIn();
    await until(() => rowOf('"number": 7') > 0, 'the new name');
    await settle();
    expect(page.current()).toContain('"number": 7');
    // Who has gone on meanwhile is not called back.
    page.backend.keepsBack = (message) => 'ev' in message && message.ev === 'changes.updated';
    await rename(page, 0, ['level'], rowOf('"level"'));
    await enter(page, 'severity');
    page.session.view.select?.(page.line(rowOf('"n"')));
    page.backend.letIn();
    await until(() => rowOf('"severity"') > 0, 'the new name');
    await settle();
    expect(page.current()).toContain('"n"');
  });

  it('in an unfolded record, and no row moves', async () => {
    const page = await show();
    page.session.foldAll(true, 9);
    page.session.goTo({ number: 20 });
    await until(() => page.rows()[0]?.querySelector('.num')?.textContent === '20', 'the record');
    await settle();
    const lines = () => page.rows().map((row) => row.querySelector('.code')?.textContent);
    const shift = () => (page.viewport.querySelector('.flow') as HTMLElement).style.transform;
    const before = { lines: lines(), shift: shift() };
    const row = before.lines.indexOf('"level": "info"');
    expect(row).toBe(2);
    await rename(page, 0, ['level'], row);
    await enter(page, 'severity');
    await until(() => lines()[row]?.startsWith('"severity"') === true, 'the new name in its place');
    await settle();
    expect(shift()).toBe(before.shift);
    expect(lines()).toEqual(before.lines.with(row, '"severity": "info"'));
  });
  it('of a member that is a record of an object, by the button', async () => {
    const page = await show(documentOf({ alpha: '1', beta: '2' }));
    await rename(page, 0, []);
    expect(input().value).toBe('alpha');
    input().value = 'gamma';
    await page.press('Rename', popover() as HTMLElement);
    expect(changesOf(page)).toEqual([[[], 'gamma']]);
    await until(() => (page.rows()[0]?.textContent ?? '').includes('gamma'), 'the new name');
  });

  it('a name that is there already stands at the field', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    await enter(page, 'n');
    expect(note()).toBe('This object has this key already');
    expect(input().value).toBe('n');
    expect(input().readOnly).toBe(false);
    expect(popover()).not.toBeNull();
    await enter(page, 'severity');
    expect(popover()).toBeNull();
  });

  it('an empty one is a name', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    await enter(page, '');
    expect(changesOf(page)).toEqual([[['level'], '']]);
    expect(page.textOf(0)).toContain('"":"error"');
  });

  it('Esc, Cancel and an unchanged name send nothing', async () => {
    const page = await show();
    for (const how of ['Escape', 'Cancel', 'Enter']) {
      await rename(page, 0, ['level']);
      if (how === 'Escape') await page.key('Escape', {}, input());
      else if (how === 'Cancel') await page.press('Cancel', popover() as HTMLElement);
      else await page.key('Enter', {}, input());
      expect(popover()).toBeNull();
    }
    expect(page.changes()).toEqual([]);
  });

  it('of two members with one name only the one that was clicked', async () => {
    const page = await show(['{"a":1,"b":2,"a":3}']);
    page.session.foldAll(true, 9);
    await until(() => page.rows().length > 1, 'the lines');
    await settle();
    const rowOf = (text: string) => page.rows().findIndex((row) => row.textContent?.includes(text));
    const line = await rename(page, 0, ['a'], rowOf('"a": 3'));
    expect(line.key.endsWith('#2')).toBe(true);
    await enter(page, 'z');
    expect(page.changes()).toMatchObject([{ path: ['a'], to: 'z', nth: 2 }]);
    expect([rowOf('"a": 1'), rowOf('"z": 3')].every((row) => row > 0)).toBe(true);
    // It is the only one with its name now.
    await rename(page, 0, ['z'], rowOf('"z": 3'));
    await enter(page, 'y');
    expect(page.changes()[1]).toMatchObject({ path: ['z'], to: 'y' });
    expect(page.changes()[1]).not.toHaveProperty('nth');
    expect(rowOf('"y": 3')).toBeGreaterThan(0);
  });

  it('the server is told when the record was seen', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    vi.spyOn(page.session.place?.windows as Windows, 'seenRev').mockReturnValue(31);
    await enter(page, 'severity');
    expect(page.backend.requests('change.add')).toMatchObject([{ rev: 0 }]);
  });

  it.each([
    ['the user opens another list', editing.draftLeft],
    ['another tab closes the file', editing.draftGone],
  ])('%s, and that is said', async (how, reason) => {
    const page = await show();
    await rename(page, 0, ['level']);
    if (how.includes('user')) page.session.zoomTo([page.id(0), 'tags']);
    else await page.other.ask('file.close', { file: page.file });
    await until(() => popover() === null, 'no field');
    expect(page.notices.filter((notice) => notice?.includes('your text'))).toEqual([reason]);
  });

  describe('another tab changes the record while the field is open', () => {
    const TRIPLE = '{"a":1,"a":2,"a":3}';
    const mine = (page: Page, nth: number): Change => ({
      ...{ kind: 'rename', container: [], id: page.id(0), path: ['a'], to: 'mine', nth },
    });
    /** The field on one of the members with the name `a`. */
    async function openAt(page: Page, nth: number) {
      page.editing.rename({ ...page.line(0), nth }, ['a']);
      await settle();
      expect(input().value).toBe('a');
    }
    const isLost = (page: Page, text: string) => {
      expect([popover(), page.notices, page.changes()]).toEqual([null, [recordEditor.nameLost], []]);
      expect(page.textOf(0)).toBe(text);
      expect(document.activeElement).toBe(page.viewport);
    };

    it.each([
      ['the one before it', 1, '{"mine":1,"a":2,"a":3}'],
      ['the same one', 2, '{"a":1,"mine":2,"a":3}'],
    ])('it renames %s', async (_, nth, text) => {
      const page = await show([TRIPLE]);
      await openAt(page, 2);
      await page.fromOther(mine(page, nth));
      isLost(page, text);
    });

    it('it undoes a step of its own', async () => {
      const page = await show([TRIPLE]);
      await page.fromOther(mine(page, 1));
      await openAt(page, 2);
      await page.step('change.undo');
      isLost(page, TRIPLE);
    });

    it.each([
      ['another text', { path: ['b'], text: '5' }, true],
      ['another record', null, false],
    ])('before the rows of now are there: %s', async (_, set, isGone) => {
      const page = await show([TRIPLE.replace('}', ',"b":4}'), '{"n":1}']);
      await openAt(page, 2);
      page.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
      if (set) await page.fromOther({ kind: 'set', container: [], id: page.id(0), ...set });
      // Nobody says which records are others.
      else await page.fromOther({ kind: 'delete', container: [], id: page.id(1) });
      const rev = page.session.place?.windows?.rev ?? 0;
      const facts = { count: 1, rev: rev + 1, undoable: true, redoable: false };
      page.backend.push({ ev: 'changes.updated', file: page.file, touched: null, ...facts });
      await enter(page, 'x');
      expect([page.changes(), popover() === null]).toEqual([[], false]);
      page.backend.reply = () => undefined;
      page.backend.release();
      await until(() => popover() === null, 'the end of the field');
      expect(page.changes()).toHaveLength(isGone ? 0 : 1);
      expect(page.notices).toEqual(isGone ? [recordEditor.nameLost] : []);
    });

    it('while the name is on its way, and it is refused', async () => {
      const page = await show([TRIPLE]);
      await openAt(page, 2);
      page.backend.reply = ({ op }) => (op === 'change.add' ? 'hold' : undefined);
      await enter(page, 'x');
      await page.fromOther(mine(page, 1));
      expect(popover()).not.toBeNull();
      const asked = page.backend.requests('change.add').at(-1);
      page.backend.push({ re: asked?.id, ev: 'error', code: 'change_refused', message: 'no' });
      await settle();
      expect([popover(), page.notices.at(-1)]).toEqual([null, recordEditor.nameLost]);
    });

    /** The member `a` goes, by a new name from another tab. */
    const takeAway = (page: Page): Change => ({
      ...{ kind: 'rename', container: [], id: page.id(0), path: ['a'], to: 'mine', nth: 1 },
    });

    it('says that the value is gone when the member is not there any more', async () => {
      const page = await show(['{"a":1,"b":2}']);
      await openAt(page, 1);
      await page.fromOther(takeAway(page));
      expect([popover(), page.notices, page.changes()]).toEqual([null, [editing.valueGone], []]);
    });

    it('does not say so of a record that is cut, where nobody can tell', async () => {
      const page = await show([`{"s":"${'x'.repeat(9_000)}","a":1}`]);
      expect(page.session.place?.windows?.record(page.id(0))?.cut).toBe(true);
      await openAt(page, 1);
      await page.fromOther(takeAway(page));
      expect([popover(), page.notices]).toEqual([null, [recordEditor.nameLost]]);
    });

    const LONG = `{"a":1,"a":2,"s":"${'x'.repeat(9_000)}","n":1}`;
    it.each(['is told', 'comes while the connection is lost', 'is of another record'])(
      'behind the cut, which %s',
      async (how) => {
        const page = await show([LONG, '{"n":1}']);
        expect(page.session.place?.windows?.record(page.id(0))?.cut).toBe(true);
        await openAt(page, 2);
        const isOther = how.includes('another');
        const id = page.id(isOther ? 1 : 0);
        const change: Change = { kind: 'set', container: [], id, path: ['n'], text: '2' };
        if (how.includes('lost'))
          await reconnect(page, () => page.other.ask('change.add', { file: page.file, change }));
        else await page.fromOther(change);
        expect(popover() === null).toBe(!isOther);
        expect(page.notices.filter((one) => one === recordEditor.nameLost)).toHaveLength(isOther ? 0 : 1);
        if (!isOther) return;
        // Nothing has happened to it since.
        await reconnect(page);
        expect(popover()).not.toBeNull();
      },
    );
  });

  it('a name with a line break is changed in the JSON editor', async () => {
    const page = await show(['{"a\\nb":1}']);
    await rename(page, 0, ['a\nb']);
    await until(() => page.box() !== null, 'the editor');
    expect(popover()).toBeNull();
    expect(page.area().value).toBe('{\n  "a\\nb": 1\n}');
  });

  it('of a record of a document whose name has a line break keeps the field', async () => {
    const page = await show(documentOf({ 'a\nb': '{"x":1}' }));
    await rename(page, 0, []);
    expect(page.box()).toBeNull();
    expect(popover()).not.toBeNull();
    // The field cannot show the break, and looking at the name does not change it.
    await page.key('Enter', {}, input());
    expect(page.changes()).toEqual([]);
    await rename(page, 0, []);
    await enter(page, 'c');
    expect(changesOf(page)).toEqual([[[], 'c']]);
  });

  it('a hostile name is text', async () => {
    const page = await show(['{"<img src=x onerror=alert(1)>‮⁦":1}']);
    await rename(page, 0, ['<img src=x onerror=alert(1)>‮⁦']);
    expect(document.querySelector('img')).toBeNull();
    expect(input().value).toContain('<img');
  });

  it('a second tab that has deleted the record: the sentence at the field', async () => {
    const page = await show();
    const id = page.id(0);
    await rename(page, 0, ['level']);
    await page.fromOther({ kind: 'delete', container: [], id });
    await enter(page, 'severity');
    expect(note()).toBe(editing.isDeleted);
    expect(input().value).toBe('severity');
  });

  it('a save of another tab closes the field with a word', async () => {
    const page = await show();
    await page.fromOther({ kind: 'set', container: [], id: page.id(1), path: ['n'], text: '500' });
    await rename(page, 0, ['level']);
    input().value = 'severity';
    await page.other.ask('save', { file: page.file });
    await until(() => popover() === null, 'no field');
    expect(page.notices).toContain(editing.draftLost);
    expect(page.changes()).toEqual([]);
  });

  const held = (page: Page) => {
    page.backend.reply = (message) => (message.op === 'change.add' ? 'hold' : undefined);
  };

  it('a reload by another tab closes the field with a word', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    await page.other.ask('file.reload', { file: page.file, drop: 1_000_000 });
    await until(() => popover() === null, 'no field');
    expect(page.notices).toContain(editing.draftLost);
  });

  async function reconnect(page: Page, meanwhile: () => Promise<unknown> = async () => {}) {
    page.backend.lose();
    await meanwhile();
    await until(() => page.session.client.state === 'open', 'the connection');
    await until(() => page.rows().length > 0, 'the rows');
    await settle();
  }

  it('a reload after the connection came back closes it', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    await reconnect(page);
    expect(popover()).not.toBeNull();
    await page.other.ask('file.reload', { file: page.file, drop: 1_000_000 });
    await until(() => popover() === null, 'no field');
  });

  it('a save while the connection was lost closes it', async () => {
    const page = await show();
    await page.fromOther({ kind: 'insert', container: [], after: null, text: '{"first":1}' });
    await rename(page, 1, ['level']);
    await reconnect(page, () => page.other.ask('save', { file: page.file }));
    await until(() => popover() === null, 'no field');
  });

  it('a second Enter while the name is on its way sends nothing', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    held(page);
    await enter(page, 'severity');
    expect(input().readOnly).toBe(true);
    await page.key('Enter', {}, input());
    expect(page.changes()).toHaveLength(1);
    page.backend.release();
    await settle();
  });

  it('Enter that composes or repeats sends nothing', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    input().value = 'severity';
    await page.key('Enter', { isComposing: true }, input());
    await page.key('Enter', { repeat: true }, input());
    expect(page.changes()).toEqual([]);
  });

  it('an answer after the field was closed leaves the focus where it is', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    held(page);
    await enter(page, 'severity');
    await page.press('Cancel', popover() as HTMLElement);
    const elsewhere = document.body.appendChild(document.createElement('input'));
    elsewhere.focus();
    page.backend.release();
    await settle();
    expect(document.activeElement).toBe(elsewhere);
  });

  it('in an unfolded record it is told whether the member is still there', async () => {
    for (const [text, said] of [
      ['{"other":1}', editing.valueGone],
      ['{"id":8}', recordEditor.nameLost],
    ] as const) {
      const page = await show();
      page.session.foldAll(true, 9);
      await until(() => page.rows().length > 5, 'the lines');
      await settle();
      const row = page.rows().findIndex((one) => one.textContent?.includes('"id": 7'));
      const id = page.id(0);
      await rename(page, 0, ['user', 'id'], row);
      await page.fromOther({ kind: 'set', container: [], id, path: ['user'], text });
      await until(() => popover() === null, 'no field');
      expect(page.notices).toEqual([said]);
    }
  });

  it('a long record that is short now is looked at as it is, and not as it was opened', async () => {
    const page = await show([`{"level":"error","pad":"${'x'.repeat(20_000)}"}`, '{"n":1}']);
    page.session.foldAll(true, 9);
    await until(() => page.rows().length > 3, 'the lines');
    await settle();
    const id = page.id(0);
    expect(page.session.place?.windows?.record(id)?.cut).toBe(true);
    await rename(page, 0, ['level'], 1);
    await page.fromOther({ kind: 'replace', container: [], id, text: '{"short":1}' });
    await until(() => popover() === null, 'no field');
    expect(page.notices).toEqual([editing.valueGone]);
  });

  it('a name that waits for the record says so', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    const confirm = page.button('Rename', popover() as HTMLElement);
    const isWaiting = () => [confirm.disabled, input().getAttribute('aria-busy')];
    // Another tab has changed the file, and the record is not here again.
    page.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    await page.fromOther({ kind: 'set', container: [], id: page.id(1), path: ['n'], text: '500' });
    await page.fromOther({ kind: 'set', container: [], id: page.id(0), path: ['n'], text: '12' });
    const { rev } = page.session.active?.pending ?? { rev: 0 };
    page.backend.push({
      ...{ ev: 'changes.updated', file: page.file, rev: rev + 1, count: 1, undoable: true, redoable: false },
      touched: [page.id(0)],
    });
    await enter(page, 'severity');
    expect(isWaiting()).toEqual([true, 'true']);
    expect(page.changes()).toEqual([]);
    // Whoever types on has not confirmed that name.
    input().dispatchEvent(new Event('input', { bubbles: true }));
    expect(isWaiting()).toEqual([false, 'false']);
  });

  it('a refusal that nothing tells has a sentence of its own, never an older one', async () => {
    const page = await show();
    page.session.tell(data('An older sentence.'));
    await rename(page, 0, ['level']);
    page.backend.reply = (message) =>
      message.op === 'change.add' ? { ev: 'error', code: 'bad_request', message: 'x' } : undefined;
    await enter(page, 'severity');
    expect(note()).toBe(recordEditor.notMade);
  });

  it('a lost connection keeps the field', async () => {
    const page = await show();
    await rename(page, 0, ['level']);
    input().value = 'severity';
    page.backend.lose();
    expect(page.session.client.state).toBe('reconnecting');
    await until(() => page.session.client.state === 'open', 'the connection');
    await until(() => page.rows().length > 0, 'the rows');
    await settle();
    expect(input().value).toBe('severity');
    await page.key('Enter', {}, input());
    await until(() => page.textOf(0).includes('severity'), 'the new name');
  });
});

it('the line of a new editor is the one that Enter focuses', async () => {
  const page = await show();
  await page.openOn(0);
  page.viewport.focus();
  page.session.view.select?.({
    id: page.backend.requests('record.get')[0]?.record as RecordId,
    key: keyOf([]),
    path: [],
    kind: 'compact',
  });
  await page.key('Enter', {}, page.viewport);
  expect(document.activeElement).toBe(page.area());
});
