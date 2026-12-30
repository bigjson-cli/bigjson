// @vitest-environment happy-dom
// "Export matching records": the button and its dialog, on the demo server.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { RequestError } from '../src/client.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { Stepper } from '../src/demo/server.ts';
import type {
  ErrorCode,
  ExportAnswer,
  ExportPreviewAnswer,
  QueryAnalyzeAnswer,
  ViewCount,
} from '../src/protocol/index.ts';
import { isQuery } from '../src/session.ts';
import { labelOf } from '../src/stages.ts';
import * as common from '../src/texts/common.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as pending from '../src/texts/pending.ts';
import * as queries from '../src/texts/queries.ts';
import * as saving from '../src/texts/saving.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { failure, until } from './backend.ts';
import { noteChains, putOnStage } from './chains.ts';
import { settle } from './connect.ts';
import { button, canUse, closePages, menuEntry, openPage, press } from './panels-page.ts';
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
  /** Files besides the first one. */
  others?: SampleFile[];
  /** Before the dialog is opened. */
  before?: (page: Awaited<ReturnType<typeof openPage>>) => void;
}

/** A page with a filter, and the dialog. */
async function exporting(options: Options = {}) {
  const { file = lines(), filter = 'n >= 0', isReadOnly, isCounting, others = [], before } = options;
  const filtering = isCounting ? { filtering: { records: 1, step: new Stepper() } } : {};
  const page = await openPage({ samples: [file, ...others], ...filtering }, (backend) => {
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
  const { backend, session } = page;
  await session.setFilter(filter);
  const count = (facts: Partial<ViewCount>) => {
    const view = session.place?.windows?.view.id;
    const start = { matched: 0, checked: 1, total: null, share: 0.5, done: false, skipped: 0, broken: 0 };
    backend.push({ ev: 'view.count', view, ...start, elapsed: 1, ticks: [], ...facts });
  };
  if (isCounting) count({ matched: 5 });
  else if (filter) await until(() => session.place?.count?.done === true, 'the count');
  else await until(() => canUse('Export'), 'the button');
  const dialogs = () => [...document.querySelectorAll('dialog')];
  const dialog = () => dialogs()[0] as HTMLDialogElement;
  const names = (within: ParentNode) =>
    [...within.querySelectorAll('footer button')].map(({ textContent }) => textContent);
  before?.(page);
  menuEntry('Export').click();
  const one = <E extends HTMLElement>(selector: string) => dialog().querySelector(selector) as E;
  const change = (element: HTMLElement, type = 'change') =>
    element.dispatchEvent(new Event(type, { bubbles: true }));
  return {
    ...{ backend, session, count, dialogs, dialog, names, one },
    area: () => one<HTMLTextAreaElement>('textarea'),
    /** Types a text as a user does: all of it at once, the caret at its end. */
    query: (text: string) => {
      const area = one<HTMLTextAreaElement>('textarea');
      area.focus();
      area.value = text;
      area.setSelectionRange(text.length, text.length);
      change(area, 'input');
    },
    missing: (value: string) => {
      one<HTMLSelectElement>('select.missing').value = value;
      change(one('select.missing'));
    },
    value: (text: string) => {
      one<HTMLInputElement>('input.missing-value').value = text;
      change(one('input.missing-value'), 'input');
    },
    check: (name: 'as-they-are' | 'excel', isOn = true) => {
      one<HTMLInputElement>(`input.${name}`).checked = isOn;
      change(one(`input.${name}`));
    },
    preview: () => one<HTMLElement>('pre.preview'),
    below: () => one<HTMLElement>('.preview-status').textContent,
    fieldSays: () => one<HTMLElement>('.query-error:not([hidden])')?.textContent ?? null,
    enabled: () => [exportTexts.doExport, common.download].map((name) => !button(name, dialog()).disabled),
    previews: () =>
      backend.requests('export.preview').map(({ id: _, op: __, view: ___, ...fields }) => fields),
    path: () => dialog().querySelector('input.write-to') as HTMLInputElement,
    type: (path: string) => {
      const input = dialog().querySelector('input.write-to') as HTMLInputElement;
      input.value = path;
      input.dispatchEvent(new Event('input', { bubbles: true }));
    },
    choose: (format: string) => {
      const select = dialog().querySelector('select.format') as HTMLSelectElement;
      select.value = format;
      select.dispatchEvent(new Event('change', { bubbles: true }));
    },
    says: () => dialog().querySelector('.dialog-body')?.textContent ?? '',
    error: () => dialog().querySelector<HTMLElement>('.dialog-error:not([hidden])')?.textContent ?? null,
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
  const isOff = () => !canUse('Export');
  expect([isOff(), dialogs().length]).toEqual([false, 1]);
  expect(dialog().getAttribute('aria-label')).toBe(exportTexts.titleMatching);
  await click(common.cancel);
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
  expect(says()).toContain(`${exportTexts.whereFilter}n >= 0`);
  expect(path().value).toBe('/data/logs/events.filtered.jsonl');
  const formats = dialog().querySelectorAll('select.format option');
  expect([...formats].map(({ textContent }) => textContent)).toEqual([
    exportTexts.jsonl,
    exportTexts.json,
    exportTexts.csv,
    exportTexts.tsv,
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
  await click(exportTexts.doExport);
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
  await click(common.cancel);
  // A copy lies in a folder of the program, and has another name there. That is no place to write to.
  Object.assign(session.active?.info ?? {}, { name: 'dropped.json', path: '/internal/copies/1f/copy' });
  menuEntry('Export').click();
  expect(path().value).toBe('dropped.filtered.jsonl');
});

it('the number is live', async () => {
  const { count, says } = await exporting({ isCounting: true });
  expect(says()).toContain(exportTexts.toExport(5) + exportTexts.soFar);
  count({ matched: 1_234 });
  expect(says()).toContain(exportTexts.toExport(1_234) + exportTexts.soFar);
  count({ matched: 1_300, cancelled: true });
  expect(says()).toContain(exportTexts.toExport(1_300) + exportTexts.soFar);
  count({ matched: 1, done: true, share: 1 });
  expect(says()).toContain(exportTexts.toExport(1));
  expect(says()).not.toContain(exportTexts.soFar);
});

it('broken records are told before', async () => {
  const { count, says, choose } = await exporting({ isCounting: true });
  count({ matched: 9, broken: 2 });
  expect(says()).not.toContain('left out');
  choose('json');
  expect(says()).toMatch(/Broken records are left out/);
  count({ matched: 9, broken: 2, done: true });
  expect(says()).toContain(exportTexts.brokenLeftOut(2));
  count({ matched: 9, broken: 1, done: true });
  expect(says()).toContain(exportTexts.brokenLeftOut(1));
  count({ matched: 9, done: true });
  expect(says()).not.toContain('left out');
});

it('an existing file asks', async () => {
  const { click, type, dialogs, names, exports, toast } = await exporting();
  type('/data/matches.jsonl');
  await click(exportTexts.doExport);
  expect(toast()).toBe(exportTexts.exported(20) + exportTexts.exportedTo('/data/matches.jsonl'));
  const again = async () => {
    menuEntry('Export').click();
    type('/data/matches.jsonl');
    await click(exportTexts.doExport);
    const question = dialogs()[1] as HTMLElement;
    expect(question.querySelector('.dialog-body')?.textContent).toBe(exportTexts.exists('matches.jsonl'));
    expect(names(question)).toEqual([common.cancel, pending.replace]);
    return question;
  };
  await click(common.cancel, await again());
  expect(dialogs()).toHaveLength(1); // to choose another name
  expect(exports()).toHaveLength(2);
  await click(common.cancel);
  await click(pending.replace, await again());
  await until(() => dialogs().length === 0, 'the end');
  expect(exports().at(-1)).toEqual({ format: 'jsonl', path: '/data/matches.jsonl', overwrite: true });
});

it('the open file is never replaced', async () => {
  const { click, type, dialogs, error, backend } = await exporting();
  type(`${DIR}events.jsonl`);
  await click(exportTexts.doExport);
  expect(error()).toContain(saving.targetIsOpen(''));
  expect(dialogs()).toHaveLength(1);
  // Also when the server asks.
  backend.reply = ({ op }) => (op === 'export' ? failure('exists', 'events.jsonl exists') : undefined);
  await click(exportTexts.doExport);
  expect(error()).toBe(saving.targetIsOpen('events.jsonl'));
  expect(dialogs()).toHaveLength(1);
});

it('the result is told after the dialog has closed', async () => {
  const { backend, click, dialogs, toast, choose } = await exporting();
  backend.reply = ({ op }) =>
    op === 'export' ? { records: 1_234, skipped: 3, failed: 0, path: '/real/a.json' } : undefined;
  choose('json');
  await click(exportTexts.doExport);
  expect(dialogs()).toEqual([]);
  expect(toast()).toBe(
    exportTexts.exported(1_234) + exportTexts.exportedTo('/real/a.json') + exportTexts.exportedBroken(3),
  );
});

it('an export that runs goes on when the file is saved, and a dialog without one says why it goes', async () => {
  const { backend, click, dialogs, session, toast } = await exporting();
  const written = { records: 20, skipped: 0, failed: 0, path: '/data/a.jsonl' };
  backend.reply = ({ op }) => (op === 'export' ? 'hold' : undefined);
  await click(exportTexts.doExport);
  const saved = { ev: 'save.progress', file: 1, written: 1, total: 1, done: true, anchors: [] };
  const before = session.place?.windows;
  backend.push(saved);
  await until(() => session.place?.windows !== before && session.place?.windows != null, 'the new view');
  await settle();
  expect(dialogs()).toHaveLength(1);
  expect(backend.count('cancel')).toBe(0);
  const [request] = backend.requests('export');
  backend.push({ re: request?.id, ...written });
  await until(() => dialogs().length === 0, 'the end');
  expect(toast()).toBe(exportTexts.exported(20) + exportTexts.exportedTo('/data/a.jsonl'));

  // What ends it is told, although the records in the dialog are others now.
  await until(() => canUse('Export'), 'the view');
  menuEntry('Export').click();
  await click(exportTexts.doExport);
  backend.push(saved);
  await settle();
  expect(backend.requests('export')).toHaveLength(2);
  const second = backend.requests('export')[1];
  backend.push({ re: second?.id, ev: 'error', code: 'write_failed', message: 'The reason' });
  await until(() => dialogs().length === 0, 'the end of it');
  expect(session.notice).toBe('The reason');

  await until(() => canUse('Export'), 'the view');
  menuEntry('Export').click();
  expect(dialogs()).toHaveLength(1);
  backend.push(saved);
  await until(() => dialogs().length === 0, 'the end of the dialog');
  expect(session.notice).toBe(pending.dialogClosed);
});

it('an export can be stopped', async () => {
  const written = { records: 20, skipped: 0, failed: 0, path: '/data/a.jsonl' };
  const cancelled = failure('cancelled', common.requestStopped);
  const ends = [
    [cancelled, null],
    // It was done before the server read the `cancel`.
    [written, exportTexts.exported(20) + exportTexts.exportedTo('/data/a.jsonl') + exportTexts.beforeStopped],
  ] as const;
  for (const stop of [common.cancel, 'Close', 'Escape']) {
    for (const [end, told] of ends) {
      const { backend, click, dialogs, dialog, says, path, toast } = await exporting();
      backend.reply = ({ op }) => (op === 'export' ? 'hold' : undefined);
      expect(says()).not.toContain(exportTexts.exporting);
      await click(exportTexts.doExport);
      expect(says()).toContain(exportTexts.exporting);
      expect(path().disabled).toBe(true);
      for (const name of [exportTexts.doExport, common.download])
        expect(button(name, dialog()).disabled).toBe(true);
      const [request] = backend.requests('export');
      if (stop === 'Escape') press('Escape', dialog());
      else await click(stop);
      await settle();
      expect(backend.requests('cancel').map(({ target }) => target)).toEqual([request?.id]);
      // Until the server says how it ended, "Cancel" leaves the dialog there.
      expect([stop, dialogs().length, toast()]).toEqual([stop, stop === common.cancel ? 1 : 0, null]);
      if (stop === common.cancel) expect(says()).toContain(exportTexts.stopping);
      backend.push({ ...end, re: request?.id });
      await settle();
      expect([stop, dialogs().length, toast()]).toEqual([stop, 0, told]);
      closePages();
    }
  }
});

it('an error stays in the dialog', async () => {
  const { backend, click, error, dialogs, path, type, says, query } = await exporting();
  for (const code of ['no_space', 'write_failed', 'outside_root'] satisfies ErrorCode[]) {
    backend.reply = ({ op }) => (op === 'export' ? failure(code, `${code} <b>here</b>`) : undefined);
    await click(exportTexts.doExport);
    expect(error()).toBe(`${code} <b>here</b>`);
    expect(dialogs()).toHaveLength(1);
    expect(path().disabled).toBe(false);
    expect(says()).not.toContain(exportTexts.exporting);
  }
  type('/other.jsonl');
  expect(error()).toBeNull();
  await click(exportTexts.doExport);
  expect(error()).not.toBeNull();
  query('$.map(r => r)'); // what is to be written is another thing now
  expect(error()).toBeNull();
  type('  ');
  expect(button(exportTexts.doExport, dialogs()[0]).disabled).toBe(true);
  expect(button(common.download, dialogs()[0]).disabled).toBe(false);
});

it('a refusal of the program is shown', async () => {
  const { backend, click, error } = await exporting();
  const refusal = 'This version of bigjson cannot do this yet';
  backend.reply = ({ op }) => (op === 'export' ? failure('internal', refusal) : undefined);
  await click(exportTexts.doExport);
  expect(error()).toBe(refusal);
  await click(common.download);
  expect(error()).toBe(refusal);
});

it('a failed download shows no path', async () => {
  const { backend, click, error } = await exporting();
  const path = '/internal/downloads/6b1f';
  const answers: [ErrorCode, string, string][] = [
    ['no_space', `There is not enough space for ${path}`, exportTexts.noSpaceDownload],
    ['exists', `${path} exists`, exportTexts.notWritten],
    ['outside_root', `${path} is outside`, exportTexts.notWritten],
    // Of these the program names no path, and says why, or what to do.
    [
      'write_failed',
      'The download cannot be written: disk quota exceeded',
      'The download cannot be written: disk quota exceeded',
    ],
    ['busy', '8 downloads are waiting already.', '8 downloads are waiting already.'],
  ];
  for (const [code, message, shown] of answers) {
    backend.reply = ({ op }) => (op === 'export' ? failure(code, message) : undefined);
    await click(common.download);
    expect(error()).toBe(shown);
  }
});

it('read only offers a download', async () => {
  const { dialog, names, says, exports, click, session } = await exporting({ isReadOnly: true });
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  expect(session.readOnly).toBe(true);
  expect(dialog().querySelector('input.write-to')).toBeNull();
  expect(says()).not.toContain(exportTexts.writeTo);
  expect(names(dialog())).toEqual([common.cancel, common.download]);
  await click(common.download);
  expect(exports()).toEqual([{ format: 'jsonl' }]);
  closePages();
  const other = await exporting();
  expect(other.names(other.dialog())).toEqual([common.cancel, common.download, exportTexts.doExport]);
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
  await click(common.download);
  expect(exports()).toEqual([{ format: 'json' }]);
  expect(clicked).toEqual([['/download/a%2Fb%3Fc', true]]);
  expect(document.querySelector('a[download]')).toBeNull();
  expect(dialogs()).toEqual([]);
  expect(toast()).toBe(exportTexts.exported(1) + exportTexts.exportedBroken(1));
});

it('the dialog goes with its filter', async () => {
  const { session, dialogs, backend, click } = await exporting();
  backend.reply = ({ op }) => (op === 'export' ? 'hold' : undefined);
  await session.setFilter('n > 3'); // by another part of the page, or of a stage in another tab
  expect(dialogs()).toEqual([]);
  // Nobody has saved or read the file.
  expect(session.notice).toBe(pending.dialogOutdated);
  menuEntry('Export').click();
  expect(dialogs()).toHaveLength(1);
  // An export that runs needs no view.
  await click(exportTexts.doExport);
  await session.setFilter('n > 4');
  expect(dialogs()).toHaveLength(1);
  expect(backend.count('cancel')).toBe(0);
});

it('the dialog goes with its file', async () => {
  const { session, dialogs } = await exporting({ others: [{ ...lines(), name: 'b.jsonl' }] });
  await session.close(session.files[0] as never);
  expect(dialogs()).toEqual([]);
  // Another file is on the screen, and that says enough.
  expect(session.notice).toBeNull();
});

it('an export that something else stops is named', async () => {
  for (const isLost of [false, true]) {
    const { session, dialogs, backend, click } = await exporting();
    backend.reply = ({ op }) => {
      if (op !== 'export') return undefined;
      return isLost ? 'hold' : failure('not_open', 'This file is not open');
    };
    await click(exportTexts.doExport);
    if (isLost) backend.lose();
    await until(() => dialogs().length === 0, 'the end');
    expect(session.notice).toBe(pending.exportStopped);
    // Also when the connection is there again.
    await until(() => session.client.state === 'open' && session.place?.windows != null, 'the view');
    await settle();
    expect(session.notice).toBe(pending.exportStopped);
    closePages();
  }
});

it('a lost connection is no save', async () => {
  const { session, dialogs, backend } = await exporting();
  backend.lose();
  await until(() => dialogs().length === 0, 'the end of the dialog');
  expect(session.notice).toBe(pending.dialogOutdated);
});

it('the question goes with its dialog', async () => {
  const { session, click, type, dialogs, exports, backend } = await exporting();
  type('/data/matches.jsonl');
  await click(exportTexts.doExport);
  const ask = async () => {
    menuEntry('Export').click();
    type('/data/matches.jsonl');
    await click(exportTexts.doExport);
    expect(dialogs()).toHaveLength(2);
    return button(pending.replace, dialogs()[1]);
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
  await click(exportTexts.doExport);
  expect(exports()).toEqual([]);
  expect(dialogs()).toEqual([]);
});

it('the focus is where the work begins', async () => {
  const { path } = await exporting();
  expect(document.activeElement).toBe(path());
  closePages();
  const { dialog } = await exporting({ isReadOnly: true });
  expect(document.activeElement).toBe(button(common.download, dialog()));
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
    await click(isDownload ? common.download : exportTexts.doExport);
    expect(signal?.aborted).toBe(false);
    await click(common.cancel);
    expect(signal?.aborted).toBe(true);
    // Nobody knows yet whether the file is there.
    expect(says()).toContain(exportTexts.stopping);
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
    fail(new RequestError('cancelled', common.requestStopped));
    await settle();
    expect([dialogs().length, toast()]).toEqual([0, null]);
  });

  it('the file was written after all', async () => {
    const { end, dialogs, toast } = await stopping();
    end({ records: 20, skipped: 0, failed: 0, path: '/data/a.jsonl' });
    await settle();
    expect(dialogs()).toEqual([]);
    expect(toast()).toBe(
      exportTexts.exported(20) + exportTexts.exportedTo('/data/a.jsonl') + exportTexts.beforeStopped,
    );
  });

  it('also when the dialog has gone already', async () => {
    const { end, dialogs, dialog, toast } = await stopping();
    press('Escape', dialog());
    expect(dialogs()).toEqual([]);
    end({ records: 20, skipped: 0, failed: 0, path: '/data/a.jsonl' });
    await settle();
    expect(toast()).toBe(
      exportTexts.exported(20) + exportTexts.exportedTo('/data/a.jsonl') + exportTexts.beforeStopped,
    );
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
  const isOff = () => !canUse('Export');
  const top = (dialog: HTMLElement) => [
    dialog.getAttribute('aria-label'),
    ...[...dialog.querySelectorAll('p.where-line')].map(({ textContent }) => textContent),
  ];
  const all = await exporting({ filter: '' });
  expect([isOff(), ...top(all.dialog())]).toEqual([false, exportTexts.title, filterBar.allRecords]);
  expect(all.path().value).toBe('/data/logs/events.export.jsonl');
  expect(all.says()).toContain(exportTexts.toExport(20));
  expect(all.says()).not.toContain(exportTexts.soFar);
  closePages();

  const some = await exporting();
  expect([isOff(), ...top(some.dialog())]).toEqual([
    false,
    exportTexts.titleMatching,
    `${exportTexts.whereFilter}n >= 0`,
  ]);
  await some.click(common.cancel);
  await some.session.setSearch('1', { isNow: true });
  await until(() => some.session.place?.count?.done === true, 'the count of the search');
  menuEntry('Export').click();
  expect(top(some.dialog())).toEqual([
    exportTexts.titleMatching,
    viewBar.wasSearched('1'),
    `${exportTexts.whereFilter}n >= 0`,
  ]);
  await some.click(common.cancel);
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
  await click(common.cancel);
  await putOnStage(session, [{ id: 1, name: 'some', text: 'n > 3' }], 1);
  await session.setFilter('');
  await until(() => session.place?.count?.done === true, 'the count of the stage');
  menuEntry('Export').click();
  expect(dialog().getAttribute('aria-label')).toBe(exportTexts.titleMatching);
  expect(path().value).toBe('/data/logs/events.filtered.jsonl');
  expect(says()).toContain(exportTexts.toExport(session.place?.count?.matched ?? 0));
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

const MAP = '$.map(r => ({n: r.n}))';

/** `Ctrl Space` behind the `r.` of a query, where names of members can follow. */
function openList(area: HTMLTextAreaElement): void {
  const at = area.value.lastIndexOf('r.') + 2;
  area.setSelectionRange(at, at);
  const key = { key: ' ', ctrlKey: true, bubbles: true, cancelable: true };
  area.dispatchEvent(new KeyboardEvent('keydown', key));
}

/** An answer of `export.preview`. */
const shown = (more: Partial<ExportPreviewAnswer> = {}): ExportPreviewAnswer => ({
  ...{ text: '{"n":0}\n', outputs: 20, looked: 34, skipped: 0, failed: 0, end: 'limit' },
  ...more,
});

/** Fake timers from here on: the demo answers in turns of its own, which `pass` drives. */
const useClock = () => vi.useFakeTimers();
const pass = (ms = 0) => vi.advanceTimersByTimeAsync(ms);

it('a query is sent with its settings', async () => {
  const page = await exporting();
  const { query, choose, missing, check, click, exports, says, path } = page;
  query(MAP);
  await settle();
  expect(says()).toContain(exportTexts.goesIntoQuery(20));
  choose('csv');
  missing('null');
  check('as-they-are');
  check('excel');
  await settle();
  const to = path().value;
  await click(exportTexts.doExport);
  expect(exports()).toEqual([
    { format: 'csv', query: MAP, missing: { value: 'null' }, guard: false, excel: true, path: to },
  ]);
  await until(() => page.dialogs().length === 0, 'the end');

  // Nothing that is at its default, and nothing that the format does not have.
  menuEntry('Export').click();
  page.check('as-they-are');
  page.check('excel');
  choose('jsonl');
  query('  // only a comment');
  await settle();
  await click(exportTexts.doExport);
  expect(exports().at(-1)).toEqual({ format: 'jsonl', path: '/data/logs/events.filtered.jsonl' });
});

it('a table shows its switches', async () => {
  const { query, choose, one, check } = await exporting();
  const state = () => [!one<HTMLElement>('.missing-row').hidden, !one<HTMLElement>('.switches').hidden];
  const expected: Record<string, [boolean[], boolean[]]> = {
    jsonl: [
      [false, false],
      [true, false],
    ],
    json: [
      [false, false],
      [true, false],
    ],
    csv: [
      [true, true],
      [true, true],
    ],
    tsv: [
      [true, true],
      [true, true],
    ],
  };
  for (const [format, [without, withQuery]] of Object.entries(expected)) {
    choose(format);
    query('');
    expect([format, ...state()]).toEqual([format, ...without]);
    query(MAP);
    expect([format, ...state()]).toEqual([format, ...withQuery]);
  }
  expect(one('.switches').textContent).toContain(exportTexts.asTheyAre);
  expect(one('.switches').textContent).toContain(exportTexts.guardNote);
  expect(one('.switches').textContent).toContain(exportTexts.forExcel);
  check('excel');
});

it('the value must be JSON', async () => {
  const { query, missing, value, one, click, exports, enabled } = await exporting();
  query(MAP);
  await settle();
  const input = () => one<HTMLInputElement>('input.missing-value');
  expect(input().hidden).toBe(true);
  missing('value');
  expect(input().hidden).toBe(false);
  const note = () => one<HTMLElement>('.not-json');
  expect(note().textContent).toBe(exportTexts.notJson);
  // Empty: there is nothing to say yet.
  expect([enabled(), note().hidden]).toEqual([[false, false], true]);
  value('abc');
  expect([enabled(), note().hidden]).toEqual([[false, false], false]);
  value('"abc"');
  expect([enabled(), note().hidden]).toEqual([[true, true], true]);
  // Without a value no preview can be made, so what stands there is dimmed.
  const isStale = () => one('pre.preview').classList.contains('stale');
  value('');
  expect(isStale()).toBe(true);
  value('"abc"');
  expect(isStale()).toBe(false);
  await click(exportTexts.doExport);
  expect(exports()[0]?.missing).toEqual({ value: '"abc"' });
});

it('the preview follows the typing', async () => {
  const { backend, query, preview, previews, below, choose } = await exporting();
  await until(() => previews().length === 1, 'the first preview');
  await settle();
  const lineNumbers = preview()
    .textContent?.trimEnd()
    .split('\n')
    .map((line) => JSON.parse(line).n);
  expect(lineNumbers).toEqual(Array.from({ length: 20 }, (_, n) => n));
  expect(below()).toBe(exportTexts.previewFirst(20, 20));
  useClock();
  for (const text of ['$', '$.', '$.m', '$.map(r => r', '$.map(r => r.n)']) {
    query(text);
    await pass(50);
  }
  await pass(249);
  expect(previews()).toHaveLength(1);
  await pass(1);
  await pass(1_000);
  expect(previews()).toHaveLength(2);
  expect(previews()[1]).toEqual({ format: 'jsonl', query: '$.map(r => r.n)' });
  expect(preview().textContent).toContain('0\n1\n2\n');

  // The answer to an older request comes late: it is not shown.
  const newest = () => backend.requests('export.preview').at(-1)?.id;
  let first: number | undefined;
  backend.keepsBack = (message) => 're' in message && message.re === first;
  query('$.map(r => r.n + 100)');
  backend.reply = ({ op, id }) => {
    if (op === 'export.preview') first ??= id;
    return undefined;
  };
  await pass(1_000);
  expect(first).toBe(newest());
  query('$.map(r => r.n + 200)');
  await pass(1_000);
  expect(preview().textContent).toContain('200\n201\n');
  backend.letIn();
  await pass(1_000);
  expect(preview().textContent).toContain('200\n201\n');
  expect(backend.requests('cancel').map(({ target }) => target)).toEqual([first]);
  choose('json');
  await pass(1_000);
  expect(preview().textContent).toContain('[\n200,');
});

it('no preview is asked for before the query is known, or while an export runs', async () => {
  const { backend, query, previews, dialogs } = await exporting();
  useClock();
  await pass(1_000);
  const before = previews().length;
  // The analysis takes its time.
  backend.reply = ({ op }) => (op === 'query.analyze' ? 'hold' : undefined);
  query('$.map(r => r.n)');
  await pass(1_000);
  expect(previews()).toHaveLength(before);
  backend.release();
  await pass(1_000);
  expect(previews()).toHaveLength(before + 1);

  // An export stops the preview that runs, and none is asked for while it does.
  backend.reply = ({ op }) => (op === 'export.preview' || op === 'export' ? 'hold' : undefined);
  query('$.map(r => r.n + 1)');
  await pass(1_000);
  const running = backend.requests('export.preview').at(-1)?.id;
  button(exportTexts.doExport, dialogs()[0]).click();
  await pass(1_000);
  expect(backend.requests('cancel').map(({ target }) => target)).toEqual([running]);
  expect(previews()).toHaveLength(before + 2);
});

it('a wrong query keeps the last preview', async () => {
  const { query, preview, previews, enabled, fieldSays, path } = await exporting();
  useClock();
  query(MAP);
  await pass(1_000);
  const good = preview().textContent;
  const asked = previews().length;
  expect([good, preview().classList.contains('stale'), enabled()]).toEqual([good, false, [true, true]]);
  query('$.map(r => nothing)');
  await pass(1_000);
  expect(fieldSays()).toContain('(line 1, column 12)');
  expect([preview().textContent, preview().classList.contains('stale')]).toEqual([good, true]);
  expect(previews()).toHaveLength(asked);
  expect(enabled()).toEqual([false, false]);
  expect(path().disabled).toBe(false);
  query('$.map(r => r.n)');
  await pass(1_000);
  expect([preview().classList.contains('stale'), enabled()]).toEqual([false, [true, true]]);
});

it('the preview says what it saw', async () => {
  const answers: ExportPreviewAnswer[] = [];
  let asked = 0;
  const { choose, below, count, session } = await exporting({
    isCounting: true,
    before: ({ session }) => {
      vi.spyOn(session, 'previewExport').mockImplementation(async (settings) => {
        if (!Object.getOwnPropertyDescriptor(settings, 'format')?.get) asked += 1;
        return answers.shift() ?? shown();
      });
      useClock();
    },
  });
  let format = 'jsonl';
  const after = async (answer: ExportPreviewAnswer) => {
    answers.push(answer);
    format = format === 'json' ? 'jsonl' : 'json';
    choose(format);
    await pass(300);
    return below();
  };
  await pass(300);
  expect(below()).toBe(exportTexts.previewFirst(34, 20));
  expect(await after(shown({ end: 'all', outputs: 7, looked: 9 }))).toBe(exportTexts.previewAll(9, 7));
  expect(await after(shown({ outputs: 1, looked: 1 }))).toBe(exportTexts.previewFirst(1, 1));
  expect(await after(shown({ outputs: 0, looked: 1_000, text: '' }))).toBe(exportTexts.previewNone(1_000));
  expect(await after(shown({ skipped: 3, failed: 1 }))).toBe(
    [exportTexts.previewFirst(34, 20), exportTexts.previewBroken(3), exportTexts.previewNotFinished(1)].join(
      '',
    ),
  );
  const looking = shown({ end: 'time', outputs: 3, looked: 500 });
  expect(await after(looking)).toBe(exportTexts.previewSoFar(3));

  // Asked again when the count has moved, at most once in 2 seconds.
  let before = asked;
  count({ matched: 5 });
  await pass(5_000);
  expect(asked).toBe(before);
  answers.push(looking, looking);
  count({ matched: 6 });
  await pass(0);
  expect(asked).toBe(before + 1);
  count({ matched: 7 });
  await pass(1_999);
  expect(asked).toBe(before + 1);
  await pass(1);
  expect(asked).toBe(before + 2);
  // Once it has all, the count does not matter.
  await pass(5_000);
  count({ matched: 8 });
  await pass(5_000);
  before = asked;
  count({ matched: 9 });
  await pass(5_000);
  expect(asked).toBe(before);

  // A table without a query has the fields of the profile as its columns.
  choose('csv');
  await pass(1_000);
  before = asked;
  const profile = session.place?.profile;
  Object.assign(session.place ?? {}, { profile: { ...profile } });
  session.emit('profile');
  await pass(1_000);
  expect(asked).toBe(before + 1);
  session.emit('profile'); // the same one
  await pass(1_000);
  expect(asked).toBe(before + 1);
});

it('a refusal of a preview is told', async () => {
  const { backend, query, fieldSays, below, preview } = await exporting();
  useClock();
  await pass(1_000);
  const good = preview().textContent;
  backend.reply = ({ op }) =>
    op === 'export.preview' ? failure('internal', 'This version of bigjson cannot do this yet') : undefined;
  query(MAP);
  await pass(1_000);
  expect(below()).toBe('This version of bigjson cannot do this yet');
  expect([preview().textContent, preview().classList.contains('stale')]).toEqual([good, true]);
  backend.reply = ({ op }) =>
    op === 'export.preview'
      ? { ...failure('query', 'Too many columns'), span: { start: 2, end: 5 } }
      : undefined;
  query('$.map(r => r)');
  await pass(1_000);
  expect(fieldSays()).toBe('Too many columns (line 1, column 3)');
});

it('what comes from the file is only text', async () => {
  const text = '{"a":"<img src=x onerror=alert(1)>"}\n';
  const { preview } = await exporting({
    before: ({ session }) => {
      vi.spyOn(session, 'previewExport').mockResolvedValue(shown({ text }));
    },
  });
  await until(() => preview().textContent !== '', 'the preview');
  expect([...preview().childNodes].map(({ nodeType }) => nodeType)).toEqual([Node.TEXT_NODE]);
  expect(preview().textContent).toBe(text);
  expect([preview().getAttribute('role'), preview().getAttribute('aria-label'), preview().tabIndex]).toEqual([
    'region',
    exportTexts.preview,
    0,
  ]);
});

it('a refusal of a query goes to the field', async () => {
  const { backend, query, click, dialogs, fieldSays, error, enabled } = await exporting();
  query(MAP);
  await settle();
  backend.reply = ({ op }) =>
    op === 'export' ? { ...failure('query', 'No such thing'), span: { start: 2, end: 5 } } : undefined;
  await click(exportTexts.doExport);
  expect(dialogs()).toHaveLength(1);
  expect(fieldSays()).toBe('No such thing (line 1, column 3)');
  expect(error()).toBeNull();
  expect(enabled()).toEqual([true, true]);
});

it('starting from the fields', async () => {
  const START = queries.startFromFields;
  const made = { label: START, kind: 'query' as const, detail: '', insert: MAP, from: 0, to: 0 };
  const other = { label: '$', kind: 'query' as const, detail: '', insert: '$.map(r => ', from: 0, to: 0 };
  let answer: Partial<QueryAnalyzeAnswer> | null = { completions: [other, made] };
  const empty: unknown[][] = [];
  let holds = false;
  let release = () => {};
  const page = await exporting({
    before: ({ session }) => {
      Object.assign(session.place ?? {}, { profile: null });
      vi.spyOn(session, 'analyzeQuery').mockImplementation(async (...args) => {
        if (args[0] !== '') return null;
        empty.push(args);
        const given = answer && { tokens: [], error: null, completions: [], whole: false, ...answer };
        if (holds) await new Promise<void>((resolve) => (release = resolve));
        return given;
      });
    },
  });
  const { session, dialog, area, click, fieldSays, one, dialogs } = page;
  const start = () => button(START, dialog());
  const say = (profile: object | null) => {
    Object.assign(session.place ?? {}, { profile });
    session.emit('profile');
  };
  expect(start().disabled).toBe(true); // no profile yet
  const profileWith = (...paths: string[]) => ({
    fields: paths.map((path) => ({ path, types: [], present: 1 })),
    whole: true,
    suggestions: [],
  });
  say(profileWith('items[].a', '.'));
  expect(start().disabled).toBe(true); // no field of the record itself
  say(profileWith('."a.b"'));
  expect(start().disabled).toBe(false);
  say(profileWith('n'));
  await settle();
  expect(empty).toEqual([]);
  holds = true;
  await click(START);
  expect([start().disabled, empty]).toEqual([true, [['', 0, 'jsonl']]]);
  release();
  await settle();
  expect([area().value, start().disabled]).toEqual([MAP, false]);
  holds = false;

  // Replaced as typing would, so that the browser's undo brings it back.
  page.query('$.n');
  const calls: unknown[][] = [];
  Object.defineProperty(document, 'execCommand', {
    configurable: true,
    value: (command: string, _: boolean, text: string) => {
      calls.push([command, text, area().selectionStart, area().selectionEnd]);
      return false;
    },
  });
  await click(START);
  expect([calls, area().value]).toEqual([[['insertText', MAP, 0, 3]], MAP]);
  Reflect.deleteProperty(document, 'execCommand');

  // No such completion: the field says so. No answer: nothing happens.
  page.query('');
  answer = { completions: [other] };
  await click(START);
  expect([area().value, fieldSays()]).toEqual(['', exportTexts.noStart]);
  page.query('');
  answer = null;
  await click(START);
  expect([area().value, fieldSays()]).toEqual(['', null]);

  // A key in the field wins.
  answer = { completions: [made] };
  holds = true;
  await click(START);
  press('a', area());
  release();
  await settle();
  expect(area().value).toBe('');

  // An answer that comes while the field is off, or after the dialog, changes nothing.
  await click(START);
  page.backend.reply = ({ op }) => (op === 'export' ? 'hold' : undefined);
  await click(exportTexts.doExport);
  expect([start().disabled, one<HTMLTextAreaElement>('textarea').disabled]).toEqual([true, true]);
  release();
  await settle();
  expect(area().value).toBe('');
  page.backend.release();
  await until(() => dialogs().length === 0, 'the end of the export');
  menuEntry('Export').click();
  await click(START);
  await click(common.cancel);
  release();
  await settle();
  expect(dialogs()).toEqual([]);
  expect(session.place?.queryDraft).toBe('');
});

it('the draft stays', async () => {
  const page = await exporting({ others: [lines('other.jsonl')] });
  const { session, query, area, click, dialogs } = page;
  query('$.map(r => r.n)');
  await click(common.cancel);
  menuEntry('Export').click();
  expect(area().value).toBe('$.map(r => r.n)');
  await click(common.cancel);
  // Another container has its own.
  const [first, second] = session.files as [(typeof session.files)[number], (typeof session.files)[number]];
  session.activate(second);
  await until(() => session.place?.windows !== null && session.place?.file === second, 'the other file');
  await settle();
  menuEntry('Export').click();
  expect(area().value).toBe('');
  await click(common.cancel);
  session.activate(first);
  await until(() => session.place?.windows !== null && session.place?.file === first, 'the first file');
  await until(() => session.place?.count?.done === true, 'its count');
  menuEntry('Export').click();
  expect(area().value).toBe('$.map(r => r.n)');
  await click(exportTexts.doExport);
  await until(() => dialogs().length === 0, 'the end');
  expect(session.place?.query).toBe('$.map(r => r.n)');
  Object.assign(session.place ?? {}, { queryDraft: '' });
  menuEntry('Export').click();
  expect(area().value).toBe('$.map(r => r.n)');
});

it('the sentence at the end', async () => {
  const cases: [object, string][] = [
    [
      { records: 1_204, skipped: 3, failed: 1, firstFailed: 17, path: '/a.csv' },
      [
        exportTexts.exported(1_204),
        exportTexts.exportedTo('/a.csv'),
        exportTexts.exportedBroken(3),
        exportTexts.exportedNotFinished(1),
        exportTexts.firstNotFinished(17),
      ].join(''),
    ],
    [
      { records: 1, skipped: 0, failed: 2_000, firstFailed: 1_500, path: '/a.csv' },
      [
        exportTexts.exported(1),
        exportTexts.exportedTo('/a.csv'),
        exportTexts.exportedNotFinished(2_000),
        exportTexts.firstNotFinished(1_500),
      ].join(''),
    ],
    [
      { records: 0, skipped: 1, failed: 0, path: '/a.csv' },
      exportTexts.exported(0) + exportTexts.exportedTo('/a.csv') + exportTexts.exportedBroken(1),
    ],
  ];
  for (const [answer, sentence] of cases) {
    const { backend, click, toast } = await exporting();
    backend.reply = ({ op }) => (op === 'export' ? answer : undefined);
    await click(exportTexts.doExport);
    expect(toast()).toBe(sentence);
    closePages();
  }
});

it('enter with a modifier exports', async () => {
  const chord = (target: Element, more: KeyboardEventInit = { ctrlKey: true }) => {
    const event = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, ...more });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  const ended = async (dialogs: () => unknown[]) => until(() => dialogs().length === 0, 'the end');
  const inField = await exporting();
  inField.query(MAP);
  await settle();
  chord(inField.area(), { key: 'Enter' });
  expect(inField.exports()).toEqual([]);
  expect(chord(inField.area())).toBe(true);
  await ended(inField.dialogs);
  expect(inField.exports()).toHaveLength(1);
  menuEntry('Export').click();
  inField.type('/data/other.jsonl'); // the first one is there now
  expect(chord(inField.path(), { metaKey: true })).toBe(true);
  await ended(inField.dialogs);
  expect(inField.exports()[1]?.path).toBeDefined();
  // While it is disabled, nothing.
  menuEntry('Export').click();
  inField.missing('value');
  chord(inField.area());
  await settle();
  expect([inField.dialogs().length, inField.exports().length]).toEqual([1, 2]);
  // With the completion list open it closes and exports.
  inField.missing('omit');
  inField.query(MAP);
  openList(inField.area());
  await until(() => inField.area().hasAttribute('aria-activedescendant'), 'the list');
  chord(inField.area());
  await settle();
  expect(inField.exports()).toHaveLength(3);
  closePages();

  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  const readOnly = await exporting({ isReadOnly: true });
  chord(readOnly.area());
  await ended(readOnly.dialogs);
  expect(readOnly.exports()).toEqual([{ format: 'jsonl' }]);
});

it('closing takes everything along', async () => {
  const page = await exporting();
  const { backend, session, query, area, click, previews, dialogs } = page;
  await until(() => previews().length === 1, 'the first preview');
  await settle();
  backend.reply = ({ op }) => (op === 'export.preview' ? 'hold' : undefined);
  query('$.map(r => r.n)');
  openList(area());
  await until(() => previews().length === 2, 'the preview that stays');
  await until(() => area().hasAttribute('aria-activedescendant'), 'the list');
  const running = backend.requests('export.preview').at(-1)?.id;
  const field = area();
  await click(common.cancel);
  expect(dialogs()).toEqual([]);
  expect(backend.requests('cancel').map(({ target }) => target)).toEqual([running]);
  expect(document.querySelector('#query-completion')).toBeNull();
  // Nothing is asked and nothing painted any more.
  const before = backend.sent.length;
  backend.release();
  session.emit('count');
  session.emit('profile');
  field.dispatchEvent(new Event('input'));
  await new Promise((resolve) => setTimeout(resolve, 400));
  await settle();
  expect(
    backend.sent.slice(before).filter(({ op }) => op === 'export.preview' || op === 'query.analyze'),
  ).toEqual([]);
  expect(session.place?.queryDraft).toBe('$.map(r => r.n)');
});

it('the notes', async () => {
  const { query, choose, says, session } = await exporting();
  const WHOLE = exportTexts.wholeNote;
  const COLUMNS = exportTexts.columnsNote;
  const FEW = exportTexts.someFieldsNote;
  const noted = () => [WHOLE, COLUMNS, FEW].map((note) => says().includes(note));
  await settle();
  expect(noted()).toEqual([false, false, false]);
  // biome-ignore lint/suspicious/noTemplateCurlyInString: it is a query.
  query('$.map(r => `${r}`)');
  await until(() => noted()[0] === true, 'the answer');
  query(MAP);
  await settle();
  expect(noted()).toEqual([false, false, false]);
  query('');
  choose('csv');
  expect(noted()).toEqual([false, true, false]);
  const profile = session.place?.profile;
  Object.assign(session.place ?? {}, { profile: { ...profile, whole: false } });
  session.emit('profile');
  expect(noted()).toEqual([false, true, true]);
  choose('jsonl');
  expect(noted()).toEqual([false, false, false]);
});

it('broken records are left out with a query and in a table', async () => {
  const { count, says, choose, query } = await exporting({ isCounting: true });
  count({ matched: 9, broken: 2, done: true });
  const is = () => says().includes(exportTexts.brokenLeftOut(2));
  expect(is()).toBe(false);
  query(MAP);
  expect(is()).toBe(true);
  query('');
  choose('tsv');
  expect(is()).toBe(true);
});

it('the queries that were used', async () => {
  const { session, dialog, area, query, type, click, dialogs } = await exporting();
  const clock = () => button(exportTexts.recentQueries, dialog());
  const list = () => dialog().querySelector<HTMLElement>('.popover');
  const rows = () => [...(list()?.querySelectorAll('.item-row .text') ?? [])].map((row) => row.textContent);
  const open = async () => {
    clock().click();
    await until(() => list() !== null, 'the list');
  };
  await open();
  expect(list()?.getAttribute('aria-label')).toBe(exportTexts.recentQueries);
  expect(list()?.textContent).toBe(exportTexts.queriesEmpty);
  clock().click(); // pressed again, it closes
  expect(list()).toBeNull();

  for (const [at, text] of ['$.map(r => r)', '$.map(r => r.n)', '$.map(r => [r.n])'].entries()) {
    query(text);
    type(`/data/${at}.jsonl`);
    await settle();
    await click(exportTexts.doExport, dialog());
    await until(() => dialogs().length === 0, 'the end');
    await settle();
    menuEntry('Export').click();
  }
  await session.starQuery('$.map(r => r)', true);
  await open();
  // Newest first, those with a star at the top.
  expect(rows()).toEqual(['$.map(r => r)', '$.map(r => [r.n])', '$.map(r => r.n)']);
  press('Escape', list() as HTMLElement);
  expect([list(), dialogs().length]).toEqual([null, 1]);

  await open();
  const row = (at: number) =>
    list()?.querySelectorAll<HTMLButtonElement>('.item-row .item')[at] as HTMLButtonElement;
  row(2).click();
  expect([list(), area().value]).toEqual([null, '$.map(r => r.n)']);
  expect(session.place?.queryDraft).toBe('$.map(r => r.n)');

  await open();
  const star = () => list()?.querySelectorAll<HTMLButtonElement>('.star')[1] as HTMLButtonElement;
  expect(star().getAttribute('aria-label')).toBe(filterBar.star);
  star().click();
  await until(() => star()?.getAttribute('aria-pressed') === 'true', 'the star');
  await click(filterBar.clearHistory, list() as HTMLElement);
  await until(() => rows().length === 2, 'the rest');
  expect(rows()).toEqual(['$.map(r => [r.n])', '$.map(r => r)']); // both have a star: the newer first
  await click(filterBar.removeStar, list() as HTMLElement);
});

/** So many fields that no table can be made of them without a query. */
const wide = (name = 'wide.jsonl'): SampleFile => ({
  ...fileOf(
    [0, 1].map((n) =>
      JSON.stringify(Object.fromEntries(Array.from({ length: 1_100 }, (_, at) => [`f${at}`, n]))),
    ),
  ),
  ...{ dir: DIR, name },
});
const TOO_MANY = 'These records have more than 1,000 fields.';
const holding = (backend: Awaited<ReturnType<typeof exporting>>['backend'], wanted: string) => {
  backend.reply = ({ op }) => (op === wanted ? 'hold' : undefined);
};

it('a late refusal of an older preview is not shown', async () => {
  // A query this long is checked by the preview only.
  const long = ` // ${'x'.repeat(20_001)}`;
  const first = await exporting();
  useClock();
  await pass(1_000);
  holding(first.backend, 'export.preview');
  first.query(`$.nope(r => r)${long}`);
  await pass(300);
  first.query(`$.map(r => r.n)${long}`);
  await pass(100);
  first.backend.release();
  await pass();
  expect(first.fieldSays()).toBeNull();
  await pass(1_000);
  expect([first.fieldSays(), first.preview().textContent?.slice(0, 4)]).toEqual([null, '0\n1\n']);
  closePages();

  // The same with the format: refused as a table, and fine as lines.
  const second = await exporting({ file: wide(), filter: '' });
  useClock();
  await pass(1_000);
  holding(second.backend, 'export.preview');
  second.choose('csv');
  await pass(300);
  second.choose('jsonl');
  second.backend.release();
  await pass();
  expect(second.fieldSays()).toBeNull();
  await pass(1_000);
  expect([second.fieldSays(), second.preview().classList.contains('stale')]).toEqual([null, false]);
});

it('a second start before the query is checked leaves it checked and previewed', async () => {
  const { backend, click, area, one, previews, preview } = await exporting();
  await until(() => !button(queries.startFromFields, document).disabled, 'the fields');
  await settle();
  backend.reply = (message) => (message.op === 'query.analyze' && message.text !== '' ? 'hold' : undefined);
  await click(queries.startFromFields);
  const made = area().value;
  expect(made).toContain('.map(');
  await click(queries.startFromFields);
  backend.release();
  await until(() => previews().at(-1)?.query === made, 'the preview of the query');
  await until(() => one('.query-copy .t-func') !== null, 'the colours');
  await settle();
  expect(preview().classList.contains('stale')).toBe(false);
});

it('an analysis that fails does not hold the preview back', async () => {
  const { backend, query, previews, preview } = await exporting();
  useClock();
  await pass(1_000);
  backend.reply = ({ op }) => (op === 'query.analyze' ? failure('internal', 'No analysis.') : undefined);
  query('$.map(r => r.n)');
  await pass(1_000);
  expect(previews().at(-1)?.query).toBe('$.map(r => r.n)');
  expect(preview().textContent?.slice(0, 4)).toBe('0\n1\n');
});

it('a refused preview is asked for again after a change of the field', async () => {
  const { choose, query, previews, fieldSays, preview } = await exporting({ file: wide(), filter: '' });
  useClock();
  await pass(1_000);
  choose('csv');
  await pass(1_000);
  expect(fieldSays()).toContain(TOO_MANY);
  const before = previews().length;
  query('  ');
  await pass(1_000);
  expect(previews()).toHaveLength(before + 1);
  expect([fieldSays()?.includes(TOO_MANY), preview().classList.contains('stale')]).toEqual([true, true]);
});

it('nothing changes the query while the question to replace is open', async () => {
  const page = await exporting();
  const { backend, query, type, click, dialogs, area, exports } = page;
  query('$.map(r => r.n)');
  type('/data/there.jsonl');
  await click(exportTexts.doExport);
  await until(() => dialogs().length === 0, 'the file');
  menuEntry('Export').click();
  type('/data/there.jsonl');
  await settle();
  // An answer of `Start from the fields`, and one of the history, are on their way.
  holding(backend, 'query.analyze');
  await click(queries.startFromFields);
  holding(backend, 'prefs.get');
  button(exportTexts.recentQueries, page.dialog()).click();
  backend.reply = () => undefined;
  await click(exportTexts.doExport);
  expect(dialogs()).toHaveLength(2);
  backend.release();
  await settle();
  expect(area().value).toBe('$.map(r => r.n)');
  expect(document.querySelector('.popover')).toBeNull();
  await click(pending.replace, dialogs()[1]);
  await until(() => dialogs().length === 0, 'the end');
  expect(exports().at(-1)).toMatchObject({ query: '$.map(r => r.n)', overwrite: true });
});

it('the list of queries closes when an export starts', async () => {
  const { backend, dialog, click } = await exporting();
  button(exportTexts.recentQueries, dialog()).click();
  await until(() => dialog().querySelector('.popover') !== null, 'the list');
  holding(backend, 'export');
  await click(exportTexts.doExport);
  expect(dialog().querySelector('.popover')).toBeNull();
});

it('a press on a button leaves the focus in the field', async () => {
  const { dialog, one, area } = await exporting();
  const pressed = (target: Element) => {
    const event = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  // Leaving the field can put a line under it, and what is below would move from under the pointer.
  const buttons = [common.cancel, common.download, exportTexts.doExport, 'Close', queries.startFromFields];
  for (const name of buttons) expect([name, pressed(button(name, dialog()))]).toEqual([name, true]);
  expect(pressed(one('label.export-switch'))).toBe(true);
  expect([pressed(area()), pressed(one('select.format')), pressed(one('input.write-to'))]).toEqual([
    false,
    false,
    false,
  ]);
});

it('a refusal leaves the focus in the dialog', async () => {
  const { backend, click, dialogs, dialog, area, path } = await exporting();
  /** Presses `Export`; a browser takes the focus from a button that is turned off. */
  const refused = async (reply: object) => {
    holding(backend, 'export');
    button(exportTexts.doExport, dialog()).focus();
    button(exportTexts.doExport, dialog()).click();
    await settle();
    const turnedOff = document.activeElement as HTMLButtonElement;
    turnedOff.disabled = false; // the DOM of the test blurs nothing that is off
    turnedOff.blur();
    turnedOff.disabled = true;
    expect(document.activeElement).toBe(document.body);
    const request = backend.requests('export').at(-1);
    backend.push({ ...reply, re: request?.id });
    await settle();
  };
  await refused({ ...failure('query', 'No such thing'), span: { start: 0, end: 1 } });
  expect(document.activeElement).toBe(area());
  await refused(failure('no_space'));
  expect(document.activeElement).toBe(path());
  await refused(failure('exists'));
  await click(common.cancel, dialogs()[1]);
  expect(document.activeElement).toBe(path());
});

it('a change of format asks the server about the query again', async () => {
  const { backend, query, choose } = await exporting();
  query(MAP);
  await settle();
  choose('csv');
  await settle();
  expect(backend.requests('query.analyze').at(-1)).toMatchObject({ text: MAP, format: 'csv' });
});

it('a choice that does not show is not sent', async () => {
  const { query, missing, click, exports } = await exporting();
  query(MAP);
  missing('null');
  query('');
  await settle();
  await click(exportTexts.doExport);
  expect(exports()).toEqual([{ format: 'jsonl', path: '/data/logs/events.filtered.jsonl' }]);
});

it('an answer of the history that comes too late opens no list', async () => {
  const { backend, dialog, query, click } = await exporting();
  await settle();
  holding(backend, 'prefs.get');
  button(exportTexts.recentQueries, dialog()).click();
  query(MAP);
  backend.release();
  await settle();
  expect(document.querySelector('.popover')).toBeNull();
  holding(backend, 'prefs.get');
  button(exportTexts.recentQueries, dialog()).click();
  await click(common.cancel);
  backend.release();
  await settle();
  expect(document.querySelector('.popover')).toBeNull();
});

it('a preview that succeeds takes away the refusal of an earlier one', async () => {
  const { backend, session, choose, fieldSays, preview } = await exporting();
  useClock();
  await pass(1_000);
  backend.reply = ({ op }) => (op === 'export.preview' ? failure('query', 'Not known yet') : undefined);
  choose('csv');
  await pass(1_000);
  expect(fieldSays()).toBe('Not known yet');
  // The profile learns more, and the same settings are accepted.
  backend.reply = () => undefined;
  Object.assign(session.place ?? {}, { profile: { ...session.place?.profile } });
  session.emit('profile');
  await pass(1_000);
  expect([fieldSays(), preview().classList.contains('stale')]).toEqual([null, false]);
});

it('a note about the query stays when a refusal is taken away', async () => {
  const { backend, query, check, choose, fieldSays, one } = await exporting();
  const note = () => one('.export-notes').textContent;
  useClock();
  await pass(1_000);
  backend.reply = ({ op }) => (op === 'export.preview' ? failure('query', 'Not known yet') : undefined);
  choose('csv');
  query('$.map(r => ({all: [...Object.keys(r)]}))');
  await pass(1_000);
  expect([fieldSays(), note()]).toEqual(['Not known yet', exportTexts.wholeNote]);
  backend.reply = () => undefined;
  check('as-they-are');
  await pass(1_000);
  expect([fieldSays(), note()]).toEqual([null, exportTexts.wholeNote]);
});

it('the note on whole records stays', async () => {
  const { backend, query, missing, fieldSays, one } = await exporting();
  const note = () => one('.export-notes').textContent;
  const WHOLE = exportTexts.wholeNote;
  useClock();
  await pass(1_000);
  query('$.map(r => ({...r}))');
  await pass(1_000);
  expect([fieldSays(), note()]).toEqual([null, WHOLE]);
  // A preview is refused, and the next one succeeds.
  backend.reply = ({ op }) => (op === 'export.preview' ? failure('query', 'Not known yet') : undefined);
  missing('null');
  await pass(1_000);
  expect([fieldSays(), note()]).toEqual(['Not known yet', WHOLE]);
  backend.reply = () => undefined;
  missing('omit');
  await pass(1_000);
  expect([fieldSays(), note()]).toEqual([null, WHOLE]);
});

it.each([
  ['the text', MAP, 'jsonl', '$.map(r => 2)'],
  ['the format', MAP, 'json', ''],
  ['the format, when the field does not check the text', `${MAP} // ${'x'.repeat(20_001)}`, 'json', ''],
])('a refusal is forgotten with %s', async (_, before, format, text) => {
  const { backend, query, choose, fieldSays, dialog, area } = await exporting();
  useClock();
  query(before);
  await pass(1_000);
  // That of an export: a preview that succeeds does not take it away.
  backend.reply = ({ op }) => (op === 'export' ? failure('query', 'Not for an export') : undefined);
  button(exportTexts.doExport, dialog()).click();
  await pass(1_000);
  expect(fieldSays()).toBe('Not for an export');
  // The field does not know the new query yet when a start that puts nothing in has it ask again.
  holding(backend, 'query.analyze');
  if (text) query(text);
  else choose(format);
  button(queries.startFromFields, dialog()).click();
  press('ArrowLeft', area());
  backend.release();
  await pass(1_000);
  expect(fieldSays()).toBeNull();
});

it('a preview that succeeds leaves the refusal of an export', async () => {
  const { backend, query, fieldSays, dialog } = await exporting();
  useClock();
  query(MAP);
  await pass(1_000);
  backend.reply = ({ op }) => (op === 'export' ? failure('query', 'Not for an export') : undefined);
  button(exportTexts.doExport, dialog()).click();
  await pass(1_000); // and with it the preview that follows
  expect(fieldSays()).toBe('Not for an export');
});

it('a start that puts nothing in keeps the refusal that is shown', async () => {
  const { backend, query, fieldSays, area, dialog, preview } = await exporting();
  useClock();
  await pass(1_000);
  backend.reply = ({ op }) => (op === 'export.preview' ? failure('query', 'No such step') : undefined);
  // So long that the field does not check it: only the preview does.
  query(`$.nope(r => r) // ${'x'.repeat(20_001)}`);
  await pass(1_000);
  expect(fieldSays()).toBe('No such step');
  backend.reply = ({ op }) => (op === 'query.analyze' ? 'hold' : undefined);
  button(queries.startFromFields, dialog()).click();
  press('ArrowLeft', area());
  backend.release();
  await pass(1_000);
  expect([fieldSays(), preview().classList.contains('stale')]).toEqual(['No such step', true]);
});

it('a refusal ends with the settings it was for', async () => {
  const { backend, query, fieldSays, below, area, dialog, choose } = await exporting();
  useClock();
  await pass(1_000);
  const refusing = (refusal: object) => {
    backend.reply = ({ op }) => (op === 'export.preview' ? refusal : undefined);
  };
  // What is not about the query stands under the preview, and the field says nothing.
  refusing(failure('internal', 'No preview now'));
  query(MAP);
  await pass(1_000);
  expect([fieldSays(), below()]).toEqual([null, 'No preview now']);
  // What is about the query stands at the field, and no more under the preview.
  refusing({ ...failure('query', 'No such step'), span: { start: 2, end: 5 } });
  // So long that the field does not check it: only the preview does.
  query(`$.nope(r => r) // ${'x'.repeat(20_001)}`);
  await pass(1_000);
  const said = 'No such step (line 1, column 3)';
  expect([fieldSays(), below()]).toEqual([said, '']);
  // It is shown again at the same place, after the field has dropped it on the way.
  backend.reply = ({ op }) => (op === 'query.analyze' ? 'hold' : undefined);
  button(queries.startFromFields, dialog()).click();
  press('ArrowLeft', area());
  backend.release();
  await pass(1_000);
  expect(fieldSays()).toBe(said);
  // With other settings it is gone.
  choose('json');
  await pass(1_000);
  expect(fieldSays()).not.toContain('No such step');
});

it('a start that answers after a refusal still has the query checked', async () => {
  const { backend, query, fieldSays, dialog, enabled, area } = await exporting();
  useClock();
  await pass(1_000);
  holding(backend, 'query.analyze');
  query('$.map(r => nothing)');
  await pass(100);
  // The answer of `Start from the fields` comes last, after that of the preview.
  let start: number | undefined;
  backend.keepsBack = (message) => 're' in message && message.re === start;
  backend.reply = ({ id, op }) => {
    if (op === 'query.analyze') start = id;
    return undefined;
  };
  button(queries.startFromFields, dialog()).click();
  press('ArrowLeft', area()); // the key wins: nothing is put in
  await pass();
  backend.release(); // the question of the field, which the start has overtaken
  await pass(1_000);
  expect(fieldSays()).toContain('Unknown name "nothing"');
  backend.letIn();
  await pass(1_000);
  expect([enabled(), fieldSays()?.includes('Unknown name "nothing"')]).toEqual([[false, false], true]);
});

it('a late refusal of a table with the fields of before is not shown', async () => {
  const { backend, session, choose, fieldSays } = await exporting({ file: wide(), filter: '' });
  useClock();
  await pass(1_000);
  holding(backend, 'export.preview');
  choose('csv');
  await pass(300);
  Object.assign(session.place ?? {}, { profile: { ...session.place?.profile } });
  session.emit('profile');
  backend.release();
  await pass();
  expect(fieldSays()).toBeNull();
  await pass(1_000);
  expect(fieldSays()).toContain(TOO_MANY);
});

it('a preview that waits for an analysis goes on when that one fails', async () => {
  const { backend, query, previews } = await exporting();
  useClock();
  await pass(1_000);
  const before = previews().length;
  holding(backend, 'query.analyze');
  query('$.map(r => r.n)');
  await pass(1_000);
  expect(previews()).toHaveLength(before);
  const request = backend.requests('query.analyze').at(-1);
  backend.push({ ...failure('internal', 'No analysis.'), re: request?.id });
  await pass(1_000);
  expect(previews().at(-1)?.query).toBe('$.map(r => r.n)');
});

it('only the newest question of the field says that no answer comes', async () => {
  const { backend, query, previews } = await exporting();
  useClock();
  await pass(1_000);
  const before = previews().length;
  holding(backend, 'query.analyze');
  for (const text of ['$.map(r => r.n)', '$.map(r => r)', '$.map(r => r.n)']) {
    query(text);
    await pass(100);
  }
  await pass(1_000);
  const [first] = backend.requests('query.analyze');
  backend.push({ ...failure('internal', 'Overtaken.'), re: first?.id });
  await pass(1_000);
  expect(previews()).toHaveLength(before);
});

/** A generator of the same numbers for the same seed (mulberry32). */
function seeded(seed: number): (below: number) => number {
  let state = seed;
  return (below) => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return Math.floor((((t ^ (t >>> 14)) >>> 0) / 2 ** 32) * below);
  };
}

/** The answers that can be held back and let go in any order. */
const HELD = new Set(['query.analyze', 'export.preview', 'export', 'prefs.get', 'profile.get']);
const LONG = ` // ${'x'.repeat(20_001)}`;
const QUERIES = [
  ...[
    '',
    '',
    '  ',
    MAP,
    '$.map(r => r.n)',
    '$.map(r => ({a: r.f0}))',
    '$.map(r => nothing)',
    '$.map(r => r.',
  ],
  ...[`$.map(r => r.n)${LONG}`, `$.nope(r => r)${LONG}`],
];

/**
 * Random steps in the dialog, on a page of its own: the answers are held and let go in any
 * order, previews are refused and accepted again, the connection is lost. At each quiet
 * moment what the dialog shows is what the server was asked and answered. One seed alone:
 * `SEED=<n> npx vitest run test/bulk.test.ts -t 'random steps'`.
 */
async function randomSteps(seed: number): Promise<void> {
  const random = seeded(seed);
  let isHolding = false;
  const held: (() => void)[] = [];
  /** The answers that have arrived, by the id of their request. */
  const answers = new Map<number, Record<string, unknown>>();
  // The wide file has so many fields that the page is slow with it: every 30th seed.
  const samples = [seed % 30 === 0 ? wide() : lines(), lines('other.jsonl')];
  const { backend, session } = await openPage({ samples }, (backend) => {
    const { connect } = backend;
    backend.connect = () => {
      const transport = connect.call(backend);
      const { onMessage } = transport;
      transport.onMessage = (listener) =>
        onMessage.call(transport, (message) => {
          if (!('re' in message) || message.re === undefined) return listener(message);
          const request = backend.sent.findLast(({ id }) => id === message.re);
          const deliver = () => {
            answers.set(message.re as number, message as unknown as Record<string, unknown>);
            listener(message);
          };
          if (isHolding && request && HELD.has(request.op)) held.push(deliver);
          else deliver();
        });
      return transport;
    };
  });
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  useClock();

  /** What was sent on a connection that is gone: it gets no answer. */
  const lost = new Set<number>();
  const dialogs = () => [...document.querySelectorAll('dialog')];
  const one = <E extends HTMLElement>(selector: string) => dialogs()[0]?.querySelector(selector) as E;
  const press = (name: string, within: ParentNode | undefined = dialogs()[0]) => {
    const found = [...(within?.querySelectorAll('button') ?? [])].find(
      (b) => b.textContent === name || b.getAttribute('aria-label') === name,
    );
    if (found && !found.disabled) found.click();
  };
  const change = (element: HTMLElement, type = 'change') =>
    element.dispatchEvent(new Event(type, { bubbles: true }));

  /** The settings that the controls show, as an export sends them. `null`: the value is none. */
  function onScreen(): Record<string, unknown> | null {
    const format = one<HTMLSelectElement>('select.format').value;
    const text = one<HTMLTextAreaElement>('textarea').value;
    const isTable = format === 'csv' || format === 'tsv';
    const settings: Record<string, unknown> = { format };
    if (isQuery(text)) settings.query = text;
    const missing = one<HTMLSelectElement>('select.missing').value;
    if (isQuery(text) || isTable) {
      if (missing === 'null') settings.missing = { value: 'null' };
      if (missing === 'value') {
        const value = one<HTMLInputElement>('input.missing-value').value;
        try {
          JSON.parse(value);
        } catch {
          return null;
        }
        settings.missing = { value };
      }
    }
    if (isTable && one<HTMLInputElement>('input.as-they-are').checked) settings.guard = false;
    if (isTable && one<HTMLInputElement>('input.excel').checked) settings.excel = true;
    return settings;
  }
  /** What a request sends besides where it goes. */
  const fieldsOf = (request: object | undefined): Record<string, unknown> => {
    const {
      id: _,
      op: __,
      view: ___,
      path: ____,
      overwrite: _____,
      ...fields
    } = { ...request } as Record<string, unknown>;
    return fields;
  };
  /** The view that the dialog speaks of. */
  const viewNow = () => session.place?.windows?.view.id;

  /** Some previews are refused, and the same settings are accepted later. */
  const accepting: typeof backend.reply = () => undefined;
  const refusing: typeof backend.reply = ({ op }) =>
    op === 'export.preview' && random(4) === 0 ? failure('query', 'Refused for now') : undefined;

  async function letGo(count: number): Promise<void> {
    for (let at = 0; at < count && held.length > 0; at++) {
      held.splice(random(held.length), 1)[0]?.();
      await pass();
    }
  }

  async function quiet(): Promise<void> {
    isHolding = false;
    for (let turn = 0; turn < 2; turn++) {
      await letGo(held.length);
      await pass(2_500);
    }
    expect(held).toEqual([]);
  }

  async function ready(): Promise<void> {
    for (let turn = 0; turn < 40; turn++) {
      if (session.client.state === 'open' && session.place?.windows && session.place.profile) return;
      await pass(500);
    }
    throw new Error(`Seed ${seed}: the page is not ready.`);
  }

  async function open(): Promise<void> {
    await ready();
    for (let turn = 0; turn < 20 && !canUse('Export'); turn++) await pass(500);
    menuEntry('Export').click();
    await pass();
  }

  function check(): void {
    const where = `seed ${seed}`;
    const settings = onScreen();
    const format = one<HTMLSelectElement>('select.format').value;
    const text = one<HTMLTextAreaElement>('textarea').value;
    const stale = one('pre.preview').classList.contains('stale');
    const line = one<HTMLElement>('.query-error');
    const shown = line.hidden ? '' : (line.textContent ?? '');
    /** What the server said last about this text and format. */
    const analysis = backend
      .requests('query.analyze')
      .filter((request) => request.text === text && request.format === format)
      .map((request) => answers.get(request.id))
      .findLast((answer) => answer && answer.ev === undefined);
    const wrong =
      isQuery(text) && text.length <= 20_000 ? (analysis?.error as { message: string } | null) : null;
    const pathEmpty = one<HTMLInputElement>('input.write-to').value.trim() === '';
    const exportButton = [...(dialogs()[0]?.querySelectorAll('button') ?? [])].find(
      (b) => b.textContent === exportTexts.doExport,
    ) as HTMLButtonElement;
    expect([where, exportButton.disabled]).toEqual([where, !settings || Boolean(wrong) || pathEmpty]);

    if (!settings || wrong) {
      expect([where, stale]).toEqual([where, true]);
    } else {
      const { excel: _, ...of } = settings;
      const asked = backend.requests('export.preview').at(-1);
      expect([where, asked?.view, fieldsOf(asked)]).toEqual([where, viewNow(), of]);
      const answer = answers.get(asked?.id ?? -1);
      expect([where, answer !== undefined]).toEqual([where, true]);
      if (answer?.ev === 'error') expect([where, stale]).toEqual([where, true]);
      else expect([where, stale, one('pre.preview').textContent]).toEqual([where, false, answer?.text]);
    }

    // A message under the field is one of the server about this text and format, and is there
    // if the query is wrong.
    const answersAbout = (op: 'export' | 'export.preview') =>
      backend
        .requests(op)
        .filter((request) => request.format === format)
        .filter((request) => (request.query ?? '') === (isQuery(text) ? text : ''))
        .map((request) => answers.get(request.id))
        .filter((answer) => answer !== undefined && answer.code !== 'cancelled');
    // A refusal of a preview is over when a later one of the same was accepted.
    const refusals = [...answersAbout('export'), answersAbout('export.preview').at(-1)]
      .filter((answer) => answer?.code === 'query')
      .map((answer) => String(answer?.message).slice(0, 40));
    const reasons = [
      ...refusals,
      ...(wrong ? [wrong.message.slice(0, 40)] : []),
      exportTexts.noStart.slice(0, 34),
    ];
    // While the list of completions is open, the end of a query is not yet called wrong, and
    // the message of before stays.
    if (one('textarea').hasAttribute('aria-activedescendant')) return;
    // A refusal of the newest preview stands there.
    if (settings && answersAbout('export.preview').at(-1)?.code === 'query') {
      expect([where, text, shown !== '']).toEqual([where, text, true]);
    }
    if (!shown) expect([where, text, Boolean(wrong)]).toEqual([where, text, false]);
    else {
      const isKnown = reasons.some((reason) => shown.startsWith(reason));
      expect([where, shown, isKnown]).toEqual([where, shown, true]);
    }
  }

  await open();
  if (random(2) === 0) backend.reply = refusing;
  const steps = 4 + random(10);
  for (let step = 0; step < steps; step++) {
    if (dialogs().length === 0) await open();
    if (dialogs().length === 2) {
      const before = backend.requests('export').at(-1);
      const view = viewNow();
      const isReplace = random(2) === 0;
      press(isReplace ? pending.replace : common.cancel, dialogs()[1]);
      await pass();
      const after = backend.requests('export').at(-1);
      if (isReplace && after !== before) {
        expect([seed, after?.view, fieldsOf(after)]).toEqual([seed, view, fieldsOf(before)]);
      }
      continue;
    }
    const area = one<HTMLTextAreaElement>('textarea');
    const action = random(15);
    if (action <= 2 && !area.disabled) {
      area.focus();
      area.value = QUERIES[random(QUERIES.length)] as string;
      area.setSelectionRange(area.value.length, area.value.length);
      change(area, 'input');
    } else if (action === 3) {
      const select = one<HTMLSelectElement>('select.format');
      if (!select.disabled) {
        select.value = ['jsonl', 'json', 'csv', 'tsv'][random(4)] as string;
        change(select);
      }
    } else if (action === 4) {
      const select = one<HTMLSelectElement>('select.missing');
      const input = one<HTMLInputElement>('input.missing-value');
      if (!select.disabled) {
        select.value = ['omit', 'null', 'value'][random(3)] as string;
        change(select);
        input.value = ['', 'abc', '"x"', '0'][random(4)] as string;
        change(input, 'input');
      }
    } else if (action === 5) {
      const box = one<HTMLInputElement>(random(2) === 0 ? 'input.as-they-are' : 'input.excel');
      if (!box.disabled) box.click();
    } else if (action === 6) {
      press(queries.startFromFields);
      // A key that wins over its answer, or not.
      const key = new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true, cancelable: true });
      if (random(2) === 0) area.dispatchEvent(key);
    } else if (action === 7) {
      const path = one<HTMLInputElement>('input.write-to');
      if (!path.disabled && random(2) === 0) {
        path.value = `/data/${random(4)}.out`;
        change(path, 'input');
      }
      const expected = onScreen();
      const view = viewNow();
      const before = backend.requests('export').length;
      press(random(3) === 0 ? common.download : exportTexts.doExport);
      const sent = backend.requests('export')[before];
      if (sent) expect([seed, sent.view, fieldsOf(sent)]).toEqual([seed, view, expected]);
    } else if (action === 8) {
      isHolding = !isHolding;
    } else if (action === 9) {
      await letGo(1 + random(4));
    } else if (action === 10) {
      press(exportTexts.recentQueries);
      await pass();
      const rows = dialogs()[0]?.querySelectorAll<HTMLButtonElement>('.popover .item-row .item');
      if (rows?.length && random(2) === 0) rows[random(rows.length)]?.click();
    } else if (action === 11 && random(3) === 0) {
      press(common.cancel);
    } else if (action === 12 && random(6) === 0) {
      for (const { id } of backend.sent) if (!answers.has(id)) lost.add(id);
      held.length = 0;
      backend.lose();
      await pass(1_000);
    } else if (action === 13) {
      // A held request of a test is not wanted here: only the reply changes.
      backend.reply = backend.reply === refusing ? accepting : refusing;
    } else if (action === 14) {
      // The fields are learned anew, and a table without a query is previewed again.
      Object.assign(session.place ?? {}, { profile: { ...session.place?.profile } });
      session.emit('profile');
    }
    await pass([0, 0, 50, 300, 900, 2_100][random(6)] as number);
  }

  await quiet();
  if (dialogs().length === 2) press(common.cancel, dialogs()[1]);
  await quiet();
  // What was refused is accepted now, and something besides the query asks for a preview again.
  if (dialogs().length === 1 && random(2) === 0) {
    backend.reply = accepting;
    const box = one<HTMLInputElement>('input.as-they-are');
    if (!one<HTMLElement>('.switches').hidden && !box.disabled) box.click();
    Object.assign(session.place ?? {}, { profile: { ...session.place?.profile } });
    session.emit('profile');
    await quiet();
  }
  if (dialogs().length === 1) {
    check();
    press(common.cancel);
  }
  await quiet();
  expect([seed, dialogs().length]).toEqual([seed, 0]);
  // Every question has its answer.
  const unanswered = backend.sent.filter(({ id, op }) => HELD.has(op) && !answers.has(id) && !lost.has(id));
  expect([seed, unanswered.map(({ op }) => op)]).toEqual([seed, []]);
}

it('random steps: the dialog shows what the server was asked and answered', async () => {
  const only = Number(process.env.SEED);
  const seeds = only ? [only] : Array.from({ length: 300 }, (_, at) => at + 1);
  for (const seed of seeds) {
    vi.useRealTimers(); // the page starts in turns of its own
    try {
      await randomSteps(seed);
    } finally {
      closePages();
    }
  }
}, 120_000);

it('the export says in which stage it is', async () => {
  const { session, backend, dialog, click } = await exporting();
  noteChains(backend);
  const stages = [
    { id: 1, name: 'some', text: 'n > 3' },
    { id: 2, parent: 1, text: 'n > 9', rest: true },
  ];
  const way = `${filterBar.allRecords} › ${stages.map((one) => labelOf(stages, one)).join(' › ')}`;
  /** Applies a filter, opens the dialog, and gives its title and the lines at the top. */
  const says = async (filter: string) => {
    await session.setFilter(filter);
    await until(() => session.place?.count?.done === true, 'the count');
    menuEntry('Export').click();
    const lines = [...dialog().querySelectorAll('p.where-line')];
    const said = lines.map((line) => [line.classList.contains('stage-line'), line.textContent]);
    const title = dialog().getAttribute('aria-label');
    await click(common.cancel);
    return [title, ...said];
  };
  const TITLE = exportTexts.titleMatching;
  await click(common.cancel);
  expect(await says('n >= 5')).toEqual([TITLE, [false, `${exportTexts.whereFilter}n >= 5`]]);

  await putOnStage(session, stages, 2);
  expect(await says('')).toEqual([TITLE, [true, `${exportTexts.inStage}${way}`]]);
  expect(await says('n >= 5')).toEqual([
    TITLE,
    [true, `${exportTexts.inStage}${way}`],
    [false, `${exportTexts.whereFilter}n >= 5`],
  ]);
});

it('the line about the stage shows a name that turns text around as harmless, each part alone', async () => {
  const { session, backend, dialog, click } = await exporting();
  noteChains(backend);
  const stages = [
    { id: 1, name: '\u202egnp.<b>x</b>', text: 'n > 3' },
    { id: 2, parent: 1, text: 'n > 5' },
  ];
  await click(common.cancel);
  await putOnStage(session, stages, 2);
  await until(() => session.place?.count?.done === true, 'the count');
  menuEntry('Export').click();
  const line = dialog().querySelector('p.stage-line');
  expect(line?.textContent).toBe(
    `${exportTexts.inStage}${filterBar.allRecords} › \ufffdgnp.<b>x</b> › n > 5`,
  );
  expect([...(line?.querySelectorAll('bdi') ?? [])].map(({ textContent }) => textContent)).toEqual([
    filterBar.allRecords,
    '\ufffdgnp.<b>x</b>',
    'n > 5',
  ]);
  expect(line?.querySelector('b')).toBeNull();
});

it('the line about the stage cuts a long filter', async () => {
  const { session, backend, dialog, click } = await exporting();
  noteChains(backend);
  await click(common.cancel);
  await putOnStage(session, [{ id: 1, text: `n != ${'9'.repeat(5_000)}` }], 1);
  await until(() => session.place?.count?.done === true, 'the count');
  menuEntry('Export').click();
  expect(dialog().querySelector('p.stage-line')?.textContent?.length).toBeLessThan(300);
});

it('the line about the filter of the bar is harmless, alone and cut', async () => {
  const { session, dialog, click } = await exporting();
  await click(common.cancel);
  const open = async (filter: string) => {
    await session.setFilter(filter);
    await until(() => session.place?.count?.done === true, 'the count');
    menuEntry('Export').click();
    const line = dialog().querySelector('p.where-line') as HTMLElement;
    const said = [line.textContent, line.querySelector('bdi')?.textContent];
    await click(common.cancel);
    return said;
  };
  const turned = await open('n != "\u202egnp.x"');
  expect(turned).toEqual([`${exportTexts.whereFilter}n != "\ufffdgnp.x"`, 'n != "\ufffdgnp.x"']);
  const [line] = await open(`n != "${'9'.repeat(5_000)}"`);
  expect(line?.length).toBeLessThan(220);
});

it('a preview of a view that is gone says nothing', async () => {
  const { backend, query, below, preview, fieldSays } = await exporting();
  useClock();
  await pass(1_000);
  const [good, status] = [preview().textContent, below()];
  let code: ErrorCode = 'cancelled';
  backend.reply = ({ op }) => (op === 'export.preview' ? failure(code, 'The reason') : undefined);
  for (const gone of ['cancelled', 'not_open'] as const) {
    code = gone;
    query(`$.map(r => r.${gone})`);
    await pass(1_000);
    expect([below(), preview().textContent, fieldSays()]).toEqual([status, good, null]);
  }
  // Any other refusal is told.
  code = 'internal';
  query(MAP);
  await pass(1_000);
  expect(below()).toBe('The reason');
});
