// @vitest-environment happy-dom
// The files, the fields and the card of a field.
import { readFile } from 'node:fs/promises';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import type { FileTab } from '../src/files.ts';
import { formatBytes } from '../src/format.ts';
import { closePopover } from '../src/layers.ts';
import type {
  Change,
  Field,
  Member,
  ProfileGetAnswer,
  Suggestion,
  SuggestionGroup,
} from '../src/protocol/index.ts';
import * as common from '../src/texts/common.ts';
import * as filesInView from '../src/texts/files_in_view.ts';
import * as filters from '../src/texts/filters.ts';
import * as pending from '../src/texts/pending.ts';
import * as sidebarTexts from '../src/texts/sidebar.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import * as suggested from '../src/texts/suggestions.ts';
import { failure, type TestBackend, until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { button, closePages, openPage, press, setWidth } from './panels-page.ts';
import { fileOf } from './view.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(closePages);

const field = (path: string, more: Partial<Field> = {}): Field => ({
  path,
  inArray: false,
  presence: 1,
  types: [{ type: 'string', share: 1 }],
  top: [],
  ...more,
});
const profile = (fields: Field[], whole = false): ProfileGetAnswer => ({
  fields,
  suggestions: [],
  sampled: 100,
  whole,
});
const withProfile = (answer: ProfileGetAnswer) =>
  openPage({ samples: [events] }, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? answer : undefined);
  });
const rows = () => [...$('fields').querySelectorAll('button.field')] as HTMLButtonElement[];
const texts = () => rows().map((row) => [...row.children].map((part) => part.textContent));
const card = () => document.querySelector('.field-card');
/** Rests the pointer on a field until its card is there. */
async function rest(row: Element | undefined) {
  card()?.remove();
  row?.dispatchEvent(new Event('pointerenter'));
  await until(() => card() !== null, 'the card');
}

it('a file row while indexing', async () => {
  const { backend, session } = await openPage({
    samples: [events],
    indexing: { steps: 2, every: 1_000_000 },
  });
  const info = () => $('files').querySelector('.file .info')?.textContent;
  const bar = () => ($('files').querySelector('.file .progress') as HTMLElement).style.width;
  const size = session.active?.info.size ?? 0;
  const progress = (bytes: number, records: number, done: boolean) =>
    backend.push({ ev: 'index.progress', file: 1, container: [], bytes, records, done });
  progress(size * 0.42, 420_000, false);
  expect(info()).toBe(statusBar.indexingPercent(42));
  expect(bar()).toBe('42%');
  for (const [records, said] of [
    [1, '1 record'],
    [1_000_000, '1,000,000 records'],
    [1_240_000_000, '1.2 billion records'],
  ] as const) {
    progress(size, records, true);
    expect(info()).toBe(`${said} · ${formatBytes(size)}`);
  }
  expect(bar()).toBe('0px');
});

