// The trees of stages in the demo server: what a session keeps of them.
import { afterEach, expect, it, vi } from 'vitest';
import { Refusal } from '../src/demo/handler.ts';
import { DemoServer } from '../src/demo/server.ts';
import { conditionOf } from '../src/demo/stages.ts';
import type { SessionPlace, SessionStage } from '../src/protocol/index.ts';
import { data } from '../src/text.ts';
import * as filters from '../src/texts/filters.ts';
import { connect } from './connect.ts';
import { fileOf } from './view.ts';

afterEach(() => vi.restoreAllMocks());

const LINES = {
  ...fileOf(Array.from({ length: 1_000 }, (_, n) => JSON.stringify({ n, odd: n % 2 === 1 }))),
  name: 'numbers.jsonl',
};
const [NUMBERS, OTHER] = ['/numbers.jsonl', '/other.jsonl'];
const SAMPLES = [LINES, { ...LINES, name: 'other.jsonl' }];

it('a refusal names its link', async () => {
  const server = new DemoServer({ samples: SAMPLES });
  const { ask } = connect(server);
  const fields = { file: 1, container: [], spec: { mode: 'filter' as const, text: 'n == 1' } };
  for (const link of [0, undefined]) {
    vi.spyOn(server.fields, 'forFilter').mockImplementation(() => {
      throw new Refusal('filter', data('No.'), { start: 1, end: 2 }, link);
    });
    const error = await ask('view.open', fields).then(
      () => null,
      (refused: object) => refused,
    );
    expect(error).toEqual({
      ...{ ev: 'error', re: expect.any(Number), code: 'filter', message: 'No.' },
      ...{ span: { start: 1, end: 2 }, ...(link !== undefined && { link }) },
    });
  }
});

it('a text without stages is a condition as before', () => {
  expect(conditionOf(' ', [])).toBeNull();
  expect(conditionOf('n == 1', [])?.highlights).toEqual([]);
  expect(() => conditionOf('n ==', [])).toThrow(
    expect.objectContaining({ code: 'filter', span: { start: 4, end: 4 }, link: undefined }),
  );
  expect(() => conditionOf('x'.repeat(1024 * 1024 + 1), [])).toThrow(filters.tooLong);
});

it('a file that is closed has no trees', async () => {
  const server = new DemoServer({ samples: SAMPLES });
  const forget = vi.spyOn(server.stages, 'forget');
  await connect(server).ask('file.close', { file: 2 });
  expect(forget).toHaveBeenCalledExactlyOnceWith(2);
});

it('a save goes through the trees', async () => {
  const tree: SessionStage[] = [{ id: 1, text: 'n > 1', fraction: 0.5 }];
  const place = (file: string, step: string | null, more: Partial<SessionPlace> = {}): SessionPlace => ({
    ...{ file, container: step === null ? [] : [step], fraction: 0 },
    ...more,
  });
  const before = [
    place(NUMBERS, 'a', { stages: tree }),
    place(NUMBERS, 'b'),
    place(NUMBERS, 'c', { stages: tree }),
    place(NUMBERS, 'd', { stages: tree }),
    place(OTHER, 'e'),
  ];
  const server = new DemoServer({
    samples: SAMPLES,
    sessions: [
      { name: 'work', files: [NUMBERS, OTHER], state: 'open', view: { active: NUMBERS, places: before } },
    ],
  });
  const { stages } = server;
  const order: string[] = [];
  vi.spyOn(stages, 'fill').mockImplementation((view) => {
    order.push('fill');
    return { ...view, places: view.places.map((one) => ({ ...one, fraction: 0.25 })) };
  });
  // Nobody has this list any more.
  vi.spyOn(stages, 'putInto').mockImplementation((one) => {
    order.push('putInto');
    const { stages: _, ...rest } = one;
    return one.container[0] === 'd' ? rest : one;
  });
  const missing = [place(OTHER, 'f', { stages: tree }), place('/closed.jsonl', null, { stages: tree })];
  vi.spyOn(stages, 'addMissing').mockImplementation((places) => {
    order.push('addMissing');
    return [...places, ...missing];
  });
  const { ask } = connect(server);
  const places = [place(NUMBERS, null), place(NUMBERS, 'a'), place('/unknown.jsonl', null)];
  await ask('session.save', { view: { active: NUMBERS, places } });
  expect(order).toEqual(['fill', ...before.map(() => 'putInto'), 'addMissing']);
  const saved = server.sessions.opened?.view.places;
  expect(saved).toEqual([
    place(NUMBERS, null, { fraction: 0.25 }),
    place(NUMBERS, 'a', { fraction: 0.25 }),
    // A list with a tree that the tab does not name stays, and one without goes.
    place(NUMBERS, 'c', { stages: tree }),
    // As does a file that it does not name.
    place(OTHER, 'e'),
    place(OTHER, 'f', { stages: tree }),
  ]);
});

it('a server without a page keeps the tree', () => {
  // It must not share lists with the page.
  const server = new DemoServer({ samples: [LINES] });
  const answer = server.stages.change(server.file(1), [], { kind: 'add', text: 'odd == true' });
  answer.stages.pop();
  expect(server.stages.get(server.file(1), [])).toHaveLength(1);
});

it('trees are kept without being named, with where each stage was left', async () => {
  const at = { id: '9', line: 1, px: 2 };
  const stages: SessionStage[] = [
    { id: 1, name: 'large', text: 'n > 1', anchor: at, fraction: 0.5 },
    { id: 2, parent: 1, text: 'n > 2', fraction: 0.75 },
    { id: 3, parent: 1, text: 'n > 2', rest: true, fraction: 0 },
  ];
  const before = { file: NUMBERS as string, container: [], fraction: 0.5, stages, stage: 2 };
  for (const isAsked of [false, true]) {
    const view = { active: NUMBERS as string, places: [before] };
    const server = new DemoServer({
      samples: SAMPLES,
      sessions: [{ name: 'work', files: [NUMBERS as string], state: 'open', view }],
    });
    const { ask } = connect(server);
    if (isAsked) await ask('stages.get', { file: 1, container: [] });
    const saved = () => server.sessions.opened?.view.places;
    const { stages: _, ...named } = before;
    await ask('session.save', { view: { ...view, places: [named] } });
    expect(saved()).toEqual([before]);
    const { stage: __, ...without } = named;
    await ask('session.save', { view: { ...view, places: [without] } });
    expect(saved()).toEqual([{ ...without, stages }]);
  }
});
