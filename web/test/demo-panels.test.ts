// The handlers of the demo server that the panels need: preferences, files on
// disk, profiles and reload.
import { expect, it } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { connect } from './connect.ts';
import { fileOf } from './view.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];
const HASH = 'a'.repeat(64);

it('preferences are kept while the server runs', async () => {
  const server = new DemoServer();
  const { ask } = connect(server);
  expect(await ask('prefs.get', {})).toMatchObject({ theme: null, wrap: false, colours: true, depth: 2 });
  await ask('prefs.set', { key: 'theme', value: 'light' });
  await ask('prefs.set', { key: 'depth', value: null });
  await ask('prefs.set', { key: 'queryUse', value: '$.map(r => r)' });
  expect(await ask('prefs.get', {})).toMatchObject({
    ...{ theme: 'light', depth: null, history: [] },
    queries: [{ text: '$.map(r => r)', starred: false }],
  });
  // Another tab of the same server sees them, another server does not.
  expect(await connect(server).ask('prefs.get', {})).toMatchObject({ theme: 'light' });
  expect(await connect().ask('prefs.get', {})).toMatchObject({ theme: null });
});

it('folders of the preview', async () => {
  const { ask } = connect();
  const list = await ask('fs.list', { path: '/var/log/shop', all: false });
  expect(list).toMatchObject({ path: '/var/log/shop', parent: '/var/log', cut: false });
  expect(list.entries.map(({ name }) => name)).toContain('events-2026-12.jsonl');
  expect(list.entries.map(({ name }) => name)).not.toContain('nginx.conf');
  const all = await ask('fs.list', { path: '/var/log/shop/', all: true });
  expect(all.entries.map(({ name }) => name)).toContain('nginx.conf');
  const root = await ask('fs.list', { path: '/', all: false });
  expect(root.parent).toBeNull();
  expect(root.entries.map(({ kind }) => kind)).toEqual(root.entries.map(() => 'folder'));
  await expect(ask('fs.list', { path: '/nowhere', all: false })).rejects.toMatchObject({
    code: 'not_found',
  });
});

it('completion', async () => {
  const { ask } = connect();
  expect(await ask('fs.complete', { prefix: '/var/l' })).toMatchObject({ paths: ['/var/log/'] });
  expect((await ask('fs.complete', { prefix: '/data/exports/u' })).paths).toEqual([
    '/data/exports/users.jsonl',
  ]);
});

it('a dropped sample is found', async () => {
  const server = new DemoServer();
  const { ask } = connect(server);
  const { info } = server.file(1);
  const fields = { name: info.name, size: info.size, mtime: 0 };
  expect(await ask('fs.locate', { ...fields, head: HASH, tail: HASH })).toMatchObject({
    matches: [{ path: info.path }],
    sure: true,
  });
  expect(await ask('fs.locate', fields)).toMatchObject({ sure: false });
  expect(await ask('fs.locate', { ...fields, name: 'other.jsonl' })).toMatchObject({ matches: [] });
  expect(await ask('fs.locate', { ...fields, size: 1 })).toMatchObject({ matches: [] });
  const recent = await ask('fs.recent', {});
  expect(recent.files.map(({ path }) => path)).toContain(info.path);
});

it('a value of the items of a list has a share of the lists', async () => {
  const lines = ['{"t":["a","a","b"],"n":"x"}', '{"t":["a"]}', '{"t":[]}', '{}'];
  const { ask } = connect(new DemoServer({ samples: [fileOf(lines)] }));
  const { fields } = await ask('profile.get', { file: 1, container: [] });
  const found = (path: string) => fields.find((field) => field.path === path);
  // As in the program: it can be above 1.
  expect(found('t[]')).toMatchObject({
    ...{ presence: 1, inArray: true },
    top: [
      { value: '"a"', share: 1 },
      { value: '"b"', share: 1 / 3 },
    ],
  });
  expect(found('n')).toMatchObject({ presence: 0.25, top: [{ value: '"x"', share: 0.25 }] });
});

it('the profile of a list', async () => {
  const { ask } = connect();
  const profile = await ask('profile.get', { file: 1, container: [] });
  expect(profile.whole).toBe(false);
  expect(profile.members).toBeUndefined();
  const email = profile.fields.find(({ path }) => path === 'user.email');
  expect(email).toMatchObject({ format: { name: 'email' }, presence: 1, inArray: false });
  expect(profile.fields.find(({ path }) => path === 'items[].price')).toMatchObject({ inArray: true });
  expect(profile.fields.find(({ path }) => path === 'trace_id')?.presence).toBeLessThan(0.9);
});

it('the profile of an object', async () => {
  const server = new DemoServer({ samples: [orders] });
  const { ask } = connect(server);
  const profile = await ask('profile.get', { file: 1, container: [] });
  expect(profile.members?.map(({ key }) => key)).toEqual(['generated_at', 'meta', 'orders']);
  expect(profile.members?.[2]).toMatchObject({ type: 'array', children: 250_000 });
  expect(profile.members?.[0]).toMatchObject({ type: 'string', children: null });
});

it('reload ends the views', async () => {
  const server = new DemoServer({ samples: [events] });
  const { ask, events: sent, next } = connect(server);
  const { view } = await ask('view.open', { file: 1, container: [], spec: null });
  await ask('view.hint', { view: view.id, anchor: null });
  const updated = next('files.updated');
  const { file } = await ask('file.reload', { file: 1 });
  expect(file.id).toBe(1);
  await updated;
  expect(sent.map(({ ev }) => ev)).toContain('files.updated');
  await expect(ask('view.hint', { view: view.id, anchor: null })).rejects.toMatchObject({ code: 'not_open' });
});

it('a better profile follows when the index is done', async () => {
  const short: SampleFile = {
    ...events,
    content: { count: 3_000, recordBytes: 20, make: (i) => ({ text: `{"n":${i}}`, valid: true }) },
  };
  const server = new DemoServer({ samples: [short], indexing: { steps: 4, every: 20 } });
  const { ask, next } = connect(server);
  const ready = next('profile.ready');
  const first = await ask('profile.get', { file: 1, container: [] });
  expect(first.whole).toBe(false);
  expect(await ready).toMatchObject({ file: 1, container: [] });
  const second = await ask('profile.get', { file: 1, container: [] });
  expect(second.sampled).toBeGreaterThan(first.sampled);
});

it('an object with more than 1,000 members is profiled like a list', async () => {
  const wide = (count: number): SampleFile => ({
    ...orders,
    name: `${count}.json`,
    content: Array.from({ length: count }, (_, i) => ({ key: `k${i}`, value: `{"n":${i}}` })),
  });
  const server = new DemoServer({ samples: [wide(1_000), wide(1_001)] });
  const { ask } = connect(server);
  const few = await ask('profile.get', { file: 1, container: [] });
  expect(few.members).toHaveLength(1_000);
  const many = await ask('profile.get', { file: 2, container: [] });
  expect(many.members).toBeUndefined();
  expect(many.fields).toMatchObject([{ path: 'n', presence: 1, types: [{ type: 'integer' }] }]);
  expect(many).toMatchObject({ sampled: 1_001, whole: true });
});
