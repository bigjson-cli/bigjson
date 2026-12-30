// @vitest-environment happy-dom
// The banners, and the message where there are no records.
import { afterEach, expect, it, vi } from 'vitest';
import { quoted, START_COMMAND } from '../src/banner.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import type { DemoSession } from '../src/demo/sessions.ts';
import { $ } from '../src/dom.ts';
import type { Editing } from '../src/editing.ts';
import type { FileTab } from '../src/files.ts';
import type { View } from '../src/protocol/index.ts';
import * as banners from '../src/texts/banners.ts';
import * as pending from '../src/texts/pending.ts';
import type { Windows } from '../src/windows.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { button, closePages, openPage } from './panels-page.ts';

const [events, , users] = SAMPLE_FILES as [SampleFile, SampleFile, SampleFile];

afterEach(closePages);

/** The name of the file, which cannot turn the direction of the sentence. */
const NAME = '\u2068events-2026-12.jsonl\u2069';

const banner = (of: 'disk' | 'connection' | 'since') =>
  document.querySelector(`.banner.${of}:not([hidden])`) as HTMLElement | null;

it('the banner of a changed file', async () => {
  const { backend, session } = await openPage({ samples: [events] });
  const changed = (what: string, more: object = {}) =>
    backend.push({ ev: 'file.changed', file: 1, what, canSaveAs: true, ...more });
  expect(banner('disk')).toBeNull();
  changed('changed');
  expect(banner('disk')?.textContent).toBe(
    `${NAME} changed on the disk. Reload it to see the new content.Reload`,
  );
  button('Reload', banner('disk') as HTMLElement).click();
  // Without changes nobody is asked.
  await until(() => banner('disk') === null, 'the end of the reload');
  const [sent, ...others] = backend.requests('file.reload');
  expect([others.length, sent?.file, sent && 'drop' in sent]).toEqual([0, 1, false]);
  changed('gone');
  expect(banner('disk')?.textContent).toBe(
    `${NAME} was deleted. bigjson still shows what it had open.Save as…`,
  );
  changed('grown', { added: 5 });
  expect(banner('disk')).toBeNull();
  expect(session.notice).toBe('5 records were added');
  expect(document.querySelector('.toast')?.textContent).toBe('5 records were added');
});

/** So many changes are pending, as an event says it. */
const pushed = (backend: TestBackend, count: number, rev = 5) =>
  backend.push({
    ...{ ev: 'changes.updated', file: 1, count, rev, undoable: true, redoable: false, touched: [] },
  });
const dialog = () => [...document.querySelectorAll('dialog')].at(-1) as HTMLDialogElement;
const title = () => dialog()?.querySelector('h2')?.textContent;

it('a changed file with changes', async () => {
  const { backend, session } = await openPage({ samples: [events] });
  pushed(backend, 2);
  backend.push({ ev: 'file.changed', file: 1, what: 'changed', canSaveAs: false });
  const shown = banner('disk') as HTMLElement;
  expect(shown.textContent).toBe(`${pending.cannotBeApplied}Export pending changesReload`);
  const exported = vi.spyOn(session.changes, 'exportChanges').mockResolvedValue();
  button('Export pending changes', shown).click();
  expect(exported).toHaveBeenCalledExactlyOnceWith(session.active);
  // Another change does not take the focus away.
  const reload = button('Reload', shown);
  reload.focus();
  pushed(backend, 3, 6);
  expect(document.activeElement).toBe(reload);
  reload.click();
  expect(title()).toBe(pending.readAgain('events-2026-12.jsonl'));
  expect(dialog().querySelector('.dialog-body')?.textContent).toBe(
    'It has 3 pending changes. They will be lost.',
  );
  expect(backend.count('file.reload')).toBe(0);
  button(pending.discardAndReload, dialog()).click();
  await until(() => banner('disk') === null, 'the end of the reload');
  expect(backend.requests('file.reload')).toMatchObject([{ file: 1, drop: 6 }]);
  // Without them it is the banner of before.
  backend.push({ ev: 'file.changed', file: 1, what: 'changed', canSaveAs: false });
  expect(banner('disk')?.textContent).toBe(
    `${NAME} changed on the disk. Reload it to see the new content.Reload`,
  );
});

