// @vitest-environment happy-dom
// The fields of several files in view: the session, `Suggested` and the offers of `analyze`, on
// the demo server.
import { afterEach, beforeEach, expect, it } from 'vitest';
import { toggle, viewAll, viewOnly } from '../src/chosen.ts';
import { CHOICE_REST } from '../src/commonfields.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { filterLists } from '../src/filterlists.ts';
import type { FileId } from '../src/protocol/index.ts';
import type { Session } from '../src/session.ts';
import * as suggestions from '../src/texts/suggestions.ts';
import { failure, until } from './backend.ts';
import { settle } from './connect.ts';
import { fileOf, giveSizes, type Shown, showView } from './view.ts';

const shownViews: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of shownViews.splice(0)) client.close();
  document.body.replaceChildren();
});

const lines = (name: string, count: number, make: (n: number) => object): SampleFile => ({
  ...fileOf(Array.from({ length: count }, (_, n) => JSON.stringify(make(n)))),
  name,
});
const SAMPLES = [
  lines('a.jsonl', 30, (n) => ({ level: n % 3 ? 'info' : 'error' })),
  lines('b.jsonl', 10, (n) => ({ color: n % 2 ? 'red' : 'blue', list: [{ inner: 1 }] })),
  lines('c.jsonl', 5, () => ({ size: 1 })),
];

async function show(files = 2) {
  const shown = await showView({ samples: SAMPLES.slice(0, files) }, {});
  shownViews.push(shown);
  await settle();
  await until(() => Boolean(shown.session.fields.profile), 'the profile of one file');
  return shown;
}
const pathsOf = ({ fields: { profile } }: Session) => profile?.fields.map(({ path }) => path) ?? null;
/** Puts all files in view, and waits for their fields. */
async function all(session: Session): Promise<void> {
  session.choose(viewAll(session.chosen, session.listed));
  expect(session.fields).toMatchObject({ profile: null, files: 2, total: 40 });
  await until(() => session.fields.profile !== null, 'the fields of both files');
}

it('the fields are those of all files in view', async () => {
  const { session, backend } = await show();
  expect([session.fields.files, session.fields.total, pathsOf(session)]).toEqual([1, 30, ['level']]);
  await all(session);
  expect(backend.requests('profile.get').at(-1)).toMatchObject({ file: 1, container: [], more: [2] });
  const shares = session.fields.profile?.fields.map(({ path, presence }) => [path, presence]);
  expect(shares).toContainEqual(['level', 0.75]);
  expect(shares).toContainEqual(['color', 0.25]);
  // One file again.
  session.activate(session.files[1] as (typeof session.files)[number]);
  await until(() => pathsOf(session)?.[0] === 'color', 'the profile of the second file');
  expect([session.fields.files, pathsOf(session)]).toEqual([1, ['color', 'list', 'list[].inner']]);
});

it('a list inside of a file has its own fields', async () => {
  const { session } = await show();
  await all(session);
  session.choose(viewOnly(session.chosen, 2 as FileId));
  await settle();
  session.zoomTo(['0', 'list']);
  await until(() => pathsOf(session)?.[0] === 'inner', 'the fields of the list');
  expect(session.fields.files).toBe(1);
});

it('the offers are those of all files, from whichever is on the screen', async () => {
  const { session, backend } = await show();
  await all(session);
  // The one that was clicked last is on the screen.
  session.choose({ ...session.chosen, last: 2 as FileId });
  expect(session.active?.info.id).toBe(2);
  for (const [text, label] of [
    ['lev', 'level'],
    ['col', 'color'],
  ] as const) {
    const answer = await session.complete(text, text.length);
    expect(answer?.completions[0]?.label).toBe(label);
  }
  expect(backend.requests('analyze').at(-1)).toMatchObject({ file: 1, container: [], more: [2] });
  // Nothing new was asked for: the same files are in view.
  expect(backend.requests('profile.get').filter(({ more }) => more)).toHaveLength(1);
});

