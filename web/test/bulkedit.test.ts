// @vitest-environment happy-dom
// The menu `Bulk edit` and its four dialogs, on the demo server.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { RequestError } from '../src/client.ts';
import type { SampleFile, SampleRecord } from '../src/demo/data.ts';
import { Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { BulkPreviewAnswer, RecordId, Stage, ViewCount } from '../src/protocol/index.ts';
import { told } from '../src/text.ts';
import * as bulkEdit from '../src/texts/bulk_edit.ts';
import * as common from '../src/texts/common.ts';
import * as editing from '../src/texts/editing.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as filters from '../src/texts/filters.ts';
import * as pending from '../src/texts/pending.ts';
import { failure, until } from './backend.ts';
import { putOnStage } from './chains.ts';
import { connect, settle } from './connect.ts';
import { button, closePages, openPage, press } from './panels-page.ts';
import { fileOf } from './view.ts';

afterEach(closePages);

const DIR = '/data/logs/';
const RECORDS = Array.from({ length: 12 }, (_, n) => `{"n":${n},"user":{"plan":"free"},"tags":[1,2]}`);
const lines = (records: readonly string[] = RECORDS): SampleFile => ({
  ...fileOf(records),
  ...{ dir: DIR, name: 'events.jsonl' },
});

interface Options {
  records?: readonly string[];
  file?: SampleFile;
  /** Files besides the first one. */
  others?: SampleFile[];
  filter?: string;
  isReadOnly?: boolean;
  /** The count is told by the test. */
  isCounting?: boolean;
}

async function page(options: Options = {}) {
  const { records, filter = 'n >= 0', isReadOnly, isCounting } = options;
  const file = options.file ?? lines(records);
  const filtering = isCounting ? { filtering: { records: 1, step: new Stepper() } } : {};
  const made = await openPage({ samples: [file, ...(options.others ?? [])], ...filtering }, (backend) => {
    if (!isReadOnly) return;
    const { connect: opened } = backend;
    backend.connect = () => {
      const transport = opened.call(backend);
      const { onMessage } = transport;
      transport.onMessage = (listener) =>
        onMessage.call(transport, (message) =>
          listener('limits' in message ? { ...message, readOnly: true } : message),
        );
      return transport;
    };
  });
  const { backend, session } = made;
  if (filter) await session.setFilter(filter);
  const count = (facts: Partial<ViewCount>) => {
    const view = session.place?.windows?.view.id;
    const start = { matched: 0, checked: 1, total: null, share: 0.5, done: false, skipped: 0, broken: 0 };
    backend.push({ ev: 'view.count', view, ...start, elapsed: 1, ticks: [], ...facts });
  };
  if (filter && !isCounting) await until(() => session.place?.count?.done === true, 'the count');
  if (isCounting) count({ matched: 5 });

  const menu = () => $('bulk-menu') as HTMLButtonElement;
  const items = () => [...document.querySelectorAll<HTMLButtonElement>('.popover button.item')];
  const dialog = () => document.querySelector('dialog') as HTMLDialogElement;
  const one = <E extends HTMLElement>(selector: string) => dialog().querySelector(selector) as E;
  const open = async (label: string) => {
    menu().click();
    button(label, document.querySelector('.popover') as HTMLElement).click();
    await settle();
  };
  const input = (name: 'path' | 'value' | 'to') => one<HTMLInputElement>(`input.bulk-${name}`);
  const type = (name: 'path' | 'value' | 'to', text: string) => {
    const field = input(name);
    field.value = text;
    field.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const add = () => dialog().querySelector('footer button[type="submit"]') as HTMLButtonElement;
  const samples = () =>
    [...dialog().querySelectorAll('.bulk-sample')].map((sample) =>
      [...sample.querySelectorAll('code')].map((code) => [code.className, code.textContent]),
    );
  const shown = () => one('.count-line').textContent;
  const problem = () => one('.dialog-error[role="alert"]:not([hidden])')?.textContent ?? null;
  const previews = () => backend.requests('bulk.preview').map(({ action }) => action);
  const adds = () => backend.requests('change.add').map(({ change }) => change);
  // Also one that is in an open dialog.
  const toast = () => document.querySelector('.toast')?.textContent ?? null;
  return {
    ...made,
    ...{ count, menu, items, dialog, one, open, input, type, add, samples, shown, problem },
    ...{ previews, adds, toast },
  };
}

type Page = Awaited<ReturnType<typeof page>>;

/** Waits until the dialog has the preview of what stands in it. */
const ready = (of: Page) => until(() => !of.add().disabled, 'the button that adds');

/** Another tab of the same server takes a record out of the file, by its place among the matches. */
async function deleteInOtherTab({ backend }: Page, at: number): Promise<void> {
  const other = connect(backend.server);
  const { view } = await other.ask('view.open', { file: 1, container: [], spec: null });
  const window = { view: view.id, from: { fraction: 0 }, dir: 1 as const, count: 20, inclusive: true };
  const { records } = await other.ask('view.window', window);
  const id = records[at]?.id as RecordId;
  await other.ask('change.add', { file: 1, change: { kind: 'delete', container: [], id } });
  other.transport.close();
}

const useClock = () => vi.useFakeTimers();
const pass = (ms = 0) => vi.advanceTimersByTimeAsync(ms);

const TITLES = {
  set: bulkEdit.setField,
  remove: bulkEdit.removeField,
  rename: bulkEdit.renameField,
  delete: bulkEdit.deleteMatches,
};

it('the menu', async () => {
  const filtered = await page();
  expect([filtered.menu().hidden, filtered.menu().disabled]).toEqual([false, false]);
  expect(filtered.menu().title).toBe('');
  filtered.menu().click();
  expect(filtered.items().map(({ textContent }) => textContent)).toEqual([
    bulkEdit.setField,
    bulkEdit.removeField,
    bulkEdit.renameField,
    bulkEdit.deleteMatches,
    bulkEdit.exportMatches,
  ]);
  expect(document.querySelector('.popover')?.getAttribute('aria-label')).toBe(bulkEdit.bulkEdit);
  expect(filtered.items()[3]?.classList.contains('bad')).toBe(true);
  expect(filtered.menu().getAttribute('aria-expanded')).toBe('true');
  press('Escape');
  expect(filtered.menu().getAttribute('aria-expanded')).toBe('false');
  // A save.
  const { file } = filtered.session.place as { file: { pending: object } };
  file.pending = { ...file.pending, saving: 0.5 };
  filtered.session.emit('changes');
  expect(filtered.menu().disabled).toBe(true);
  file.pending = { ...file.pending, saving: null };
  filtered.session.emit('changes');
  expect(filtered.menu().disabled).toBe(false);
  // No record matches.
  await filtered.session.setFilter('n > 100');
  await until(() => filtered.session.place?.count?.done === true, 'the count of nothing');
  expect([filtered.menu().disabled, filtered.menu().title]).toEqual([true, '']);
  closePages();

  const all = await page({ filter: '' });
  expect([all.menu().hidden, all.menu().disabled, all.menu().title]).toEqual([
    false,
    true,
    bulkEdit.applyFirst,
  ]);
  // A stage with an empty bar has a filter.
  await putOnStage(all.session, [{ id: 1, parent: null as never, text: 'n >= 0', rest: false }], 1);
  expect([all.menu().disabled, all.menu().title]).toEqual([false, '']);
  closePages();

  const readOnly = await page({ isReadOnly: true });
  expect(readOnly.menu().hidden).toBe(true);
});

it('the menu opens the export', async () => {
  const of = await page();
  await of.open(bulkEdit.exportMatches);
  expect(of.dialog().getAttribute('aria-label')).toBe(exportTexts.titleMatching);
});

describe('each dialog sends its action', () => {
  const cases = [
    ['set', { op: 'set', path: 'user.plan', text: '"pro"' }],
    ['remove', { op: 'remove', path: 'user.plan' }],
    ['rename', { op: 'rename', path: 'user.plan', to: 'tier' }],
    ['delete', { op: 'delete' }],
  ] as const;
  it.each(cases)('%s', async (kind, action) => {
    const of = await page();
    of.menu().focus();
    await of.open(TITLES[kind]);
    if (kind !== 'delete') of.type('path', ' user.plan ');
    if (kind === 'set') of.type('value', ' "pro" ');
    if (kind === 'rename') of.type('to', ' tier ');
    await ready(of);
    expect(of.add().textContent).toBe(bulkEdit.add);
    of.add().click();
    await until(() => of.dialog() === null, 'the dialog has closed');
    expect(of.adds()).toEqual([{ kind: 'bulk', view: of.session.place?.windows?.view.id, action }]);
    // The button that has opened it can be off now: no record may match any more.
    expect(document.activeElement).toBe($('viewport'));
    expect(of.toast()).toBe(bulkEdit.added);
  });
});

it('the value goes out as it was typed', async () => {
  for (const text of ['12345678901234567890', '1.0', '-0']) {
    const of = await page();
    await of.open(bulkEdit.setField);
    of.type('path', 'n');
    of.type('value', text);
    await ready(of);
    expect(of.previews().at(-1)).toEqual({ op: 'set', path: 'n', text });
    of.add().click();
    await until(() => of.dialog() === null, 'the dialog has closed');
    expect(of.adds()).toMatchObject([{ action: { text } }]);
    closePages();
  }
});

it('a dialog that was left takes no focus when the answer comes', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  of.backend.reply = ({ op }) => (op === 'change.add' ? 'hold' : undefined);
  of.add().click();
  await settle();
  of.dialog()?.close();
  $('query').focus();
  of.backend.release();
  await until(() => of.toast() === bulkEdit.added, 'the toast');
  expect(document.activeElement).toBe($('query'));
});

it('the toast waits for the answer', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  of.backend.reply = ({ op }) => (op === 'change.add' ? 'hold' : undefined);
  of.add().click();
  await settle();
  expect([of.dialog() !== null, of.toast(), of.add().disabled]).toEqual([true, null, true]);
  // Pressed again, nothing more is sent.
  of.add().click();
  of.backend.release();
  await until(() => of.dialog() === null, 'the dialog has closed');
  expect([of.adds().length, of.toast()]).toEqual([1, bulkEdit.added]);
});