it('closing by keyboard', async () => {
  const { session } = await openPage({ samples: [events, orders] });
  const close = vi.spyOn(session, 'closeAll');
  const x = button(sidebarTexts.closeNamed('events-2026-12.jsonl'), $('files'));
  // A button that the Tab key reaches: the browser turns Enter on it into a click.
  expect(x.tabIndex).toBe(0);
  expect(x.disabled).toBe(false);
  // vitest runs in `web/`, and it hands no text of a style sheet to an import.
  const css = await readFile('src/styles/filelist.css', 'utf8');
  expect(css).toMatch(/\.listed \.close/);
  expect(css).not.toMatch(/\.(close|row-button)[^{]*\{[^}]*(display: none|visibility: hidden)/);
  x.focus();
  expect(document.activeElement).toBe(x);
  x.click();
  expect(close.mock.calls.map(([files]) => files)).toEqual([[session.files[0]]]);
  await until(() => session.files.length === 1);
  expect($('files').querySelectorAll('li.file')).toHaveLength(1);
  // The focus does not fall back to the start of the page.
  expect(document.activeElement).toBe($('files').querySelector('.file .open'));
});

const many = (count: number): SampleFile[] =>
  Array.from({ length: count }, (_, n) => ({ ...events, dir: `/data/${n % 2}/`, name: `Log-${n}.jsonl` }));
const listed = () =>
  [...$('files').querySelectorAll<HTMLElement>('li.file:not([hidden]) .name')].map(
    (name) => name.textContent,
  );
/** Nothing says that no file is found. */
const isNone = () => $('files').querySelector<HTMLElement>('.side-note')?.hidden ?? true;
const find = (text: string) => {
  const search = $('file-search') as HTMLInputElement;
  search.value = text;
  search.dispatchEvent(new Event('input'));
};
const inMenu = (label: string) =>
  [...document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')].find(
    ({ textContent }) => textContent === label,
  );

it('files are found by name when there are many', async () => {
  const { session } = await openPage({ samples: many(21) });
  const search = $('file-search') as HTMLInputElement;
  const closeListed = $('close-listed');
  expect([search.hidden, closeListed.hidden]).toEqual([false, true]);
  find(' LOG-1 ');
  // 1 and 10 to 19.
  expect(listed()).toHaveLength(11);
  expect(closeListed.textContent).toBe(sidebarTexts.closeFiles(11));
  find('nothing');
  expect(listed()).toEqual([]);
  expect(isNone()).toBe(false);
  expect(closeListed.hidden).toBe(true);
  find('log-1');
  closeListed.focus();
  closeListed.click();
  await until(() => session.files.length === 10);
  expect(document.activeElement).toBe($('files').querySelector('.file.on .open'));
  // Few are left, so all are shown and there is nothing to look for.
  expect(listed()).toEqual([0, 2, 3, 4, 5, 6, 7, 8, 9, 20].map((n) => `Log-${n}.jsonl`));
  expect([search.hidden, search.value, closeListed.hidden]).toEqual([true, '', true]);
  expect(isNone()).toBe(true);
});

it('the focus stays in the list that is found', async () => {
  const { session } = await openPage({ samples: many(30) });
  const closeOf = async (name: string) => {
    const files = session.files.length;
    const x = button(`Close ${name}`, $('files'));
    x.focus();
    x.click();
    await until(() => session.files.length === files - 1);
  };
  const focused = () => document.activeElement?.closest('li')?.querySelector('.name')?.textContent;
  // The active file, the first one, is not among those that are found.
  find('log-2');
  await closeOf('Log-22.jsonl');
  expect(focused()).toBe('Log-23.jsonl');
  // After the last one comes the one before it.
  await closeOf('Log-29.jsonl');
  expect(focused()).toBe('Log-28.jsonl');
  find('log-13');
  await closeOf('Log-13.jsonl');
  expect(document.activeElement).toBe($('file-search'));
  // The active file is listed: it gets the focus, as without a search.
  find('log-0');
  session.activate(session.files[5] as never);
  find('log-');
  await closeOf('Log-7.jsonl');
  expect(focused()).toBe('Log-5.jsonl');
});

it('closing many reads none of them, and goes on after a failure', async () => {
  const { backend, session } = await openPage({ samples: many(5) });
  const views = vi.fn();
  backend.reply = ({ op, file }: { op: string; file?: number }) => {
    if (op === 'view.open') views();
    return op === 'file.close' && file === 2
      ? { ev: 'error', code: 'internal', message: 'It cannot be closed.' }
      : undefined;
  };
  const [first, , , , last] = session.files;
  expect(session.active).toBe(first);
  await session.closeAll(session.files.slice(0, 4));
  expect(session.files.map(({ info }) => info.name)).toEqual(['Log-1.jsonl', 'Log-4.jsonl']);
  expect(session.notice).toBe('It cannot be closed.');
  // Only the file that stays has come on screen.
  expect(session.active).toBe(last);
  expect(views).toHaveBeenCalledTimes(1);
});

it('few files need no search', async () => {
  await openPage({ samples: many(20) });
  expect($('file-search').hidden).toBe(true);
});

it('all files but one are closed', async () => {
  const { session } = await openPage({ samples: many(5) });
  button(common.more, $('files').querySelectorAll('li')[3]).click();
  inMenu(sidebarTexts.closeOthers)?.click();
  await until(() => session.files.length === 1);
  expect(listed()).toEqual(['Log-3.jsonl']);
  expect(session.active?.info.name).toBe('Log-3.jsonl');
  button(common.more, $('files').querySelector('.file') as HTMLElement).click();
  expect(inMenu(sidebarTexts.closeOthers)).toBeUndefined();
});

it('standard input is closed only after a question', async () => {
  const { backend, session } = await openPage({ samples: many(3) });
  const piped = (input: 'arriving' | 'ended') =>
    backend.push({
      ev: 'files.updated',
      files: session.files.map(({ info }, n) => (n === 1 ? { ...info, name: 'stdin', input } : info)),
    });
  const dialog = () => document.querySelector('dialog');
  piped('arriving');
  button(sidebarTexts.closeNamed('stdin'), $('files')).click();
  expect(dialog()?.querySelector('h2')?.textContent).toBe(sidebarTexts.closeFile('stdin'));
  expect([...(dialog()?.querySelectorAll('.dialog-body p') ?? [])].map((p) => p.textContent)).toEqual([
    sidebarTexts.stopsAndCopyGone('stdin'),
  ]);
  expect(dialog()?.textContent).not.toContain('other');
  button(common.cancel, dialog() as HTMLElement).click();
  expect([dialog(), session.files.length]).toEqual([null, 3]);
  // The same for several files at once: none is closed before the answer.
  piped('ended');
  button(common.more, $('files').querySelectorAll('li')[0]).click();
  inMenu(sidebarTexts.closeOthers)?.click();
  expect(session.files).toHaveLength(3);
  expect(dialog()?.textContent).not.toContain(sidebarTexts.stopsReading);
  expect(dialog()?.querySelector('h2')?.textContent).toBe(sidebarTexts.closeFileAndOthers(1, 'stdin'));
  expect(dialog()?.textContent).toContain(sidebarTexts.otherStays);
  expect(dialog()?.textContent).toContain(sidebarTexts.copyGone('stdin'));
  button(sidebarTexts.closeAndDelete, dialog() as HTMLElement).click();
  await until(() => session.files.length === 1);
});

/** So many changes are pending in a file, as an event says it. */
const pushed = (backend: TestBackend, file: number, count: number, rev = count) =>
  backend.push({ ev: 'changes.updated', file, count, rev, undoable: true, redoable: false, touched: [] });

it('closing asks', async () => {
  const dialog = () => document.querySelector('dialog') as HTMLDialogElement;
  const title = () => dialog()?.querySelector('h2')?.textContent;
  const said = () =>
    [...dialog().querySelectorAll('.dialog-body :is(p, li)')].map(({ textContent }) => textContent);
  const choices = () => [...dialog().querySelectorAll('footer button')].map((one) => one.textContent);

  // One file.
  const { backend, session } = await openPage({ samples: many(5) });
  pushed(backend, 1, 3);
  button(sidebarTexts.closeNamed('Log-0.jsonl'), $('files')).click();
  expect(title()).toBe(pending.closeFile('Log-0.jsonl'));
  expect(title()?.replace(/[\u2068\u2069]/g, '')).toBe('Close Log-0.jsonl?');
  expect(said()).toEqual([pending.lostButNotTheFile(3)]);
  expect(choices()).toEqual([common.cancel, pending.closeWithoutSaving]);
  button(common.cancel, dialog()).click();
  expect([session.files.length, backend.count('file.close')]).toEqual([5, 0]);

  // Several: one question for all, with the first three names.
  const closeOthers = () => {
    button(common.more, $('files').querySelectorAll('li')[4]).click();
    inMenu(sidebarTexts.closeOthers)?.click();
  };
  pushed(backend, 2, 1);
  closeOthers();
  expect(title()).toBe(pending.closeFiles(4));
  expect(said()).toEqual([pending.lostInFiles(4, 2), ...['Log-0.jsonl', 'Log-1.jsonl'], pending.filesStay]);
  button(common.cancel, dialog()).click();
  pushed(backend, 3, 1);
  pushed(backend, 4, 1_000);
  closeOthers();
  expect(said()).toEqual([
    pending.lostInFiles(1_005, 4),
    ...['Log-0.jsonl', 'Log-1.jsonl', 'Log-2.jsonl', pending.moreFiles(1)],
    pending.filesStay,
  ]);
  expect(document.querySelectorAll('dialog')).toHaveLength(1);
  button(pending.closeWithoutSaving, dialog()).click();
  await until(() => session.files.length === 1, 'the end');
  expect(backend.requests('file.close').map(({ drop }) => drop)).toEqual([3, 1, 1, 1_000]);
  closePages();

  // Piped data with changes: one question, not two.
  const piped = await openPage({ samples: many(2) });
  piped.backend.push({
    ev: 'files.updated',
    files: piped.session.files.map(({ info }, n) =>
      n === 0 ? { ...info, name: 'stdin', input: 'ended' } : info,
    ),
  });
  pushed(piped.backend, 1, 1);
  button(sidebarTexts.closeNamed('stdin'), $('files')).click();
  expect(title()).toBe(sidebarTexts.closeFile('stdin'));
  expect(said()).toEqual([pending.willBeLost(1), sidebarTexts.copyGone('stdin')]);
  button(sidebarTexts.closeAndDelete, dialog()).click();
  await until(() => piped.session.files.length === 1, 'the end');
  expect(document.querySelector('dialog')).toBeNull();
  closePages();

  // Indexes and changes. A name is text.
  const bad = '<img src=x>\u202e.jsonl';
  const samples = [{ ...events, dir: '/', name: bad }];
  const saved = await openPage({ samples, sessions: [{ name: 'work', files: [`/${bad}`], state: 'open' }] });
  const files = (more: object) =>
    saved.backend.push({
      ev: 'files.updated',
      files: saved.session.files.map(({ info }) => ({ ...info, ...more })),
    });
  pushed(saved.backend, 1, 2);
  button(sidebarTexts.closeNamed(bad), $('files')).click();
  expect(title()).toBe(pending.closeFile('<img src=x>\ufffd.jsonl'));
  expect(dialog().querySelector('img')).toBeNull();
  button(common.cancel, dialog()).click();
  files({ indexes: 3_000_000 });
  button(sidebarTexts.closeNamed(bad), $('files')).click();
  expect(title()).toMatch(new RegExp(`^${sidebarTexts.takeOutFile('.*').replace('?', '\\?')}$`));
  expect(said()).toEqual([
    pending.willBeLost(2),
    sidebarTexts.indexesAndAfter(sidebarTexts.fileStays, 3_000_000),
  ]);
});

it('closing several files brings the one of before back', async () => {
  const { backend, session } = await openPage({ samples: many(3) });
  const [first, , third] = session.files;
  const id = backend.server.file(1).root.record(0).id;
  const other = connect(backend.server);
  // This tab has not heard of the change yet.
  backend.keepsBack = (message) => 'ev' in message && message.ev !== 'error';
  const change: Change = { kind: 'delete', container: [], id };
  await other.ask('change.add', { file: 1, change });
  expect(session.active).toBe(first);
  const closeOthers = () => {
    button(common.more, $('files').querySelectorAll('li')[session.files.length - 1]).click();
    inMenu(sidebarTexts.closeOthers)?.click();
  };
  closeOthers();
  const dialog = () => document.querySelector('dialog') as HTMLDialogElement;
  await until(() => dialog() !== null, 'the question');
  // The second file had nothing to lose.
  expect(session.files).toEqual([first, third]);
  expect(session.active).toBe(first);
  button(common.cancel, dialog()).click();
  expect(session.active).toBe(first);
  backend.letIn();
  other.transport.close();
});

it('who has gone to another file meanwhile stays there', async () => {
  const { backend, session } = await openPage({ samples: many(21) });
  const [zero, one] = session.files as [FileTab, FileTab];
  const five = session.files[5] as FileTab;
  session.activate(one);
  find('log-1');
  backend.reply = ({ op }) => (op === 'file.close' ? 'hold' : undefined);
  $('close-listed').click();
  // It is about to be closed, so another one is shown.
  await until(() => session.active === zero, 'the other file');
  session.activate(five);
  const id = backend.server.file(2).root.record(0).id;
  const { tell } = backend.server.pending.add(
    backend.server.file(2),
    { kind: 'delete', container: [], id },
    null,
  );
  tell();
  backend.release();
  await until(() => document.querySelector('dialog') !== null, 'the question');
  expect(session.active).toBe(five);
});

it('a file with changes has a dot', async () => {
  const { backend } = await openPage({ samples: many(2) });
  const dots = () =>
    [...$('files').querySelectorAll<HTMLElement>('.file .changed')].map(
      ({ hidden, title }) => !hidden && title,
    );
  expect(dots()).toEqual([false, false]);
  pushed(backend, 2, 3);
  expect(dots()).toEqual([false, pending.hasChanges]);
  pushed(backend, 2, 0, 4);
  expect(dots()).toEqual([false, false]);
});

it("reopen from the file's menu", async () => {
  const { session } = await openPage({ samples: [events, orders] });
  const reload = vi.spyOn(session, 'reload').mockResolvedValue();
  const menu = (row: number) => {
    button(common.more, $('files').querySelectorAll('li')[row]).click();
    return [...document.querySelectorAll('[role="menuitem"]')] as HTMLButtonElement[];
  };
  const [, asJson] = menu(0);
  expect(asJson?.textContent).toBe(sidebarTexts.reopenJson);
  asJson?.click();
  expect(reload.mock.lastCall?.slice(0, 2)).toEqual([session.files[0], 'json']);
  const [, asLines] = menu(1);
  expect(asLines?.textContent).toBe(sidebarTexts.reopenJsonl);
  asLines?.click();
  expect(reload.mock.lastCall?.slice(0, 2)).toEqual([session.files[1], 'jsonl']);
});

describe('a file is shown in its folder', () => {
  /** What the menu of the first file has, dividers included. */
  const menu = () => {
    button(common.more, $('files').querySelector('li') as HTMLElement).click();
    return [...(document.querySelector('.menu')?.children ?? [])].map((item) =>
      item.tagName === 'HR' ? '-' : item.textContent,
    );
  };

  it.each([
    ['finder', sidebarTexts.showInFinder],
    ['explorer', sidebarTexts.showInExplorer],
    ['folder', sidebarTexts.openFolder],
  ] as const)('first in the menu, in the words of the system: %s', async (showsFile, words) => {
    const { backend, session } = await openPage({ samples: [events, orders] }, ({ server }) => {
      server.showsFile = showsFile;
    });
    expect(menu().slice(0, 3)).toEqual([words, '-', sidebarTexts.reopenJson]);
    inMenu(words)?.click();
    await until(() => backend.count('file.show') === 1, 'the request');
    const { id: _, ...sent } = backend.requests('file.show')[0] ?? {};
    // No path: the server knows it.
    expect(sent).toEqual({ op: 'file.show', file: session.files[0]?.info.id });
    await settle();
    expect(session.notice).toBeNull();
  });

  it('it is missing when the server does not offer it', async () => {
    await openPage({ samples: [events] }, ({ server }) => {
      server.showsFile = undefined;
    });
    expect(menu()).toEqual([sidebarTexts.reopenJson, '-', sidebarTexts.indexes]);
  });

  it('it is missing for a copy, which lies in a folder of bigjson', async () => {
    const { backend, session } = await openPage({ samples: [events] });
    const { info } = session.files[0] as FileTab;
    for (const copy of [{ name: 'stdin', input: 'ended' }, { name: 'dropped.jsonl' }]) {
      backend.push({ ev: 'files.updated', files: [{ ...info, ...copy }] });
      expect(menu()[0]).toBe(sidebarTexts.reopenJson);
      closePopover();
    }
    backend.push({ ev: 'files.updated', files: [info] });
    expect(menu()[0]).toBe(sidebarTexts.showInFinder);
  });

  it('a failure is told in the sentence of the server', async () => {
    const { backend, session } = await openPage({ samples: [events] });
    backend.reply = ({ op }) => (op === 'file.show' ? failure('not_found', 'It is gone.') : undefined);
    menu();
    inMenu(sidebarTexts.showInFinder)?.click();
    await until(() => session.notice === 'It is gone.', 'the sentence');
  });
});

it('the field list', async () => {
  const fields = [
    field('rare', { presence: 0.031 }),
    field('two', {
      types: [
        { type: 'integer', share: 0.9 },
        { type: 'string', share: 0.05 },
        { type: 'null', share: 0.05 },
      ],
    }),
    field('all', {
      types: [
        { type: 'boolean', share: 0.99 },
        { type: 'null', share: 0.01 },
      ],
    }),
  ];
  await withProfile(profile(fields));
  await until(() => rows().length === 3, 'the fields');
  expect(texts()).toEqual([
    ['rare', filters.typeStr, '≈3.1%'],
    ['two', filters.typeMix, ''],
    ['all', filters.typeBool, ''],
  ]);
  const mixed = [...$('fields').querySelectorAll('.type')].map(({ classList }) => classList.contains('mix'));
  expect(mixed).toEqual([false, true, false]);
  expect($('field-count').textContent).toBe('3');
  closePages();
  await withProfile(profile(fields, true));
  await until(() => rows().length === 3, 'the fields');
  expect(texts()[0]).toEqual(['rare', filters.typeStr, '3.1%']);
});

it('finding a field', async () => {
  await withProfile(profile([field('user.email'), field('level')]));
  await until(() => rows().length === 2, 'the fields');
  const search = $('field-search') as HTMLInputElement;
  const find = (value: string) => {
    search.value = value;
    search.dispatchEvent(new Event('input'));
  };
  find('EMA');
  expect(texts().map(([path]) => path)).toEqual(['user.email']);
  expect($('field-count').textContent).toBe('2');
  find('zzz');
  expect($('fields').textContent).toBe(sidebarTexts.noField);
});

it('before the sample is read', async () => {
  await openPage({ samples: [events] }, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? 'hold' : undefined);
  });
  expect($('fields').textContent).toBe(suggested.readingSample);
});

