// @vitest-environment happy-dom
// "Export matching records": the button and its dialog, on the demo server.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { RequestError } from '../src/client.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { ErrorCode, ExportAnswer, ViewCount } from '../src/protocol/index.ts';
import { labelOf } from '../src/stages.ts';
import { failure, until } from './backend.ts';
import { noteChains, putOnStage } from './chains.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage, press } from './panels-page.ts';
import { fileOf } from './view.ts';

afterEach(closePages);

const DIR = '/data/logs/';
const lines = (name = 'events.jsonl'): SampleFile => ({
  ...fileOf(Array.from({ length: 20 }, (_, n) => `{"n":${n}}`)),
  ...{ dir: DIR, name },
});

interface Options {
  file?: SampleFile;
  filter?: string;
  isReadOnly?: boolean;
  /** The count is told by the test. */
  isCounting?: boolean;
}

/** A page with a filter, and the dialog. */
async function exporting({ file = lines(), filter = 'n >= 0', isReadOnly, isCounting }: Options = {}) {
  const filtering = isCounting ? { filtering: { records: 1, step: new Stepper() } } : {};
  const { backend, session } = await openPage({ samples: [file], ...filtering }, (backend) => {
    if (!isReadOnly) return;
    // Everything else as the demo says it.
    const { connect } = backend;
    backend.connect = () => {
      const transport = connect.call(backend);
      const { onMessage } = transport;
      transport.onMessage = (listener) =>
        onMessage.call(transport, (message) =>
          listener('limits' in message ? { ...message, readOnly: true } : message),
        );
      return transport;
    };
  });
  await session.setFilter(filter);
  const count = (facts: Partial<ViewCount>) => {
    const view = session.place?.windows?.view.id;
    const start = { matched: 0, checked: 1, total: null, share: 0.5, done: false, skipped: 0, broken: 0 };
    backend.push({ ev: 'view.count', view, ...start, elapsed: 1, ticks: [], ...facts });
  };
  if (isCounting) count({ matched: 5 });
  else if (filter) await until(() => session.place?.count?.done === true, 'the count');
  else await until(() => !($('bulk-edit') as HTMLButtonElement).disabled, 'the button');
  const dialogs = () => [...document.querySelectorAll('dialog')];
  const dialog = () => dialogs()[0] as HTMLDialogElement;
  const names = (within: ParentNode) =>
    [...within.querySelectorAll('footer button')].map(({ textContent }) => textContent);
  $('bulk-edit').click();
  return {
    ...{ backend, session, count, dialogs, dialog, names },
    path: () => dialog().querySelector('input') as HTMLInputElement,
    type: (path: string) => {
      const input = dialog().querySelector('input') as HTMLInputElement;
      input.value = path;
      input.dispatchEvent(new Event('input', { bubbles: true }));
    },
    choose: (format: string) => {
      const select = dialog().querySelector('select.format') as HTMLSelectElement;
      select.value = format;
      select.dispatchEvent(new Event('change', { bubbles: true }));
    },
    says: () => dialog().querySelector('.dialog-body')?.textContent ?? '',
    error: () => dialog().querySelector<HTMLElement>('[role="alert"]:not([hidden])')?.textContent ?? null,
    click: async (name: string, within: ParentNode = dialog()) => {
      button(name, within).click();
      await settle();
    },
    /** The message at the bottom, when it is not in a dialog. */
    toast: () => document.querySelector('body > .toast')?.textContent ?? null,
    exports: () => backend.requests('export').map(({ id: _, op: __, view: ___, ...fields }) => fields),
  };
}