it('a preview shows before and after', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  await ready(of).catch(() => {});
  const whole = (n: number) => ['', RECORDS[n] as string];
  await until(() => of.samples().length === 3, 'the preview of whole records');
  expect(of.samples()).toEqual([0, 1, 2].map((n) => [whole(n)]));
  expect(of.one('.bulk-preview h3').textContent).toBe('First 3 records');
  expect([...of.dialog().querySelectorAll('.bulk-sample span')].map((span) => span.textContent)).toEqual([
    'Record 1',
    'Record 2',
    'Record 3',
  ]);
  const first = async () => {
    await ready(of);
    return of.samples()[0];
  };
  of.type('path', 'user.plan');
  of.type('value', '"pro"');
  await until(() => of.samples()[0]?.length === 2, 'the preview of the set');
  expect(await first()).toEqual([
    ['', '"free"'],
    ['after', '"pro"'],
  ]);
  of.type('path', 'user.other');
  await until(() => of.samples()[0]?.[0]?.[1] === bulkEdit.missing, 'the missing value');
  expect(await first()).toEqual([
    ['', bulkEdit.missing],
    ['after', '"pro"'],
  ]);
});

it('a remove and a rename show the path, and an array shows as a whole', async () => {
  const of = await page();
  await of.open(bulkEdit.removeField);
  of.type('path', 'user.plan');
  await until(() => of.samples()[0]?.[0]?.[0] === 'before', 'the preview of the removal');
  expect(of.samples()[0]).toEqual([['before', 'user.plan: "free"']]);
  of.type('path', 'user.none');
  await until(() => of.samples()[0]?.[0]?.[1] === bulkEdit.missing, 'the missing value');
  // Items are not removed by their place: the array stays as it is.
  of.type('path', 'tags[]');
  await until(() => of.samples()[0]?.[0]?.[1] === '[1,2]', 'the array');
  expect(of.samples()[0]).toEqual([
    ['', '[1,2]'],
    ['after', '[1,2]'],
  ]);
  closePages();

  const renaming = await page();
  await renaming.open(bulkEdit.renameField);
  renaming.type('path', 'user.plan');
  renaming.type('to', 'tier');
  await until(() => renaming.samples()[0]?.length === 2, 'the preview of the rename');
  expect(renaming.samples()[0]).toEqual([
    ['', 'user.plan: "free"'],
    ['after', 'user.tier: "free"'],
  ]);
  renaming.type('path', 'n');
  await until(() => renaming.samples()[0]?.[0]?.[1] === 'n: 0', 'a field of the record');
  expect(renaming.samples()[0]?.[1]).toEqual(['after', 'tier: 0']);
  renaming.type('path', 'nothing');
  await until(() => renaming.samples()[0]?.[0]?.[1] === bulkEdit.missing, 'the missing field');
  expect(renaming.samples()[0]).toHaveLength(1);
});