it('the field card', async () => {
  await withProfile(
    profile([
      field('user.plan', {
        types: [
          { type: 'string', share: 0.92 },
          { type: 'null', share: 0.08 },
        ],
        top: [{ value: '"free"', share: 0.55 }],
      }),
      field('n', {
        types: [{ type: 'integer', share: 1 }],
        numbers: { min: '1', median: '2', p95: '3', max: '4' },
      }),
    ]),
  );
  await until(() => rows().length === 2, 'the fields');
  vi.useFakeTimers();
  const [plan] = rows();
  plan?.dispatchEvent(new Event('pointerenter'));
  vi.advanceTimersByTime(349);
  expect(card()).toBeNull();
  vi.advanceTimersByTime(1);
  const shown = card()?.textContent ?? '';
  expect(shown).toContain('user.plan');
  expect(shown).toContain(sidebarTexts.typesSeen);
  expect(shown).toContain('≈92%');
  expect(shown).toContain(sidebarTexts.topValues);
  expect(shown).toContain('user.plan == "free"');
  expect(shown).toContain('exists(user.plan)');
  plan?.dispatchEvent(new Event('pointerleave'));
  vi.advanceTimersByTime(199);
  expect(card()).not.toBeNull();
  vi.advanceTimersByTime(1);
  expect(card()).toBeNull();
});