it('the button waits for a match', async () => {
  const { session, dialogs, dialog, count, click } = await exporting({ isCounting: true });
  const isOff = () => ($('bulk-edit') as HTMLButtonElement).disabled;
  expect($('bulk-edit').textContent).toBe('Export…');
  expect([isOff(), dialogs().length]).toEqual([false, 1]);
  expect(dialog().getAttribute('aria-label')).toBe('Export matching records');
  await click('Cancel');
  expect(dialogs()).toEqual([]);
  count({ matched: 0 });
  expect(isOff()).toBe(true);
  count({ matched: 1 });
  expect(isOff()).toBe(false);
  await session.setFilter('');
  await until(() => session.place?.windows !== null, 'the view without a filter');
  expect(isOff()).toBe(false);
});

it('the format changes the extension', async () => {
  const { path, choose, type, says, click, exports, dialog } = await exporting();
  expect(says()).toContain('Where n >= 0');
  expect(path().value).toBe('/data/logs/events.filtered.jsonl');
  const formats = dialog().querySelectorAll('select.format option');
  expect([...formats].map(({ textContent }) => textContent)).toEqual([
    'JSONL, one record per line',
    'JSON array',
    'CSV, a table with commas',
    'TSV, a table with tabs',
  ]);
  choose('json');
  expect(path().value).toBe('/data/logs/events.filtered.json');
  choose('jsonl');
  expect(path().value).toBe('/data/logs/events.filtered.jsonl');
  // Not a name without one of the two.
  for (const typed of ['/data/matches', '/data/matches.txt', '/data.json/matches']) {
    type(typed);
    choose('json');
    expect(path().value).toBe(typed);
    choose('jsonl');
    expect(path().value).toBe(typed);
  }
  type('/data/matches.JSONL');
  choose('json');
  expect(path().value).toBe('/data/matches.json');
  await click('Export');
  expect(exports()).toEqual([{ format: 'json', path: '/data/matches.json' }]);
});

it('the path starts as the name of the file', async () => {
  const pathFor = async (file: SampleFile) => {
    const { path } = await exporting({ file });
    const { value } = path();
    closePages();
    return value;
  };
  expect(await pathFor(lines('a.b.ndjson'))).toBe('/data/logs/a.b.filtered.jsonl');
  expect(await pathFor(lines('plain'))).toBe('/data/logs/plain.filtered.jsonl');
  const { session, click, path } = await exporting();
  await click('Cancel');
  // A copy lies in a folder of the program, and has another name there. That is no place to write to.
  Object.assign(session.active?.info ?? {}, { name: 'dropped.json', path: '/internal/copies/1f/copy' });
  $('bulk-edit').click();
  expect(path().value).toBe('dropped.filtered.jsonl');
});

it('the number is live', async () => {
  const { count, says } = await exporting({ isCounting: true });
  expect(says()).toContain('5 records to export so far');
  count({ matched: 1_234 });
  expect(says()).toContain('1,234 records to export so far');
  count({ matched: 1_300, cancelled: true });
  expect(says()).toContain('1,300 records to export so far');
  count({ matched: 1, done: true, share: 1 });
  expect(says()).toContain('1 record to export');
  expect(says()).not.toContain('so far');
});

it('broken records are told before', async () => {
  const { count, says, choose } = await exporting({ isCounting: true });
  count({ matched: 9, broken: 2 });
  expect(says()).not.toContain('left out');
  choose('json');
  expect(says()).toMatch(/Broken records are left out/);
  count({ matched: 9, broken: 2, done: true });
  expect(says()).toContain('2 broken records are left out');
  count({ matched: 9, broken: 1, done: true });
  expect(says()).toContain('1 broken record is left out');
  count({ matched: 9, done: true });
  expect(says()).not.toContain('left out');
});