it('a set of each item shows the whole array', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  of.type('path', 'tags[]');
  of.type('value', '0');
  await until(() => of.samples()[0]?.[1]?.[0] === 'after', 'the preview');
  expect(of.samples()[0]).toEqual([
    ['', '[1,2]'],
    ['after', '[0,0]'],
  ]);
});

describe('an item of an array is not taken out or renamed, and the preview says so', () => {
  const unchanged = async (of: Page, value: string) => {
    await until(() => of.samples()[0]?.[0]?.[1] === value && of.samples()[0]?.length === 2, 'the preview');
    expect(of.samples()[0]).toEqual([
      ['', value],
      ['after', value],
    ]);
  };

  it('remove', async () => {
    const of = await page();
    await of.open(bulkEdit.removeField);
    of.type('path', 'tags[0]');
    await unchanged(of, '1');
    of.type('path', '.');
    await unchanged(of, RECORDS[0] as string);
  });

  it('rename', async () => {
    const of = await page();
    await of.open(bulkEdit.renameField);
    of.type('to', 'x');
    of.type('path', 'tags[0]');
    await unchanged(of, '1');
    of.type('path', '.');
    await unchanged(of, RECORDS[0] as string);
  });
});

it('a delete shows the records struck through', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await until(() => of.samples().length === 3, 'the preview');
  expect(of.samples()[0]).toEqual([['before', RECORDS[0]]]);
});

it('one record is called the record', async () => {
  const of = await page({ filter: 'n == 3' });
  await of.open(bulkEdit.deleteMatches);
  await until(() => of.samples().length === 1, 'the preview');
  expect(of.one('.bulk-preview h3').textContent).toBe(bulkEdit.oneSample);
  expect(of.shown()).toBe('1 record affected');
});

describe('the fields say what is wrong', () => {
  const settled = async () => {
    useClock();
    await pass(1_000);
  };

  it('a path that does not parse', async () => {
    const of = await page();
    await of.open(bulkEdit.removeField);
    of.type('path', 'user..plan');
    await until(() => of.problem() !== null, 'the refusal');
    expect([of.problem(), of.add().disabled]).toEqual([filters.expectedFieldPath, true]);
    // The last preview stays, marked as old.
    expect(of.one('.bulk-preview').classList.contains('stale')).toBe(true);
    of.type('path', 'user.plan');
    await ready(of);
    expect([of.problem(), of.one('.bulk-preview').classList.contains('stale')]).toEqual([null, false]);
  });

  it('a new name with a dot', async () => {
    const of = await page();
    await of.open(bulkEdit.renameField);
    of.type('path', 'n');
    for (const name of ['a.b', 'a b', 'a[0]', 'a"b']) {
      of.type('to', name);
      await settled();
      expect([of.problem(), of.add().disabled], name).toEqual([bulkEdit.oneWord, true]);
      vi.useRealTimers();
    }
    of.type('to', 'a-b');
    await ready(of);
    expect(of.problem()).toBeNull();
  });

  it('a value that is no JSON', async () => {
    const of = await page();
    await of.open(bulkEdit.setField);
    of.type('path', 'n');
    of.type('value', 'pro');
    await settled();
    expect([of.problem(), of.add().disabled]).toEqual([bulkEdit.notJsonValue, true]);
    expect(of.previews().at(-1)).toEqual({ op: 'delete' });
  });

  it('an empty field', async () => {
    const of = await page();
    await of.open(bulkEdit.setField);
    await settled();
    expect([of.problem(), of.add().disabled]).toEqual([null, true]);
    // Nothing is said while a field is empty, also when another one is wrong.
    of.type('value', 'pro');
    await pass(1_000);
    expect([of.problem(), of.add().disabled]).toEqual([null, true]);
    of.type('value', '1');
    of.type('path', '  ');
    await pass(1_000);
    expect([of.problem(), of.add().disabled]).toEqual([null, true]);
  });
});