it('the field card by keyboard', async () => {
  await withProfile(profile([field('a'), field('b')]));
  await until(() => rows().length === 2, 'the fields');
  const [a, b] = rows() as [HTMLButtonElement, HTMLButtonElement];
  vi.useFakeTimers();
  a.focus();
  vi.advanceTimersByTime(350);
  expect(card()?.querySelector('h2')?.textContent).toBe('a');
  press('Escape', a);
  expect(card()).toBeNull();
  b.focus();
  vi.advanceTimersByTime(350);
  press('ArrowRight', b);
  expect(document.activeElement).toBe(card());
  press('ArrowLeft');
  expect(card()).toBeNull();
  expect(document.activeElement).toBe(b);
});

it('the field with the focus keeps it, and its card stays', async () => {
  const { session } = await withProfile(profile([field('a'), field('b')]));
  await until(() => rows().length === 2, 'the fields');
  const b = rows()[1] as HTMLButtonElement;
  vi.useFakeTimers();
  b.focus();
  vi.advanceTimersByTime(350);
  press('ArrowRight', b);
  expect(document.activeElement).toBe(card());
  // As when an index is built, or the file grows: the fields are the same.
  session.emit('files');
  vi.advanceTimersByTime(1_000);
  expect(rows()[1]).toBe(b);
  expect(document.activeElement).toBe(card());
  // A new profile with the same field: its row is a new one, and the card is that of the new row.
  session.emit('profile');
  vi.advanceTimersByTime(1_000);
  expect(rows()[1]).not.toBe(b);
  expect(document.activeElement).toBe(card());
  press('Escape', card() as Element);
  expect(card()).toBeNull();
  expect(document.activeElement).toBe(rows()[1]);
  session.emit('profile');
  expect(document.activeElement).toBe(rows()[1]);
  // It was closed by hand, and does not come back with the focus that the new row gets.
  vi.advanceTimersByTime(1_000);
  expect(card()).toBeNull();
  rows()[1]?.blur();
  rows()[1]?.focus();
  vi.advanceTimersByTime(350);
  press('ArrowRight', rows()[1]);
  expect(document.activeElement).toBe(card());
  // One that is not listed any more.
  ($('field-search') as HTMLInputElement).value = 'a';
  session.emit('profile');
  expect(card()).toBeNull();
  expect(document.activeElement).toBe($('viewport'));
  // Nobody loses the focus to them.
  session.emit('profile');
  expect(document.activeElement).toBe($('viewport'));
});