it('the banner of a changed file follows its changes', async () => {
  const { backend } = await openPage({ samples: [events] });
  backend.push({ ev: 'file.changed', file: 1, what: 'changed', canSaveAs: false });
  const said = () => banner('disk')?.querySelector('span')?.textContent;
  expect(said()).toBe(`${NAME} changed on the disk. Reload it to see the new content.`);
  pushed(backend, 1);
  expect(said()).toBe(pending.cannotBeApplied);
  pushed(backend, 0, 6);
  expect(said()).toBe(`${NAME} changed on the disk. Reload it to see the new content.`);
});

it('the banner names the file on the screen', async () => {
  const { backend, session } = await openPage({ samples: [events, users] });
  for (const file of [1, 2]) backend.push({ ev: 'file.changed', file, what: 'gone', canSaveAs: false });
  const said = () => banner('disk')?.textContent;
  expect(said()).toBe(banners.deleted(events.name));
  session.activate(session.files[1] as FileTab);
  await until(() => said() === banners.deleted(users.name), 'the other name');
  // A file can get another name.
  const files = session.files.map(({ info }, at) => (at === 1 ? { ...info, name: 'new.jsonl' } : info));
  backend.push({ ev: 'files.updated', files });
  await until(() => said() === banners.deleted('new.jsonl'), 'the new name');
});

it('the focus goes to the records when the banner goes', async () => {
  const { backend, session } = await openPage({ samples: [events] });
  const changed = () => backend.push({ ev: 'file.changed', file: 1, what: 'changed', canSaveAs: false });
  changed();
  button('Reload', banner('disk') as HTMLElement).focus();
  // Its buttons are others now: the focus stays in it.
  pushed(backend, 1);
  expect(document.activeElement).toBe(button('Export pending changes', banner('disk') as HTMLElement));
  pushed(backend, 0, 6);
  expect(document.activeElement).toBe(button('Reload', banner('disk') as HTMLElement));
  button('Reload', banner('disk') as HTMLElement).click();
  await until(() => banner('disk') === null, 'the end of the reload');
  expect(document.activeElement).toBe($('viewport'));
  // Who is elsewhere stays there.
  changed();
  $('search').focus();
  await session.reload(session.active as FileTab);
  expect([banner('disk'), document.activeElement]).toEqual([null, $('search')]);
});

it('a file that is gone', async () => {
  const { backend, session } = await openPage({ samples: [events, users] });
  const [first, second] = session.files as [FileTab, FileTab];
  const gone = (canSaveAs: boolean) => backend.push({ ev: 'file.changed', file: 1, what: 'gone', canSaveAs });
  gone(true);
  button('Save as…', banner('disk') as HTMLElement).click();
  expect(title()).toBe(pending.saveAsTitle);
  expect(dialog().querySelector('input')?.value).toBe(first.info.path);
  button('Cancel', dialog()).click();
  // It is that of the file on the screen.
  session.activate(second);
  expect(banner('disk')).toBeNull();
  session.activate(first);
  // What cannot be read any more cannot be saved.
  gone(false);
  expect(banner('disk')?.querySelector('button')).toBeNull();
});