it('an error is tied to the field that it is about', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  const marked = () =>
    (['path', 'value'] as const).map((name) => [
      of.input(name).getAttribute('aria-invalid'),
      of.input(name).getAttribute('aria-describedby'),
    ]);
  const [none, wrong] = [
    [null, null],
    ['true', 'bulk-problem'],
  ];
  expect(marked()).toEqual([none, none]);
  of.type('path', 'n');
  of.type('value', 'x');
  expect(of.one('#bulk-problem').textContent).toBe(bulkEdit.notJsonValue);
  expect(marked()).toEqual([none, wrong]);
  of.type('value', '1');
  of.type('path', 'a..b');
  await until(() => of.problem() !== null, 'the refusal of the path');
  expect(marked()).toEqual([wrong, none]);
  of.type('path', 'n');
  expect(marked()).toEqual([none, none]);
  closePages();

  const renaming = await page();
  await renaming.open(bulkEdit.renameField);
  renaming.type('path', 'n');
  renaming.type('to', 'a.b');
  expect(renaming.input('to').getAttribute('aria-invalid')).toBe('true');
  expect(renaming.input('path').hasAttribute('aria-invalid')).toBe(false);
  // What is about no field marks none.
  renaming.type('to', 'm');
  await ready(renaming);
  const { file } = renaming.session.place as { file: { pending: object } };
  file.pending = { ...file.pending, saving: 0.2 };
  renaming.session.emit('changes');
  expect(renaming.problem()).toBe(editing.waitForSave);
  expect(renaming.dialog().querySelector('[aria-invalid]')).toBeNull();
});

it('the preview follows the typing', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  useClock();
  await pass(1_000);
  of.backend.sent.length = 0;
  of.type('path', 'n');
  for (const value of ['1', '12', '123']) {
    of.type('value', value);
    await pass(100);
  }
  expect(of.previews()).toEqual([]);
  await pass(299);
  expect(of.previews()).toEqual([{ op: 'set', path: 'n', text: '123' }]);
});

it('a late answer of an older preview is not shown', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  useClock();
  await pass(1_000);
  const answer = (value: string): BulkPreviewAnswer => ({
    count: 12,
    complete: true,
    samples: [{ id: '1', number: 1, before: '"free"', after: value }],
  });
  const waiting: ((value: BulkPreviewAnswer) => void)[] = [];
  vi.spyOn(of.session.changes, 'preview').mockImplementation(
    () => new Promise<BulkPreviewAnswer>((resolve) => waiting.push(resolve)),
  );
  of.type('path', 'n');
  of.type('value', '1');
  await pass(400);
  const before = of.samples();
  of.type('value', '2');
  await pass(400);
  expect([waiting.length, of.add().disabled]).toEqual([2, true]);
  // Nothing flashes while the answer is awaited.
  expect(of.samples()).toEqual(before);
  waiting[1]?.(answer('2'));
  await pass(0);
  waiting[0]?.(answer('1'));
  await pass(0);
  expect(of.samples()[0]?.[1]).toEqual(['after', '2']);
  expect(of.add().disabled).toBe(false);
});

it('a late refusal of an older preview changes nothing', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  useClock();
  await pass(1_000);
  const waiting: { resolve(value: BulkPreviewAnswer): void; reject(error: unknown): void }[] = [];
  vi.spyOn(of.session.changes, 'preview').mockImplementation(
    () => new Promise<BulkPreviewAnswer>((resolve, reject) => waiting.push({ resolve, reject })),
  );
  of.type('path', 'n');
  of.type('value', '1');
  await pass(400);
  of.session.emit('changes');
  const rev = of.session.place as unknown as { file: { pending: { rev: number } } };
  rev.file.pending = { ...rev.file.pending, rev: rev.file.pending.rev + 1 };
  of.session.emit('changes');
  await pass(400);
  expect(waiting).toHaveLength(2);
  waiting[1]?.resolve({ count: 12, complete: true, samples: [] });
  await pass(0);
  waiting[0]?.reject(new RequestError('changed', told('The file has changed')));
  await pass(0);
  expect([of.problem(), of.add().disabled]).toEqual([null, false]);
});