describe('a card over the new profile of a file that grows', () => {
  /** The card of `b`, and what puts another profile in the place of the one before. */
  const withCard = async () => {
    const { session } = await withProfile(profile([field('a'), field('b')]));
    await until(() => rows().length === 2, 'the fields');
    vi.useFakeTimers();
    const point = (type: string, row = rows()[1]) => row?.dispatchEvent(new Event(type));
    point('pointerenter');
    vi.advanceTimersByTime(350);
    const shown = card() as HTMLElement;
    const take = (b: Partial<Field> | null, topic: 'profile' | 'files' = 'profile') => {
      const fields = [field('a'), ...(b ? [field('b', b)] : [])];
      Object.assign(session.place as object, { profile: profile(fields) });
      session.emit(topic);
    };
    return { session, shown, take, point };
  };
  const top = (value: string) => ({ top: [{ value, share: 0.5 }] });

  it('says what is new, and stays until the pointer leaves', async () => {
    const { shown, take, point } = await withCard();
    take(top('"new"'));
    vi.advanceTimersByTime(1_000);
    expect(card()).toBe(shown);
    expect(shown.textContent).toContain('b == "new"');
    // The browser tells of the pointer once more: it rests on another row now.
    point('pointerenter');
    vi.advanceTimersByTime(1_000);
    expect(card()).toBe(shown);
    // One that leaves is not held back.
    point('pointerleave');
    take(top('"newer"'));
    vi.advanceTimersByTime(200);
    expect(card()).toBeNull();
  });
  it('stays in the window when it gets higher', async () => {
    const { shown, take } = await withCard();
    const button = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect');
    button.mockReturnValue({ right: 200, top: 700 } as DOMRect);
    const height = vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get');
    vi.stubGlobal('innerHeight', 768);
    height.mockReturnValue(50);
    take(top('1'));
    expect(shown.style.top).toBe('694px');
    height.mockReturnValue(300);
    take(top('2'));
    expect(shown.style.top).toBe('460px');
  });
  it('keeps the focus at its button', async () => {
    const { shown, take } = await withCard();
    take(top('1'));
    const second = () => shown.querySelectorAll('button')[1] as HTMLButtonElement;
    const before = second();
    before.focus();
    // As a browser does it: the focus leaves what is taken out of the page.
    const replace = shown.replaceChildren.bind(shown);
    vi.spyOn(shown, 'replaceChildren').mockImplementation((...parts) => {
      before.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: null }));
      replace(...parts);
    });
    take(top('2'));
    expect(second()).not.toBe(before);
    expect(document.activeElement).toBe(second());
    // The same again: nothing is drawn.
    const now = second();
    take(top('2'));
    expect(second()).toBe(now);
    vi.advanceTimersByTime(1_000);
    expect(card()).toBe(shown);
    // With fewer buttons it is the card itself.
    take({ inArray: true });
    expect(shown.contains(document.activeElement)).toBe(true);
  });
  it('goes with its field, and with its list', async () => {
    const { session, take, point } = await withCard();
    take(null);
    expect(card()).toBeNull();
    take({});
    point('pointerenter');
    vi.advanceTimersByTime(350);
    expect(card()).not.toBeNull();
    vi.spyOn(session, 'place', 'get').mockReturnValue(Object.create(session.place) as never);
    session.emit('place');
    expect(card()).toBeNull();
    expect(rows()).toHaveLength(2);
  });
  it('comes also when the profile came while the pointer rested', async () => {
    const { take, point } = await withCard();
    point('pointerleave');
    vi.advanceTimersByTime(200);
    expect(card()).toBeNull();
    point('pointerenter');
    vi.advanceTimersByTime(100);
    take(top('3'));
    vi.advanceTimersByTime(250);
    expect(card()?.textContent).toContain('b == 3');
  });
  it('the list of files tells of another profile, too', async () => {
    const { take } = await withCard();
    const before = rows();
    take(null, 'files');
    expect(rows()).toHaveLength(1);
    expect(before).toHaveLength(2);
  });
});

it('a field that takes the focus again does not scroll the list', async () => {
  const { session } = await withProfile(profile([field('a'), field('b')]));
  await until(() => rows().length === 2, 'the fields');
  rows()[1]?.focus();
  const focus = vi.spyOn(HTMLElement.prototype, 'focus');
  session.emit('profile');
  expect(document.activeElement).toBe(rows()[1]);
  expect(focus.mock.calls).toEqual([[{ preventScroll: true }]]);
});

it('large numbers keep their digits', async () => {
  const numbers = { min: '1', median: '1.50', p95: '2e400', max: '9007199254740993' };
  await withProfile(profile([field('id', { types: [{ type: 'integer', share: 1 }], numbers })]));
  await until(() => rows().length === 1, 'the fields');
  await rest(rows()[0]);
  const facts = [...(card()?.querySelectorAll('.fact') ?? [])].map((f) => f.textContent);
  expect(facts).toEqual(
    expect.arrayContaining([
      `${filters.maximum}9,007,199,254,740,993`,
      `${filters.median}1.50`,
      `${filters.p95}2e400`,
    ]),
  );
});

it('a member jumps', async () => {
  const { session } = await openPage({ samples: [orders] });
  await until(() => rows().length === 3, 'the members');
  expect(texts().map(([name, type]) => [name, type])).toEqual([
    ['generated_at', filters.typeStr],
    ['meta', filters.typeObj],
    ['orders', filters.typeArr],
  ]);
  const goTo = vi.spyOn(session, 'goTo');
  rows()[2]?.click();
  expect(goTo).toHaveBeenCalledExactlyOnceWith({ number: 3 });
  expect(card()).toBeNull();
});

it('closing the last file leaves the focus on the empty screen', async () => {
  const { session } = await openPage({ samples: [events] });
  const x = button(sidebarTexts.closeNamed('events-2026-12.jsonl'), $('files'));
  x.focus();
  x.click();
  await until(() => session.files.length === 0, 'the file to close');
  expect(document.activeElement).toBe($('empty-open'));
});

