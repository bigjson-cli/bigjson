// @vitest-environment happy-dom
// The Open dialog.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import { pickFile } from '../src/openfiles.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import { failure, until } from './backend.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage } from './panels-page.ts';

const [events] = SAMPLE_FILES as [SampleFile];

afterEach(closePages);

const dialog = () => document.querySelector('dialog.browser') as HTMLDialogElement | null;
const rows = () => [...(dialog()?.querySelectorAll('.browser-row') ?? [])] as HTMLButtonElement[];
const nameOf = (row: Element) => row.querySelector('.text')?.textContent;
const names = () => rows().map(nameOf);
const row = (name: string) => rows().find((r) => nameOf(r) === name) as HTMLButtonElement;
const selected = () =>
  rows()
    .filter((r) => r.getAttribute('aria-selected') === 'true')
    .map(nameOf);
const primary = () => dialog()?.querySelector('footer .primary') as HTMLButtonElement;
const path = () => dialog()?.querySelector('input') as HTMLInputElement;
const crumb = (label: string) => button(label, dialog()?.querySelector('.crumbs') as ParentNode);

/** Opens the dialog at a folder. */
async function browse(folder = '/var/log/shop', setup: Parameters<typeof openPage>[1] = undefined) {
  const page = await openPage({ samples: SAMPLE_FILES }, setup);
  $('open-files').click();
  await until(() => rows().length > 0, 'the folder');
  if (folder !== '/var/log/shop') await go(folder);
  return page;
}

async function go(folder: string): Promise<void> {
  type(`${folder}/`);
  await settle();
}

function type(value: string): void {
  path().value = value;
  path().dispatchEvent(new Event('input'));
}

it('folders, files, selection', async () => {
  const { backend } = await browse('/var/log');
  row('shop').click();
  await until(() => names().includes('events-2026-12.jsonl'), 'the files');
  expect(primary().disabled).toBe(true);
  expect(primary().textContent).toBe(sidebar.openFile);
  row('events-2026-12.jsonl').click();
  row('events-2026-11.jsonl').click();
  expect(primary().textContent).toBe(sidebar.openCount(2));
  crumb('var').click();
  await until(() => names().join() === 'log', 'the folder around');
  expect(primary().textContent).toBe(sidebar.openCount(2));
  expect(backend.requests('fs.list').at(-1)).toMatchObject({ path: '/var', all: false });
});

it('a double click opens', async () => {
  const { session } = await browse();
  const openFiles = vi.spyOn(session, 'openFiles');
  const first = row('events-2026-12.jsonl');
  first.click();
  expect(row('events-2026-12.jsonl')).toBe(first);
  first.click();
  expect(row('events-2026-12.jsonl')).toBe(first);
  first.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
  expect(openFiles).toHaveBeenCalledExactlyOnceWith(['/var/log/shop/events-2026-12.jsonl']);
  await until(() => dialog() === null, 'the dialog to close');
});

it('a typed file selects it', async () => {
  await browse('/var/log');
  row('shop').click();
  await until(() => names().includes('events-2026-11.jsonl'), 'the files');
  row('events-2026-11.jsonl').click();
  type('/data/exports/users.jsonl');
  await until(() => selected().join() === 'users.jsonl', 'the file');
  expect(primary().textContent).toBe(sidebar.openFile);
});

it('all files', async () => {
  const { backend } = await browse();
  expect(names()).not.toContain('nginx.conf');
  const kinds = dialog()?.querySelector('select') as HTMLSelectElement;
  kinds.value = 'all';
  kinds.dispatchEvent(new Event('change'));
  await until(() => names().includes('nginx.conf'), 'all files');
  expect(backend.requests('fs.list').at(-1)).toMatchObject({ all: true });
});