it('another program still writes', async () => {
  const bad = '<img src=x>\u202e.jsonl';
  const { backend, session, view } = await openPage({
    samples: [
      { ...events, name: bad },
      { ...users, name: 'b.jsonl' },
    ],
  });
  const [first, second] = session.files as [FileTab, FileTab];
  const late = () => document.querySelector('.banner.late:not([hidden])') as HTMLElement | null;
  const said = () => late()?.querySelector('span')?.textContent;
  const tell = (file: number) => backend.push({ ev: 'save.late', file });
  expect(late()).toBeNull();
  tell(1);
  expect(said()).toBe(pending.lateChanges('<img src=x>\ufffd.jsonl'));
  expect(said()).toMatch(
    /^Another program still writes to the old .+\. What it writes is not in the saved file\.$/,
  );
  expect(late()?.querySelector('img')).toBeNull();
  // Each file has its own.
  session.activate(second);
  expect(late()).toBeNull();
  tell(2);
  expect(said()).toBe(pending.lateChanges('b.jsonl'));
  session.activate(first);
  expect(said()).toBe(pending.lateChanges('<img src=x>\ufffd.jsonl'));
  // Closed, it stays closed until the next save brings another one.
  const focus = vi.spyOn(view, 'focus');
  button('Close', late() as HTMLElement).click();
  expect([late(), focus.mock.calls.length]).toEqual([null, 1]);
  session.activate(second);
  session.activate(first);
  expect(late()).toBeNull();
  await session.reload(first);
  tell(1);
  expect(late()).not.toBeNull();
  // Neither a reload nor a save takes it away: only the user does.
  await session.reload(first);
  expect(late()).not.toBeNull();
  const save = { ev: 'save.progress', file: 1, written: 1, total: 1, done: true, anchors: [] };
  backend.push(save);
  expect(late()).not.toBeNull();
  button('Close', late() as HTMLElement).click();
  expect(late()).toBeNull();
  backend.push(save);
  expect(late()).toBeNull();
});

it('what is written too late is said of the old file, also when that is not open any more', async () => {
  const { backend, session, view } = await openPage({ samples: [events, { ...users, name: 'b.jsonl' }] });
  const [first, second] = session.files as [FileTab, FileTab];
  const late = () => document.querySelector('.banner.late:not([hidden])') as HTMLElement | null;
  const said = () => late()?.querySelector('span')?.textContent;
  // Save as of another tab: the new name comes after the end, and the late lines after that.
  const old = first.info.name;
  const step = { ev: 'save.progress', file: 1, written: 0, total: 1, done: false };
  backend.push(step);
  backend.push({ ...step, written: 1, done: true, anchors: [] });
  backend.push({
    ev: 'files.updated',
    files: [{ ...first.info, name: 'new.jsonl', path: '/new.jsonl' }, second.info],
  });
  expect(first.info.name).toBe('new.jsonl');
  backend.push({ ev: 'save.late', file: 1 });
  expect(said()).toBe(pending.lateChanges(old));
  // The next save is one of the new file, and what comes late then is about that.
  backend.push(step);
  backend.push({ ...step, written: 1, done: true, anchors: [] });
  expect(said()).toBe(pending.lateChanges(old));
  backend.push({ ev: 'save.late', file: 1 });
  expect(said()).toBe(pending.lateChanges('new.jsonl'));

  // The file goes right after it, here or in another tab: the user still has to hear of it.
  backend.push({ ev: 'files.updated', files: [second.info] });
  expect([session.active, said()]).toEqual([second, pending.lateChanges('new.jsonl')]);
  backend.push({ ev: 'files.updated', files: [] });
  expect(said()).toBe(pending.lateChanges('new.jsonl'));
  expect(late()?.closest('[hidden]')).toBeNull();
  const focus = vi.spyOn(view, 'focus');
  button('Close', late() as HTMLElement).click();
  expect([late(), focus.mock.calls.length]).toEqual([null, 1]);
});

// UI reference 15, "Restoring". What the server says of it is in `saved.changed`.
const pathOf = ({ dir, name }: SampleFile) => dir + name;
const SINCE = 'This file changed since the session was used. The place can differ.';
const used = (more: Partial<DemoSession> = {}): DemoSession => ({
  name: 'used',
  files: [pathOf(events), pathOf(users)],
  state: 'open',
  changed: [pathOf(events)],
  ...more,
});

it('a file that changed since the session was used', async () => {
  const { backend, session } = await openPage({ samples: [events, users], sessions: [used()] });
  const [first, second] = session.files as [FileTab, FileTab];
  expect(banner('since')?.querySelector('span')?.textContent).toBe(SINCE);
  // It is said, and does not interrupt.
  expect(banner('since')?.getAttribute('role')).toBe('status');
  session.activate(second);
  expect(banner('since')).toBeNull();
  session.activate(first);
  expect(banner('since')).not.toBeNull();
  // What is wrong now comes before what was then.
  backend.push({ ev: 'file.changed', file: first.info.id, what: 'changed', canSaveAs: true });
  expect(banner('disk')).not.toBeNull();
  expect(banner('since')).toBeNull();
});