it('an object that reports no members shows its fields', async () => {
  await openPage({ samples: [orders] }, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? profile([field('n')]) : undefined);
  });
  await until(() => rows().length === 1, 'the fields');
  expect(texts()).toEqual([['n', filters.typeStr, '']]);
  await rest(rows()[0]);
  expect(card()?.querySelector('h2')?.textContent).toBe('n');
});

it('the card stays inside a narrow window', async () => {
  setWidth(420);
  await withProfile(profile([field('a')]));
  await until(() => rows().length === 1, 'the fields');
  const [row] = rows() as [HTMLButtonElement];
  vi.spyOn(row, 'getBoundingClientRect').mockReturnValue({ right: 252, top: 100 } as DOMRect);
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(300);
  await rest(row);
  expect((card() as HTMLElement).style.left).toBe('112px');
  setWidth(1024);
  await rest(row);
  expect((card() as HTMLElement).style.left).toBe('258px');
});

// ------------------------------------------------- conditions, the caret, notes

const suggestion = (group: SuggestionGroup, text: string, path: string, share = 0.5): Suggestion => ({
  group,
  text,
  share,
  field: path,
});
const examples = (title: string) => {
  const section = [...(card()?.querySelectorAll('section') ?? [])].find(
    (each) => each.querySelector('h3')?.textContent === title,
  );
  return [...(section?.querySelectorAll<HTMLButtonElement>('button.example') ?? [])];
};
const written = (title: string) =>
  examples(title).map((each) => [
    each.querySelector('code')?.textContent,
    each.querySelector('span')?.textContent,
  ]);

it('the card offers conditions', async () => {
  const fields = [
    field('a', { top: [{ value: '"x"', share: 0.5 }] }),
    field('b'),
    field('c[]', { inArray: true }),
  ];
  const suggestions = [
    suggestion('values', 'a == "x"', 'a'),
    suggestion('missing', 'missing(a)', 'a', 0.1),
    suggestion('types', 'a is number', 'a', 0.2),
    suggestion('formats', 'not (a is email)', 'a', 0.3),
    suggestion('numbers', 'a > 1', 'a', 0.0005),
    suggestion('empties', 'a == null', 'a', 0.4),
    suggestion('missing', 'missing(b)', 'b', 0.1),
  ];
  const { session } = await withProfile({ ...profile(fields), suggestions });
  await until(() => rows().length === 3, 'the fields');
  const use = vi.spyOn(session, 'useCondition').mockResolvedValue(true);

  await rest(rows()[0]);
  // Up to four, none of the values.
  expect(written(sidebarTexts.conditions)).toEqual([
    ['missing(a)', '≈10%'],
    ['a is number', '≈20%'],
    ['not (a is email)', '≈30%'],
    ['a > 1', '≈500'],
  ]);
  examples(sidebarTexts.conditions)[1]?.click();
  expect(use).toHaveBeenLastCalledWith('a is number', false);
  expect(card()).toBeNull();

  await rest(rows()[0]);
  expect(written(sidebarTexts.topValues)).toEqual([['a == "x"', '≈50%']]);
  examples(sidebarTexts.topValues)[0]?.dispatchEvent(new MouseEvent('click', { shiftKey: true }));
  expect(use).toHaveBeenLastCalledWith('a == "x"', true);

  // Fewer than two: presence is added.
  await rest(rows()[1]);
  expect(written(sidebarTexts.conditions)).toEqual([
    ['missing(b)', '≈10%'],
    ['exists(b)', ''],
  ]);
  await rest(rows()[2]);
  expect(written(sidebarTexts.conditions)).toEqual([
    ['c[] is not null', ''],
    ['missing(c[])', ''],
  ]);
});

it.each([
  ['missing(a)', false, ['missing(a)', 'exists(a)']],
  ['exists(a)', false, ['exists(a)', 'missing(a)']],
  ['a[] is not null', true, ['a[] is not null', 'missing(a[])']],
  ['a > 1', false, ['a > 1', 'exists(a)', 'missing(a)']],
])('the card lists no filter twice: %s', async (text, inArray, listed) => {
  const path = inArray ? 'a[]' : 'a';
  const suggestions = [suggestion('missing', text, path, 0.1)];
  await withProfile({ ...profile([field(path, { inArray })]), suggestions });
  await until(() => rows().length === 1, 'the fields');
  await rest(rows()[0]);
  expect(written(sidebarTexts.conditions).map(([filter]) => filter)).toEqual(listed);
});

it('a click on a field opens the filter with a row for it', async () => {
  const { session } = await withProfile(profile([field('level')]));
  await until(() => rows().length === 1, 'the fields');
  await rest(rows()[0]);
  expect(card()).not.toBeNull();
  rows()[0]?.click();
  // The card would lie over it.
  expect(card()).toBeNull();
  const row = () => session.place?.filterDraft?.tree?.nodes[0];
  await until(() => row() !== undefined, 'the row');
  expect(row()).toMatchObject({ field: 'level', op: '==' });
  expect(document.querySelector('.filter-popup')?.contains(document.activeElement)).toBe(true);
  expect((document.activeElement as HTMLInputElement).value).toBe('');
});

it('a part of the fields is said', async () => {
  await withProfile({ ...profile([field('a')]), partly: true });
  await until(() => rows().length === 1, 'the fields');
  expect($('fields').lastElementChild?.textContent).toBe(sidebarTexts.partly);
  closePages();
  await withProfile(profile([field('a')]));
  await until(() => rows().length === 1, 'the fields');
  expect($('fields').textContent).not.toContain(sidebarTexts.partly);
  closePages();
  // Of an object every key is listed, also when a record in it was too large to be read whole.
  const members: Member[] = [{ key: 'orders', type: 'array', id: '0', children: null }];
  await withProfile({ ...profile([]), members, partly: true });
  await until(() => rows().length === 1, 'the keys');
  expect(texts()).toEqual([['orders', filters.typeArr, '']]);
  expect($('fields').textContent).not.toContain(sidebarTexts.partly);
});

it('an estimated median has the sign', async () => {
  const numbers = { min: '1', median: '2000', p95: '3000', max: '4000', estimated: true };
  await withProfile(profile([field('n', { types: [{ type: 'integer', share: 1 }], numbers })], true));
  await until(() => rows().length === 1, 'the fields');
  await rest(rows()[0]);
  const facts = [...(card()?.querySelectorAll('.fact') ?? [])].map((f) => f.textContent);
  expect(facts).toEqual(
    expect.arrayContaining([
      `${filters.minimum}1`,
      `${filters.median}≈2,000`,
      `${filters.p95}≈3,000`,
      `${filters.maximum}4,000`,
    ]),
  );
});