it('a folder on the command line', async () => {
  await openPage({ samples: [events] }, (backend) => {
    backend.reply = ({ op }) =>
      op === 'hello'
        ? {
            version: '',
            run: 'r',
            readOnly: false,
            editing: true,
            roots: [],
            limits: {
              windowRecords: 200,
              openWhole: 1,
              copy: 1,
              rawEdit: 1,
              duplicate: 1,
              keepIds: 1,
              hash: 1,
              message: 1,
            },
            files: [],
            openDialog: '/data/exports',
          }
        : undefined;
  });
  await until(() => names().includes('refunds-2026.jsonl'), 'the folder');
  expect(path().value).toBe('/data/exports/');
});

it('a file that does not open', async () => {
  const { backend } = await browse('/data/exports');
  backend.reply = ({ op }) => (op === 'file.open' ? failure('not_found', 'No file at `x`') : undefined);
  row('refunds-2026.jsonl').click();
  primary().click();
  await until(() => Boolean(dialog()?.querySelector('[role="alert"]')?.textContent), 'the message');
  expect(dialog()?.querySelector('[role="alert"]')?.textContent).toContain('No file at `x`');
  expect(dialog()?.open).toBe(true);
  expect(selected()).toEqual(['refunds-2026.jsonl']);
});

it('a fault of the page is not told', async () => {
  const log = vi.spyOn(console, 'error').mockImplementation(() => {});
  const { backend } = await browse('/data/exports');
  backend.reply = ({ op }) => (op === 'file.open' ? failure('bad_request', 'Broken.') : undefined);
  row('users.jsonl').click();
  primary().click();
  await until(() => dialog() === null, 'the dialog to close');
  expect(document.body.textContent).not.toContain('Broken.');
  log.mockRestore();
});

it('completion while typing', async () => {
  const { backend } = await browse();
  const answers: ((paths: string[]) => void)[] = [];
  backend.reply = (message) => {
    if (message.op !== 'fs.complete') return undefined;
    answers.push((paths) => backend.push({ re: message.id, paths }));
    return 'hold';
  };
  type('/var/l');
  type('/var/lo');
  expect(backend.requests('fs.complete').map(({ prefix }) => prefix)).toEqual(['/var/l', '/var/lo']);
  const many = Array.from({ length: 30 }, (_, i) => `/var/log${i}/`);
  answers[1]?.(many);
  answers[0]?.(['/var/old/']);
  await settle();
  const options = [...(dialog()?.querySelectorAll('datalist option') ?? [])] as HTMLOptionElement[];
  expect(options.map((o) => o.value)).toEqual(many.slice(0, 20));
});

it('recent files are listed', async () => {
  const size = 560_000_000;
  const files = [
    { path: '/var/log/shop/events-2026-12.jsonl', name: 'events-2026-12.jsonl', size, mtime: 1 },
    { path: '/var/log/shop/gone.jsonl', name: 'gone.jsonl', size: null, mtime: null },
    { path: '/data/exports/users.jsonl', name: 'users.jsonl', size: 19_000_000, mtime: 1 },
  ];
  const { backend } = await browse('/var/log/shop', (made) => {
    made.reply = ({ op }) => (op === 'fs.recent' ? { files } : undefined);
  });
  await until(() => Boolean(dialog()?.querySelector('.browser-recent .item')), 'the recent files');
  const recent = [...(dialog()?.querySelectorAll('.browser-recent .item') ?? [])] as HTMLButtonElement[];
  expect(
    recent.map((item) => [
      item.querySelector('.text')?.textContent,
      item.querySelector('.hint')?.textContent,
    ]),
  ).toEqual([
    ['events-2026-12.jsonl', '560 MB'],
    ['gone.jsonl', undefined],
    ['users.jsonl', '19.0 MB'],
  ]);
  expect(backend.count('fs.recent')).toBe(1);
  recent[2]?.click();
  await until(() => selected().join() === 'users.jsonl', 'the file');
  expect(path().value).toBe('/data/exports/');
});

