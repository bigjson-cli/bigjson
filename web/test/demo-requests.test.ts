// What the demo server says to a request that it cannot read, and what only it says.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { expect, it } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { DemoServer, DemoTab } from '../src/demo/server.ts';
import type { ErrorReport } from '../src/protocol/index.ts';
import * as demo from '../src/texts/demo.ts';
import * as files from '../src/texts/files.ts';
import * as terminal from '../src/texts/terminal.ts';
import { until } from './backend.ts';
import { connect } from './connect.ts';

const refusal = (code: string, message: string) => expect.objectContaining({ code, message });
const pathOf = ({ dir, name }: SampleFile) => dir + name;

/** What a tab gets for a text that no page sends. */
async function answerTo(text: string): Promise<ErrorReport> {
  const got: ErrorReport[] = [];
  new DemoTab(new DemoServer(), (message) => got.push(JSON.parse(message))).receive(text);
  await until(() => got.length > 0, 'the answer');
  return got[0] as ErrorReport;
}

it('a message that cannot be read', async () => {
  expect((await answerTo('{')).message.startsWith(terminal.messageUnreadable(''))).toBe(true);
  expect(await answerTo('{}')).toEqual({
    ...{ ev: 'error', code: 'bad_request' },
    message: terminal.messageUnreadable('missing field `id`'),
  });
  expect(await answerTo('{"id":7}')).toEqual({
    ...{ ev: 'error', re: 7, code: 'bad_request' },
    message: terminal.messageUnreadable('missing field `op`'),
  });
});

it('a field with a wrong value', async () => {
  const { ask } = connect();
  const { view } = await ask('view.open', { file: 1, container: [], spec: null });
  const unreadable = (reason: string) => refusal('bad_request', terminal.messageUnreadable(reason));
  const fields = { view: view.id, from: { fraction: 0 }, dir: 1, count: 1, inclusive: true };
  for (const [wrong, name] of [
    [{ dir: 5 }, 'dir'],
    [{ count: 1.5 }, 'count'],
    [{ from: { fraction: 'a' } }, 'from'],
    [{ from: { number: -1 } }, 'from'],
  ] as const) {
    await expect(ask('view.window', { ...fields, ...wrong } as never)).rejects.toEqual(
      unreadable(`\`${name}\``),
    );
  }
  await expect(ask('session.open', {} as never)).rejects.toEqual(unreadable('`session`'));
  for (const key of ['foo', 'history']) {
    await expect(ask('prefs.set', { key, value: 1 } as never)).rejects.toEqual(unreadable('`key`'));
  }
});

it('a value that is gone is named by the way to it', async () => {
  const { ask } = connect();
  const path = ['user', 'no "name"\u202e', 3];
  await expect(ask('record.get', { file: 1, container: [], record: '0', path })).rejects.toEqual(
    refusal('bad_id', files.badId('0 → "user" → "no \\"name\\"\\u{202e}" → 3')),
  );
});

it('what only the demo refuses', async () => {
  const { ask } = connect();
  const { name } = SAMPLE_FILES[0] as SampleFile;
  const only = refusal('internal', demo.readsOnlyAs('jsonl', name));
  await expect(ask('file.reload', { file: 1, as: 'json' })).rejects.toEqual(only);
  await ask('file.close', { file: 1 });
  await expect(ask('file.open', { path: pathOf(SAMPLE_FILES[0] as SampleFile), as: 'json' })).rejects.toEqual(
    only,
  );
  // A fault of the demo itself.
  const server = new DemoServer();
  server.openFile = () => {
    throw new Error('a fault');
  };
  const broken = connect(server);
  await broken.ask('file.close', { file: 1 });
  await expect(broken.ask('file.open', { path: pathOf(SAMPLE_FILES[0] as SampleFile) })).rejects.toEqual(
    refusal('internal', demo.failedOn('Error: a fault', 'file.open')),
  );
});

it('only the demo says it', () => {
  const src = `${import.meta.dirname}/../src`;
  const all = readdirSync(src, { recursive: true, encoding: 'utf8' }).map((path) =>
    path.replaceAll('\\', '/'),
  );
  const users = all
    .filter((path) => path.endsWith('.ts') && statSync(`${src}/${path}`).isFile())
    .filter((path) => /from '[^']*\/texts\/demo\.ts'/.test(readFileSync(`${src}/${path}`, 'utf8')));
  expect(users.length).toBeGreaterThan(0);
  expect(users.filter((path) => !path.startsWith('demo/'))).toEqual([]);
  // Nor does the program or the core.
  const crates = `${src}/../../crates`;
  const rust = ['bigjson/src', 'bigjson-core/src'].flatMap((folder) =>
    readdirSync(`${crates}/${folder}`, { recursive: true, encoding: 'utf8' })
      .filter((path) => path.endsWith('.rs'))
      .map((path) => `${crates}/${folder}/${path}`),
  );
  expect(rust.length).toBeGreaterThan(50);
  const uses = /\bdemo::|\bbigjson_text::(?:\{[^}]*\bdemo\b|demo\b)/;
  expect(rust.filter((path) => uses.test(readFileSync(path, 'utf8')))).toEqual([]);
  // Each of them is said.
  const said = users.map((path) => readFileSync(`${src}/${path}`, 'utf8')).join('\n');
  expect(Object.keys(demo).filter((id) => !said.includes(`demo.${id}`))).toEqual([]);
});