it('it waits for the count', async () => {
  const of = await page({ isCounting: true });
  await of.open(bulkEdit.deleteMatches);
  await settle();
  expect(of.shown()).toBe('5 records affected, still counting');
  const line = of.one('.count-line');
  expect(['role', 'aria-busy'].map((name) => line.getAttribute(name))).toEqual(['status', 'true']);
  expect([of.add().textContent, of.add().disabled]).toEqual([editing.stillCounting, true]);
  of.count({ matched: 7, done: true });
  await ready(of);
  expect([of.shown(), of.add().textContent, of.problem()]).toEqual([
    '7 records affected',
    bulkEdit.add,
    null,
  ]);
  expect(line.getAttribute('aria-busy')).toBe('false');
  // The same words are not put there again, or a reader would say them with each letter that is typed.
  const words = line.firstChild;
  of.session.emit('changes');
  expect(line.firstChild).toBe(words);
  of.count({ matched: 7, cancelled: true });
  expect(of.problem()).toBe(bulkEdit.countStopped);
  expect([of.add().disabled, of.add().textContent]).toEqual([true, bulkEdit.add]);
  expect(of.one('.count-line').hidden).toBe(true);
});

it('a count that has failed is as one that was stopped', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  const view = of.session.place?.windows?.view.id;
  of.backend.push({ ...failure('internal', 'The pass has failed'), view });
  await until(() => of.problem() !== null, 'the fault');
  expect([of.problem(), of.add().disabled, of.one('.count-line').hidden]).toEqual([
    bulkEdit.countStopped,
    true,
    true,
  ]);
});

it('a refusal of a dialog that was closed is told at the bottom', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  of.backend.reply = ({ op }) => (op === 'change.add' ? 'hold' : undefined);
  of.add().click();
  await settle();
  button(common.cancel, of.dialog()).click();
  const told = vi.spyOn(of.session, 'tell');
  const { id } = of.backend.requests('change.add')[0] as { id: number };
  of.backend.push({ ...failure('saving', editing.waitForSave), re: id });
  await until(() => told.mock.calls.length > 0, 'the message');
  expect(told).toHaveBeenCalledWith(editing.waitForSave);
});

it('an item of the menu that is out of date does nothing', async () => {
  const of = await page();
  of.menu().click();
  const { file } = of.session.place as { file: { pending: object } };
  file.pending = { ...file.pending, saving: 0.5 };
  button(bulkEdit.deleteMatches, document.querySelector('.popover') as HTMLElement).click();
  expect(of.dialog()).toBeNull();
});

it('a set of no records cannot be added', async () => {
  const of = await page({ isCounting: true });
  await of.open(bulkEdit.deleteMatches);
  of.count({ matched: 0, done: true });
  await settle();
  expect([of.shown(), of.add().disabled]).toEqual(['0 records affected', true]);
  expect(of.one('.bulk-preview h3').hidden || of.samples().length > 0).toBe(true);
});

it('another tab changes the file', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  expect([of.shown(), of.samples()[0]?.[0]?.[1]]).toEqual(['12 records affected', RECORDS[0]]);
  await deleteInOtherTab(of, 0);
  await until(() => of.samples()[0]?.[0]?.[1] === RECORDS[1], 'the preview of now');
  await until(() => of.shown() === '11 records affected', 'the count of now');
});

it('the button is off while the preview is from before a change', async () => {
  const of = await page({ filter: 'user.plan == "free"' });
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  of.backend.reply = ({ op }) => (op === 'bulk.preview' ? 'hold' : undefined);
  const other = connect(of.backend.server);
  const { view } = await other.ask('view.open', { file: 1, container: [], spec: null });
  const window = { view: view.id, from: { fraction: 0 }, dir: 1 as const, count: 3, inclusive: true };
  const { records } = await other.ask('view.window', window);
  for (const { id } of records) {
    const set = { kind: 'set' as const, container: [], id, path: ['user', 'plan'], text: '"pro"' };
    await other.ask('change.add', { file: 1, change: set });
  }
  other.transport.close();
  await until(() => of.shown() === '9 records affected', 'the count of now');
  // Still the records of before.
  expect(of.samples()[0]?.[0]?.[1]).toBe(RECORDS[0]);
  expect(of.add().disabled).toBe(true);
  of.backend.release();
  await ready(of);
  expect(of.samples()[0]?.[0]?.[1]).toBe(RECORDS[3]);
});

it('records that stay as they are', async () => {
  const file = lines();
  const make = (index: number): SampleRecord =>
    index < 2
      ? { text: RECORDS[index] as string, valid: true }
      : { text: '{"n":', valid: false, reason: 'the value is not complete' };
  file.content = { count: 4, recordBytes: 80, make };
  for (const kind of ['set', 'remove', 'rename', 'delete'] as const) {
    const of = await page({ file, filter: '$bytes > 0' });
    await of.open(TITLES[kind]);
    await until(() => of.session.place?.count?.done === true, 'the count');
    const note = of.one('.broken-stay');
    expect([kind, note.hidden]).toEqual([kind, kind === 'delete']);
    if (kind !== 'delete') expect(note.textContent).toBe('2 broken records stay as they are');
    closePages();
  }
});

it('records that are too large stay as they are', async () => {
  const of = await page();
  const answer = (tooLarge?: number) => {
    of.backend.reply = ({ op }) =>
      op === 'bulk.preview'
        ? { count: 12, complete: true, samples: [], ...(tooLarge !== undefined && { tooLarge }) }
        : undefined;
  };
  answer(2);
  await of.open(bulkEdit.removeField);
  of.type('path', 'n');
  await ready(of);
  expect(of.one('.large-stay').textContent).toBe('2 records above 67.1 MB stay as they are');
  answer(1);
  of.type('path', 'user');
  await until(
    () => of.one('.large-stay').textContent === '1 record above 67.1 MB stays as it is',
    'the line',
  );
  of.count({ matched: 12, cancelled: true });
  expect(of.one('.large-stay').hidden).toBe(true);
  of.count({ matched: 12, done: true });
  expect(of.one('.large-stay').hidden).toBe(false);
  answer();
  of.type('path', 'tags');
  await until(() => of.one<HTMLElement>('.large-stay').hidden === true, 'no line');
});