it('using a condition of the card gives the focus to the records', async () => {
  const { session } = await withProfile(profile([field('a')]));
  await until(() => rows().length === 1, 'the fields');
  vi.spyOn(session, 'useCondition').mockResolvedValue(true);
  const [row] = rows() as [HTMLButtonElement];
  vi.useFakeTimers();
  row.focus();
  vi.advanceTimersByTime(350);
  press('ArrowRight', row);
  press('ArrowDown');
  const chosen = document.activeElement as HTMLButtonElement;
  expect(chosen.textContent).toContain('exists(a)');
  chosen.click(); // Enter on a button
  expect(card()).toBeNull();
  expect(document.activeElement).toBe($('viewport'));
  vi.advanceTimersByTime(1_000);
  expect(card()).toBeNull();
});

describe('the files in view', () => {
  const three = (): SampleFile[] =>
    ['a', 'b', 'c'].map((name, at) => ({
      ...fileOf(Array.from({ length: 10 * (at + 1) }, (_, n) => JSON.stringify({ n }))),
      name: `${name}.jsonl`,
    }));
  /** What the rows say, `All files` first. */
  const says = () =>
    [...$('files').querySelectorAll<HTMLElement>('.pick')].map((one) =>
      [...one.querySelectorAll('small')].map(({ textContent }) => textContent),
    );
  const matches = () => says().map((lines) => (lines.length > 1 ? lines[0] : null));
  const boxes = () => [...$('files').querySelectorAll<HTMLElement>('.tickbox')];
  const name = (at: number) => $('files').querySelectorAll<HTMLElement>('.pick')[at];
  const title = () => [$('file-name').textContent, $('file-name').parentElement?.title];

  it('the fields are those of all files in view', async () => {
    const samples = ['a', 'b'].map((name, at) => ({
      ...fileOf(Array.from({ length: 30 - 20 * at }, () => JSON.stringify({ both: 1, [name]: 'x' }))),
      name: `${name}.jsonl`,
    }));
    const { session } = await openPage({ samples });
    const heading = () => document.querySelector('.fields-head h2')?.textContent;
    const listed = () => rows().map((row) => [...row.children].map(({ textContent }) => textContent));
    await until(() => rows().length === 2, 'the fields of one file');
    expect(heading()).toBe('Fields');

    name(0)?.click();
    // Until they are known, nothing is said of them.
    expect([heading(), rows().length]).toEqual(['Fields of 2 files', 0]);
    expect($('fields').textContent).toBe('Reading a sample…');
    await until(() => rows().length === 3, 'the fields of both files');
    expect(listed()).toEqual([
      ['both', 'int', ''],
      ['a', 'str', '75%'],
      ['b', 'str', '25%'],
    ]);
    expect($('field-count').textContent).toBe('3');

    // Another one of them on the screen changes nothing, and the card stays.
    const before = rows();
    vi.useFakeTimers();
    rows()[2]?.focus();
    vi.advanceTimersByTime(1_000);
    expect(card()?.textContent).toContain('b == "x"');
    expect(card()?.textContent).toContain('25%');
    session.choose({ ...session.chosen, last: 2 });
    expect(session.active?.info.id).toBe(2);
    expect(card()).not.toBeNull();
    vi.useRealTimers();
    // Nor is a row made anew, also not when the program has told of the file once more: while one
    // scrolls through many files this comes with each of them.
    await settle();
    expect(rows().map((row) => before.indexOf(row))).toEqual([0, 1, 2]);

    // The filter that a click begins is one of all files.
    rows()[2]?.click();
    const row = () => session.place?.filterDraft?.tree?.nodes[0];
    await until(() => row() !== undefined, 'the row');
    expect(row()).toMatchObject({ field: 'b' });

    name(1)?.click();
    await until(() => heading() === 'Fields' && rows().length === 2, 'the fields of one file again');
  });

  it('when the fields of several files are refused, the list says why', async () => {
    const { backend, session } = await openPage({ samples: three().slice(0, 2) });
    const why = 'The file changed since it was opened';
    backend.reply = (message) =>
      message.op === 'profile.get' && message.more ? failure('changed', why) : undefined;
    name(0)?.click();
    expect($('fields').textContent).toBe('Reading a sample…');
    await until(() => session.fields.refused !== null, 'the refusal');
    expect($('fields').textContent).toBe(why);
    backend.reply = () => undefined;
    backend.push({ ev: 'profile.ready', file: 2, container: [] });
    await until(() => rows().length === 1, 'the fields');
    expect(session.fields.refused).toBeNull();
  });

  it('an index is of one file, so the card of several says nothing of it', async () => {
    const saved = [{ name: 'work', files: ['/a.jsonl', '/b.jsonl'], state: 'open' as const }];
    const { backend, session } = await openPage({ samples: three().slice(0, 2), sessions: saved });
    await until(() => session.indexes !== null && rows().length === 1, 'the fields and the indexes');
    // As of files that are large enough for one.
    const records = { state: 'ready', bytes: 1, share: 1 };
    for (const file of [1, 2])
      backend.push({ ev: 'index.updated', file, container: [], records, fields: [] });
    const entry = async () => {
      vi.useFakeTimers();
      rows()[0]?.focus();
      vi.advanceTimersByTime(1_000);
      vi.useRealTimers();
      expect(card()).not.toBeNull();
      return card()?.querySelector('.card-index') !== null;
    };
    expect(await entry()).toBe(true);
    name(0)?.click();
    await until(() => session.fields.files === 2 && rows().length === 1, 'the fields of both');
    expect(await entry()).toBe(false);
  });

  it('every row says its matches, also of files that are not in view', async () => {
    const { session } = await openPage({ samples: three() });
    expect(matches()).toEqual([null, null, null, null]);
    await session.setFilter('n >= 10');
    await until(() => matches()[0] !== '…', 'the counts');
    expect(matches().map((line) => line?.split(' · ')[0])).toEqual([
      '30 match',
      '0 match',
      '10 match',
      '20 match',
    ]);
    expect($('files').querySelectorAll('.nil')).toHaveLength(1);
    await session.setFilter('');
    expect(matches()).toEqual([null, null, null, null]);
  });

  it('counts are kept: a filter, another one, the first again', async () => {
    const { session, backend } = await openPage({ samples: three() });
    const counted = () => until(() => matches()[0] !== '…', 'the counts');
    await session.setFilter('n >= 10');
    await counted();
    expect(backend.requests('tally.open')).toMatchObject([
      { files: [{ file: 1 }, { file: 2 }, { file: 3 }], spec: { mode: 'filter', text: 'n >= 10' } },
    ]);
    await session.setFilter('n >= 20');
    await counted();
    await session.setFilter('n >= 10');
    expect(matches()[0]).toContain('30 match');
    // Another choice asks for nothing, nor does a new order of the files in view.
    boxes()[3]?.click();
    expect(backend.count('tally.open')).toBe(2);
    expect(matches()[0]).toContain('30 match');
  });

  it('the files in view are counted first', async () => {
    const { session, backend } = await openPage({ samples: three() });
    session.choose({ files: [2, 3], before: null, last: 3 });
    await session.setFilter('n >= 10');
    expect(backend.requests('tally.open')[0]?.files.map(({ file }) => file)).toEqual([3, 2, 1]);
  });

  it('a file that is changed is counted again', async () => {
    const { session } = await openPage({ samples: three() });
    await session.setFilter('n >= 10');
    await until(() => matches()[0] !== '…', 'the counts');
    session.activate(session.files[2] as FileTab);
    await until(() => Boolean(session.place?.windows), 'the view');
    const change = { kind: 'insert', container: [], after: null, text: '{"n": 11}' };
    await session.client.request('change.add', { file: 3, change } as never);
    await until(() => matches()[3]?.startsWith('21 match') === true, 'the new count');
    expect(
      matches()
        .slice(0, 3)
        .map((line) => line?.split(' · ')[0]),
    ).toEqual(['31 match', '0 match', '10 match']);
  });

  it('are counted anew after a lost connection', async () => {
    const { session, backend, view } = await openPage({ samples: three() });
    expect(view).toBeDefined();
    backend.reply = ({ op }) => (op === 'tally.open' ? 'hold' : undefined);
    await session.setFilter('n >= 10');
    expect(matches()[0]).toBe('…');
    backend.lose();
    backend.reply = () => undefined;
    await until(() => session.client.state === 'open', 'the connection');
    await until(() => matches()[0]?.startsWith('30 match') === true, 'the counts');
  });

  it('the title: one, two and all', async () => {
    const { session } = await openPage({ samples: three() });
    expect(title()).toEqual(['a.jsonl', '/a.jsonl']);
    boxes()[2]?.click();
    expect(title()).toEqual([filesInView.filesTitle(2), 'a.jsonl\nb.jsonl']);
    expect([$('file-dir').textContent, $('file-format').hidden]).toEqual(['', true]);
    expect(document.title).toContain(filesInView.filesTitle(2));
    name(0)?.click();
    expect(title()).toEqual([filesInView.allTitle(3), 'a.jsonl\nb.jsonl\nc.jsonl']);
    name(3)?.click();
    expect(title()).toEqual(['c.jsonl', '/c.jsonl']);
    expect($('file-format').hidden).toBe(false);
    expect(session.chosen.before).toEqual([1, 2, 3]);
  });

  it('the news of the counts come with the others: the empty screen is there first', async () => {
    const { session } = await openPage({ samples: [events] });
    await session.setFilter('level == "error"');
    const wasEmpty: boolean[] = [];
    session.on('counts', () => {
      if (session.files.length === 0) wasEmpty.push(!$('empty').hidden);
    });
    button(sidebarTexts.closeNamed(events.name), $('files')).focus();
    await session.closeAll(session.files);
    expect(wasEmpty).toEqual([true]);
    expect(document.activeElement).toBe($('empty-open'));
  });

  it('`Indexes…` of a file in which a list is on the screen has that file alone in view', async () => {
    const { session } = await openPage({ samples: three() });
    session.choose({ files: [1, 2], before: null, last: 1 });
    session.zoomTo(['0', 'n']);
    button(common.more, $('files').querySelectorAll('li.file')[0] as HTMLElement).click();
    inMenu(sidebarTexts.indexes)?.click();
    expect([session.chosen.files, session.place?.path, session.active?.info.id]).toEqual([[1], [], 1]);
  });

  it('`Indexes…` of another file leaves the list that it has shown', async () => {
    const { session } = await openPage({ samples: three() });
    session.activate(session.files[1] as FileTab);
    session.zoomTo(['0', 'n']);
    session.activate(session.files[0] as FileTab);
    expect(session.files[1]?.place.path).toEqual(['0', 'n']);
    button(common.more, $('files').querySelectorAll('li.file')[1] as HTMLElement).click();
    inMenu(sidebarTexts.indexes)?.click();
    expect([session.chosen.files, session.place?.path]).toEqual([[2], []]);
  });

  it('one file always stays: it is said', async () => {
    const { session } = await openPage({ samples: three() });
    boxes()[1]?.click();
    expect(session.notice).toBe(filesInView.oneStays);
    expect(session.chosen.files).toEqual([1]);
  });

  it('a file that could not be closed brings the choice back', async () => {
    const { session, backend } = await openPage({ samples: three() });
    session.choose({ files: [1, 3], before: null, last: 1 });
    backend.reply = ({ op }) =>
      op === 'file.close' ? { ev: 'error', code: 'busy', message: 'It has changes.' } : undefined;
    button(common.more, $('files').querySelectorAll('li.file')[1] as HTMLElement).click();
    expect(inMenu(sidebarTexts.closeOthers)).toBeDefined();
    inMenu(sidebarTexts.closeOthers)?.click();
    expect(session.active).toBe(session.files[1]);
    await until(() => session.notice === 'It has changes.', 'the refusal');
    await until(() => session.active === session.files[0], 'the file of before');
    expect(session.chosen.files).toEqual([1, 3]);
  });

  it('a file that is taken out of view while another one closes stays out', async () => {
    const { session, backend } = await openPage({ samples: three() });
    session.choose({ files: [1, 2], before: null, last: 1 });
    backend.reply = ({ op }) => (op === 'file.close' ? 'hold' : undefined);
    $('files').querySelectorAll<HTMLElement>('li.file .close')[2]?.click();
    boxes()[2]?.click();
    expect(session.chosen.files).toEqual([1]);
    backend.release();
    await until(() => session.files.length === 2, 'the closed file');
    await settle();
    expect(session.chosen.files).toEqual([1]);
  });
});