it('a typed path that names no file selects nothing', async () => {
  const { session } = await browse('/var/log');
  const openFiles = vi.spyOn(session, 'openFiles');
  type('/data/exports/orders.json');
  await until(() => selected().join() === 'orders.json', 'the file');
  type('/data/exports/nothere.json');
  await settle();
  expect(selected()).toEqual([]);
  expect(primary().disabled).toBe(true);
  // `Enter` in the path field presses the primary button.
  primary().click();
  expect(openFiles).not.toHaveBeenCalled();
  // Also at once, before the folder of the new path has been listed.
  type('/data/exports/orders.json');
  await until(() => selected().join() === 'orders.json', 'the file');
  type('/nowhere/orders.json');
  expect(primary().disabled).toBe(true);
});

it('a full path selects a file that the switch leaves out', async () => {
  const { session, backend } = await browse();
  const openFiles = vi.spyOn(session, 'openFiles').mockResolvedValue([]);
  // As it is typed: letter by letter, in one folder.
  for (const typed of ['/var/log/shop/ngin', '/var/log/shop/nginx.con', '/var/log/shop/nginx.conf']) {
    type(typed);
  }
  await until(() => selected().join() === 'nginx.conf', 'the file');
  expect(primary().disabled).toBe(false);
  expect(dialog()?.querySelector('select')?.value).toBe('json');
  // The folder is asked for all its files once, not with every letter.
  expect(backend.requests('fs.list').filter(({ all }) => all)).toHaveLength(1);
  primary().click();
  expect(openFiles).toHaveBeenCalledExactlyOnceWith(['/var/log/shop/nginx.conf']);
});

it('a full path selects such a file in another folder too', async () => {
  await browse();
  type('/data/exports/export.log');
  await until(() => selected().join() === 'export.log', 'the file');
  expect(names()).toContain('users.jsonl');
});

/** The dialog on a listed folder, with every path that was asked for. */
async function browseAt(folder: string) {
  const listed: string[] = [];
  await openPage({ samples: [events] }, (backend) => {
    backend.reply = (message) => {
      if (message.op !== 'fs.list') return undefined;
      listed.push(message.path);
      return { path: message.path === '' ? folder : message.path, parent: null, entries: [], cut: false };
    };
  });
  $('open-files').click();
  const crumbs = () => dialog()?.querySelector('.crumbs') as HTMLElement;
  await until(() => (dialog()?.querySelector('.crumbs')?.childElementCount ?? 0) > 0, 'the breadcrumb');
  const steps = () => [...crumbs().querySelectorAll('button')].map((b) => b.textContent);
  return { listed, crumbs, steps };
}

it('the breadcrumb of a Windows network folder starts at its share', async () => {
  const { listed, crumbs, steps } = await browseAt('\\\\server\\share\\a\\b');
  expect(crumbs().textContent).toBe('\\\\server\\share\\a\\b');
  expect(steps()).toEqual(['\\\\server\\share', 'a', 'b']);
  button('a', crumbs()).click();
  await until(() => steps().length === 2, 'the folder a');
  button('\\\\server\\share', crumbs()).click();
  await until(() => steps().length === 1, 'the share');
  expect(listed).toEqual(['', '\\\\server\\share\\a', '\\\\server\\share']);
});

it('the breadcrumb of a Windows drive', async () => {
  const { crumbs, steps } = await browseAt('C:\\a\\b');
  expect(crumbs().textContent).toBe('C:\\a\\b');
  expect(steps()).toEqual(['C:\\', 'a', 'b']);
});

// A number of the dialog stands as it is, without a comma.
it('a thousand entries of a cut list, and a thousand chosen files are counted', async () => {
  const entries = Array.from({ length: 1_000 }, (_, n) => ({
    name: `${n}.json`,
    kind: 'file' as const,
    size: 1,
    mtime: null,
  }));
  await openPage({ samples: [events] }, (backend) => {
    backend.reply = ({ op }) =>
      op === 'fs.list' ? { path: '/d', parent: null, entries, cut: true } : undefined;
  });
  $('open-files').click();
  await until(() => rows().length === 1_000, 'the files');
  expect(dialog()?.querySelector('.browser-note')?.textContent).toBe(
    'Only the first 1000 entries are shown.',
  );
  // A thousand clicks would mark a thousand rows each, so the message of the button is asked.
  expect(sidebar.openCount(1_000)).toBe('Open 1000 files');
});