it('a sentence that is hidden is not said', async () => {
  const of = await page();
  of.backend.reply = ({ op }) =>
    op === 'bulk.preview' ? { count: 12, complete: true, samples: [], tooLarge: 2 } : undefined;
  await of.open(bulkEdit.deleteMatches);
  const said = () =>
    (of.dialog().getAttribute('aria-describedby') ?? '')
      .split(' ')
      .map((id) => document.getElementById(id)?.textContent)
      .filter((text) => text !== '');
  await until(() => !of.one('.large-stay').hidden, 'all sentences');
  const where = `${exportTexts.whereFilter}n >= 0`;
  expect(said()).toEqual([where, '12 records affected', '2 records above 67.1 MB stay as they are']);
  of.count({ matched: 12, cancelled: true });
  expect(said()).toEqual([where]);
});

it('what a reader says of each dialog', async () => {
  const of = await page();
  const said = () =>
    (of.dialog().getAttribute('aria-describedby') ?? '')
      .split(' ')
      .map((id) => document.getElementById(id)?.textContent);
  const where = `${exportTexts.whereFilter}n >= 0`;
  for (const [kind, sentences] of [
    ['set', [where]],
    ['remove', [where]],
    ['rename', [where]],
    ['delete', [where, '12 records affected']],
  ] as const) {
    await of.open(TITLES[kind]);
    expect([kind, said().filter((text) => text !== '')]).toEqual([kind, sentences]);
    // A name that a record has already goes away with a rename, and with nothing else.
    const sentence = 'Where a record has both fields, the one that had the new name before is removed';
    expect(of.dialog().textContent?.includes(sentence)).toBe(kind === 'rename');
    button(common.cancel, of.dialog()).click();
  }
});

it('one broken record stays as it is', async () => {
  const of = await page({ isCounting: true });
  await of.open(bulkEdit.setField);
  of.count({ matched: 3, broken: 1, done: true });
  expect(of.one('.broken-stay').textContent).toBe('1 broken record stays as it is');
  of.count({ matched: 3, done: true });
  expect(of.one('.broken-stay').hidden).toBe(true);
});

it('the where line', async () => {
  const long = `n >= 0 or user.plan == "${'x'.repeat(300)}\u202e"`;
  const of = await page({ filter: long });
  // Each dialog names the sentences that describe it.
  const htmlOf = (line: Element) => line.outerHTML.replace(/ id="[^"]*"/, '');
  const lineOfExport = async () => {
    $('bulk-edit').click();
    const lines = [...of.dialog().querySelectorAll('.where-line')].map(htmlOf);
    button('Cancel', of.dialog()).click();
    return lines;
  };
  const lineOfBulk = async () => {
    await of.open(bulkEdit.deleteMatches);
    const lines = [...of.dialog().querySelectorAll('.where-line')].map(htmlOf);
    button('Cancel', of.dialog()).click();
    return lines;
  };
  const expected = await lineOfExport();
  expect(await lineOfBulk()).toEqual(expected);
  expect(expected.join('')).toContain(exportTexts.whereFilter);
  expect(expected.join('')).not.toContain('\u202e');
  expect(expected.join('').length).toBeLessThan(400);
  // A chain of stages.
  const stages = [
    { id: 1, parent: null as never, text: 'n >= 0', rest: false, name: 'errors\u2066' },
    { id: 2, parent: 1, text: 'n >= 1', rest: false },
  ] as Stage[];
  await putOnStage(of.session, stages, 2);
  const chain = await lineOfExport();
  expect(chain[0]).toContain('In ');
  expect(chain[0]).toContain('›');
  expect(await lineOfBulk()).toEqual(chain);
});

it('by keyboard', async () => {
  const of = await page();
  of.menu().focus();
  of.menu().click();
  expect(document.activeElement).toBe(of.items()[0]);
  press('ArrowDown');
  press('ArrowDown');
  expect(document.activeElement).toBe(of.items()[2]);
  (document.activeElement as HTMLButtonElement).click();
  await settle();
  expect(of.dialog().getAttribute('aria-label')).toBe(bulkEdit.renameTitle);
  expect(document.activeElement).toBe(of.input('path'));
  await until(() => of.session.place?.profile !== null, 'the profile');
  const list = of.dialog().querySelector(`#${of.input('path').getAttribute('list')}`) as HTMLElement;
  await until(() => list.children.length > 0, 'the field names');
  const names = [...list.querySelectorAll('option')].map((option) => option.value);
  expect(names).toContain('n');
  of.type('path', 'n');
  of.type('to', 'm');
  await ready(of);
  of.input('to').focus();
  // Enter in a field presses the button that adds, as the form of the dialog does.
  of.add().click();
  await until(() => of.dialog() === null, 'the dialog has closed');
  expect(of.adds()).toHaveLength(1);
});

it('a delete leaves the focus on Cancel when the button can be pressed', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  const cancel = button(common.cancel, of.dialog());
  expect(document.activeElement).toBe(cancel);
  await ready(of);
  expect(document.activeElement).toBe(cancel);
});