it('an existing file asks', async () => {
  const { click, type, dialogs, names, exports, toast } = await exporting();
  type('/data/matches.jsonl');
  await click('Export');
  expect(toast()).toBe('Exported 20 records to /data/matches.jsonl');
  const again = async () => {
    $('bulk-edit').click();
    type('/data/matches.jsonl');
    await click('Export');
    const question = dialogs()[1] as HTMLElement;
    expect(question.querySelector('.dialog-body')?.textContent).toBe('matches.jsonl exists. Replace it?');
    expect(names(question)).toEqual(['Cancel', 'Replace']);
    return question;
  };
  await click('Cancel', await again());
  expect(dialogs()).toHaveLength(1); // to choose another name
  expect(exports()).toHaveLength(2);
  await click('Cancel');
  await click('Replace', await again());
  await until(() => dialogs().length === 0, 'the end');
  expect(exports().at(-1)).toEqual({ format: 'jsonl', path: '/data/matches.jsonl', overwrite: true });
});

it('the open file is never replaced', async () => {
  const { click, type, dialogs, error, backend } = await exporting();
  type(`${DIR}events.jsonl`);
  await click('Export');
  expect(error()).toContain('is open here. Choose another name.');
  expect(dialogs()).toHaveLength(1);
  // Also when the server asks.
  backend.reply = ({ op }) => (op === 'export' ? failure('exists', 'events.jsonl exists') : undefined);
  await click('Export');
  expect(error()).toBe('events.jsonl is open here. Choose another name.');
  expect(dialogs()).toHaveLength(1);
});

it('the result is told after the dialog has closed', async () => {
  const { backend, click, dialogs, toast, choose } = await exporting();
  backend.reply = ({ op }) =>
    op === 'export' ? { records: 1_234, skipped: 3, failed: 0, path: '/real/a.json' } : undefined;
  choose('json');
  await click('Export');
  expect(dialogs()).toEqual([]);
  expect(toast()).toBe('Exported 1,234 records to /real/a.json, 3 broken records left out');
});

it('an export can be stopped', async () => {
  const written = { records: 20, skipped: 0, failed: 0, path: '/data/a.jsonl' };
  const cancelled = failure('cancelled', 'The request was stopped.');
  const ends = [
    [cancelled, null],
    // It was done before the server read the `cancel`.
    [written, 'Exported 20 records to /data/a.jsonl before it was stopped'],
  ] as const;
  for (const stop of ['Cancel', 'Close', 'Escape']) {
    for (const [end, told] of ends) {
      const { backend, click, dialogs, dialog, says, path, toast } = await exporting();
      backend.reply = ({ op }) => (op === 'export' ? 'hold' : undefined);
      expect(says()).not.toContain('Exporting…');
      await click('Export');
      expect(says()).toContain('Exporting…');
      expect(path().disabled).toBe(true);
      for (const name of ['Export', 'Download']) expect(button(name, dialog()).disabled).toBe(true);
      const [request] = backend.requests('export');
      if (stop === 'Escape') press('Escape', dialog());
      else await click(stop);
      await settle();
      expect(backend.requests('cancel').map(({ target }) => target)).toEqual([request?.id]);
      // Until the server says how it ended, "Cancel" leaves the dialog there.
      expect([stop, dialogs().length, toast()]).toEqual([stop, stop === 'Cancel' ? 1 : 0, null]);
      if (stop === 'Cancel') expect(says()).toContain('Stopping…');
      backend.push({ ...end, re: request?.id });
      await settle();
      expect([stop, dialogs().length, toast()]).toEqual([stop, 0, told]);
      closePages();
    }
  }
});

it('an error stays in the dialog', async () => {
  const { backend, click, error, dialogs, path, type, says } = await exporting();
  for (const code of ['no_space', 'write_failed', 'outside_root'] satisfies ErrorCode[]) {
    backend.reply = ({ op }) => (op === 'export' ? failure(code, `${code} <b>here</b>`) : undefined);
    await click('Export');
    expect(error()).toBe(`${code} <b>here</b>`);
    expect(dialogs()).toHaveLength(1);
    expect(path().disabled).toBe(false);
    expect(says()).not.toContain('Exporting…');
  }
  type('/other.jsonl');
  expect(error()).toBeNull();
  type('  ');
  expect(button('Export', dialogs()[0]).disabled).toBe(true);
  expect(button('Download', dialogs()[0]).disabled).toBe(false);
});