it('the suggested filters are for all in view', async () => {
  const { session } = await show();
  const draft = { state: { is: 'empty' }, tree: null, add: async () => {}, replace: async () => {} };
  const { host } = filterLists({ session, draft } as unknown as Parameters<typeof filterLists>[0]);
  document.body.append(host);
  host.querySelector<HTMLButtonElement>('[role="tab"]')?.click();
  const offered = () => [...host.querySelectorAll('.list code')].map(({ textContent }) => textContent);
  expect(offered()).toContain('level == "error"');
  expect(offered()).not.toContain('color == "red"');
  await all(session);
  expect(offered()).toEqual(expect.arrayContaining(['level == "error"', 'color == "red"', 'missing(level)']));
  const share = [...host.querySelectorAll('button.use')].find((use) =>
    use.textContent?.startsWith('missing(level)'),
  );
  expect(share?.querySelector('span')?.textContent).toBe('25%');
  // Only an object offers a way into its members, and several files are lists.
  expect(session.fields.profile?.members).toBeUndefined();
  expect(host.textContent).not.toContain(suggestions.zoomIn);
});

it('a tiny share is a number of the records of all files', async () => {
  const shown = await show();
  const { session, backend } = shown;
  const offered = [{ group: 'values', text: 'rare == 1', share: 0.0005, field: 'rare' }];
  backend.reply = (message) =>
    message.op === 'profile.get' && message.more
      ? { fields: [], suggestions: offered, sampled: 40, whole: false }
      : undefined;
  await all(session);
  // As many as a large file has.
  for (const [file, records] of [
    [1, 30_000],
    [2, 10_000],
  ]) {
    backend.push({ ev: 'index.progress', file, container: [], bytes: 1, records, done: true, size: 1 });
  }
  const draft = { state: { is: 'empty' }, tree: null, add: async () => {}, replace: async () => {} };
  const { host } = filterLists({ session, draft } as unknown as Parameters<typeof filterLists>[0]);
  host.querySelector<HTMLButtonElement>('[role="tab"]')?.click();
  expect(session.fields.total).toBe(40_000);
  expect(host.querySelector('button.use span')?.textContent).toBe('≈20');
});

it('until the fields of a new choice are there, those before stand under their own number', async () => {
  const shown = await show(3);
  const { session, backend } = shown;
  session.choose(viewAll(session.chosen, session.listed));
  await until(() => session.fields.profile !== null, 'the fields of all three');
  backend.reply = (message) => (message.op === 'profile.get' && message.more ? 'hold' : undefined);
  const next = toggle(session.chosen, 3 as FileId, session.listed);
  session.choose(next as NonNullable<typeof next>);
  expect(session.inView).toHaveLength(2);
  expect(session.fields).toMatchObject({ files: 3, total: 45 });
  backend.release();
  await until(() => session.fields.files === 2, 'the fields of the two');
  expect(session.fields.total).toBe(40);
});

const common = ({ backend }: Shown) => backend.requests('profile.get').filter(({ more }) => more).length;

it('a file that this tab has read again brings new fields', async () => {
  const shown = await show();
  const { session } = shown;
  await all(session);
  expect(common(shown)).toBe(1);
  // The program tells this tab nothing: it has asked for the profile of the file itself.
  shown.backend.keepsBack = (message) => 'ev' in message && message.ev === 'profile.ready';
  await session.reload(session.files[0] as (typeof session.files)[number]);
  await until(() => common(shown) === 2, 'the fields after the reload');
  // Also of one that is in view and not on the screen.
  await session.reload(session.files[1] as (typeof session.files)[number]);
  await until(() => common(shown) === 3, 'the fields after the other reload');
});

it('open suggested filters say why there are none when the refusal comes', async () => {
  const { session, backend } = await show();
  const draft = { state: { is: 'empty' }, tree: null, add: async () => {}, replace: async () => {} };
  const { host } = filterLists({ session, draft } as unknown as Parameters<typeof filterLists>[0]);
  document.body.append(host);
  host.querySelector<HTMLButtonElement>('[role="tab"]')?.click();
  const said = () => host.querySelector('.list')?.textContent;
  backend.reply = (message) => (message.op === 'profile.get' && message.more ? 'hold' : undefined);
  session.choose(viewAll(session.chosen, session.listed));
  expect(said()).toBe(suggestions.readingSample);
  await until(() => common({ backend } as Shown) === 1, 'the request');
  backend.push({ ...failure('changed'), re: backend.requests('profile.get').at(-1)?.id });
  await until(() => session.fields.refused !== null, 'the refusal');
  expect(said()).toBe('The server says changed.');
});