it('the note about a changed file with several in view names the file', async () => {
  const names = ['a.jsonl', 'b.jsonl'];
  const samples = names.map((name) => ({ ...events, dir: '/', name }));
  const { session } = await openPage({
    samples,
    sessions: [used({ files: ['/a.jsonl', '/b.jsonl'], changed: ['/b.jsonl'] })],
  });
  const [first, other] = session.files as [FileTab, FileTab];
  const said = () => banner('since')?.querySelector('span')?.textContent;
  expect(banner('since')).toBeNull();
  session.choose({ files: [first.info.id, other.info.id], before: null, last: first.info.id });
  expect(said()).toBe(`b.jsonl · ${SINCE}`);
  session.standAt(other);
  expect(said()).toBe(`b.jsonl · ${SINCE}`);
  button('Close', banner('since') as HTMLElement).click();
  expect(banner('since')).toBeNull();
  session.standAt(first);
  expect(banner('since')).toBeNull();
});

it('the note about a changed file follows the first row, and is not said twice', async () => {
  const names = ['a.jsonl', 'b.jsonl'];
  const both = names.map((name) => `/${name}`);
  const { session } = await openPage({
    samples: names.map((name) => ({ ...events, dir: '/', name })),
    sessions: [used({ files: both, changed: both })],
  });
  const [first, other] = session.files as [FileTab, FileTab];
  session.choose({ files: [first.info.id, other.info.id], before: null, last: first.info.id });
  const text = banner('since')?.querySelector('span') as HTMLElement;
  expect(text.textContent).toBe(`a.jsonl · ${SINCE}`);
  const watcher = new MutationObserver(() => {});
  watcher.observe(text, { childList: true, characterData: true, subtree: true });
  session.emit('files');
  expect(watcher.takeRecords()).toEqual([]);
  session.standAt(other);
  expect(text.textContent).toBe(`b.jsonl · ${SINCE}`);
  expect(watcher.takeRecords()).not.toEqual([]);
  watcher.disconnect();
});

it('the note about a changed file goes', async () => {
  const both = [pathOf(events), pathOf(users)];
  const { backend, session } = await openPage({
    samples: [events, users],
    sessions: [used({ changed: both })],
  });
  const [first, second] = session.files as [FileTab, FileTab];
  button('Close', banner('since') as HTMLElement).click();
  expect(banner('since')).toBeNull();
  expect(document.activeElement).toBe($('viewport'));
  // The other file has its own.
  session.activate(second);
  expect(banner('since')).not.toBeNull();
  await session.reload(second);
  expect(banner('since')).toBeNull();
  // News about the same session do not bring it back.
  session.activate(first);
  backend.push({ ev: 'session.updated', session: { ...session.saved, name: 'other', changed: both } });
  await until(() => session.saved?.name === 'other', 'the news');
  expect(banner('since')).toBeNull();
  // Another session, or the same one opened again, tells it anew.
  backend.push({ ev: 'session.updated', session: null });
  await until(() => session.saved === null, 'the end of the session');
  backend.push({
    ev: 'session.updated',
    session: { id: 'used-1', name: 'used', view: { active: null, places: [] }, missing: [], changed: both },
  });
  await until(() => banner('since') !== null, 'the banner');
});

it('the note about a changed file goes when another tab reads the file again', async () => {
  for (const isTold of [true, false]) {
    const { backend, session } = await openPage({ samples: [events, users], sessions: [used()] });
    const id = session.files[0]?.info.id as number;
    expect(banner('since')).not.toBeNull();
    // It has changed once more, or the other tab reloads it all the same.
    if (isTold) backend.push({ ev: 'file.changed', file: id, what: 'changed', canSaveAs: true });
    const view = session.place?.windows?.view.id;
    const other = testClient(new TestBackend(backend.server));
    await until(() => other.state === 'open', 'the other tab');
    await other.request('file.reload', { file: id });
    await until(() => (session.place?.windows?.view.id ?? view) !== view, 'the new view');
    expect(banner('disk')).toBeNull();
    expect(banner('since')).toBeNull();
    other.close();
    closePages();
  }
});