it('a held key presses nothing in a dialog', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  const enter = (repeat: boolean) =>
    new KeyboardEvent('keydown', { key: 'Enter', repeat, bubbles: true, cancelable: true });
  for (const target of [button(common.cancel, of.dialog()), of.add()]) {
    expect([target.dispatchEvent(enter(true)), target.dispatchEvent(enter(false))]).toEqual([false, true]);
  }
});

it('a refused add keeps the dialog', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  of.backend.reply = ({ op }) => (op === 'change.add' ? failure('saving', editing.waitForSave) : undefined);
  of.add().click();
  await until(() => of.problem() !== null, 'the refusal');
  expect([of.problem(), of.toast(), of.add().disabled]).toEqual([editing.waitForSave, null, false]);
});

it('a save that runs holds the button', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  const { file } = of.session.place as { file: { pending: object } };
  file.pending = { ...file.pending, saving: 0.2 };
  of.session.emit('changes');
  expect([of.problem(), of.add().disabled]).toEqual([editing.waitForSave, true]);
  file.pending = { ...file.pending, saving: null };
  of.session.emit('changes');
  expect([of.problem(), of.add().disabled]).toEqual([null, false]);
});

it('names and values are text', async () => {
  const records = ['{"<img src=x onerror=alert(1)>\\u202e":"a\\nb<b>\\u2066","n":1}'];
  const of = await page({ records, filter: 'n == 1' });
  await of.open(bulkEdit.removeField);
  await until(() => of.samples().length === 1, 'the whole record');
  await until(() => of.session.place?.profile !== null, 'the profile');
  of.type('path', '."<img src=x onerror=alert(1)>\u202e"');
  await ready(of);
  expect(of.dialog().querySelector('img, b')).toBeNull();
  expect(of.dialog().textContent).not.toMatch(/[\u202e\u2066]/);
  expect(of.samples()[0]?.[0]?.[1]).toContain('<img src=x');
  // A name with such a mark is not offered: the list of the browser would show it as it is.
  const names = [...of.dialog().querySelectorAll('datalist option')].map(
    (o) => (o as HTMLOptionElement).value,
  );
  expect(names).toEqual(['n']);
});

it('a view that is gone closes the dialog', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  useClock();
  of.type('path', 'n');
  of.type('value', '1');
  const { place } = of.session;
  void of.session.reload(place?.file as never);
  await pass(1_000);
  expect(of.dialog()).toBeNull();
  expect(of.toast()).toBe(pending.dialogClosed);
  of.backend.sent.length = 0;
  await pass(10_000);
  expect(of.previews()).toEqual([]);
});

it('a change of the filter closes the dialog', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await of.session.setFilter('n > 3');
  await until(() => of.dialog() === null, 'the dialog has closed');
  expect(of.session.notice).toBe(pending.dialogOutdated);
});

it('a count that moves asks for the preview again, not too often', async () => {
  const of = await page({ isCounting: true });
  await of.open(bulkEdit.deleteMatches);
  useClock();
  await pass(3_000);
  of.backend.sent.length = 0;
  for (let matched = 6; matched < 30; matched++) {
    of.count({ matched });
    await pass(100);
  }
  // 2.4 seconds of counting.
  expect(of.previews().length).toBeLessThanOrEqual(2);
  expect(of.previews().length).toBeGreaterThanOrEqual(1);
  await pass(3_000);
  of.backend.sent.length = 0;
  of.count({ matched: 29 });
  await pass(3_000);
  expect(of.previews()).toEqual([]);
});

it('a preview of a view that is gone says nothing', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  useClock();
  await pass(1_000);
  for (const code of ['cancelled', 'not_open'] as const) {
    of.backend.reply = ({ op }) => (op === 'bulk.preview' ? failure(code, 'The reason') : undefined);
    of.session.emit('changes');
    Object.assign((of.session.place as { file: { pending: object } }).file, {
      pending: {
        ...(of.session.place as { file: { pending: { rev: number } } }).file.pending,
        rev: code.length,
      },
    });
    of.session.emit('changes');
    await pass(1_000);
    expect(of.problem()).toBeNull();
  }
});

it('the preview is asked again when the file has changed and the count has not', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  const other = connect(of.backend.server);
  const { view } = await other.ask('view.open', { file: 1, container: [], spec: null });
  const window = { view: view.id, from: { fraction: 0 }, dir: 1 as const, count: 1, inclusive: true };
  const { records } = await other.ask('view.window', window);
  const id = records[0]?.id as RecordId;
  const set = { kind: 'set' as const, container: [], id, path: ['user', 'plan'], text: '"new"' };
  await other.ask('change.add', { file: 1, change: set });
  other.transport.close();
  await until(() => Boolean(of.samples()[0]?.[0]?.[1]?.includes('"new"')), 'the preview of now');
  expect(of.shown()).toBe('12 records affected');
});

it('a preview that fails after one that was shown turns the button off', async () => {
  const of = await page();
  await of.open(bulkEdit.deleteMatches);
  await ready(of);
  of.backend.reply = ({ op }) =>
    op === 'bulk.preview' ? failure('changed', 'The file has changed') : undefined;
  await deleteInOtherTab(of, 0);
  await until(() => of.problem() !== null, 'the refusal');
  expect([of.problem(), of.add().disabled]).toEqual(['The file has changed', true]);
});

