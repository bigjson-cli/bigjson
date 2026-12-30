// @vitest-environment happy-dom
// What the view says and does while a filter works: searches, refusals, nothing
// found, faults, and that the place stays. The view has 20 lines.
import { readFile } from 'node:fs/promises';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, Stepper } from '../src/demo/server.ts';
import type { Change, ViewCount } from '../src/protocol/index.ts';
import { Session } from '../src/session.ts';
import * as common from '../src/texts/common.ts';
import * as filesTexts from '../src/texts/files.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as records from '../src/texts/records.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { failure, type TestBackend, testClient, until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { drawn, fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

const NO_MATCH = viewBar.noMatchIn('test.jsonl');

const open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open.splice(0)) client.close();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const ORDERS = SAMPLE_FILES.find(({ name }) => name === 'orders.json') as SampleFile;

/** Lines with the numbers from 0 in `n`. */
const numbered = (count: number): SampleFile =>
  fileOf(Array.from({ length: count }, (_, n) => `{"n":${n},"even":${n % 2 === 0}}`));

async function show(
  sample: SampleFile = numbered(1_000),
  options: DemoOptions = {},
  prepare?: (backend: TestBackend) => void,
) {
  const shown = await showView({ samples: [sample], ...options }, {}, prepare);
  open.push(shown);
  await drawn(shown);
  const { host, session, backend } = shown;
  const flow = host.querySelector('.flow') as HTMLElement;
  /** What stands in the place of the records, with its button. */
  const message = () => host.querySelector<HTMLElement>('.nothing:not([hidden])');
  return {
    ...shown,
    flow,
    message,
    said: () => message()?.querySelector('span')?.textContent ?? null,
    press: async (name: string) => {
      const button = message()?.querySelector('button');
      expect(button?.textContent).toBe(name);
      button?.click();
      await settle();
    },
    isDim: () => flow.classList.contains('waiting'),
    count: (facts: Partial<ViewCount>) => {
      const view = session.place?.windows?.view.id;
      const start = { matched: 0, checked: 0, total: null, share: 0, done: false };
      const rest = { skipped: 0, broken: 0, elapsed: 1, ticks: [] };
      backend.push({ ev: 'view.count', view, ...start, ...rest, ...facts });
    },
    /** The numbers with the place of each on the screen. */
    places: () => shown.numbers().map((number, index) => [number, shown.y(shown.line(index))]),
  };
}
/** The passes test 100 records with each step. */
const stepped = async (sample?: SampleFile) => {
  const step = new Stepper();
  const shown = await show(sample, { filtering: { records: 100, step } });
  /** Lets them go on, and waits until the page has heard of it. */
  const next = async () => {
    step.next();
    await settle();
  };
  return { ...shown, next };
};

/** The note while a search runs, with whatever count it has. */
const CHECKED = new RegExp(`^${records.searchingChecked(7).replace('7', '[\\d,]+')}$`);

describe('a search', () => {
  it('a note says how far the search is', async () => {
    const { session, notes, next, numbers, wheel, flow } = await stepped(numbered(2_000));
    // Below: the first match is there at once, the next one is far.
    await session.setFilter('n == 5 or n == 1950');
    await until(() => numbers().join() === '6', 'the first match');
    await until(() => notes().length > 0, 'the note');
    const before = notes();
    expect(before).toEqual([expect.stringMatching(CHECKED)]);
    await next();
    expect(notes()).not.toEqual(before);
    expect(flow.querySelector('.edge-note')?.textContent).toBe(notes()[0]); // below the rows
    while (numbers().length < 2) await next();
    await next();
    expect(notes()).toEqual([]);

    // Above: from the last match upwards.
    session.goTo('last');
    await settle();
    await session.setFilter('n == 3 or n > 1900');
    await until(() => numbers().includes('1,951'), 'the matches');
    session.goTo('last');
    await until(() => numbers().at(-1) === '2,000', 'the end');
    wheel(-200 * LINE);
    await until(() => notes().some((note) => CHECKED.test(note)), 'the note above');
    const head = document.querySelector('.edge-note.head');
    expect(head?.textContent?.startsWith(records.searching)).toBe(true);
    expect(numbers()[0]).toBe('1,902');
  });

  it('a slow search dims the rows after 150 ms', async () => {
    const { session, isDim, view, numbers, notes, next } = await stepped();
    vi.useFakeTimers({ toFake: ['performance', 'setTimeout', 'clearTimeout'] });
    const applied = session.setFilter('n == 950');
    await vi.advanceTimersByTimeAsync(140);
    expect(await applied).toBe(true);
    expect(isDim()).toBe(false);
    expect(numbers()[0]).toBe('1'); // the rows of before
    await vi.advanceTimersByTimeAsync(30);
    expect([isDim(), view.waiting]).toEqual([true, true]);
    // Over the old rows, so that they do not move.
    expect(notes()).toEqual([records.searchingChecked(100)]);
    vi.useRealTimers();
    await next();
    expect(notes()).toEqual([records.searchingChecked(200)]);
    while (numbers()[0] !== '951') await next();
    expect([isDim(), view.waiting]).toEqual([false, false]);
  });

  it('rows stay while a new view opens', async () => {
    const { session, backend, texts, places } = await show();
    session.goTo({ number: 300 });
    await until(() => places()[0]?.[0] === '300', 'the jump');
    const before = places();
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const applied = session.setFilter('even == true');
    await settle();
    expect(places()).toEqual(before);
    backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    const held = texts();
    backend.release();
    backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    expect(await applied).toBe(true);
    expect(texts()).toEqual(held); // and while its first records are looked for
    backend.release();
    await until(() => places()[0]?.[0] === '301', 'the first match');
  });
});

it('a refused text dims the rows until the next key', async () => {
  const { session, host, numbers, view } = await show();
  const isStale = () => host.classList.contains('stale');
  expect(await session.setFilter('n ==')).toBe(false);
  expect(isStale()).toBe(true);
  expect(view.waiting).toBe(false); // the rows are right, and can be used
  expect(numbers()[0]).toBe('1');
  session.draftFilter('n == ');
  expect(isStale()).toBe(false);
  const css = await readFile('src/styles/data.css', 'utf8');
  expect(css).toMatch(/\.viewport\.stale \.flow :not\(mark\) \{\s*color: var\(--text-muted\);/);
});

describe('when nothing is there', () => {
  it('nothing matches', async () => {
    const { session, said, press, view, rows, numbers, backend } = await show();
    session.goTo({ number: 500 });
    await until(() => numbers()[0] === '500', 'the jump');
    await session.setFilter('n < 0');
    await until(() => said() !== null, 'the message');
    await settle();
    expect(said()).toBe(NO_MATCH);
    expect(rows()).toEqual([]);
    expect(view.nothing).toBeNull(); // the container is not empty
    const asked = backend.count('view.window');
    await settle();
    expect(backend.count('view.window')).toBe(asked);
    await press(viewBar.showAll);
    await until(() => numbers()[0] === '500', 'the place of before');
    expect(session.place).toMatchObject({ filter: null, draft: '' });
    expect(said()).toBeNull();
  });

  it('all records are shown again after a search and a filter', async () => {
    const { session, said, press } = await show();
    await session.setFilter('n >= 0');
    await session.setSearch('nowhere', { isNow: true });
    await until(() => said() === NO_MATCH, 'the message');
    await press(viewBar.showAll);
    await until(() => said() === null, 'all records');
    expect(session.place).toMatchObject({ filter: null, search: '' });
  });

  it('an empty file is not a filter without a match', async () => {
    const empty: SampleFile = { ...fileOf(['1']), kind: 'json', content: [{ key: 'a', value: '[]' }] };
    const { session, view, line, said } = await show(empty);
    session.zoomIn(line(0));
    await until(() => view.nothing === 'empty', 'the empty list');
    await session.setFilter('n < 0');
    await settle();
    expect(view.nothing).toBe('empty');
    expect(said()).toBeNull();
  });

  it('a finished count with nothing needs no search', async () => {
    const { session, count, said, backend, numbers } = await stepped();
    // It ends while the first match is looked for.
    await session.setFilter('n < 0');
    await settle();
    expect(session.place?.windows?.seeking).toBe(true);
    count({ checked: 1_000, total: 1_000, share: 1, done: true });
    await settle();
    expect(said()).toBe(NO_MATCH);
    expect(session.place?.windows?.seeking).toBe(false);
    expect(backend.count('cancel')).toBe(1);
    // It is known before anything is looked for.
    const asked = backend.count('view.window');
    session.goTo('last');
    session.goTo({ number: 7 });
    await settle();
    expect(backend.count('view.window')).toBe(asked);
    expect(said()).toBe(NO_MATCH);
    // The file grew, and now there is something.
    backend.reply = ({ op }) =>
      op === 'view.window' ? { records: [record], end: 'end', checked: 1, rev: 0 } : undefined;
    const { id, at, text } = backend.server.file(1).root.record(999);
    const record = { id, at, text, number: 1_000, bytes: text.length, valid: true };
    count({ matched: 1, checked: 1_001, total: 1_001, share: 1, done: true });
    await until(() => numbers()[0] === '1,000', 'the new match');
    expect(said()).toBeNull();
  });
});

const EMPTY: SampleFile = {
  ...numbered(1),
  content: { count: 0, recordBytes: 10, make: () => ({ text: '', valid: true }) },
};

describe('records that were changed under a filter', () => {
  /** What the server lists in this view now. */
  async function listed({ client, session }: Awaited<ReturnType<typeof show>>): Promise<string[]> {
    const view = session.place?.windows?.view.id ?? 0;
    const fields = { view, from: { fraction: 0 }, dir: 1 as const, count: 20, inclusive: true };
    const { records } = await client.request('view.window', fields);
    return records.map(({ text }) => text);
  }
  const at = ({ session, backend }: Awaited<ReturnType<typeof show>>, index: number) =>
    backend.server.file(session.active?.info.id ?? 0).root.record(index).id;

  it('the last match stays listed', async () => {
    const shown = await show();
    const { session, said, texts, host } = shown;
    const { changes } = session;
    await session.setFilter('n == 7');
    await settle();
    const id = at(shown, 7);
    await changes.add({ kind: 'set', container: [], id, path: ['n'], text: '-1' });
    await until(() => session.place?.count?.matched === 0, 'the count');
    await settle();
    expect([said(), texts()]).toEqual([null, ['{"n":-1,"even":false}']]);
    expect(host.querySelector('.stray')).not.toBeNull();
    expect(session.view.nothing).toBeNull();

    await changes.undo();
    await until(() => session.place?.count?.matched === 1, 'the match');
    await settle();
    await changes.add({ kind: 'delete', container: [], id });
    await until(() => session.place?.count?.matched === 0, 'the count');
    await settle();
    expect([said(), texts()]).toEqual([null, ['{"n":7,"even":false}']]);
    expect(host.querySelector('.row.deleted')).not.toBeNull();
    // Also in a new view: the deleted one is no match, and still listed.
    await session.setFilter('n == 7 and even == false');
    await settle();
    expect([said(), texts()]).toEqual([null, ['{"n":7,"even":false}']]);

    // In a stage, too.
    await changes.undo();
    await session.stages.next();
    await until(() => session.place?.count?.matched === 1, 'the stage');
    await changes.add({ kind: 'delete', container: [], id });
    await until(() => session.place?.count?.matched === 0, 'the count');
    await settle();
    expect([said(), texts()]).toEqual([null, ['{"n":7,"even":false}']]);
  });

  it('they leave when the same filter is applied again', async () => {
    const shown = await show(numbered(50));
    const { session, texts, backend, host } = shown;
    await session.setFilter('n < 3');
    await settle();
    // Nothing was changed: nothing is counted again.
    const opened = backend.count('view.open');
    await session.setFilter(' n < 3 ');
    expect(backend.count('view.open')).toBe(opened);
    await session.changes.add({ kind: 'set', container: [], id: at(shown, 1), path: ['n'], text: '9' });
    await until(() => host.querySelector('.stray') !== null, 'the words');
    expect(await session.setFilter('n < 3')).toBe(true);
    await settle();
    expect(host.querySelector('.stray')).toBeNull();
    expect(texts().map((text) => JSON.parse(text).n)).toEqual([0, 2]);
    await session.setFilter('n < 3');
    expect(backend.count('view.open')).toBe(opened + 1);
    // Without a filter nothing is left out.
    await session.setFilter('');
    await settle();
    const all = backend.count('view.open');
    await session.changes.undo();
    await session.setFilter('');
    expect(backend.count('view.open')).toBe(all);
  });

  it('a list without a match gets one', async () => {
    const shown = await show(numbered(50));
    const { session, said, texts, backend } = shown;
    const other = connect(backend.server);
    await session.setFilter('n == 99');
    await settle();
    expect(said()).toBe(NO_MATCH);
    const file = session.active?.info.id ?? 0;
    const change = { kind: 'set', container: [], id: at(shown, 3), path: ['n'], text: '99' } satisfies Change;
    const one = () => until(() => texts()[0]?.startsWith('{"n":99,') === true && said() === null, 'the row');
    const ways = [
      ['n > 98', () => session.changes.add(change)],
      ['n > 97', () => other.ask('change.add', { file, change })],
    ] as const;
    for (const [next, add] of ways) {
      await add();
      await one();
      await session.changes.undo();
      // It was listed since the filter was applied, so it stays although nothing is pending.
      await until(() => texts()[0]?.startsWith('{"n":3,') === true, 'the record of before');
      await settle();
      expect([said(), texts().length, session.active?.pending.count]).toEqual([null, 1, 0]);
      await session.setFilter(next);
      await settle();
      expect([said(), texts()]).toEqual([NO_MATCH, []]);
    }
    // Another change of the file brings nothing to this list.
    await session.changes.add({ ...change, text: '5' });
    await settle();
    expect(said()).toBe(NO_MATCH);
    // Nor does the server hear the same question again and again.
    const asked = backend.count('view.window');
    await settle();
    expect(backend.count('view.window')).toBe(asked);
    other.transport.close();
  });

  it('a file without records gets one', async () => {
    const page = await showView({ samples: [EMPTY] });
    open.push(page);
    const { session, view, texts, host } = page;
    await until(() => view.nothing === 'empty', 'the empty list');
    await session.changes.add({ kind: 'insert', container: [], after: null, text: '{"n":1}' });
    await until(() => texts().length === 1, 'the new record');
    await settle();
    expect([view.nothing, texts()]).toEqual([null, ['{"n":1}']]);
    await session.changes.undo();
    await until(() => view.nothing === 'empty', 'the empty list');
    expect(texts()).toEqual([]);
    // Whoever has found it: the view hears of it.
    const show = vi.spyOn(view, 'show').mockImplementation(() => {});
    await session.changes.redo();
    await settle();
    show.mockRestore();
    session.place?.windows?.seek({ fraction: 0 }, 1, () => {});
    await until(() => texts().length === 1, 'the new record');
    // It has a record, so it is the filter that finds none.
    await session.setFilter('n == 2');
    await settle();
    expect(host.querySelector('.nothing:not([hidden]) span')?.textContent).toBe(NO_MATCH);
    expect(view.nothing).toBeNull();
  });

  it('random changes under a filter', async () => {
    for (let seed = 1; seed <= 12; seed++) {
      let state = seed * 48_271;
      const random = (below: number) => {
        state = (state * 48_271) % 2_147_483_647;
        return state % below;
      };
      const shown = await show(numbered(8));
      const { session, backend, texts, said } = shown;
      const file = session.active?.info.id ?? 0;
      const other = connect(backend.server);
      backend.inTurns = seed % 2 === 0;
      await session.setFilter('n == 3');
      const steps: string[] = [];
      for (let step = 0; step < 12; step++) {
        const id = at(shown, random(8));
        const made: Change[] = [
          { kind: 'set', container: [], id, path: ['n'], text: String(random(2) * 3) },
          { kind: 'delete', container: [], id },
          { kind: 'insert', container: [], after: id, text: `{"n":${2 + random(2)}}` },
        ];
        const change = made[random(3)] as Change;
        const op = (['change.undo', 'change.redo', 'change.discard'] as const)[random(9)];
        steps.push(op ?? JSON.stringify(change));
        const tab = random(2) === 0 ? other : { ask: session.client.request.bind(session.client) };
        if (op) await tab.ask(op, { file });
        else await tab.ask('change.add', { file, change }).catch(() => {}); // of a deleted one
        if (random(3) === 0) continue; // the next one comes before the answers
        await settle();
        await settle();
        const rows = await listed(shown);
        expect(texts(), `seed ${seed}: ${steps.join('; ')}`).toEqual(rows);
        expect(said(), `seed ${seed}: ${steps.join('; ')}`).toBe(rows.length > 0 ? null : NO_MATCH);
      }
      other.transport.close();
    }
  }, 30_000);
});

it('a fault offers to try again', async () => {
  const { session, backend, said, press, view, numbers } = await show();
  await session.setFilter('even == true');
  await until(() => numbers()[1] === '3', 'the matches');
  const id = session.place?.windows?.view.id;
  backend.push({ ...failure('internal', filesTexts.fault), view: id });
  expect(said()).toBe(filesTexts.fault);
  expect(view.waiting).toBe(true); // no keys and no actions for the rows behind it
  await press(common.tryAgain);
  await until(() => said() === null, 'the new view');
  expect(session.place?.windows?.view.id).not.toBe(id);
  expect(numbers()[1]).toBe('3');
  expect(view.waiting).toBe(false);
  // Without a filter it cannot be shown any more.
  backend.push({ ...failure('internal'), view: session.place?.windows?.view.id });
  expect(said()).not.toBeNull();
  await session.setFilter('');
  expect(said()).toBeNull();
});

describe('the place stays', () => {
  it('records that come above leave the top row where it is', async () => {
    const { session, places, next, numbers, wheel, notes } = await stepped();
    session.goTo({ number: 951 });
    await until(() => numbers()[0] === '951', 'the jump');
    await session.setFilter('n < 100 or n >= 950');
    await until(() => numbers()[0] === '951', 'the first match');
    await until(() => numbers().length > 20, 'the matches');
    wheel(5);
    await settle();
    const before = places();
    expect(before[0]).toEqual(['951', -5]);
    // The last 100 matches above are found by a search that takes nine steps.
    session.place?.windows?.next(session.place.anchor?.id ?? '', -1);
    await until(() => notes().length === 0, 'a view without a note');
    for (let i = 0; i < 12; i++) {
      await next();
      expect(places()).toEqual(before);
    }
    expect(session.place?.windows?.next(session.place.anchor?.id ?? '', -1)).toMatchObject({ number: 100 });
    wheel(-LINE);
    await settle();
    expect(numbers().slice(0, 2)).toEqual(['100', '951']);
  });

  it('the place stays while the count grows', async () => {
    const { session, places, next, numbers, wheel, count } = await stepped();
    await session.setFilter('even == true');
    session.goTo({ number: 101 });
    await until(() => numbers()[0] === '101', 'the jump');
    while (numbers().length < 21) await next();
    wheel(7);
    await settle();
    const before = places();
    for (let step = 1; step <= 5; step++) {
      count({ matched: 50 * step, checked: 100 * step, share: step / 10 });
      await next();
      expect(places()).toEqual(before);
    }
  });

  it('a filter keeps the place, and so does removing it', async () => {
    const { session, places, numbers, line, anchor, wheel } = await show();
    session.goTo({ number: 401 });
    await until(() => numbers()[0] === '401', 'the jump');
    session.toggleFold(line(0));
    await settle();
    wheel(LINE + 6); // in the middle of an open record
    await settle();
    expect(anchor()).toMatchObject({ line: 1, px: 6 });
    const top = () => [places()[0], { ...anchor() }];
    const before = top();
    const tops: unknown[] = [];
    session.on('frame', () => tops.push(places()[0]));
    await session.setFilter('even == true');
    await until(() => numbers().includes('403') && !numbers().includes('402'), 'the matches');
    expect(top()).toEqual(before);
    await session.setFilter('');
    await until(() => numbers().includes('402'), 'all records');
    await settle();
    expect(top()).toEqual(before);
    expect(new Set(tops.map((place) => JSON.stringify(place)))).toEqual(new Set([JSON.stringify(before[0])]));
  });
});

describe('a stage', () => {
  it('says when no records are left, and goes back', async () => {
    const { session, message, said, press, host } = await show(numbered(100));
    await session.setFilter('even == true');
    await session.stages.next();
    await settle();
    expect(message()).toBeNull();
    await session.setFilter('n == 1');
    await settle();
    await session.stages.next();
    await until(() => said() === records.noRecordsLeft, 'the message');
    host.focus();
    message()?.querySelector('button')?.focus();
    await press(`${records.backTo}even == true`);
    await until(() => message() === null, 'the parent');
    expect(session.place?.stage).toBe(1);
    expect(document.activeElement).toBe(host);
  });

  it('goes back to all records from a stage of the top', async () => {
    const { session, said, press } = await show(numbered(100));
    await session.setFilter('n > 1000');
    await session.stages.next();
    await until(() => said() === records.noRecordsLeft, 'the message');
    await press(`${records.backTo}${filterBar.allRecords}`);
    await until(() => said() === null, 'all records');
    expect(session.place?.stage).toBeNull();
  });

  it('says that no record matches when a filter stands in the bar', async () => {
    const { session, said, press } = await show(numbered(100));
    await session.setFilter('even == true');
    await session.stages.next();
    await settle();
    await session.setFilter('n > 1000');
    await until(() => said() === NO_MATCH, 'the message');
    await press(viewBar.showAll);
    await until(() => said() === null, 'the stage');
    expect(session.place?.stage).toBe(1);
  });

  it('does not say that of a stage that is not counted yet', async () => {
    const { session, said, backend } = await show(numbered(100));
    await session.setFilter('n > 1000');
    await session.stages.next();
    await until(() => said() === records.noRecordsLeft, 'the message');
    await session.stages.show(null);
    await settle();
    // Nothing is known of the new view until its count is there.
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'view.count';
    await session.stages.show(1);
    await settle();
    expect(said()).not.toBe(records.noRecordsLeft);
    backend.letIn();
    await until(() => said() === records.noRecordsLeft, 'the message');
  });
});

it('the way back names a stage without the marks that turn text around', async () => {
  const { session, message } = await show(numbered(100));
  await session.setFilter('even == true');
  await session.stages.next();
  await settle();
  await session.stages.rename(1, '\u202egnp.x');
  await session.setFilter('n == 1');
  await session.stages.next();
  await until(() => message()?.querySelector('button') != null, 'the message');
  expect(message()?.querySelector('button')?.textContent).toBe(`${records.backTo}\ufffdgnp.x`);
  expect(message()?.querySelector('button bdi')?.textContent).toBe('\ufffdgnp.x');
});

describe('the keys of the current line', () => {
  const long = 'x'.repeat(5_000);
  const NESTED = '{"a":{"b":{"c":[1,{"d":2}]}},"n":3}';
  /** The lines of NESTED, all open. */
  const ALL_OPEN = [
    '{',
    '"a": {',
    '"b": {',
    '"c": [',
    '1,',
    '{',
    '"d": 2',
    '}',
    ']',
    '}',
    '},',
    '"n": 3',
    '}',
  ];

  /** `↓` until the current line is this one. */
  async function goDown({ session, host, key }: Awaited<ReturnType<typeof show>>, text: string) {
    const current = () => host.querySelector('.row.current .code')?.textContent ?? null;
    for (let i = 0; i < 40 && !current()?.startsWith(text); i++) {
      key('ArrowDown');
      await settle();
    }
    expect(current()).toMatch(text);
    return session.place?.current;
  }

  /** A document that breaks off after its third record. */
  const showBroken = async () => {
    const shown = await show(ORDERS);
    const { windows } = shown.place();
    const syntaxError = { offset: 9, reason: 'unexpected character', context: '}}' };
    vi.spyOn(windows as NonNullable<typeof windows>, 'syntaxError', 'get').mockReturnValue(syntaxError);
    shown.session.foldAll(false);
    await settle();
    return shown;
  };

  it('Shift → unfolds a record fully', async () => {
    const shown = await show(fileOf([NESTED, `{"big":{"t":"${long}"},"o":{"p":{"q":1}}}`, '5', '{"n":4}']));
    const { key, texts, host } = shown;
    const right = async () => {
      key('ArrowRight', { shiftKey: true });
      await settle();
    };
    const isCurrent = (text: string) =>
      expect(host.querySelector('.row.current .code')?.textContent).toBe(text);

    // A closed record. `→` alone would leave `b` folded.
    await goDown(shown, '{"a"');
    await right();
    await until(() => texts().length > 4, 'the lines');
    expect(texts().slice(0, ALL_OPEN.length)).toEqual(ALL_OPEN);
    isCurrent('{');
    // It never folds.
    await right();
    expect(texts().slice(0, ALL_OPEN.length)).toEqual(ALL_OPEN);

    // A record without members has nothing to unfold.
    await goDown(shown, '5');
    const before = texts();
    await right();
    expect(texts()).toEqual(before);
    isCurrent('5');
  });

  it('Shift → on a line inside unfolds its record around it', async () => {
    const filler = Array.from({ length: 30 }, (_, n) => `{"n":${n}}`);
    const shown = await show(fileOf([...filler, NESTED, ...filler]));
    const { session, key, texts } = shown;
    session.goTo({ number: 31 });
    await settle();
    shown.wheel(-6 * LINE);
    await settle();
    key('ArrowRight');
    await settle();
    expect(texts()).toContain(`"b": {…}${records.keyCount(1)}`);
    await goDown(shown, '"n": 3');
    const line = session.place?.current;
    if (!line) throw new Error('no current line');
    const y = shown.y(line);
    key('ArrowRight', { shiftKey: true });
    await settle();
    expect(texts()).toContain('"d": 2');
    expect(session.place?.current).toEqual(line);
    expect(shown.y(line)).toBe(y);
  });

  it('Shift → on a broken record opens it, and on a list it zooms in', async () => {
    const broken = await show(fileOf([`{"a":"${long}`], false));
    broken.key('ArrowDown');
    for (let i = 0; i < 2; i++) {
      broken.key('ArrowRight', { shiftKey: true });
      await settle();
      expect(broken.texts()[0]).toHaveLength(5_006);
    }
    const lists = await show(ORDERS);
    const zoomIn = vi.spyOn(lists.session, 'zoomIn').mockImplementation(() => {});
    const line = await goDown(lists, '"orders"');
    expect(line?.kind).toBe('lazy');
    lists.key('ArrowRight', { shiftKey: true });
    expect(zoomIn).toHaveBeenCalledExactlyOnceWith(line);
  });

  it('Shift → asks again for a record that could not be read', async () => {
    const shown = await show(fileOf([`{"a":{"b":{"c":1}},"s":"${long}"}`]));
    const { backend, key, texts } = shown;
    backend.reply = ({ op }) => (op === 'record.get' ? failure('read_failed') : undefined);
    key('ArrowDown');
    key('ArrowRight', { shiftKey: true });
    await until(() => texts().includes('The server says read_failed.'), 'the reason');
    backend.release();
    key('ArrowRight', { shiftKey: true });
    await until(() => texts().includes('"c": 1'), 'the lines');
  });

  it('Shift → on a record with a stub does as Alt click', async () => {
    const stub = { path: ['big'], kind: 'object' as const, bytes: 9_000, children: 2 };
    const outline = { parts: ['{"big":', stub, ',"o":{"p":{"q":1}}}'], cut: false };
    const answer = { rev: 0, bytes: 9_000, valid: true, outline };
    const linesAfter = async (unfold: (shown: Awaited<ReturnType<typeof show>>) => void) => {
      const shown = await show(fileOf([`{"big":"${long}"}`]));
      shown.backend.reply = ({ op }) => (op === 'record.get' ? answer : undefined);
      shown.key('ArrowDown');
      unfold(shown);
      await until(() => shown.texts().length > 3, 'the lines');
      await settle();
      expect(shown.backend.count('record.get')).toBe(1); // the stub is not asked for
      return shown.texts();
    };
    const byKey = await linesAfter(({ key }) => key('ArrowRight', { shiftKey: true }));
    const byClick = await linesAfter(({ click, host }) =>
      click(host.querySelector('.gut .fold'), { altKey: true }),
    );
    expect(byKey).toEqual(byClick);
    expect(byKey).toContain('"q": 1');
    expect(byKey[1]).toContain('"big": {…}');
  });

  it('→ shows more of a long text', async () => {
    const shown = await show(fileOf([`{"s":"${'x'.repeat(500)}","n":1}`, `{"t":"${long}"}`]));
    const { key, texts, session } = shown;
    session.foldAll(true, 2);
    await until(() => texts().length > 6, 'the lines');
    await settle();
    const line = await goDown(shown, '"s"');
    expect(texts()[1]).toMatch(new RegExp(`${records.showMore}$`));
    key('ArrowRight');
    await until(() => texts()[1] === `"s": "${'x'.repeat(500)}",`, 'the rest');
    expect(session.place?.current).toEqual(line);
    // The rest of this one is asked of the server, once.
    await goDown(shown, '"t"');
    const at = texts().findIndex((text) => text.startsWith('"t"'));
    const asked = shown.backend.count('record.get');
    for (let i = 0; i < 3; i++) key('ArrowRight');
    await until(() => texts()[at] === `"t": "${long}"`, 'the rest from the server');
    expect(shown.backend.count('record.get') - asked).toBeLessThanOrEqual(1);
    // It is whole: there is no more.
    const before = [texts(), shown.backend.count('record.get')];
    key('ArrowRight');
    await settle();
    expect([texts(), shown.backend.count('record.get')]).toEqual(before);
  });

  it('→ leaves a text alone that cannot be read further', async () => {
    const shown = await show(fileOf([`{"s":"${long}"}`]));
    const stub = { path: ['big'], kind: 'string' as const, bytes: 100_000_000, children: null };
    const outline = { parts: ['{"big":', stub, '}'], cut: false };
    const facts = { rev: 0, bytes: 100_000_000, valid: true };
    shown.backend.reply = (message) => {
      if (message.op !== 'record.get') return undefined;
      return message.path?.length ? { ...facts, text: '"xxx', cut: true } : { ...facts, outline };
    };
    shown.session.foldAll(true, 2);
    await until(() => shown.texts().length > 2, 'the outline');
    await goDown(shown, '"big"');
    shown.key('ArrowRight');
    await until(() => shown.texts()[1]?.endsWith(records.copyValue) === true, 'the start of the text');
    await settle();
    const copyValue = vi.spyOn(shown.session, 'copyValue').mockResolvedValue();
    const before = [shown.texts(), shown.backend.count('record.get')];
    shown.key('ArrowRight');
    await settle();
    expect([shown.texts(), shown.backend.count('record.get')]).toEqual(before);
    expect(copyValue).not.toHaveBeenCalled();
  });

  it('→ on the error row reads the file as JSONL', async () => {
    const shown = await showBroken();
    const { session, key, texts, backend } = shown;
    const line = await goDown(shown, 'Syntax error');
    expect(line?.kind).toBe('syntax-error');
    backend.reply = ({ op }) => (op === 'file.reload' ? 'hold' : undefined);
    // It belongs to no record, so there is nothing to unfold.
    const before = texts();
    key('ArrowRight', { shiftKey: true });
    await settle();
    expect(texts()).toEqual(before);
    expect(backend.count('file.reload')).toBe(0);
    key('ArrowRight');
    // The key is held.
    for (let i = 0; i < 3; i++) key('ArrowRight', { repeat: true });
    await settle();
    expect(backend.requests('file.reload')).toMatchObject([{ file: session.active?.info.id, as: 'jsonl' }]);
  });
});

it('reading the file as JSONL loses no pending change', async () => {
  const shown = await show(ORDERS);
  const { session, backend, host } = shown;
  const { windows } = shown.place();
  const syntaxError = { offset: 9, reason: 'unexpected character', context: '}}' };
  vi.spyOn(windows as NonNullable<typeof windows>, 'syntaxError', 'get').mockReturnValue(syntaxError);
  session.foldAll(false);
  const id = shown.line(0).id;
  await session.changes.add({ kind: 'rename', container: [], id, path: [], to: 'other' });
  await until(() => session.active?.pending.count === 1, 'the change');
  await settle();
  host.querySelector<HTMLElement>('[data-act=reopen]')?.click();
  await until(() => document.querySelector('dialog') !== null, 'the question');
  await settle();
  // Nothing is sent before the user has said yes.
  expect(backend.count('file.reload')).toBe(0);
  expect(session.active?.pending.count).toBe(1);
  expect(session.active?.info.kind).toBe('json');
});

it('the records take the focus that went with the empty screen', async () => {
  const { session, backend } = await show(numbered(10));
  const [file] = session.files;
  if (!file) throw new Error('no file');
  await session.close(file);
  // A page that begins without a file: the records are hidden, and a button has the focus.
  const [content, button, host] = ['main', 'button', 'div'].map((name) => document.createElement(name)) as [
    HTMLElement,
    HTMLElement,
    HTMLElement,
  ];
  host.tabIndex = 0;
  content.hidden = true;
  content.append(host);
  document.body.replaceChildren(content, button);
  const client = testClient(backend);
  open.push({ client } as Shown);
  const page = new Session(client);
  page.attach(mountDataView(host, page));
  await page.start();
  button.focus();
  await page.openFiles([file.info.path ?? '']);
  await until(() => page.place !== null, 'the file');
  await settle();
  expect(document.activeElement).toBe(button);
  button.remove(); // with its screen
  content.hidden = false;
  page.emit('frame');
  expect(document.activeElement).toBe(host);
});

describe('when the last file has gone and another one comes', () => {
  /** Closes the only file, does something, and shows a file again. */
  async function change(meanwhile: (page: { host: HTMLElement; button: HTMLElement }) => void) {
    const { session, host, rows } = await show(numbered(10));
    const content = document.createElement('main');
    const button = document.createElement('button');
    document.body.append(button, content);
    content.append(host);
    const [file] = session.files;
    if (!file) throw new Error('no file');
    expect(document.activeElement).toBe(document.body); // it is not taken at the start
    await session.close(file);
    content.hidden = true;
    meanwhile({ host, button });
    // happy-dom gives the focus also to what is hidden, so nothing may ask for it yet.
    const focus = vi.spyOn(host, 'focus');
    await session.openFiles([file.info.path ?? '']);
    await until(() => rows().length > 0, 'the rows');
    await settle();
    expect(focus).not.toHaveBeenCalled();
    content.hidden = false;
    session.emit('frame');
    session.emit('frame');
    return { focus, host, button };
  }

  it('the records take a focus that was lost, once', async () => {
    const { focus, host } = await change(() => {});
    expect(focus).toHaveBeenCalledOnce();
    expect(document.activeElement).toBe(host);
  });

  it('they leave it to who has it', async () => {
    const { focus, button } = await change(({ button }) => button.focus());
    expect(focus).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(button);
    // It was not lost with the file, so it is not taken later either.
    button.blur();
    open.at(-1)?.session.emit('frame');
    expect(focus).not.toHaveBeenCalled();
  });
});