// A half-written last line was completed: no record is new.
it('a file that grew by no record is not told', async () => {
  const { backend, session } = await openPage({ samples: [events] });
  const tell = vi.spyOn(session, 'tell');
  const grown = (added: number) =>
    backend.push({ ev: 'file.changed', file: 1, what: 'grown', added, canSaveAs: true });
  grown(0);
  expect(tell).not.toHaveBeenCalled();
  // And it starts no pause: what comes next is told at once.
  grown(5);
  expect(tell).toHaveBeenCalledExactlyOnceWith('5 records were added');
});

/** The server tells of a file that grows all the time up to five times a second. */
it('a file that goes on growing is told in sums', async () => {
  const { backend, session } = await openPage({ samples: [events, users] });
  const told: string[] = [];
  session.on('notice', () => told.push(session.notice ?? ''));
  const grown = (file: number, more: object) =>
    backend.push({ ev: 'file.changed', file, what: 'grown', canSaveAs: true, ...more });
  vi.useFakeTimers();
  try {
    for (let time = 0; time < 100; time++) grown(1, { added: 20 });
    grown(2, { added: 1 });
    expect(told).toEqual(['20 records were added', 'users.jsonl: 1 record was added']);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(told.slice(2)).toEqual(['1,980 records were added']);
    // The number is not always known.
    grown(1, {});
    grown(1, { added: 5 });
    await vi.advanceTimersByTimeAsync(10_000);
    expect(told.slice(3)).toEqual(['Records were added']);
    // After a pause in which nothing came, the next one is told at once.
    await vi.advanceTimersByTimeAsync(10_000);
    grown(1, { added: 1 });
    expect(told.slice(4)).toEqual(['1 record was added']);
    // A file that was closed meanwhile is not named any more.
    grown(1, { added: 7 });
    backend.push({ ev: 'files.updated', files: [] });
    await vi.advanceTimersByTimeAsync(20_000);
    expect(told).toHaveLength(5);
  } finally {
    vi.useRealTimers();
  }
});

it('the server stopped', async () => {
  const { backend, session } = await openPage({ samples: [events] });
  expect(banner('connection')).toBeNull();
  backend.reply = () => 'hold';
  backend.lose();
  expect(banner('connection')?.textContent).toBe('Connecting again…');
  session.client.close();
  const text = banner('connection')?.textContent;
  expect(text).toBe(`bigjson has stoppedStart it again: ${START_COMMAND} ${events.dir}${events.name}`);
});

it('the start command quotes what a shell would read', async () => {
  const spaced: SampleFile = { ...events, dir: '/data/', name: 'a $(x).jsonl' };
  const nasty: SampleFile = { ...events, dir: '/data/', name: "it's.jsonl" };
  const { session } = await openPage({ samples: [events, spaced, nasty] });
  session.activate(session.files[1] as never);
  session.client.close();
  expect(banner('connection')?.querySelector('code')?.textContent).toBe(
    `${START_COMMAND} '/data/a $(x).jsonl' ${events.dir}${events.name}`,
  );
});

it('the start command leaves out what was piped in', async () => {
  const { backend, session } = await openPage({
    samples: [events, { ...events, dir: '/data/', name: 'b.jsonl' }],
  });
  const files = session.files.map(({ info }, n) => (n === 0 ? { ...info, input: 'ended' } : info));
  backend.push({ ev: 'files.updated', files });
  session.client.close();
  expect(banner('connection')?.querySelector('code')?.textContent).toBe(`${START_COMMAND} /data/b.jsonl`);
});

// PowerShell reads these as quotes: U+2018 to U+201B as ', U+201C to U+201F as ".
const QUOTES = ['\u2018', '\u2019', '\u201a', '\u201b', '\u201c', '\u201d', '\u201e', '\u201f'];