it('a refusal of the program is shown', async () => {
  const { backend, click, error } = await exporting();
  const refusal = 'This version of bigjson cannot do this yet.';
  backend.reply = ({ op }) => (op === 'export' ? failure('internal', refusal) : undefined);
  await click('Export');
  expect(error()).toBe(refusal);
  await click('Download');
  expect(error()).toBe(refusal);
});

it('a failed download shows no path', async () => {
  const { backend, click, error } = await exporting();
  const path = '/internal/downloads/6b1f';
  const answers: [ErrorCode, string, string][] = [
    ['no_space', `There is not enough space for ${path}`, 'There is not enough space for the download.'],
    ['write_failed', `${path} cannot be written: full`, 'The download cannot be written.'],
    ['exists', `${path} exists`, 'The download cannot be written.'],
    ['outside_root', `${path} is outside`, 'The download cannot be written.'],
    ['write_failed', 'C:\\downloads\\6b1f is gone', 'The download cannot be written.'],
    // The program names no path, and says what to do.
    ['write_failed', '8 downloads are waiting already.', '8 downloads are waiting already.'],
  ];
  for (const [code, message, shown] of answers) {
    backend.reply = ({ op }) => (op === 'export' ? failure(code, message) : undefined);
    await click('Download');
    expect(error()).toBe(shown);
  }
});

it('read only offers a download', async () => {
  const { dialog, names, says, exports, click, session } = await exporting({ isReadOnly: true });
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  expect(session.readOnly).toBe(true);
  expect(dialog().querySelector('input')).toBeNull();
  expect(says()).not.toContain('Write to');
  expect(names(dialog())).toEqual(['Cancel', 'Download']);
  await click('Download');
  expect(exports()).toEqual([{ format: 'jsonl' }]);
  closePages();
  const other = await exporting();
  expect(other.names(other.dialog())).toEqual(['Cancel', 'Download', 'Export']);
});

it('a download is a link', async () => {
  const { backend, click, toast, dialogs, exports, choose } = await exporting();
  const clicked: [string | null, boolean][] = [];
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    clicked.push([this.getAttribute('href'), this.hasAttribute('download')]);
  });
  backend.reply = ({ op }) =>
    op === 'export' ? { records: 1, skipped: 1, failed: 0, download: 'a/b?c' } : undefined;
  choose('json');
  await click('Download');
  expect(exports()).toEqual([{ format: 'json' }]);
  expect(clicked).toEqual([['/download/a%2Fb%3Fc', true]]);
  expect(document.querySelector('a[download]')).toBeNull();
  expect(dialogs()).toEqual([]);
  expect(toast()).toBe('Exported 1 record, 1 broken record left out');
});

it('the dialog goes with its filter', async () => {
  const { session, dialogs, backend, click } = await exporting();
  backend.reply = ({ op }) => (op === 'export' ? 'hold' : undefined);
  await click('Export');
  await session.setFilter('n > 3'); // by another part of the page
  expect(dialogs()).toEqual([]);
  expect(backend.count('cancel')).toBe(1);
  $('bulk-edit').click();
  expect(dialogs()).toHaveLength(1);
  await session.close(session.files[0] as never);
  expect(dialogs()).toEqual([]);
});