// `Find it…` of a missing file starts in the folder where that file was.
it('a path that is typed before the first list is found', async () => {
  const { backend, session } = await openPage({ samples: SAMPLE_FILES });
  backend.inTurns = true;
  backend.reply = (message) => (message.op === 'fs.list' ? 'hold' : undefined);
  pickFile(session, '/var/log/gone.jsonl', async () => {});
  type('/var/log/shop/events-2026-12.jsonl');
  await until(() => backend.count('fs.list') === 2, 'both requests');
  backend.release();
  await until(() => names().includes('events-2026-12.jsonl'), 'the files');
  await settle();
  expect(selected()).toEqual(['events-2026-12.jsonl']);
  expect(primary().disabled).toBe(false);
});

it('an older list of a folder that comes late is dropped', async () => {
  const { backend } = await browse();
  const answers = new Map<string, () => void>();
  backend.reply = (message) => {
    if (message.op !== 'fs.list') return undefined;
    const entries = [{ name: `in ${message.path}.json`, kind: 'file', size: 1, mtime: null }];
    answers.set(message.path, () =>
      backend.push({ re: message.id, path: message.path, parent: null, entries, cut: false }),
    );
    return 'hold';
  };
  type('/data/');
  type('/var/');
  answers.get('/var')?.();
  answers.get('/data')?.();
  await settle();
  expect(names()).toEqual(['in /var.json']);
});

describe('the first folder and what the user writes', () => {
  const FILE = '/var/log/shop/events-2026-12.jsonl';
  /** The dialog is open, and the answer with its first folder is held back. */
  async function opening() {
    const { backend } = await openPage({ samples: SAMPLE_FILES }, (made) => {
      made.reply = ({ op }) => (op === 'fs.list' ? 'hold' : undefined);
    });
    $('open-files').click();
    expect(path().value).toBe('');
    return backend;
  }
  /** As a paste does it: the text goes where the caret is, in one go. */
  function paste(text: string): void {
    path().setRangeText(text, path().selectionStart ?? 0, path().selectionEnd ?? 0, 'end');
    path().dispatchEvent(new Event('input'));
  }

  it('a path that is there before the answer stays', async () => {
    const backend = await opening();
    paste(FILE);
    backend.release();
    await until(() => !primary().disabled, 'the button');
    expect(path().value).toBe(FILE);
    expect(selected()).toEqual(['events-2026-12.jsonl']);
  });

  it('a name without a folder stays too', async () => {
    const backend = await opening();
    paste('ev');
    backend.release();
    await until(() => rows().length > 0, 'the folder');
    expect(path().value).toBe('ev');
  });

  it('a whole path behind the folder stands alone', async () => {
    const backend = await opening();
    path().select(); // empty still: the answer comes before the text
    backend.release();
    await until(() => path().value !== '', 'the folder');
    const folder = path().value;
    expect(folder).toMatch(/\/$/);
    path().setSelectionRange(folder.length, folder.length);
    paste(FILE);
    expect(path().value).toBe(FILE);
    await until(() => !primary().disabled, 'the button');
  });

  it('what goes on from the folder is left alone', async () => {
    const backend = await opening();
    backend.release();
    await until(() => path().value !== '', 'the folder');
    const folder = path().value;
    for (const more of ['events', '-2026', '/tmp/x']) {
      path().setSelectionRange(path().value.length, path().value.length);
      paste(more);
    }
    // Only directly behind the folder that the page has written.
    expect(path().value).toBe(`${folder}events-2026/tmp/x`);
  });
});