it('a POSIX path that no shell can take out of its quotes is left out', () => {
  expect(quoted('/var/log/a-b_c.json')).toBe('/var/log/a-b_c.json');
  expect(quoted('/var/log/two words.json')).toBe("'/var/log/two words.json'");
  // Bare, a shell would drop the backslash and name another file.
  expect(quoted('/var/log/a\\b.json')).toBe("'/var/log/a\\b.json'");
  for (const quote of ["'", ...QUOTES]) expect(quoted(`/tmp/a${quote}; id; .json`)).toBeNull();
  for (const control of ['\n', '\r', '\t', '\u0007']) expect(quoted(`/tmp/a${control}b.json`)).toBeNull();
});

it('a Windows path goes between double quotes, or is left out', () => {
  expect(quoted('C:\\data\\a.json')).toBe('C:\\data\\a.json');
  expect(quoted('\\\\server\\share\\a.json')).toBe('\\\\server\\share\\a.json');
  expect(quoted('C:\\my data\\a.json')).toBe('"C:\\my data\\a.json"');
  expect(quoted("C:\\it's.json")).toBe('"C:\\it\'s.json"');
  for (const bad of ['$', '`', '%', '!', '"', ...QUOTES, '\n']) {
    expect(quoted(`C:\\d\\a${bad};calc;.json`)).toBeNull();
    expect(quoted(`\\\\server\\share\\a${bad}b.json`)).toBeNull();
  }
});

it('why there are no records', async () => {
  let nothing: 'empty' | 'failed' | null = null;
  const { session } = await openPage({ samples: [events] });
  Object.defineProperty(session.view, 'nothing', { get: () => nothing });
  const message = () => document.querySelector('.nothing:not([hidden]) span')?.textContent ?? null;
  nothing = 'empty';
  session.emit('frame');
  expect(message()).toBe('This file has no records');
  nothing = null;
  session.emit('frame');
  expect(message()).toBeNull();
  session.zoomTo(['nowhere'], 'x');
  await until(() => Boolean(session.place?.failed || session.place?.path.length === 0));
  nothing = 'failed';
  const place = session.place;
  if (place) place.failed = { code: 'read_failed', message: 'The file cannot be read.' } as never;
  session.emit('frame');
  expect(message()).toBe('The file cannot be read.');
  if (place) place.failed = { code: 'bad_request', message: 'A fault.' } as never;
  session.emit('frame');
  expect(message()).toBeNull();
  expect($('viewport').textContent).not.toContain('A fault.');
});

it('an empty list offers a first record', async () => {
  const { session } = await openPage({ samples: [events] });
  let nothing: 'empty' | 'failed' | null = 'empty';
  Object.defineProperty(session.view, 'nothing', { get: () => nothing });
  const insert = vi.spyOn(session.editors?.editing as Editing, 'insertAbove').mockImplementation(() => {});
  const button = () =>
    document.querySelector<HTMLButtonElement>('.nothing:not([hidden]) button:not([hidden])');
  session.emit('frame');
  expect(button()?.textContent).toBe('Insert record');
  button()?.click();
  expect(insert).toHaveBeenCalledExactlyOnceWith(null);
  // Not where the reason is another one, and not in an object.
  const { place } = session;
  if (place) place.failed = { code: 'read_failed', message: 'The file cannot be read.' } as never;
  nothing = 'failed';
  session.emit('frame');
  expect(button()).toBeNull();
  nothing = 'empty';
  const kind = vi.spyOn(place?.windows as Windows, 'view', 'get');
  kind.mockReturnValue({ ...(place?.windows?.view as View), kind: 'object' });
  session.emit('frame');
  expect(button()).toBeNull();
  kind.mockRestore();
  session.emit('frame');
  expect(button()).not.toBeNull();
});

// Spec, section 6: a notice says how many records were added, whichever tab or
// file is on screen.
it('a file that is not on screen grew', async () => {
  const { backend, session } = await openPage({ samples: [events, users] });
  backend.push({ ev: 'file.changed', file: 2, what: 'grown', added: 5, canSaveAs: true });
  expect(session.notice).toBe('users.jsonl: 5 records were added');
  expect(banner('disk')).toBeNull();
  backend.push({ ev: 'file.changed', file: 9, what: 'grown', added: 1, canSaveAs: true });
  expect(session.notice).toBe('users.jsonl: 5 records were added');
});