it('a file that can be read again brings the fields that were refused', async () => {
  const shown = await show();
  const { session, backend } = shown;
  const isCommon = (message: { op: string; more?: unknown }) =>
    message.op === 'profile.get' && Boolean(message.more);
  backend.reply = (message) => (isCommon(message) ? failure('changed') : undefined);
  session.choose(viewAll(session.chosen, session.listed));
  await until(() => common(shown) === 1, 'the request');
  await settle();
  const why = 'The server says changed.';
  expect(session.fields).toMatchObject({ profile: null, refused: why, files: 2 });
  const draft = { state: { is: 'empty' }, tree: null, add: async () => {}, replace: async () => {} };
  const { host } = filterLists({ session, draft } as unknown as Parameters<typeof filterLists>[0]);
  host.querySelector<HTMLButtonElement>('[role="tab"]')?.click();
  expect(host.querySelector('.empty-note')?.textContent).toBe(why);
  backend.reply = () => undefined;
  // Another tab has read it again, and only the answer about the file itself tells this one.
  session.choose({ ...session.chosen, last: 2 as FileId });
  await until(() => session.fields.profile !== null, 'the fields of both files');
  expect(pathsOf(session)).toEqual(expect.arrayContaining(['level', 'color']));
});

it('another profile of a file is news, also when only its answer tells', async () => {
  const shown = await show();
  const { session, backend } = shown;
  await all(session);
  const lookAt = async (last: number) => {
    session.choose({ ...session.chosen, last: last as FileId });
    await settle();
  };
  await lookAt(2);
  await lookAt(1);
  // The same profile again is none.
  await new Promise((resolve) => setTimeout(resolve, 2 * CHOICE_REST));
  expect(common(shown)).toBe(1);
  // Another tab has had it read again while this one asked.
  // Without the number of the request that it answers.
  const known = Object.entries(session.place?.profile ?? {}).filter(([name]) => name !== 're');
  const own = { ...Object.fromEntries(known), sampled: 29 };
  backend.reply = (message) =>
    message.op === 'profile.get' && message.file === 1 && !message.more ? own : undefined;
  await lookAt(2);
  await lookAt(1);
  await until(() => common(shown) === 2, 'the common fields');
  // After `profile.ready` one request is enough.
  const next = { ...own, sampled: 28 };
  backend.reply = (message) =>
    message.op === 'profile.get' && message.file === 1 && !message.more ? next : undefined;
  backend.push({ ev: 'profile.ready', file: 1, container: [] });
  await until(() => common(shown) === 3, 'the common fields after the news');
  await new Promise((resolve) => setTimeout(resolve, 3 * CHOICE_REST));
  expect(session.place?.profile?.sampled).toBe(28);
  expect(common(shown)).toBe(3);
});

it('says when there is nothing to suggest, for one file and for several', async () => {
  const empty = ['x.jsonl', 'y.jsonl'].map((name) => lines(name, 3, () => ({})));
  const shown = await showView({ samples: [...empty, ...SAMPLES] }, {});
  shownViews.push(shown);
  const { session } = shown;
  await until(() => session.fields.profile !== null, 'the profile of one file');
  expect(session.fields.profile?.suggestions).toEqual([]);
  const draft = { state: { is: 'empty' }, tree: null, add: async () => {}, replace: async () => {} };
  const { host } = filterLists({ session, draft } as unknown as Parameters<typeof filterLists>[0]);
  document.body.append(host);
  host.querySelector<HTMLButtonElement>('[role="tab"]')?.click();
  const said = () => host.querySelector('.list')?.textContent;
  expect(said()).toBe(suggestions.none);
  const both = session.listed.slice(0, 2);
  session.choose(viewAll(session.chosen, both));
  await until(() => session.fields.files === 2 && session.fields.profile !== null, 'the fields of both');
  expect(said()).toBe(suggestions.none);
  // Something to suggest takes its place.
  session.activate(session.files[2] as (typeof session.files)[number]);
  await until(() => said()?.includes('level') === true, 'the suggested filters');
  expect(said()).not.toContain(suggestions.none);
});

it('news of one of the files, and a new connection, ask again', async () => {
  const { session, backend } = await show();
  await all(session);
  const asked = () => backend.requests('profile.get').filter(({ more }) => more).length;
  backend.push({ ev: 'profile.ready', file: 2, container: ['0', 'list'] });
  backend.push({ ev: 'profile.ready', file: 2, container: [] });
  await until(() => asked() === 2, 'the next profile');
  backend.lose();
  await until(() => asked() === 3, 'the profile of the new connection');
  expect(session.fields.files).toBe(2);
});