it('a count does not hold back a preview that was typed for', async () => {
  const of = await page({ isCounting: true });
  await of.open(bulkEdit.setField);
  useClock();
  await pass(500);
  of.backend.sent.length = 0;
  of.type('path', 'n');
  of.type('value', '1');
  await pass(100);
  of.count({ matched: 9 });
  await pass(200);
  expect(of.previews()).toEqual([{ op: 'set', path: 'n', text: '1' }]);
});

it('the same settings are not asked for twice', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  of.type('path', 'n');
  of.type('value', '1');
  await ready(of);
  useClock();
  await pass(1_000);
  of.backend.sent.length = 0;
  of.type('value', ' 1 ');
  await pass(1_000);
  expect([of.previews(), of.add().disabled]).toEqual([[], false]);
});

it('a message that stays is not written again', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  of.type('path', 'n');
  of.type('value', 'x');
  const node = of.one('.dialog-error').firstChild;
  of.type('value', 'xy');
  expect(of.problem()).toBe(bulkEdit.notJsonValue);
  expect(of.one('.dialog-error').firstChild).toBe(node);
});

it('what the server refused goes with the next change of a field', async () => {
  const of = await page();
  await of.open(bulkEdit.setField);
  of.type('path', 'n');
  of.type('value', '1');
  await ready(of);
  of.backend.reply = ({ op }) => (op === 'change.add' ? failure('change_refused', 'No room') : undefined);
  of.add().click();
  await until(() => of.problem() !== null, 'the refusal');
  of.type('value', '2');
  expect(of.problem()).toBeNull();
});

it('a dialog that was closed asks for nothing more', async () => {
  const of = await page({ isCounting: true });
  await of.open(bulkEdit.setField);
  useClock();
  await pass(3_000);
  of.backend.sent.length = 0;
  of.type('path', 'n');
  of.type('value', '1');
  button(common.cancel, of.dialog()).click();
  await pass(5_000);
  expect(of.previews()).toEqual([]);
  // And when nothing was waiting.
  vi.useRealTimers();
  await of.open(bulkEdit.deleteMatches);
  useClock();
  await pass(3_000);
  button(common.cancel, of.dialog()).click();
  of.backend.sent.length = 0;
  of.count({ matched: 100 });
  await pass(5_000);
  expect(of.previews()).toEqual([]);
});

it('another file closes the dialog', async () => {
  const other = { ...lines(), name: 'other.jsonl' };
  const of = await page({ others: [other] });
  await of.open(bulkEdit.deleteMatches);
  await of.session.openFiles(['/data/logs/other.jsonl']);
  await until(() => of.dialog() === null, 'the dialog has closed');
  expect(of.session.notice).toBeNull();
});

it('a quoted name with a dot or brackets is one name', async () => {
  const records = ['{"a[]":7,"b.c":2}'];
  const of = await page({ records, filter: '$bytes > 0' });
  await of.open(bulkEdit.renameField);
  of.type('path', '."b.c"');
  of.type('to', 'd');
  await until(() => of.samples()[0]?.length === 2, 'the preview of the rename');
  expect(of.samples()[0]).toEqual([
    ['', '."b.c": 2'],
    ['after', '.d: 2'],
  ]);
  of.type('path', '."a[]"');
  await until(() => Boolean(of.samples()[0]?.[0]?.[1]?.startsWith('."a[]"')), 'the other name');
  expect(of.samples()[0]).toEqual([
    ['', '."a[]": 7'],
    ['after', '.d: 7'],
  ]);
});

it('a sign that turns the text is replaced in the preview', async () => {
  // The character itself in the record, not its escape.
  const records = ['{"a":"x\u202ey","n":1}'];
  const of = await page({ records, filter: 'n == 1' });
  await of.open(bulkEdit.setField);
  of.type('path', 'a');
  of.type('value', '"z\u2066"');
  await until(() => of.samples()[0]?.length === 2, 'the preview');
  expect(of.samples()[0]).toEqual([
    ['', '"x\ufffdy"'],
    ['after', '"z\ufffd"'],
  ]);
});

it('a new record is called so above its preview', async () => {
  const of = await page();
  const sample = (id: string) => ({ id, number: null, before: '1', after: null });
  vi.spyOn(of.session.changes, 'preview').mockResolvedValue({
    count: 2,
    complete: true,
    samples: [sample('+1'), sample('5')],
  });
  await of.open(bulkEdit.deleteMatches);
  await until(() => of.samples().length === 2, 'the preview');
  const titles = [...of.dialog().querySelectorAll('.bulk-sample')].map(
    (one) => one.querySelector('span')?.textContent ?? null,
  );
  // A record with no number that is not new has no title.
  expect(titles).toEqual([bulkEdit.sampleNew, null]);
});

it('a new name is taken letter by letter', async () => {
  const of = await page();
  await of.open(bulkEdit.renameField);
  of.type('path', 'n');
  of.type('to', '$&');
  await until(() => of.samples()[0]?.length === 2, 'the preview');
  expect(of.samples()[0]?.[1]).toEqual(['after', '$&: 0']);
});

it('the field names follow a profile that comes later', async () => {
  const of = await page();
  await of.open(bulkEdit.removeField);
  const place = of.session.place as unknown as { profile: object };
  place.profile = { ...place.profile, fields: [{ path: 'later', types: [] }] };
  of.session.emit('profile');
  const names = [...of.dialog().querySelectorAll('datalist option')].map(
    (option) => (option as HTMLOptionElement).value,
  );
  expect(names).toEqual(['later']);
});