it('the question goes with its dialog', async () => {
  const { session, click, type, dialogs, exports, backend } = await exporting();
  type('/data/matches.jsonl');
  await click('Export');
  const ask = async () => {
    $('bulk-edit').click();
    type('/data/matches.jsonl');
    await click('Export');
    expect(dialogs()).toHaveLength(2);
    return button('Replace', dialogs()[1]);
  };
  // Another filter, and the same one in a view that was opened again.
  for (const change of [() => session.setFilter('n > 3'), () => session.reload(session.files[0] as never)]) {
    const replace = await ask();
    const before = exports().length;
    const view = session.place?.windows?.view.id;
    await change();
    await until(() => ![view, undefined].includes(session.place?.windows?.view.id), 'the other view');
    await until(() => session.place?.count?.done === true, 'its count');
    await settle();
    expect(dialogs()).toEqual([]);
    replace.click(); // as if it had been pressed in the same moment
    await settle();
    expect(exports()).toHaveLength(before);
  }
  // A filter that is still being opened changes nothing yet, and then nothing is written for it.
  const replace = await ask();
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  const applied = session.setFilter('n > 5');
  await settle();
  expect(dialogs()).toHaveLength(2);
  backend.release();
  await applied;
  expect(dialogs()).toEqual([]);
  const before = exports().length;
  replace.click();
  await settle();
  expect(exports()).toHaveLength(before);
});

it('nothing is written for another view', async () => {
  const { session, dialogs, exports, type, click } = await exporting();
  type('/data/a.jsonl');
  // The view is another one, and nobody has said so yet.
  Object.assign(session.place ?? {}, { windows: null });
  await click('Export');
  expect(exports()).toEqual([]);
  expect(dialogs()).toEqual([]);
});

it('the focus is where the work begins', async () => {
  const { path } = await exporting();
  expect(document.activeElement).toBe(path());
  closePages();
  const { dialog } = await exporting({ isReadOnly: true });
  expect(document.activeElement).toBe(button('Download', dialog()));
});

describe('the end of a stopped export', () => {
  /** The dialog with an export that ends when the test says so, also after it was stopped. */
  async function stopping(isDownload = false) {
    const page = await exporting();
    const { session, click, dialog, says } = page;
    let end = (_: ExportAnswer) => {};
    let fail = (_: RequestError) => {};
    let signal: AbortSignal | undefined;
    vi.spyOn(session, 'exportMatches').mockImplementation((_, given) => {
      signal = given;
      return new Promise((resolve, reject) => {
        end = resolve;
        fail = reject;
      });
    });
    const link = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    await click(isDownload ? 'Download' : 'Export');
    expect(signal?.aborted).toBe(false);
    await click('Cancel');
    expect(signal?.aborted).toBe(true);
    // Nobody knows yet whether the file is there.
    expect(says()).toContain('Stopping…');
    for (const one of dialog().querySelectorAll<HTMLButtonElement>('footer button')) {
      expect(one.disabled).toBe(true);
    }
    return {
      ...page,
      link,
      end: (answer: ExportAnswer) => end(answer),
      fail: (error: RequestError) => fail(error),
    };
  }

  it('it was stopped in time', async () => {
    const { fail, dialogs, toast } = await stopping();
    fail(new RequestError('cancelled', 'The request was stopped.'));
    await settle();
    expect([dialogs().length, toast()]).toEqual([0, null]);
  });

  it('the file was written after all', async () => {
    const { end, dialogs, toast } = await stopping();
    end({ records: 20, skipped: 0, failed: 0, path: '/data/a.jsonl' });
    await settle();
    expect(dialogs()).toEqual([]);
    expect(toast()).toBe('Exported 20 records to /data/a.jsonl before it was stopped');
  });

  it('also when the dialog has gone already', async () => {
    const { end, dialogs, dialog, toast } = await stopping();
    press('Escape', dialog());
    expect(dialogs()).toEqual([]);
    end({ records: 20, skipped: 0, failed: 0, path: '/data/a.jsonl' });
    await settle();
    expect(toast()).toBe('Exported 20 records to /data/a.jsonl before it was stopped');
  });

  it('a download that was stopped is not fetched', async () => {
    const { end, dialogs, toast, link } = await stopping(true);
    end({ records: 20, skipped: 0, failed: 0, download: 'x' });
    await settle();
    expect([dialogs().length, toast()]).toEqual([0, null]);
    expect(link).not.toHaveBeenCalled();
  });
});

