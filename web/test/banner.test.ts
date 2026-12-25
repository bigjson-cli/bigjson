// @vitest-environment happy-dom
// The banners, and the message where there are no records.
import { afterEach, expect, it, vi } from 'vitest';
import { quoted, START_COMMAND } from '../src/banner.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import type { DemoSession } from '../src/demo/sessions.ts';
import { $ } from '../src/dom.ts';
import type { FileTab } from '../src/files.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { button, closePages, openPage } from './panels-page.ts';

const [events] = SAMPLE_FILES as [SampleFile];

afterEach(closePages);

const banner = (of: 'disk' | 'connection' | 'since') =>
  document.querySelector(`.banner.${of}:not([hidden])`) as HTMLElement | null;

it('the banner of a changed file', async () => {
  const { backend, session } = await openPage({ samples: [events] });
  const reload = vi.spyOn(session, 'reload').mockResolvedValue();
  const changed = (what: string, more: object = {}) =>
    backend.push({ ev: 'file.changed', file: 1, what, canSaveAs: true, ...more });
  expect(banner('disk')).toBeNull();
  changed('changed');
  expect(banner('disk')?.textContent).toBe('This file changed on disk.Reload');
  button('Reload', banner('disk') as HTMLElement).click();
  expect(reload).toHaveBeenCalledExactlyOnceWith(session.files[0]);
  changed('gone');
  expect(banner('disk')?.textContent).toBe('This file was deleted. bigjson still shows what it had open.');
  changed('grown', { added: 5 });
  expect(banner('disk')).toBeNull();
  expect(session.notice).toBe('5 records were added.');
  expect(document.querySelector('.toast')?.textContent).toBe('5 records were added.');
});

// UI reference 15, "Restoring". What the server says of it is in `saved.changed`.
const [, , users] = SAMPLE_FILES as [SampleFile, SampleFile, SampleFile];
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
  expect(tell).toHaveBeenCalledExactlyOnceWith('5 records were added.');
});

/** The server tells of a file that grows all the time up to five times a second. */
it('a file that goes on growing is told in sums', async () => {
  const [, , users] = SAMPLE_FILES as [SampleFile, SampleFile, SampleFile];
  const { backend, session } = await openPage({ samples: [events, users] });
  const told: string[] = [];
  session.on('notice', () => told.push(session.notice ?? ''));
  const grown = (file: number, more: object) =>
    backend.push({ ev: 'file.changed', file, what: 'grown', canSaveAs: true, ...more });
  vi.useFakeTimers();
  try {
    for (let time = 0; time < 100; time++) grown(1, { added: 20 });
    grown(2, { added: 1 });
    expect(told).toEqual(['20 records were added.', 'users.jsonl: 1 record was added.']);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(told.slice(2)).toEqual(['1,980 records were added.']);
    // The number is not always known.
    grown(1, {});
    grown(1, { added: 5 });
    await vi.advanceTimersByTimeAsync(10_000);
    expect(told.slice(3)).toEqual(['Records were added.']);
    // After a pause in which nothing came, the next one is told at once.
    await vi.advanceTimersByTimeAsync(10_000);
    grown(1, { added: 1 });
    expect(told.slice(4)).toEqual(['1 record was added.']);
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
  expect(text).toBe(`bigjson stopped.Start it again: ${START_COMMAND} ${events.dir}${events.name}`);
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
  const message = () => document.querySelector('.nothing:not([hidden])')?.textContent ?? null;
  nothing = 'empty';
  session.emit('frame');
  expect(message()).toBe('This file has no records.');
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

// Spec, section 6: a notice says how many records were added, whichever tab or
// file is on screen.
it('a file that is not on screen grew', async () => {
  const [, , users] = SAMPLE_FILES as [SampleFile, SampleFile, SampleFile];
  const { backend, session } = await openPage({ samples: [events, users] });
  backend.push({ ev: 'file.changed', file: 2, what: 'grown', added: 5, canSaveAs: true });
  expect(session.notice).toBe('users.jsonl: 5 records were added.');
  expect(banner('disk')).toBeNull();
  backend.push({ ev: 'file.changed', file: 9, what: 'grown', added: 1, canSaveAs: true });
  expect(session.notice).toBe('users.jsonl: 5 records were added.');
});