it('every list can be exported', async () => {
  const isOff = () => ($('bulk-edit') as HTMLButtonElement).disabled;
  const top = (dialog: HTMLElement) => [
    dialog.getAttribute('aria-label'),
    ...[...dialog.querySelectorAll('p.where-line')].map(({ textContent }) => textContent),
  ];
  const all = await exporting({ filter: '' });
  expect([isOff(), ...top(all.dialog())]).toEqual([false, 'Export records', 'All records']);
  expect(all.path().value).toBe('/data/logs/events.export.jsonl');
  expect(all.says()).toContain('20 records to export');
  expect(all.says()).not.toContain('so far');
  closePages();

  const some = await exporting();
  expect([isOff(), ...top(some.dialog())]).toEqual([false, 'Export matching records', 'Where n >= 0']);
  await some.click('Cancel');
  await some.session.setFilter('n > 999');
  await until(() => some.session.place?.count?.done === true, 'the count of none');
  expect(isOff()).toBe(true);
  closePages();

  await openPage({ samples: [] });
  expect(isOff()).toBe(true);
});

it('a stage is a filtered list', async () => {
  const { session, backend, dialog, click, says, path } = await exporting();
  noteChains(backend);
  await click('Cancel');
  await putOnStage(session, [{ id: 1, name: 'some', text: 'n > 3' }], 1);
  await session.setFilter('');
  await until(() => session.place?.count?.done === true, 'the count of the stage');
  $('bulk-edit').click();
  expect(dialog().getAttribute('aria-label')).toBe('Export matching records');
  expect(path().value).toBe('/data/logs/events.filtered.jsonl');
  expect(says()).toContain(`${session.place?.count?.matched} records to export`);
  expect(dialog().querySelectorAll('p.where-line:not(.stage-line)')).toHaveLength(0);
});

it('the ending follows the format', async () => {
  const { path, choose, type, dialog } = await exporting();
  for (const format of ['json', 'csv', 'tsv', 'jsonl']) {
    choose(format);
    expect(path().value).toBe(`/data/logs/events.filtered.${format}`);
  }
  for (const other of ['jsonl', 'NDJSON', 'json', 'csv', 'Tsv']) {
    type(`/data/a.${other}`);
    choose('csv');
    expect(path().value).toBe('/data/a.csv');
    choose('jsonl');
  }
  // Written by hand: nothing is added to a name that ends in none of the five.
  for (const typed of ['/data/matches', '/data/matches.txt', '/data.json/matches', 'x.csv.gz']) {
    type(typed);
    for (const format of ['json', 'csv', 'tsv', 'jsonl']) {
      choose(format);
      expect(path().value).toBe(typed);
    }
  }
  expect(dialog()).toBeDefined();
});

it('the export says in which stage it is', async () => {
  const { session, backend, dialog, click } = await exporting();
  noteChains(backend);
  const stages = [
    { id: 1, name: 'some', text: 'n > 3' },
    { id: 2, parent: 1, text: 'n > 9', rest: true },
  ];
  const way = `All records › ${stages.map((one) => labelOf(stages, one)).join(' › ')}`;
  /** Applies a filter, opens the dialog, and gives its title and the lines at the top. */
  const says = async (filter: string) => {
    await session.setFilter(filter);
    await until(() => session.place?.count?.done === true, 'the count');
    $('bulk-edit').click();
    const lines = [...dialog().querySelectorAll('p.where-line')];
    const said = lines.map((line) => [line.classList.contains('stage-line'), line.textContent]);
    const title = dialog().getAttribute('aria-label');
    await click('Cancel');
    return [title, ...said];
  };
  const TITLE = 'Export matching records';
  await click('Cancel');
  expect(await says('n >= 5')).toEqual([TITLE, [false, 'Where n >= 5']]);

  await putOnStage(session, stages, 2);
  expect(await says('')).toEqual([TITLE, [true, `In ${way}`]]);
  expect(await says('n >= 5')).toEqual([TITLE, [true, `In ${way}`], [false, 'Where n >= 5']]);
});
