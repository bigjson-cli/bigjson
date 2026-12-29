// @vitest-environment happy-dom
// Stages in the session: every action, and what other tabs do meanwhile. The page runs on
// the demo server, with the real data view.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer } from '../src/demo/server.ts';
import type { FileTab, TabPlace } from '../src/files.ts';
import { applyFilter } from '../src/filterbar.ts';
import type { ContainerPath, Stage, StageChange, StageFilter } from '../src/protocol/index.ts';
import { chainOf } from '../src/stages.ts';
import * as common from '../src/texts/common.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import type { ServerMessage } from '../src/transport.ts';
import { failure, until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { drawn, fileOf, giveSizes, type Shown, showView } from './view.ts';

const shownViews: Shown[] = [];
const tabs: TestTab[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of shownViews.splice(0)) client.close();
  for (const { transport } of tabs.splice(0)) transport.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** `/numbers.jsonl`: a thousand lines with `n` from 0. The record with the number 1 has `n` 0. */
const LINES: SampleFile = {
  ...fileOf(Array.from({ length: 1_000 }, (_, n) => JSON.stringify({ n, odd: n % 2 === 1 }))),
  name: 'numbers.jsonl',
};
const LISTS: SampleFile = {
  ...{ dir: '/', name: 'lists.json', kind: 'json', sizeLabel: '' },
  content: [
    { key: 'a', value: '[1, 2, 3, 4]' },
    { key: 'b', value: '[5, 6]' },
  ],
};
const ODD = 'odd == true';
const FILE = '/numbers.jsonl';
const GONE = 'This stage is no longer there';
/** The label stands between marks that keep its direction to itself. */
const gone = (label: string) => `The stage \u2068${label}\u2069 was deleted in another tab`;

const add = (text: string, parent?: number, isRest = false): StageChange => ({
  ...{ kind: 'add', text },
  ...(parent !== undefined && { parent }),
  ...(isRest && { rest: true }),
});
const edit = (stage: number, text: string): StageChange => ({ kind: 'edit', stage, text });
const remove = (stage: number): StageChange => ({ kind: 'delete', stage });

/** A page on the lines, and one more tab that knows only the protocol. `made` is there from the start. */
async function show(made: StageChange[] = [], options: DemoOptions = {}) {
  const shown = await showView({ samples: [LINES, LISTS], ...options });
  shownViews.push(shown);
  await drawn(shown);
  const { session, backend, numbers } = shown;
  const other = connect(backend.server);
  tabs.push(other);
  const file = session.files.find(({ info }) => info.path === FILE) as FileTab;
  session.activate(file);
  const place = session.place as TabPlace;
  /** Another tab changes the tree of the lines. */
  const change = async (step: StageChange, container: ContainerPath = []) => {
    const answer = await other.ask('stages.change', { file: file.info.id, container, change: step });
    await settle();
    return answer;
  };
  for (const step of made) await change(step);
  await drawn(shown);
  backend.sent.length = 0;
  const notices: (string | null)[] = [];
  session.on('notice', () => notices.push(session.notice));
  const top = async (number: string) => {
    await until(() => numbers()[0] === number, `record ${number} on top, not ${numbers()[0]}`);
    await settle();
  };
  return {
    ...{ ...shown, place, other, change, notices, top, file, stages: session.stages },
    /** What the page asked for: only what is about views and trees. */
    asked: () =>
      backend.sent.map(({ op }) => op).filter((op) => op === 'view.open' || op.startsWith('stages.')),
    /** The newest chain that a view was opened with. `null`: all records. */
    chain: () => {
      const spec = backend.requests('view.open').at(-1)?.spec;
      return spec?.mode === 'filter' ? [...(spec.within ?? []), ...(spec.text ? [spec.text] : [])] : null;
    },
    /** The tree as the server has it. */
    tree: () => backend.server.stages.get(backend.server.file(file.info.id), []),
    goTo: async (number: number) => {
      session.goTo({ number });
      await top(String(number));
    },
    counted: () => until(() => place.count?.done === true, 'the end of the count'),
    history: async () => (await session.history()).map(({ text }) => text),
  };
}
const link = (text: string): StageFilter => ({ text });
const rest = (text: string): StageFilter => ({ text, rest: true });

// ------------------------------------------------------------- the actions

it('next stage keeps the records', async () => {
  const { session, stages, place, goTo, top, asked, counted, numbers, tree } = await show();
  await goTo(301);
  await session.setFilter(ODD);
  await top('302');
  await counted();
  const { windows, anchor, count } = place;
  const rows = numbers();
  const told: string[] = [];
  for (const topic of ['stages', 'filter']) session.on(topic, () => told.push(topic));
  place.current = { id: anchor?.id ?? '', key: '', path: [], kind: 'folded' };
  const { current } = place;
  const before = asked().length;

  expect(await stages.next()).toBe(true);
  await settle();
  expect(asked().slice(before)).toEqual(['stages.change']);
  expect(place).toMatchObject({ stage: 1, draft: '', isDraft: false, filter: { text: '' }, stageChanges: 1 });
  expect([place.windows, place.anchor, place.count, place.current]).toEqual([
    windows,
    anchor,
    count,
    current,
  ]);
  expect(numbers()).toEqual(rows);
  expect(stages.countOf(place, 1)).toBe(500);
  expect(place.stages).toEqual([{ id: 1, text: ODD }]);
  expect(tree()).toEqual(place.stages);
  expect(told).toEqual(expect.arrayContaining(['stages', 'filter']));

  // An empty bar makes none.
  expect(await stages.next()).toBe(false);
  expect(asked().slice(before)).toEqual(['stages.change']);
});

it('next stage applies what is typed', async () => {
  const { session, stages, place, asked, counted, chain, history } = await show();
  session.draftFilter(' odd == true ');
  expect(await stages.next()).toBe(true);
  expect(asked()).toEqual(['view.open', 'stages.change']);
  expect(place).toMatchObject({ stage: 1, draft: '', filter: { text: '' }, stages: [{ id: 1, text: ODD }] });
  expect(await history()).toEqual([ODD]);
  await counted();

  session.draftFilter('n >');
  expect(await stages.next()).toBe(false);
  expect(place).toMatchObject({ stage: 1, draft: 'n >', refused: { start: 3, end: 3 } });
  expect(place.stages).toHaveLength(1);
  expect(asked()).toEqual(['view.open', 'stages.change', 'view.open']);

  // Below the stage on the screen.
  session.draftFilter('n > 10');
  expect(await stages.next()).toBe(true);
  expect(place.stages.at(-1)).toEqual({ id: 2, parent: 1, text: 'n > 10' });
  expect(chain()).toEqual([link(ODD), 'n > 10']);
});

it('next stage twice is one stage', async () => {
  const { session, stages, place, top, tree } = await show();
  await session.setFilter(ODD);
  // Two presses before the first answer.
  await Promise.all([stages.next(), stages.next()]);
  await settle();
  expect(place).toMatchObject({ stage: 1, draft: '', filter: { text: '' } });
  await stages.show(null);
  await top('2');
  await session.setFilter(ODD);
  expect(await stages.next()).toBe(true);
  expect(place.stage).toBe(1);
  expect(tree()).toHaveLength(1);
});

it('a stage that cannot be made is told', async () => {
  const { session, stages, place, backend, notices } = await show();
  await session.setFilter(ODD);
  await settle();
  backend.reply = ({ op }) => (op === 'stages.change' ? failure('stage_refused', 'No room.') : undefined);
  expect(await stages.next()).toBe(false);
  expect(place).toMatchObject({ stage: null, draft: ODD, filter: { text: ODD }, stageChanges: 0 });
  expect(notices).toEqual(['No room.']);
});

it('what the user does while a stage is made stays', async () => {
  const { session, stages, place, backend, tree } = await show();
  await session.setFilter(ODD);
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const typed = stages.next();
  await until(() => backend.count('stages.change') === 1, 'the request');
  session.draftFilter('n > 1');
  backend.release();
  expect(await typed).toBe(true);
  expect(place).toMatchObject({ stage: 1, draft: 'n > 1', isDraft: true, filter: { text: '' } });

  // Another filter is applied before the stage is there: that one stays on the screen.
  await session.setFilter('n > 2');
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const late = stages.next();
  await until(() => backend.count('stages.change') === 2, 'the request');
  await session.setFilter('n > 3');
  backend.release();
  expect(await late).toBe(true);
  expect(place).toMatchObject({ stage: 1, draft: 'n > 3', filter: { text: 'n > 3' } });
  expect(place.stages).toEqual(tree());
  expect(tree()).toHaveLength(2);
});

it('next stage while views are opened', async () => {
  const { session, stages, place, backend, tree } = await show([add('n > 1')]);
  const hold = (op: string) => {
    backend.reply = (message) => (message.op === op ? 'hold' : undefined);
  };
  // The user goes to another stage before the new one is there.
  await session.setFilter(ODD);
  hold('stages.change');
  const late = stages.next();
  await until(() => backend.count('stages.change') === 1, 'the request');
  const went = stages.show(1);
  backend.release();
  expect(await late).toBe(true);
  await went;
  await settle();
  expect(place).toMatchObject({ stage: 1, opening: null, stages: [{ id: 1 }, { id: 2 }] });

  // The records are read again after a fault: the view that comes is that of the new stage.
  await stages.show(null);
  await session.setFilter('n > 899');
  await settle();
  place.isBroken = true;
  backend.sent.length = 0;
  hold('view.open');
  session.tryAgain();
  const made = stages.next();
  await until(() => tree().length === 3, 'the stage');
  await until(() => backend.count('view.open') === 2, 'both views');
  backend.release();
  expect(await made).toBe(true);
  await settle();
  expect(place).toMatchObject({ stage: 3, isBroken: false, draft: '', filter: { text: '' } });
  expect(place.count?.matched).toBe(100);

  // The user goes to another list before the filter is applied: no stage is made.
  session.draftFilter('n > 950');
  hold('view.open');
  const left = stages.next();
  session.activate(session.files[1] as FileTab);
  backend.release();
  expect(await left).toBe(false);
  await settle();
  expect(tree()).toHaveLength(3);
});

it('going back shows the place', async () => {
  const { session, stages, place, goTo, top, history } = await show();
  await goTo(101);
  await session.setFilter(ODD);
  await top('102');
  await stages.next();
  await goTo(502);
  await session.setFilter('n > 200');
  await stages.next();
  await goTo(802);
  await session.setFilter('n > 300');

  await stages.show(1);
  await top('502');
  expect(place).toMatchObject({ stage: 1, draft: '', isDraft: false, filter: { text: '' } });
  expect((await history())[0]).toBe('n > 300');
  await stages.show(null);
  await top('102');
  expect(place).toMatchObject({ stage: null, draft: '', filter: null });
  await stages.show(2);
  await top('802');
  await stages.show(1);
  await top('502');

  // The stage on the screen: only the bar is emptied.
  await session.setFilter('n > 600');
  await top('602');
  await stages.show(1);
  expect(place).toMatchObject({ stage: 1, draft: '', filter: { text: '' } });
  session.draftFilter('typed');
  await stages.show(1);
  expect(place).toMatchObject({ stage: 1, draft: '' });
});

it('a stage that is chosen while another one is opened wins', async () => {
  const { stages, place, backend, counted } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(1);
  await counted();
  const { windows } = place;
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  const first = stages.show(2);
  await stages.show(1); // back to the one that is there still
  backend.release();
  await first;
  await settle();
  expect(place).toMatchObject({ stage: 1, opening: null });
  expect(place.windows).toBe(windows);

  await stages.show(99);
  expect(place.stage).toBe(1);
});

it('a stage that cannot be opened leaves the old one', async () => {
  const { session, stages, place, backend, numbers, notices } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(1);
  await session.setFilter('n > 5');
  await settle();
  const rows = numbers();
  const { windows } = place;
  backend.reply = ({ op }) => (op === 'view.open' ? { ...failure('regex', 'No.'), link: 1 } : undefined);
  await stages.show(2);
  expect(place).toMatchObject({ windows, stage: 1, draft: 'n > 5', filter: { text: 'n > 5' } });
  expect(numbers()).toEqual(rows);
  expect(notices).toEqual(['No.']);
  // Nor is it edited.
  await stages.edit(2);
  expect(place).toMatchObject({ stage: 1, editing: null, draft: 'n > 5' });
});

it('the rest is made once', async () => {
  const { stages, place, asked, chain, counted, backend, tree } = await show([add(ODD)]);
  await stages.showRest(1);
  expect(place.stage).toBe(2);
  expect(tree()).toEqual([
    { id: 1, text: ODD },
    { id: 2, text: ODD, rest: true },
  ]);
  expect(asked()).toEqual(['stages.change', 'view.open']);
  expect(chain()).toEqual([rest(ODD)]);
  await counted();
  expect([place.count?.matched, stages.countOf(place, 2), place.stageChanges]).toEqual([500, 500, 1]);

  // The rest of a rest is the stage.
  await stages.showRest(2);
  expect(place.stage).toBe(1);
  backend.sent.length = 0;
  await stages.showRest(1);
  expect(place.stage).toBe(2);
  expect(asked()).toEqual(['view.open']);
});

// ----------------------------------------------------------------- editing

it('edit puts the filter into the bar', async () => {
  const { session, stages, place, asked, chain, counted, backend, history } = await show([
    ...[add(ODD), add('n > 100', 1), add('n > 200', 2)],
  ]);
  await stages.edit(2);
  expect(place).toMatchObject({ stage: 2, editing: 2, draft: 'n > 100', filter: { text: '' } });
  backend.sent.length = 0;
  await applyFilter(session, ' n > 899 ', 'enter');
  expect(asked()).toEqual(['stages.change', 'view.open']);
  expect(chain()).toEqual([link(ODD), link('n > 899')]);
  expect(place).toMatchObject({ stage: 2, editing: null, draft: '', isDraft: false, refused: null });
  await counted();
  expect([place.count?.matched, stages.countOf(place, 2)]).toEqual([50, 50]);
  expect((await history())[0]).toBe('n > 899');

  // The stages below have it too.
  await stages.edit(1);
  await session.enterFilter('odd == false');
  await stages.show(3);
  expect(chain()).toEqual([link('odd == false'), link('n > 899'), link('n > 200')]);

  // From a stage with a filter in the bar, and the same text again.
  await session.setFilter('n > 950');
  await stages.edit(3);
  expect(place).toMatchObject({ stage: 3, editing: 3, draft: 'n > 200', filter: { text: '' } });
  backend.sent.length = 0;
  expect(await session.enterFilter('n > 200')).toBe(true);
  expect(place).toMatchObject({ editing: null, draft: '' });
  expect(asked()).toEqual(['stages.change']);
});

it('a wrong edit changes nothing', async () => {
  const { session, stages, place, asked, notices, tree, backend } = await show([add(ODD), add('n > 1')]);
  await stages.edit(1);
  const [before, { windows }] = [structuredClone(tree()), place];
  backend.sent.length = 0;
  for (const [text, refused] of [
    ['  n >', { message: 'Expected a value after ">"', start: 5, end: 5 }],
    ['', { message: 'A stage needs a filter' }],
    ['n > 1', { message: 'There is a stage with this filter already' }],
  ] as const) {
    expect(await session.enterFilter(text)).toBe(false);
    expect(place.refused).toEqual(refused);
    expect(place).toMatchObject({ windows, stage: 1, editing: 1, draft: text });
  }
  expect(tree()).toEqual(before);
  expect(place.stages).toEqual(before);
  expect(notices).toEqual([]);
  expect(asked()).toEqual(['stages.change', 'stages.change', 'stages.change']);
  expect(place.stageChanges).toBe(0);

  // No answer about the filter.
  backend.reply = ({ op }) => (op === 'stages.change' ? failure('internal', 'Broken.') : undefined);
  expect(await session.enterFilter('n > 2')).toBe(false);
  expect(place).toMatchObject({ refused: null, editing: 1, draft: 'n > 2' });
  expect(notices).toEqual(['Broken.']);
});

it('Esc ends an edit', async () => {
  const { session, stages, place, asked, backend } = await show([add(ODD)]);
  for (const end of [
    () => session.callBackFilter(),
    () => applyFilter(session, ''), // the `×`
    () => stages.show(1),
  ]) {
    await stages.edit(1);
    session.draftFilter('n >');
    const { windows } = place;
    backend.sent.length = 0;
    await end();
    expect(place).toMatchObject({
      windows,
      stage: 1,
      editing: null,
      draft: '',
      isDraft: false,
      refused: null,
    });
    expect(asked()).toEqual([]);
  }
  stages.stopEditing();
  expect(place).toMatchObject({ stage: 1, editing: null });
});

it('a click while editing changes no stage', async () => {
  const { session, stages, place, backend, tree } = await show([add(ODD)]);
  await stages.edit(1);
  backend.sent.length = 0;
  await applyFilter(session, 'n == 1 or n == 3'); // from the history
  expect(place.draft).toBe('n == 1 or n == 3');
  await applyFilter(session, 'n < 900', true); // a suggestion with Shift
  expect(place.draft).toBe('(n == 1 or n == 3) and n < 900');
  await session.useCondition('n > 500', false); // "Filter by this"
  expect(place).toMatchObject({ draft: 'n > 500', editing: 1 });
  expect(await stages.next()).toBe(false);
  expect(backend.sent).toEqual([]);
  await applyFilter(session, place.draft, 'enter');
  expect(backend.requests('stages.change').map(({ change }) => change)).toEqual([edit(1, 'n > 500')]);
  expect(tree()).toEqual([{ id: 1, text: 'n > 500' }]);
});

it('what is typed while an edit is on its way stays', async () => {
  const { session, stages, place, backend, chain } = await show([add(ODD)]);
  await stages.edit(1);
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const refused = session.enterFilter('n >');
  session.draftFilter('n > 5');
  backend.release();
  expect(await refused).toBe(false);
  expect(place).toMatchObject({ draft: 'n > 5', refused: null, editing: 1 });

  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const taken = session.enterFilter('n > 5');
  session.draftFilter('n < 9');
  backend.release();
  expect(await taken).toBe(true);
  expect(place).toMatchObject({ draft: 'n < 9', isDraft: true, editing: null, filter: { text: '' } });
  expect(chain()).toEqual([link('n > 5')]);
});

it('an edit can be too much for a stage below', async () => {
  const patterns = (count: number) => new Array(count).fill('/1/').join(' or ');
  const tooMany = 'These stages have more than 100 regular expressions';
  const { session, stages, place, backend, notices, numbers } = await show([
    ...[add(patterns(60)), add(patterns(40), 1)],
  ]);
  await stages.show(2);
  await stages.edit(1);
  expect(await session.enterFilter(patterns(61))).toBe(true);
  await settle();
  const { windows } = place;
  const rows = numbers();
  await stages.show(2);
  expect(backend.requests('view.open').at(-1)?.spec).toMatchObject({ within: [{}, {}] });
  expect(place).toMatchObject({ windows, stage: 1, draft: '', refused: null });
  expect(numbers()).toEqual(rows);
  expect(notices).toEqual([tooMany]);

  // The stage that is edited can be the one: the edit is taken, its records are not there.
  await stages.show(null);
  await session.reload(place.file);
  await session.setFilter('n > 1');
  await stages.next();
  session.draftFilter(patterns(50));
  await stages.next();
  await session.setFilter(patterns(50));
  await stages.next();
  await settle();
  const last = place.stage as number;
  const old = place.windows;
  await stages.edit(last);
  expect(await session.enterFilter(patterns(51))).toBe(true);
  expect(place).toMatchObject({ stage: last, editing: null, draft: '', refused: null });
  expect([place.windows, session.notice]).toEqual([old, tooMany]);
  // What is on the screen are not the records of this stage.
  expect(stages.countOf(place, last)).toBeNull();
  backend.sent.length = 0;
  await stages.show(last);
  expect(backend.count('view.open')).toBe(1);
});

// ------------------------------------------------------ deleting and naming

it('deleting what is on the screen goes up', async () => {
  const { session, stages, place, goTo, top, notices, tree, chain, asked, backend } = await show([
    ...[add(ODD), add('n > 100', 1), add('n > 200', 2), add('n > 300', 3)],
  ]);
  await stages.show(1);
  await goTo(402);
  await stages.show(4);
  session.draftFilter('typed');
  await stages.remove(2);
  await top('402');
  expect(place).toMatchObject({
    stage: 1,
    draft: '',
    filter: { text: '' },
    stages: [{ id: 1 }],
    stageChanges: 1,
  });
  expect(chain()).toEqual([link(ODD)]);
  expect(notices).toEqual([]);
  // Another one than that on the screen.
  const { windows } = place;
  await stages.showRest(1);
  await stages.show(1);
  backend.sent.length = 0;
  await stages.remove(5);
  expect(place.stage).toBe(1);
  expect(asked()).toEqual(['stages.change']);
  await stages.remove(1);
  expect(place).toMatchObject({ stage: null, filter: null, stages: [] });
  expect(place.windows).not.toBe(windows);
  expect(tree()).toEqual([]);
  await stages.remove(1);
  expect(notices).toEqual([GONE]);
});

it('a place that is gone is left once', async () => {
  const { session, stages, place } = await show([add(ODD)]);
  await stages.show(1);
  session.draftFilter('n >');
  await session.enterFilter('n >');
  expect(place).toMatchObject({ stage: 1, draft: 'n >', refused: { start: 3, end: 3 } });
  // The bar of the stage goes with it, and no refusal stays below the empty one.
  await stages.remove(1);
  expect(place).toMatchObject({ stage: null, draft: '', refused: null });
});

it('the bar is filled only with what was asked', async () => {
  const { stages, place } = await show([add(ODD), add('n > 100', 1)]);
  await stages.edit(2);
  expect(place).toMatchObject({ stage: 2, editing: 2, draft: 'n > 100' });
  // As the session does when the view of another stage is there: it leaves this one, and
  // then writes what is to stand in the bar. Only the filter that the page put there goes.
  place.goTo(1);
  place.draft = 'n > 900';
  expect(place.draft).toBe('n > 900');
});

it('a stage gets a name', async () => {
  const { stages, place, asked, tree } = await show([add(ODD)]);
  await stages.rename(1, ' odd ones ');
  expect(tree()).toEqual([{ id: 1, name: 'odd ones', text: ODD }]);
  expect(place).toMatchObject({ stages: tree(), stage: null, stageChanges: 1 });
  // The dialog tells it.
  await expect(stages.rename(1, 'x'.repeat(65))).rejects.toMatchObject({ code: 'bad_name' });
  expect(place.stageChanges).toBe(1);
  await stages.rename(1, ' ');
  expect(tree()).toEqual([{ id: 1, text: ODD }]);
  expect(asked()).toEqual(['stages.change', 'stages.change', 'stages.change']);
});

it('an id means one stage', async () => {
  const { session, stages, place, goTo, counted } = await show();
  await session.setFilter(ODD);
  await stages.next();
  await session.setFilter('n > 100');
  await stages.next();
  await goTo(502);
  await counted();
  await stages.show(1);
  expect(stages.countOf(place, 2)).toBe(450);
  expect(place.left.get(2)?.anchor).not.toBeNull();
  await stages.remove(2);
  expect([place.left.has(2), place.stageCounts.has(2)]).toEqual([false, false]);
  await stages.showRest(1);
  expect(place.stage).toBe(3);
  await stages.show(1);
  await session.setFilter('n > 200');
  await stages.next();
  expect(place.stages.map(({ id }) => id)).toEqual([1, 3, 4]);
  expect(stages.countOf(place, 2)).toBeNull();
});

// -------------------------------------------------------------- other tabs

it('another tab changes the tree', async () => {
  const { stages, place, change, asked, notices, tree, chain, goTo, top, backend } = await show([add(ODD)]);
  await stages.show(1);
  await goTo(302);
  backend.sent.length = 0;
  await change(add('n > 100', 1));
  await change({ kind: 'rename', stage: 1, name: 'odd ones' });
  expect(place).toMatchObject({ stages: tree(), stage: 1, stageChanges: 0 });
  expect(asked()).toEqual([]);
  await stages.show(2);
  await goTo(502);

  backend.sent.length = 0;
  await change(edit(1, 'n > 0'));
  expect(asked()).toEqual(['view.open']);
  expect(chain()).toEqual([link('n > 0'), link('n > 100')]);
  await top('502');
  expect(notices).toEqual([]);

  await change(remove(2));
  expect(place).toMatchObject({ stage: 1, filter: { text: '' }, stages: tree() });
  expect(chain()).toEqual([link('n > 0')]);
  expect(notices).toEqual([gone('n > 100')]);
  await top('302');
  await change(remove(1));
  expect(place).toMatchObject({ stage: null, filter: null });
  expect(notices.at(-1)).toBe(gone('odd ones'));
});

it('another tab changes what is in the bar', async () => {
  const { session, stages, place, change, chain, notices } = await show([add(ODD), add('n > 100', 1)]);
  // A filter in the bar stays when the stage is read again.
  await stages.show(2);
  await session.setFilter('n < 900');
  await change(edit(1, 'n > 0'));
  expect(chain()).toEqual([link('n > 0'), link('n > 100'), 'n < 900']);
  expect(place).toMatchObject({ stage: 2, draft: 'n < 900', isDraft: false, filter: { text: 'n < 900' } });
  // The text of an edit, too.
  await stages.edit(2);
  session.draftFilter('n > 150');
  await change(edit(2, 'n > 120'));
  expect(chain()).toEqual([link('n > 0'), link('n > 120')]);
  expect(place).toMatchObject({ stage: 2, editing: 2, draft: 'n > 150' });
  expect(notices.splice(0)).toHaveLength(1);
  // The stage goes: what the user has typed stands in the bar and is not applied.
  await change(remove(2));
  expect(place).toMatchObject({ stage: 1, editing: null, draft: 'n > 150', isDraft: true });
  expect(place.filter?.text).toBe('');
  // The unchanged filter of the stage was nothing that anybody had typed.
  await stages.edit(1);
  await change(remove(1));
  expect(place).toMatchObject({ stage: null, editing: null, draft: '', filter: null });
  expect(notices).toHaveLength(2);
});

describe('a stage that was deleted is left, whatever becomes of the view above', () => {
  const TREE = [add(ODD), add('n > 100', 1)];
  /** On the second stage, and from now on no view is opened. */
  async function onSecond(filter = '') {
    const shown = await show(TREE);
    const { session, stages, backend, counted } = shown;
    await stages.show(2);
    if (filter) await session.setFilter(filter);
    await counted();
    await settle();
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    return shown;
  }
  /** The next filter is one in the first stage: `n > 5` is true of 497 odd numbers. */
  async function filters({ session, stages, place, chain, counted }: Awaited<ReturnType<typeof show>>) {
    expect(await session.setFilter('n > 5')).toBe(true);
    await counted();
    expect(chain()).toEqual([link(ODD), 'n > 5']);
    expect(place).toMatchObject({ stage: 1, count: { matched: 497 } });
    expect(await stages.next()).toBe(true);
    expect(place.stages.at(-1)).toMatchObject({ parent: 1, text: 'n > 5' });
  }

  it('the connection is lost', async () => {
    const shown = await onSecond();
    const { place, backend, change, counted } = shown;
    await change(remove(2));
    backend.lose();
    backend.release();
    await until(() => place.windows !== null && place.count?.matched === 500, 'the stage above');
    await counted();
    expect(place).toMatchObject({ stage: 1, stages: [{ id: 1 }] });
    await filters(shown);
  });

  it.each([
    ['another tab', (shown: Awaited<ReturnType<typeof show>>) => shown.change(remove(2)), 'n > 7'],
    ['this tab', ({ stages }: Awaited<ReturnType<typeof show>>) => stages.remove(2), ''],
  ])('Esc, after %s has deleted it', async (_, run, draft) => {
    const shown = await onSecond('n > 7');
    const { session, place, backend, counted, chain } = shown;
    const deleted = run(shown);
    await until(() => place.stages.length === 1, 'the tree');
    session.callBackFilter();
    expect(place).toMatchObject({ opening: { stage: 1 }, filter: { text: '' }, draft });
    backend.release();
    await deleted;
    await settle();
    await counted();
    expect(chain()).toEqual([link(ODD)]);
    expect(place).toMatchObject({ stage: 1, count: { matched: 500 }, draft });
    await filters(shown);
  });

  it('the view fails', async () => {
    const shown = await onSecond();
    const { session, stages, place, backend, change, notices, counted } = shown;
    backend.reply = ({ op }) => (op === 'view.open' ? failure('internal', 'Broken.') : undefined);
    await change(remove(2));
    expect(notices).toEqual([gone('n > 100'), 'Broken.']);
    expect(place).toMatchObject({ stage: 1, filter: { text: '' }, stages: [{ id: 1 }], opening: null });
    // The records on the screen are those of before. Nobody takes them for the stage above.
    expect(place.count?.cancelled).toBe(true);
    expect(stages.countOf(place, 1)).toBeNull();
    backend.reply = () => undefined;
    // "Search on", or `Enter` in the empty bar.
    session.tryAgain();
    await until(() => place.count?.matched === 500, 'the stage above');
    await counted();
    await filters(shown);
  });

  it('a filter that is entered before the view is there', async () => {
    const shown = await onSecond();
    const { session, place, backend, change, chain, counted } = shown;
    await change(remove(2));
    // One that is wrong leaves the user in the stage above, and the text in the bar.
    const wrong = session.setFilter('n >');
    backend.release();
    expect(await wrong).toBe(false);
    await settle();
    expect(place).toMatchObject({ stage: 1, draft: 'n >', refused: { start: 3 }, filter: { text: '' } });
    // The 450 records of the stage that is gone make room for those of this one.
    await until(() => place.count?.matched === 500, 'the stage above');
    expect(place).toMatchObject({ isBroken: false, draft: 'n >', refused: { start: 3 } });
    expect(await session.setFilter('n > 5')).toBe(true);
    await counted();
    expect(chain()).toEqual([link(ODD), 'n > 5']);
    expect(place).toMatchObject({ stage: 1, count: { matched: 497 } });
  });

  /** Lets the answers in one by one, in the order that the test wants. */
  function inOrder({ backend }: Awaited<ReturnType<typeof show>>) {
    const late: ServerMessage[] = [];
    backend.reply = () => undefined;
    backend.keepsBack = (message) => {
      const isView = 'view' in message && typeof message.view === 'object';
      return (
        (isView || ('re' in message && 'ev' in message && message.ev === 'error')) && late.push(message) > 0
      );
    };
    return {
      waiting: (count: number) => until(() => late.length === count, `${count} answers`),
      give: async (at = 0) => {
        backend.push(late.splice(at, 1)[0] as ServerMessage);
        await settle();
      },
      free: () => {
        backend.keepsBack = () => false;
        for (const message of late.splice(0)) backend.push(message);
      },
    };
  }

  it.each([
    ['another tab', (shown: Awaited<ReturnType<typeof show>>) => shown.change(remove(2))],
    ['this tab', ({ stages }: Awaited<ReturnType<typeof show>>) => void stages.remove(2)],
  ])('Enter, Esc and Enter, after %s has deleted it', async (_, run) => {
    const shown = await onSecond();
    const { session, place, chain } = shown;
    const answers = inOrder(shown);
    run(shown);
    await answers.waiting(1);
    expect(place.stage).toBe(1); // at once
    const first = session.setFilter('n > 9');
    session.callBackFilter();
    const second = session.setFilter('n > 5');
    await answers.waiting(3);
    for (let answer = 0; answer < 3; answer++) await answers.give();
    answers.free();
    expect([await first, await second]).toEqual([false, true]);
    expect(chain()).toEqual([link(ODD), 'n > 5']);
    expect(place).toMatchObject({ stage: 1, count: { matched: 497 }, isBroken: false });
    await filters(shown);
  });

  it('the answers overtake each other', async () => {
    const shown = await onSecond();
    const { session, stages, place, change } = shown;
    const answers = inOrder(shown);
    await change(remove(2));
    const wrong = session.setFilter('n >');
    await answers.waiting(2);
    await answers.give(1);
    expect(await wrong).toBe(false);
    const right = session.setFilter('n > 5');
    await answers.waiting(2);
    await answers.give(1);
    await answers.give();
    answers.free();
    expect(await right).toBe(true);
    expect(place).toMatchObject({ stage: 1, filter: { text: 'n > 5' }, count: { matched: 497 } });
    expect(stages.countOf(place, 1)).toBeNull();
    await filters(shown);
  });

  it.each([
    ['a stage is deleted', 2, remove(2), 'n >', [link(ODD)], 500],
    ['the only stage is deleted', 1, remove(1), 'n >', [], null],
    ['a filter is another one', 2, edit(2, 'n > 900'), 'n >', [link(ODD), link('n > 900')], 50],
    ['a filter is another one, and Esc', 2, edit(2, 'n > 900'), 'n > 5', [link(ODD), link('n > 900')], 50],
  ])('old records do not pass for right: %s', async (_, stage, step, typed, within, matched) => {
    const shown = await onSecond();
    const { session, stages, place, change, chain, backend } = shown;
    backend.reply = () => undefined;
    await stages.show(stage);
    await settle();
    const { windows } = place;
    const answers = inOrder(shown);
    const broken: boolean[] = [];
    session.on('filter', () => place.isBroken && broken.push(true));
    await change(step);
    expect(place.count?.cancelled).toBe(true); // at once
    const entered = session.setFilter(typed);
    await answers.waiting(2);
    await answers.give();
    if (typed !== 'n >') session.callBackFilter();
    await answers.give();
    answers.free();
    expect(await entered).toBe(false);
    // Nobody has to ask for them, and nothing went wrong.
    await until(() => place.windows !== windows, 'the right records');
    await settle();
    expect(broken).toEqual([]);
    expect(chain() ?? []).toEqual(within);
    expect(place).toMatchObject({
      isBroken: false,
      stage: stage === 2 && within.length === 2 ? 2 : place.stage,
    });
    expect(place.count?.matched ?? null).toBe(matched);
    expect(place.count?.cancelled).toBeUndefined();
  });

  it('a good filter on its way is no fault', async () => {
    const shown = await onSecond();
    const { session, place, change, chain } = shown;
    const answers = inOrder(shown);
    const broken: boolean[] = [];
    session.on('filter', () => place.isBroken && broken.push(true));
    await change(edit(2, 'n > 900'));
    const entered = session.setFilter('n > 950');
    await answers.waiting(2);
    await answers.give();
    expect(place).toMatchObject({
      isBroken: false,
      opening: { text: 'n > 950' },
      count: { cancelled: true },
    });
    await answers.give();
    answers.free();
    expect(await entered).toBe(true);
    await settle();
    expect(broken).toEqual([]);
    expect(chain()).toEqual([link(ODD), link('n > 900'), 'n > 950']);
    expect(place).toMatchObject({ isBroken: false, count: { matched: 25, done: true } });
  });

  it('a filter that fails is a fault when the right view fails, too', async () => {
    const shown = await onSecond();
    const { session, place, backend, change } = shown;
    await change(remove(2));
    const wrong = session.setFilter('n >');
    backend.release();
    backend.reply = ({ op }) => (op === 'view.open' ? failure('internal', 'Broken.') : undefined);
    expect(await wrong).toBe(false);
    await until(() => place.isBroken, 'the fault');
    expect(place).toMatchObject({ stage: 1, opening: null, count: { cancelled: true } });
    const asked = backend.count('view.open');
    await settle();
    expect(backend.count('view.open')).toBe(asked); // not again and again
  });

  it('a view that "Show in context" has asked for does not come', async () => {
    const shown = await onSecond();
    const { session, place, backend, change, counted } = shown;
    const context = session.showInContext(shown.line(0));
    await change(remove(2));
    const wrong = session.setFilter('n >');
    backend.release();
    await Promise.all([context, wrong]);
    await until(() => place.count?.matched === 500, 'the stage above');
    await counted();
    expect(place).toMatchObject({ stage: 1, isBroken: false, draft: 'n >' });
  });

  it('what is typed on the way to another stage stays', async () => {
    const { session, stages, place, backend, change } = await onSecond();
    const went = stages.show(null);
    session.draftFilter('n > 5');
    await change(remove(2));
    backend.release();
    await went;
    await settle();
    expect(place).toMatchObject({ stage: null, filter: null, draft: 'n > 5' });
  });

  it('an old view is stopped, and says nothing more', async () => {
    const shown = await onSecond();
    const { stages, place, backend, change } = shown;
    const answers = inOrder(shown);
    const stopCount = vi.fn();
    place.stopCount = stopCount;
    const { count } = place;
    await change(edit(1, 'n > 10'));
    expect(stopCount).toHaveBeenCalledTimes(1);
    // One that was on its way.
    backend.push({ ...count, ev: 'view.count' });
    expect(place.count).toMatchObject({ matched: 0, done: false, cancelled: true });
    expect(stages.countOf(place, 2)).toBeNull();
    // Another change: the first view is not wanted any more, and the next one is on its way.
    await change(edit(1, 'n > 899'));
    await answers.waiting(2);
    await answers.give();
    expect(place).toMatchObject({ isBroken: false, opening: { stage: 2 } });
    await answers.give();
    answers.free();
    expect(place).toMatchObject({ isBroken: false, opening: null, count: { matched: 100, done: true } });
  });

  it('what is typed while this tab deletes it stays', async () => {
    for (const enter of [false, true]) {
      const { session, stages, place, backend, notices } = await onSecond();
      session.draftFilter(enter ? 'n > 9' : 'n > 1');
      backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
      const deleted = stages.remove(2);
      if (enter) backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      const entered = enter ? session.setFilter('n > 9') : session.draftFilter('n > 9');
      backend.release();
      await Promise.all([deleted, entered]);
      await settle();
      expect(place).toMatchObject({ stage: 1, draft: 'n > 9', isDraft: true, filter: { text: '' } });
      expect(notices.length).toBe(enter ? 1 : 0); // "Press Enter to apply it"
    }
  });

  it('that one is deleted, too', async () => {
    const shown = await onSecond();
    const { session, place, backend, change, counted, chain } = shown;
    session.draftFilter('n > 9');
    await change(remove(2));
    await change(edit(1, 'n > 1'));
    await change({ kind: 'rename', stage: 1, name: 'x' });
    expect(place).toMatchObject({ opening: { stage: 1 }, draft: 'n > 9' });
    await change(remove(1));
    backend.release();
    await until(() => place.stage === null && place.windows?.view.records === 1_000, 'all records');
    await settle();
    expect(chain()).toBeNull();
    expect(place).toMatchObject({ filter: null, count: null, draft: 'n > 9', stages: [] });
    await session.setFilter('n > 9');
    await counted();
    expect(place.count?.matched).toBe(990);
  });

  it('Enter in the empty bar opens it', async () => {
    const { session, place, backend, change } = await onSecond();
    backend.reply = ({ op }) => (op === 'view.open' ? failure('internal', 'Broken.') : undefined);
    await change(remove(2));
    backend.reply = () => undefined;
    expect(await session.setFilter('')).toBe(true);
    await until(() => place.count?.matched === 500, 'the stage above');
  });

  it('the file is read again', async () => {
    const shown = await onSecond();
    const { session, place, backend, change, counted } = shown;
    await change(remove(2));
    // The view of the stage above is not there yet.
    await session.reload(place.file);
    backend.release();
    await until(() => place.windows !== null && place.count !== null, 'the view');
    await counted();
    expect(place).toMatchObject({ stage: 1, count: { matched: 500 } });
    await filters(shown);
  });

  it('another stage was on its way, and does not open', async () => {
    const shown = await onSecond();
    const { stages, place, backend, change, notices } = shown;
    const top = stages.show(null);
    await change(remove(2));
    // The user has left it already.
    expect(notices).toEqual([]);
    expect(place).toMatchObject({ stage: 1, opening: { stage: null } });
    backend.lose();
    await top;
    backend.release();
    await until(() => place.windows !== null && place.count?.matched === 500, 'the stage above');
    await filters(shown);
  });
});

it('whatever happens, the next filter is one in a stage that is there', async () => {
  let seed = 1;
  const random = (below: number) => {
    seed = (seed * 48_271) % 2_147_483_647;
    return seed % below;
  };
  const texts = [ODD, 'n > 100', 'n > 200', 'n >', '"9"'];
  const text = () => texts[random(texts.length)] as string;
  const { session, stages, place, backend, change, tree, chain, counted } = await show();
  const id = () => tree()[random(tree().length || 1)]?.id ?? 1;
  const steps: (() => unknown)[] = [
    ...[
      () => session.setFilter(text()),
      () => session.setFilter(''),
      () => stages.next(),
      () => stages.next(),
    ],
    ...[() => stages.show(id()), () => stages.show(null), () => stages.showRest(id())],
    ...[() => stages.edit(id()), () => session.enterFilter(text()), () => session.callBackFilter()],
    ...[() => stages.remove(id()), () => change(remove(id())), () => change(remove(place.stage ?? 1))],
    ...[() => change(edit(id(), text())), () => change(add(text(), id())), () => session.reload(place.file)],
    ...[() => backend.lose(), () => session.draftFilter(text())],
  ];
  for (let round = 0; round < 40; round++) {
    backend.reply = ({ op }) => {
      if (op !== 'view.open') return undefined;
      return [undefined, 'hold' as const, failure('internal', 'Broken.')][random(3)];
    };
    const running: unknown[] = [];
    const done: string[] = [];
    for (let step = 0; step < 5; step++) {
      const at = random(steps.length);
      done.push(String(steps[at]).replace('() => ', ''));
      running.push(Promise.resolve(steps[at]?.()).catch(() => {}));
      for (let turn = random(4); turn > 0; turn--) await new Promise((resolve) => setTimeout(resolve));
    }
    backend.release();
    await Promise.all(running);
    await until(() => session.client.state === 'open' && !place.opening, 'an end');
    await settle();
    const name = `${round}: ${done.join('; ')}`;
    expect(place.stages, name).toEqual(tree());
    expect(place.stage === null || tree().some((stage) => stage.id === place.stage), name).toBe(true);
    if (place.editing !== null) stages.stopEditing();
    // A new filter each time, so a view is opened.
    const filter = `n >= ${round}`;
    expect(await session.setFilter(filter), name).toBe(true);
    await counted();
    const within = chainOf(tree(), place.stage);
    expect(chain(), name).toEqual([...within, filter]);
  }
}, 20_000);

it('the newest click wins, also without a view', async () => {
  const { session, stages, place, backend, counted } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(1);
  for (const filter of ['n > 5', '']) {
    await session.setFilter(filter);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    await session.reload(place.file);
    expect(place.windows).toBeNull();
    const clicks = [stages.show(2), stages.show(1)];
    backend.release();
    await Promise.all(clicks);
    await settle();
    await counted();
    expect(place).toMatchObject({ stage: 1, draft: '', filter: { text: '' }, count: { matched: 500 } });
  }
});

it('a stage that is edited here and there', async () => {
  const { session, stages, place, change, notices, tree } = await show([add(ODD)]);
  const told = 'The filter of this stage was changed in another tab';
  await stages.edit(1);
  // Nothing was typed: the bar has the new filter, and `Enter` does not put the old one back.
  await change(edit(1, 'n > 1'));
  expect(place).toMatchObject({ editing: 1, draft: 'n > 1' });
  expect(notices).toEqual([told]);
  await session.enterFilter(place.draft);
  expect(tree()).toEqual([{ id: 1, text: 'n > 1' }]);
  // What was typed stays, and the user knows of the other change before `Enter`.
  await stages.edit(1);
  session.draftFilter('n > 2');
  await change(edit(1, 'n > 3'));
  expect(place).toMatchObject({ editing: 1, draft: 'n > 2' });
  expect(notices).toEqual([told, told]);
  // A name is no other filter.
  await change({ kind: 'rename', stage: 1, name: 'x' });
  expect(notices).toHaveLength(2);
  await session.enterFilter(place.draft);
  expect(tree()[0]?.text).toBe('n > 2');
  expect(notices).toHaveLength(2);
});

it('next stage opens a view when the records are old ones', async () => {
  const { session, stages, place, backend, change, chain, counted } = await show([add(ODD)]);
  await stages.show(1);
  await session.setFilter('n > 5');
  backend.reply = ({ op }) => (op === 'view.open' ? failure('internal', 'Broken.') : undefined);
  await change(edit(1, 'n > 899'));
  backend.reply = () => undefined;
  expect(place).toMatchObject({ stage: 1, isDraft: false, filter: { text: 'n > 5' } });
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const before = backend.count('stages.change');
  const made = stages.next();
  await until(() => backend.count('stages.change') > before, 'the request');
  session.draftFilter('n < 950'); // stays
  backend.release();
  expect(await made).toBe(true);
  await counted();
  expect(chain()).toEqual([link('n > 899'), link('n > 5')]);
  expect(place).toMatchObject({ stage: 2, draft: 'n < 950', count: { matched: 100 } });
});

it('a filter that is left behind becomes no stage', async () => {
  const { session, stages, place, backend } = await show([add(ODD)]);
  await session.setFilter('n > 5');
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  const went = stages.show(1);
  expect(await stages.next()).toBe(false);
  backend.release();
  await went;
  expect(place).toMatchObject({ stage: 1, stages: [{ id: 1 }] });
  expect(backend.count('stages.change')).toBe(0);
});

it('a list that the user has left is not edited', async () => {
  const { session, stages, place, backend } = await show([add(ODD)]);
  await stages.show(1);
  await session.setFilter('n > 5');
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  const edited = stages.edit(1);
  session.activate(session.files[1] as FileTab);
  backend.release();
  await edited;
  expect(place).toMatchObject({ stage: 1, editing: null, draft: '' });
});

it('an answer for a file that is closed changes nothing', async () => {
  const { session, stages, place, backend } = await show([add(ODD)]);
  const { stages: before } = place;
  // The answers come after the file has gone.
  backend.keepsBack = (message) => 'stages' in message;
  const renamed = stages.rename(1, 'x');
  place.areStagesKnown = false;
  const loaded = stages.load(place);
  await settle();
  await session.close(place.file);
  backend.letIn();
  await Promise.all([renamed, loaded]);
  expect(place.stages).toBe(before);
});

it('a change is something that the user does', async () => {
  const { session, stages, place, backend } = await show([add('n > 1')]);
  await session.setFilter(ODD);
  await settle();
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const running: Promise<unknown>[] = [];
  for (const run of [() => stages.rename(1, 'x'), () => stages.next()]) {
    place.file.isMoved = false;
    running.push(run());
    // Before the answer: a session that is opened now must not move what the user is at.
    expect(place.file.isMoved).toBe(true);
  }
  backend.release();
  await Promise.all(running);
});

describe('what is typed while an action waits stays in the bar', () => {
  /** Holds one kind of request back, runs the action, types, and lets go. */
  async function typing(
    shown: Awaited<ReturnType<typeof show>>,
    op: string,
    run: () => Promise<unknown>,
    type: () => unknown,
  ) {
    const { backend } = shown;
    const before = backend.count(op as 'view.open');
    backend.reply = (message) => (message.op === op ? 'hold' : undefined);
    const running = run();
    await until(() => backend.count(op as 'view.open') > before, 'the request');
    const typed = type();
    backend.release();
    await Promise.all([running, typed]);
    await settle();
  }

  it('next stage', async () => {
    const shown = await show([add(ODD)]);
    const { session, stages, place } = shown;
    await stages.show(1);
    session.draftFilter('n > 300');
    await typing(
      shown,
      'view.open',
      () => stages.next(),
      () => session.draftFilter('n < 400'),
    );
    expect(place.stages.at(-1)).toEqual({ id: 2, parent: 1, text: 'n > 300' });
    expect(place).toMatchObject({ stage: 2, draft: 'n < 400', isDraft: true, filter: { text: '' } });
    // The same when the records have to be read for it.
    session.draftFilter('n > 500');
    await session.setFilter('n > 500');
    place.isBroken = true;
    session.tryAgain();
    await typing(
      shown,
      'stages.change',
      () => stages.next(),
      () => session.draftFilter('n < 600'),
    );
    expect(place).toMatchObject({ stage: 3, draft: 'n < 600', filter: { text: '' } });
  });

  it('edit', async () => {
    const shown = await show([add(ODD), add('n > 100', 1)]);
    const { session, stages, place, tree } = shown;
    for (const from of [null, 2]) {
      await stages.show(from);
      await session.setFilter('n > 5');
      await typing(
        shown,
        'view.open',
        () => stages.edit(2),
        () => session.draftFilter('n > 700'),
      );
      expect(place).toMatchObject({ stage: 2, editing: 2, draft: 'n > 700', filter: { text: '' } });
      stages.stopEditing();
    }
    await stages.edit(2);
    expect(place.draft).toBe('n > 100');
    expect(tree()[1]?.text).toBe('n > 100');
  });

  it('the rest', async () => {
    for (const enter of [true, false]) {
      const shown = await show([add(ODD)]);
      const { session, stages, place } = shown;
      await stages.show(1);
      await typing(
        shown,
        'stages.change',
        () => stages.showRest(1),
        () => (enter ? session.setFilter('n > 9') : session.draftFilter('n > 9')),
      );
      expect(place).toMatchObject({ stage: 2, draft: 'n > 9', isDraft: true, filter: { text: '' } });
    }
    // What stood there before is left behind.
    const shown = await show([add(ODD)]);
    const { session, stages, place } = shown;
    await session.setFilter('n > 9');
    await typing(
      shown,
      'stages.change',
      () => stages.showRest(1),
      () => {},
    );
    expect(place).toMatchObject({ stage: 2, draft: '' });
  });
});

it('a stage that this tab has deleted itself, and never heard of it', async () => {
  const deletes = async (made: StageChange[], shownStage: number, gone: number, meanwhile?: StageChange) => {
    const { stages, place, backend, change, notices, tree } = await show(made);
    await stages.show(shownStage);
    // The server does it, and the answer is lost with the connection.
    backend.keepsBack = (message) => 'stages' in message;
    const deleted = stages.remove(gone);
    await until(() => !tree().some(({ id }) => id === gone), 'the deletion');
    await settle();
    backend.lose();
    await deleted;
    backend.keepsBack = () => false;
    if (meanwhile) await change(meanwhile);
    await until(() => JSON.stringify(place.stages) === JSON.stringify(tree()), 'the new tree');
    await until(() => place.windows !== null && !place.opening, 'the view');
    await settle();
    return { ...{ place, stages, change }, notices: notices.splice(0) };
  };
  const lost = common.connectionLost;
  // The one on the screen lies below it; and it was the only one.
  const above = await deletes([add(ODD), add('n > 100', 1), add('n > 200', 2)], 3, 2);
  expect(above.notices).toEqual([lost]);
  expect(above.place.stage).toBe(1);
  expect((await deletes([add(ODD)], 1, 1)).notices).toEqual([lost]);
  // Another tab has deleted another one.
  const theirs = await deletes([add(ODD), add('n > 100'), add('n > 200')], 2, 1, remove(2));
  expect(theirs.notices).toEqual([lost, gone('n > 100')]);
});

it('a deletion that never reached the server is forgotten', async () => {
  const { stages, place, backend, change, notices } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(2);
  /** Loses the connection, and waits for the next one. */
  const lose = async (meanwhile?: StageChange) => {
    const asked = backend.count('stages.get');
    backend.lose();
    if (meanwhile) await change(meanwhile);
    backend.reply = () => undefined;
    await until(() => backend.count('stages.get') > asked, 'the next connection');
    await until(() => place.windows !== null && !place.opening, 'the view');
    await settle();
  };
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const deleted = stages.remove(2);
  await lose();
  await deleted;
  expect(place).toMatchObject({ stage: 2, stages: [{ id: 1 }, { id: 2 }] });
  notices.length = 0;
  // Now it was another tab.
  await lose(remove(2));
  expect(place.stage).toBe(1);
  expect(notices).toEqual([gone('n > 100')]);
});

describe('a bar filter that is too much for an edited chain', () => {
  const patterns = (count: number) => new Array(count).fill('/1/').join(' or ');
  it.each([
    ['the stage on the screen', 1, 1, [add(patterns(40))]],
    ['a stage above it', 2, 1, [add(patterns(40)), add('n > 1', 1)]],
  ])('%s is edited elsewhere', async (_, shownStage, edited, made) => {
    const { session, stages, place, backend, change, counted } = await show(made);
    await stages.show(shownStage);
    expect(await session.setFilter(patterns(50))).toBe(true);
    await counted();
    await change(edit(edited, patterns(60)));
    await until(() => place.isBroken, 'the fault');
    const asked = backend.count('view.open');
    // Longer than the page waits before it looks again.
    await new Promise((resolve) => setTimeout(resolve, 100));
    await settle();
    expect(backend.count('view.open')).toBe(asked);
    const tooMany = { message: 'These stages have more than 100 regular expressions' };
    expect(place).toMatchObject({ stage: shownStage, refused: tooMany, draft: patterns(50) });
    // Without that filter it goes.
    expect(await session.setFilter('')).toBe(true);
    await counted();
    expect(place).toMatchObject({ isBroken: false, filter: { text: '' }, count: { done: true } });
  });
});

describe('typed text stays when the tree changes on the way', () => {
  const TREE = [add(ODD), add('n > 100', 1), add('n > 200', 2)];
  /** Runs an action, types when its view was asked for, changes the tree, and lets all in. */
  async function onTheWay(
    run: (shown: Awaited<ReturnType<typeof show>>) => Promise<unknown>,
    step: StageChange | null,
    typed: readonly string[] = ['n < 400'],
    from: number | null = null,
  ) {
    const shown = await show(TREE);
    const { session, stages, backend, change } = shown;
    if (from !== null) await stages.show(from);
    session.draftFilter('n > 1');
    if (from !== null) await session.setFilter('n > 1');
    await settle();
    const before = backend.count('view.open');
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const running = run(shown);
    await until(() => backend.count('view.open') > before, 'the view');
    for (const text of typed) session.draftFilter(text);
    if (step) await change(step);
    backend.release();
    await running;
    await until(() => shown.place.opening === null, 'the end');
    await settle();
    return shown;
  }
  const draft = 'n < 400';

  it('edit, show, and the rest, with an edit elsewhere', async () => {
    const edited = await onTheWay(({ stages }) => stages.edit(2), edit(1, 'n > 0'));
    // It is still the stage that the user wants to edit.
    expect(edited.place).toMatchObject({ stage: 2, editing: 2, draft, filter: { text: '' } });
    const gone = await onTheWay(({ stages }) => stages.show(2), edit(1, 'n > 0'));
    expect(gone.place).toMatchObject({ stage: 2, editing: null, draft });
    const others = await onTheWay(({ stages }) => stages.showRest(2), edit(1, 'n > 0'));
    expect(others.place).toMatchObject({ stage: 4, draft });
    expect(others.chain()).toEqual([link('n > 0'), rest('n > 100')]);
  });

  it('next stage, with an edit elsewhere', async () => {
    const { place, tree } = await onTheWay(
      async ({ session, stages }) => {
        session.draftFilter('n > 7');
        return stages.next();
      },
      edit(1, 'n > 0'),
      [draft],
      1,
    );
    expect(place).toMatchObject({ draft, stages: tree() });
  });

  it('edit, and the stage is deleted elsewhere', async () => {
    const { place, notices } = await onTheWay(({ stages }) => stages.edit(3), remove(3));
    expect(place).toMatchObject({ stage: 2, editing: null, draft, filter: { text: '' } });
    expect(notices).toEqual([gone('n > 200')]);
  });

  it('edit, and the stage is deleted here', async () => {
    const { place } = await onTheWay(async ({ stages, session, backend }) => {
      const running = [stages.edit(3), stages.remove(3)];
      session.draftFilter(draft);
      await until(() => backend.count('view.open') === 2, 'the view above');
      backend.release();
      return Promise.all(running);
    }, null);
    expect(place).toMatchObject({ stage: 2, editing: null, draft });
  });

  it('what stood there before goes, and what was deleted stays away', async () => {
    const nothing = await onTheWay(({ stages }) => stages.show(2), edit(1, 'n > 0'), []);
    expect(nothing.place).toMatchObject({ stage: 2, draft: '' });
    const filled = await onTheWay(({ stages }) => stages.edit(2), edit(1, 'n > 0'), []);
    expect(filled.place).toMatchObject({ editing: 2, draft: 'n > 100' });
    const emptied = await onTheWay(({ stages }) => stages.edit(2), edit(1, 'n > 0'), [draft, '']);
    expect(emptied.place).toMatchObject({ editing: 2, draft: '' });
    const here = await onTheWay(({ stages }) => stages.edit(2), null, [draft, ''], 2);
    expect(here.place).toMatchObject({ editing: 2, draft: '' });
  });

  it('a filter that is entered on the way, with the text of before', async () => {
    const { place } = await onTheWay(
      async ({ stages, session, change }) => {
        const went = stages.show(2);
        const entered = session.setFilter('n > 1');
        await change(edit(1, 'n > 0'));
        return Promise.all([went, entered]);
      },
      null,
      [],
    );
    expect(place).toMatchObject({ stage: 2, draft: 'n > 1' });
  });
});

describe('the newer of two views is there first, and the user goes on', () => {
  /** `edit` waits for the older view, and the newer one is on the screen. */
  async function waiting() {
    const shown = await show([add(ODD), add('n > 100', 1)]);
    const { stages, place, backend, change } = shown;
    const late: ServerMessage[] = [];
    backend.keepsBack = (message) =>
      'view' in message && typeof message.view === 'object' && late.push(message) > 0;
    const edited = stages.edit(2);
    await until(() => late.length === 1, 'the first view');
    await change(edit(1, 'n > 0'));
    await until(() => late.length === 2, 'the second view');
    backend.keepsBack = () => false;
    backend.push(late[1] as ServerMessage);
    await settle();
    expect(place).toMatchObject({ stage: 2, editing: null, draft: '' });
    const end = async () => {
      backend.push(late[0] as ServerMessage);
      await edited;
      await settle();
    };
    return { ...shown, end };
  }

  it('nothing is typed', async () => {
    const { place, end } = await waiting();
    await end();
    expect(place).toMatchObject({ stage: 2, editing: 2, draft: 'n > 100' });
  });

  it('a text is typed', async () => {
    const { session, place, end } = await waiting();
    session.draftFilter('n < 400');
    await end();
    expect(place).toMatchObject({ stage: 2, editing: 2, draft: 'n < 400', filter: { text: '' } });
  });

  it('a text is typed and deleted', async () => {
    const { session, place, end } = await waiting();
    for (const text of ['n', '']) session.draftFilter(text);
    await end();
    expect(place).toMatchObject({ stage: 2, editing: 2, draft: '' });
  });

  it('a filter is applied', async () => {
    const { session, place, end, counted } = await waiting();
    expect(await session.setFilter('n < 400')).toBe(true);
    await end();
    await counted();
    // The user has gone on: the stage is not edited.
    expect(place).toMatchObject({ stage: 2, editing: null, draft: 'n < 400', isDraft: false });
    expect(place).toMatchObject({ filter: { text: 'n < 400' }, count: { matched: 299 } });
  });

  it('a filter is on its way', async () => {
    const { session, place, backend, end } = await waiting();
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const entered = session.setFilter('n < 400');
    await end();
    expect(place).toMatchObject({ editing: null, draft: 'n < 400' });
    backend.release();
    expect(await entered).toBe(true);
    expect(place).toMatchObject({ stage: 2, editing: null, draft: 'n < 400', filter: { text: 'n < 400' } });
  });
});

describe('the text of before is typed again', () => {
  /** Holds the change of the tree back, and types another text and the old one. */
  async function again(
    shown: Awaited<ReturnType<typeof show>>,
    run: () => Promise<unknown>,
    text = 'n > 300',
  ) {
    const { session, backend } = shown;
    const before = backend.count('stages.change');
    backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
    const running = run();
    await until(() => backend.count('stages.change') > before, 'the request');
    for (const typed of ['n > 30', text]) session.draftFilter(typed);
    backend.release();
    await running;
    await settle();
  }

  it('while the rest is made', async () => {
    const shown = await show([add(ODD)]);
    shown.session.draftFilter('n > 300');
    await again(shown, () => shown.stages.showRest(1));
    expect(shown.place).toMatchObject({ stage: 2, draft: 'n > 300', isDraft: true });
  });

  it('while the next stage is made', async () => {
    for (const isOld of [false, true]) {
      const shown = await show([add(ODD)]);
      const { session, stages, place, backend, change } = shown;
      await stages.show(1);
      await session.setFilter('n > 300');
      if (isOld) {
        backend.reply = ({ op }) => (op === 'view.open' ? failure('internal', 'Broken.') : undefined);
        await change(edit(1, 'n > 0'));
      }
      await again(shown, () => stages.next());
      expect(place).toMatchObject({ stage: 2, draft: 'n > 300', isDraft: true, filter: { text: '' } });
      expect(place.isBroken).toBe(false);
    }
  });

  it('while the stage on the screen is deleted', async () => {
    const shown = await show([add(ODD)]);
    await shown.stages.show(1);
    shown.session.draftFilter('n > 300');
    await again(shown, () => shown.stages.remove(1));
    expect(shown.place).toMatchObject({ stage: null, draft: 'n > 300', isDraft: true });
  });

  it('while another tab changes or deletes the stage that is edited', async () => {
    const told = [`The filter of this stage was changed in another tab`, gone(ODD)];
    for (const [at, step] of [edit(1, 'n > 1'), remove(1)].entries()) {
      const { session, stages, place, change, notices } = await show([add(ODD)]);
      await stages.edit(1);
      for (const text of ['odd', ODD]) session.draftFilter(text);
      await change(step);
      expect(place).toMatchObject({ stage: at === 0 ? 1 : null, draft: ODD, isDraft: true });
      expect(notices).toEqual([told[at]]);
    }
  });

  it('while the stage is edited', async () => {
    const shown = await show([add(ODD)]);
    const { session, stages, place } = shown;
    await stages.edit(1);
    await again(shown, () => session.enterFilter('n > 300'));
    expect(place).toMatchObject({ stage: 1, editing: null, draft: 'n > 300', isDraft: true });
  });
});

it('"Show in context" leaves a draft behind, also after other ways', async () => {
  const shown = await show([add(ODD), add('n > 100', 1)]);
  const { session, stages, place } = shown;
  await stages.show(1);
  await stages.show(2);
  await settle();
  session.draftFilter('n < 400');
  await session.showInContext(shown.line(0));
  expect(place).toMatchObject({ stage: 1, draft: '', filter: { text: '' } });
});

it('the filter of a stage is entered on the way to another one', async () => {
  const { session, stages, place, backend } = await show([add(ODD), add('n > 100')]);
  await stages.edit(1);
  session.callBackFilter();
  const late: ServerMessage[] = [];
  backend.keepsBack = (message) =>
    'view' in message && typeof message.view === 'object' && late.push(message) > 0;
  const went = stages.show(2);
  const entered = session.setFilter(ODD);
  await until(() => late.length === 2, 'both views');
  backend.keepsBack = () => false;
  for (const message of late) {
    backend.push(message);
    await settle();
  }
  await went;
  expect(await entered).toBe(true);
  expect(place).toMatchObject({ stage: 2, draft: ODD, isDraft: false, filter: { text: ODD } });
});

it('what the page puts into the bar was not typed', async () => {
  // The answer to an edit empties the bar while another action waits.
  const { session, stages, place, backend } = await show([add(ODD), add('n > 100')]);
  await stages.edit(1);
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const changed = session.enterFilter('n > 1');
  const others = stages.showRest(2);
  backend.release();
  await Promise.all([changed, others]);
  await settle();
  expect(place).toMatchObject({ stage: 3, editing: null, draft: '' });
});

it('the name of a stage cannot turn a message round', async () => {
  const { stages, change, notices } = await show([add(ODD), add('n > 1')]);
  await change({ kind: 'rename', stage: 1, name: '\u202egnp.<b>x</b>\u2066' });
  await stages.show(1);
  await change(remove(1));
  expect(notices).toEqual(['The stage \u2068\ufffdgnp.<b>x</b>\ufffd\u2069 was deleted in another tab']);
  // A name that is written from right to left stands alone between the marks.
  await change({ kind: 'rename', stage: 2, name: '\u05d0\u05d1 1' });
  await stages.show(2);
  await change(remove(2));
  expect(notices.at(-1)).toBe('The stage \u2068\u05d0\u05d1 1\u2069 was deleted in another tab');
});

it('the newer of two views is there first', async () => {
  const { stages, session, place, backend, change } = await show([add(ODD), add('n > 100', 1)]);
  const late: ServerMessage[] = [];
  backend.keepsBack = (message) =>
    'view' in message && typeof message.view === 'object' && late.push(message) > 0;
  const edited = stages.edit(2);
  await until(() => late.length === 1, 'the first view');
  session.draftFilter('n < 400');
  await change(edit(1, 'n > 0'));
  await until(() => late.length === 2, 'the second view');
  backend.keepsBack = () => false;
  for (const message of late.reverse()) {
    backend.push(message);
    await settle();
  }
  await edited;
  expect(place).toMatchObject({ stage: 2, editing: 2, draft: 'n < 400' });
});

it('the text of the bar is entered while the rest is made', async () => {
  const { stages, session, place, backend } = await show([add(ODD)]);
  await stages.show(1);
  session.draftFilter('n > 9');
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const others = stages.showRest(1);
  await until(() => backend.count('stages.change') === 1, 'the request');
  await session.setFilter('n > 9');
  backend.release();
  await others;
  expect(place).toMatchObject({ stage: 2, draft: 'n > 9', filter: { text: '' } });
});

it('a view that fails on the way to another stage leaves the right records', async () => {
  const { stages, place, backend, change, notices, session } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(2);
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  await change(edit(2, 'n > 799'));
  const broken: boolean[] = [];
  session.on('filter', () => place.isBroken && broken.push(true));
  let isFirst = true;
  backend.reply = ({ op }) => {
    if (op !== 'view.open' || !isFirst) return undefined;
    isFirst = false;
    return failure('internal', 'Broken.');
  };
  await stages.show(1);
  await until(() => place.count?.matched === 100, 'the right records');
  expect(place).toMatchObject({ stage: 2, isBroken: false });
  expect([broken, notices]).toEqual([[], ['Broken.']]);
});

it('a filter that is called back while the right records come', async () => {
  const { stages, place, backend, change, session } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(2);
  const hold = () => {
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  };
  const broken: boolean[] = [];
  session.on('filter', () => place.isBroken && broken.push(true));
  hold();
  await change(edit(2, 'n > 799'));
  const first = session.setFilter('n < 870');
  session.callBackFilter();
  backend.release();
  hold();
  await first;
  // The page asks for the right records by itself.
  await until(() => place.opening?.text === '', 'the next view');
  const entered = session.setFilter('n < 850');
  session.callBackFilter();
  backend.release();
  expect(await entered).toBe(false);
  await until(() => place.count?.matched === 100, 'the right records');
  expect(broken).toEqual([]);
});

it('many changes on the way ask for the right records once', async () => {
  const { stages, place, backend, change, session, notices } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(2);
  const late: ServerMessage[] = [];
  backend.keepsBack = (message) =>
    'view' in message && typeof message.view === 'object' && late.push(message) > 0;
  const went = stages.show(1);
  const entered = session.setFilter('n < 5');
  await until(() => late.length === 2, 'both views');
  backend.push(late[0] as ServerMessage);
  await went;
  await change(edit(2, 'n > 799'));
  for (const name of ['a', 'b', 'c']) await change({ kind: 'rename', stage: 2, name });
  const asked = backend.count('view.open');
  backend.reply = ({ op }) => (op === 'view.open' ? failure('internal', 'Broken.') : undefined);
  session.callBackFilter();
  backend.push(late[1] as ServerMessage);
  expect(await entered).toBe(false);
  await until(() => place.isBroken, 'the fault');
  await new Promise((resolve) => setTimeout(resolve, 60));
  expect(backend.count('view.open')).toBe(asked + 1);
  expect(notices).toEqual(['Broken.']);
});

describe('the bar holds what stands there, and nothing else', () => {
  /** Notes each text that anybody can see in `place.draft`. */
  function seen({ session, place }: Awaited<ReturnType<typeof show>>) {
    const drafts = new Set<string>();
    for (const topic of ['filter', 'stages', 'count', 'place'])
      session.on(topic, () => drafts.add(place.draft));
    return drafts;
  }
  const held = ({ backend }: Awaited<ReturnType<typeof show>>) => {
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  };
  /** "Next stage" makes one stage, empties the bar, and does nothing the second time. */
  async function makesOne({ stages, place, tree }: Awaited<ReturnType<typeof show>>, text: string) {
    expect(place.draft).toBe(text);
    expect(await stages.next()).toBe(true);
    expect(place).toMatchObject({ draft: '', filter: { text: '' } });
    expect(await stages.next()).toBe(false);
    expect(tree().filter((stage) => stage.text === text)).toHaveLength(1);
  }

  it('the stage on the way is deleted, and the one above has changed', async () => {
    const shown = await show([add(ODD), add('n > 100', 1)]);
    const { session, stages, place, backend, change, counted } = shown;
    const drafts = seen(shown);
    await stages.show(1);
    await session.setFilter('n > 5');
    held(shown);
    const went = stages.show(2);
    expect(place.draft).toBe('n > 5');
    await change(edit(1, 'n > 0'));
    await change(remove(2));
    expect(place.draft).toBe('n > 5');
    backend.release();
    await went;
    await settle();
    await counted();
    await makesOne(shown, 'n > 5');
    expect([...drafts].toSorted()).toEqual(['', 'n > 5']);
  });

  it('after a lost connection, with one tab', async () => {
    const shown = await show([add(ODD)]);
    const { session, stages, place, backend } = shown;
    const drafts = seen(shown);
    await session.setFilter('n > 5');
    held(shown);
    const asked = backend.count('view.open');
    backend.lose();
    await until(() => backend.count('view.open') > asked, 'the next connection');
    const running = [stages.edit(1), stages.remove(1)];
    await until(() => place.stages.length === 0, 'the deletion');
    backend.release();
    await Promise.all(running);
    await until(() => place.windows !== null && !place.opening, 'the view');
    await settle();
    await makesOne(shown, 'n > 5');
    expect([...drafts].toSorted()).toEqual(['', 'n > 5']);
  });

  it.each([
    ['edits', edit(2, 'n > 150'), 2, []],
    [
      'deletes',
      remove(2),
      null,
      [/^The stage \u2068n > 100\u2069 was deleted/, filterBar.notAppliedReopened],
    ],
  ])('a filter is entered on the way, and another tab %s the stage', async (_, step, stage, told) => {
    const shown = await show([add(ODD), add('n > 100')]);
    const { session, stages, place, backend, change, notices } = shown;
    const late: ServerMessage[] = [];
    backend.keepsBack = (message) =>
      'view' in message && typeof message.view === 'object' && late.push(message) > 0;
    const went = stages.show(2);
    const entered = session.setFilter('n < 400');
    await until(() => late.length === 2, 'both views');
    backend.push(late.shift() as ServerMessage);
    await went;
    await change(step);
    backend.keepsBack = () => false;
    for (const message of late) backend.push(message);
    expect(await entered).toBe(false);
    await until(() => !place.opening, 'the end');
    await settle();
    expect(place).toMatchObject({ stage, draft: 'n < 400', isDraft: true });
    expect(notices).toEqual(told.map((text) => expect.stringMatching(text)));
  });

  it('what is typed after a filter has come first', async () => {
    const { session, stages, place, backend } = await show([add(ODD)]);
    const late: ServerMessage[] = [];
    backend.keepsBack = (message) =>
      'view' in message && typeof message.view === 'object' && late.push(message) > 0;
    const went = stages.show(1);
    const entered = session.setFilter('n < 400');
    await until(() => late.length === 2, 'both views');
    // The view of the filter is there before that of the click.
    backend.push(late[1] as ServerMessage);
    expect(await entered).toBe(true);
    expect(place).toMatchObject({ stage: 1, draft: 'n < 400', filter: { text: 'n < 400' } });
    session.draftFilter('n < 401');
    expect(place.draft).toBe('n < 401');
    session.draftFilter('');
    expect(place.draft).toBe('');
    backend.push(late[0] as ServerMessage);
    await went;
    expect(place).toMatchObject({ stage: 1, draft: '' });
  });

  it('the text of the bar is typed again on the way', async () => {
    const shown = await show([add(ODD)]);
    const { session, stages, place, backend } = shown;
    session.draftFilter('n > 5');
    held(shown);
    const went = stages.show(1);
    for (const text of ['n > ', 'n > 5']) session.draftFilter(text);
    backend.release();
    await went;
    expect(place).toMatchObject({ stage: 1, draft: 'n > 5' });
  });

  it('the user turns back, and the answer of the way there comes', async () => {
    const shown = await show([add(ODD), add('n > 100')]);
    const { session, stages, place, backend } = shown;
    await stages.show(1);
    await session.setFilter('n > 5');
    const late: ServerMessage[] = [];
    backend.keepsBack = (message) =>
      'view' in message && typeof message.view === 'object' && late.push(message) > 0;
    const went = stages.show(2);
    const edited = stages.edit(1);
    await until(() => late.length === 2, 'both views');
    backend.push(late[0] as ServerMessage);
    await went;
    for (const text of ['n', '']) session.draftFilter(text);
    backend.push(late[1] as ServerMessage);
    await edited;
    // The user has emptied the bar, so the filter of the stage does not come back.
    expect(place).toMatchObject({ stage: 1, editing: 1, draft: '' });
  });

  it('a stage with old records is edited', async () => {
    const shown = await show([add(ODD), add('n > 100')]);
    const { session, stages, place, backend, change } = shown;
    await stages.show(2);
    backend.reply = ({ op }) => (op === 'view.open' ? failure('internal', 'Broken.') : undefined);
    await change(edit(2, 'n > 200'));
    expect(place.isBroken).toBe(true);
    const asked = backend.count('view.open');
    held(shown);
    const edited = stages.edit(2);
    await until(() => backend.count('view.open') > asked, 'the right records');
    session.draftFilter('n < 400');
    backend.release();
    await edited;
    expect(place).toMatchObject({ stage: 2, editing: 2, draft: 'n < 400', isBroken: false });
  });

  it('a stage that is edited while the user leaves it', async () => {
    const shown = await show([add(ODD), add('n > 100')]);
    const { stages, place, backend, change } = shown;
    await stages.edit(1);
    held(shown);
    const went = stages.show(2);
    await change(edit(1, 'n > 1'));
    expect(place.draft).toBe('n > 1');
    backend.release();
    await went;
    expect(place).toMatchObject({ stage: 2, editing: null, draft: '' });
  });

  it('the next stage is made while a view that was called back is still to come', async () => {
    const shown = await show([add(ODD)]);
    const { session, stages, place, backend } = shown;
    await session.setFilter('n > 5');
    held(shown);
    const went = stages.show(1);
    session.draftFilter('n > 6');
    session.draftFilter('n > 5');
    session.callBackFilter();
    expect(await stages.next()).toBe(true);
    expect(place).toMatchObject({ stage: 2, draft: '' });
    backend.release();
    await went;
    expect(place).toMatchObject({ stage: 2, draft: '' });
  });
});

it('a filter that takes the place of another one is no fault', async () => {
  const { session, stages, place, backend, change } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(2);
  const late: ServerMessage[] = [];
  backend.keepsBack = (message) =>
    'view' in message && typeof message.view === 'object' && late.push(message) > 0;
  const broken: boolean[] = [];
  session.on('filter', () => place.isBroken && broken.push(true));
  await change(remove(2));
  const first = session.setFilter('n < 401');
  const went = stages.show(1);
  await until(() => late.length === 3, 'three views');
  const give = async () => {
    backend.push(late.shift() as ServerMessage);
    await settle();
  };
  await give();
  const last = session.setFilter('n > 11');
  session.callBackFilter();
  await new Promise((resolve) => setTimeout(resolve, 60)); // the page looks 20 ms apart
  backend.keepsBack = () => false;
  while (late.length > 0) await give();
  await Promise.all([first, went, last]);
  await until(() => place.count?.matched === 500, 'the right records');
  expect(broken).toEqual([]);
});

it('the same typing error is entered twice while the right records come', async () => {
  const { session, stages, place, backend, change } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(2);
  const broken: boolean[] = [];
  session.on('filter', () => place.isBroken && broken.push(true));
  const late: ServerMessage[] = [];
  const isRefusal = (message: ServerMessage) =>
    'ev' in message && message.ev === 'error' && 'span' in message;
  backend.keepsBack = (message) =>
    (('view' in message && typeof message.view === 'object') || isRefusal(message)) && late.push(message) > 0;
  const give = async (at = 0) => {
    backend.push(late.splice(at, 1)[0] as ServerMessage);
    await settle();
  };
  await change(edit(2, 'n > 799'));
  const first = session.setFilter('n >');
  await until(() => late.length === 2, 'the refusal');
  await give();
  await give();
  expect(await first).toBe(false);
  // The page asks for the right records; the refusal of the second one is faster.
  await until(() => late.length === 1, 'the right records');
  const second = session.setFilter('n >');
  await until(() => late.length === 2, 'the second refusal');
  await give(1);
  expect(await second).toBe(false);
  await give();
  backend.keepsBack = () => false;
  for (const message of late.splice(0)) backend.push(message);
  await until(() => place.count?.matched === 100, 'the right records');
  expect(broken).toEqual([]);
});

it('text that was typed and deleted does not come back', async () => {
  const { session, stages, place, backend } = await show([add(ODD)]);
  await stages.show(1);
  const hold = (op: string) => {
    backend.reply = (message) => (message.op === op ? 'hold' : undefined);
  };
  hold('stages.change');
  const others = stages.showRest(1);
  await until(() => backend.count('stages.change') === 1, 'the request');
  session.draftFilter('n < 400');
  const before = backend.count('view.open');
  backend.release();
  hold('view.open');
  await until(() => backend.count('view.open') > before, 'the view');
  expect(place.draft).toBe('n < 400');
  session.draftFilter('');
  backend.release();
  await others;
  expect(place).toMatchObject({ stage: 2, draft: '' });
});

it('Esc on the way to another stage is no fault', async () => {
  const { session, stages, place, backend, change, counted, notices } = await show([
    add(ODD),
    add('n > 100', 1),
  ]);
  await stages.show(2);
  await session.setFilter('n < 900');
  const broken: boolean[] = [];
  session.on('filter', () => place.isBroken && broken.push(true));
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  await change(edit(2, 'n > 799'));
  const went = stages.show(1);
  session.callBackFilter();
  backend.release();
  await went;
  await until(() => place.count?.matched === 50, 'the right records');
  await counted();
  expect(place).toMatchObject({ stage: 2, draft: 'n < 900', filter: { text: 'n < 900' }, isBroken: false });
  expect([broken, notices]).toEqual([[], []]);

  // The text that stands in the bar already, entered and called back.
  session.draftFilter('n < 850');
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  await change(edit(2, 'n > 699'));
  const entered = session.setFilter('n < 850');
  session.callBackFilter();
  backend.release();
  expect(await entered).toBe(false);
  await until(() => place.count?.matched === 100, 'the right records');
  expect(broken).toEqual([]);
});

describe('changes of this tab whose answer was lost', () => {
  /** The server does it, and the connection is lost before the answer. */
  async function lost(
    made: StageChange[],
    run: (shown: Awaited<ReturnType<typeof show>>) => Promise<unknown>,
  ) {
    const shown = await show(made);
    const { stages, backend, tree, notices, place } = shown;
    await stages.show(1);
    const before = JSON.stringify(tree());
    backend.keepsBack = (message) => 'stages' in message;
    const running = run(shown);
    await until(() => JSON.stringify(tree()) !== before, 'the change');
    await settle();
    // The next tree is not asked for before the test says so.
    backend.reply = ({ op }) => (op === 'stages.get' ? 'hold' : undefined);
    const asked = backend.count('stages.get');
    backend.lose();
    await running;
    backend.keepsBack = () => false;
    await until(() => backend.count('stages.get') > asked, 'the question');
    expect(notices.splice(0)).toEqual([common.connectionLost]);
    const end = async () => {
      backend.release();
      await until(() => JSON.stringify(place.stages) === JSON.stringify(tree()), 'the tree');
      await until(() => place.windows !== null && !place.opening, 'the view');
      await settle();
    };
    return { ...shown, end };
  }

  it('an edit', async () => {
    const { place, notices, end, stages, change, chain } = await lost(
      [add(ODD)],
      async ({ stages, session }) => {
        await stages.edit(1);
        return session.enterFilter('n > 899');
      },
    );
    await end();
    expect(chain()).toEqual([link('n > 899')]);
    expect(place).toMatchObject({ stage: 1, editing: null, draft: '', count: { matched: 100 } });
    expect(notices).toEqual([]);
    // Another one is one of another tab again.
    await stages.edit(1);
    await change(edit(1, ODD));
    await change(edit(1, 'n > 899'));
    expect(notices).toHaveLength(2);
  });

  it('an edit, and another tab has changed the filter again', async () => {
    const { place, notices, end, change } = await lost([add(ODD)], async ({ stages, session }) => {
      await stages.edit(1);
      return session.enterFilter('n > 899');
    });
    await change(edit(1, 'n > 700'));
    await end();
    expect(place).toMatchObject({ stage: 1, editing: 1, draft: 'n > 899' });
    expect(notices).toEqual(['The filter of this stage was changed in another tab']);
  });

  it('a deletion, and another tab is faster than the question', async () => {
    const { place, notices, end, change } = await lost([add(ODD), add('n > 100')], ({ stages }) =>
      stages.remove(1),
    );
    await change({ kind: 'rename', stage: 2, name: 'large' });
    await end();
    expect(place).toMatchObject({ stage: null, stages: [{ id: 2, name: 'large' }] });
    expect(notices).toEqual([]);
  });
});

it('an edit that was answered is not remembered', async () => {
  for (const isRefused of [false, true]) {
    const { stages, session, backend, change, notices } = await show([add(ODD)]);
    await stages.edit(1);
    if (isRefused)
      backend.reply = ({ op }) => (op === 'stages.change' ? failure('internal', 'Broken.') : undefined);
    expect(await session.enterFilter('n > 5')).toBe(!isRefused);
    backend.reply = () => undefined;
    if (!isRefused) {
      await stages.edit(1);
      await change(edit(1, 'n > 7'));
    }
    notices.length = 0;
    // The same text, and this time it is the other tab.
    await change(edit(1, 'n > 5'));
    expect(notices).toEqual(['The filter of this stage was changed in another tab']);
  }
});

it('a deletion that was answered is not remembered', async () => {
  const { stages, place, backend, change, notices, tree } = await show([add(ODD), add('n > 100', 1)]);
  // Refused, and done in vain: the stage is there, and another tab deletes it later.
  await stages.show(2);
  backend.reply = ({ op }) => (op === 'stages.change' ? failure('internal', 'Broken.') : undefined);
  await stages.remove(2);
  backend.reply = () => undefined;
  await change(remove(2));
  expect(notices).toEqual(['Broken.', gone('n > 100')]);
  // The answer has another tree than the tab thinks: the id is there again.
  await change(add('n > 300', 1));
  await stages.show(3);
  const before = tree();
  backend.reply = ({ op }) => (op === 'stages.change' ? { stages: before } : undefined);
  await stages.remove(3);
  backend.reply = () => undefined;
  await change(remove(3));
  expect(place.stage).toBe(1);
  expect(notices.slice(2)).toEqual([gone('n > 300')]);
});

it('nothing is said over old records when the connection or the file has gone', async () => {
  for (const isFile of [false, true]) {
    const { session, stages, place, backend, change } = await show([add(ODD), add('n > 100', 1)]);
    await stages.show(2);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    await change(edit(2, 'n > 900'));
    const { windows } = place;
    const asked = backend.count('view.open');
    const broken: boolean[] = [];
    session.on('filter', () => place.isBroken && broken.push(true));
    if (isFile) {
      // The container has gone from its file, and its view is still there for a moment.
      place.file.forget(place);
      place.windows = windows;
      place.opening = null;
      backend.release();
    } else {
      backend.lose();
    }
    await new Promise((resolve) => setTimeout(resolve, 60));
    expect(broken).toEqual([]);
    if (isFile) expect(backend.count('view.open')).toBe(asked);
  }
});

it('a sign of two units is not cut in the middle', async () => {
  const { stages, change, notices } = await show([add(ODD)]);
  await change({ kind: 'rename', stage: 1, name: `${'a'.repeat(59)}😀😀` });
  await stages.show(1);
  await change(remove(1));
  expect(notices).toEqual([gone(`${'a'.repeat(59)}…`)]);
});

it('a long label is cut in the message', async () => {
  const { stages, change, notices } = await show([add(`n > ${'0'.repeat(5_000)}`)]);
  await stages.show(1);
  await change(remove(1));
  expect(notices[0]).toMatch(/^The stage \u2068n > 0+…\u2069 was deleted in another tab$/);
  expect(notices[0]?.length).toBeLessThan(150);
});

it('the tree changes while a stage is being opened', async () => {
  const { stages, place, backend, change, chain, notices, counted } = await show([
    ...[add(ODD), add('n > 100', 1), add('n > 200', 2)],
  ]);
  const hold = () => {
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  };
  hold();
  const first = stages.show(2);
  await change(edit(2, 'n > 899'));
  backend.release();
  await first;
  await settle();
  await counted();
  expect(chain()).toEqual([link(ODD), link('n > 899')]);
  expect(place).toMatchObject({ stage: 2, count: { matched: 50 } });

  // The one that is on its way goes, and the one on the screen does not.
  const { windows } = place;
  hold();
  const second = stages.show(3);
  await change(remove(3));
  backend.release();
  await second;
  await settle();
  expect(place).toMatchObject({ stage: 2, opening: null, stages: [{ id: 1 }, { id: 2 }] });
  expect(place.windows).toBe(windows);
  expect(notices).toEqual([gone('n > 200')]);
});

it('a list that is not on the screen follows without a word', async () => {
  const { session, stages, place, change, notices, top, backend, chain } = await show([
    ...[add(ODD), add('n > 100', 1)],
  ]);
  await stages.show(2);
  session.activate(session.files[1] as FileTab);
  await settle();
  const other = session.place;
  await change(edit(1, 'n > 0'));
  expect(chain()).toEqual([link('n > 0'), link('n > 100')]);
  await change(remove(2));
  expect([session.place, session.place?.stage, session.place?.stages]).toEqual([other, null, []]);
  expect(place).toMatchObject({ stage: 1, filter: { text: '' } });
  expect(notices).toEqual([]);

  // Without a view it is only remembered.
  await session.reload(place.file);
  expect(place.windows).toBeNull();
  backend.sent.length = 0;
  await change(remove(1));
  expect(backend.count('view.open')).toBe(0);
  expect(place).toMatchObject({ stage: null, filter: null, stages: [] });
  session.activate(place.file);
  await top('1');
  expect(chain()).toBeNull();
});

it('an answer and an event cross', async () => {
  const shown = await show([add(ODD)], { delay: ({ op }) => (op === 'stages.change' ? 5 : 0) });
  const { session, stages, place, tree, other, backend } = shown;
  const ask = (change: StageChange) =>
    other.ask('stages.change', { file: place.file.info.id, container: [], change });
  await stages.show(1);
  await session.setFilter('n > 100');
  // The other one is first, and its event comes before the answer.
  const theirs = ask(add('n > 200', 1));
  await Promise.all([stages.next(), theirs]);
  await settle();
  expect(place).toMatchObject({ stage: 3, stages: tree(), filter: { text: '' } });
  expect(tree()).toHaveLength(3);

  // This one is first, and the event comes right behind the answer.
  await session.setFilter('n > 300');
  const made = stages.next();
  await Promise.all([made, ask({ kind: 'rename', stage: 1, name: 'odd ones' })]);
  await settle();
  expect(place).toMatchObject({ stage: 4, stages: tree() });
  expect(tree()[0]?.name).toBe('odd ones');

  // Both come late, the answer first, and the event has the new stage deleted again.
  await session.setFilter('n > 400');
  const late: ServerMessage[] = [];
  backend.keepsBack = (message) => 'stages' in message && late.push(message) > 0;
  const gone = stages.next();
  await until(() => tree().length === 5, 'the stage');
  await ask(remove(5));
  expect(late.map((message) => 'ev' in message)).toEqual([false, true]);
  // Each in a turn of its own, as over a WebSocket.
  for (const message of late) {
    backend.push(message);
    await new Promise((resolve) => setTimeout(resolve));
  }
  await gone;
  await settle();
  expect(place).toMatchObject({ stage: 4, stages: tree() });
  expect(tree()).toHaveLength(4);
  const last = other.events.filter(({ ev }) => ev === 'stages.updated').at(-1) as { stages: Stage[] };
  expect(last.stages.map(({ id }) => id)).toEqual([1, 2, 3, 4, 5]);
});

it('a slow tree does not move the user', async () => {
  const { session, stages, place, backend, change } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(2);
  backend.reply = ({ op }) => (op === 'stages.get' ? 'hold' : undefined);
  await session.reload(place.file);
  await until(() => backend.count('stages.get') === 1, 'the question');
  await change(remove(1));
  session.activate(session.files[1] as FileTab);
  await until(() => session.place?.windows !== null, 'the other list');
  const other = session.place;
  backend.release();
  await settle();
  expect(session.place).toBe(other);
  expect(session.place).toMatchObject({ stage: null, stages: [] });
  expect(place).toMatchObject({ stage: null, stages: [] });
  session.activate(place.file);
  await until(() => place.windows !== null, 'the lines');
  await settle();

  // A stage that is made while the user goes away does not take the user back.
  await session.setFilter(ODD);
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const made = stages.next();
  await until(() => backend.count('stages.change') > 0, 'the request');
  session.activate(session.files[1] as FileTab);
  backend.release();
  await made;
  await settle();
  expect(session.place).toBe(other);
  expect(place).toMatchObject({ stage: null, stages: [{ id: 3 }], filter: { text: ODD } });
});

it('the newest way of the user wins', async () => {
  const { stages, place, backend } = await show([add(ODD), add('n > 100')]);
  await stages.show(1);
  backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
  const late = stages.showRest(1);
  await stages.show(2);
  backend.release();
  await late;
  await settle();
  expect(place).toMatchObject({ stage: 2, opening: null });
  expect(place.stages).toHaveLength(3);
});

// ------------------------------------------- reading again, and the counts

it('a reload takes the tree along or away', async () => {
  const { session, stages, place, backend, chain, notices, top } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(2);
  await session.reload(place.file);
  await until(() => place.windows !== null, 'the view');
  await settle();
  expect(place).toMatchObject({ stage: 2, stages: [{ id: 1 }, { id: 2 }], areStagesKnown: true });
  expect(chain()).toEqual([link(ODD), link('n > 100')]);
  expect(notices).toEqual([]);

  backend.reply = ({ op }) => (op === 'stages.get' ? { stages: [] } : undefined);
  await session.reload(place.file);
  await top('1');
  expect(place).toMatchObject({ stage: null, filter: null, stages: [] });
  expect(notices).toEqual(['The stages of this list are gone: the file has changed.']);
  // Where no stage was on the screen, nothing is said.
  await session.reload(place.file);
  await settle();
  expect(notices).toHaveLength(1);
});

it('the tree is asked for once', async () => {
  const { session, stages, place, backend } = await show([add(ODD)]);
  await stages.load(place);
  session.activate(session.files[1] as FileTab);
  await settle();
  session.activate(place.file);
  await settle();
  expect(backend.requests('stages.get').map(({ file }) => file)).toEqual([session.files[1]?.info.id]);
  // One that failed is asked for again.
  backend.reply = ({ op }) => (op === 'stages.get' ? failure('internal') : undefined);
  await session.reload(place.file);
  await settle();
  expect(place).toMatchObject({ areStagesKnown: false, stages: [{ id: 1 }] });
});

describe('counts are forgotten', () => {
  /** Two stages that are counted, and the first one on the screen. */
  async function counted() {
    const shown = await show();
    const { session, stages, place } = shown;
    const count = () => [null, 1, 2].map((stage) => stages.countOf(place, stage));
    await session.setFilter(ODD);
    await stages.next();
    await session.setFilter('n > 100');
    await stages.next();
    await shown.counted();
    await stages.show(1);
    await shown.counted();
    expect(count()).toEqual([1_000, 500, 450]);
    return { ...shown, count };
  }

  it('when the file grows', async () => {
    const { session, backend, place, count } = await counted();
    const { id } = place.file.info;
    const files = session.files.map(({ info }) => (info.id === id ? { ...info, records: 1_001 } : info));
    backend.push({ ev: 'files.updated', files });
    backend.push({ ev: 'file.changed', file: id, what: 'grown', added: 1, canSaveAs: true });
    expect(count()).toEqual([1_001, null, null]);
    const { count: before } = place;
    backend.push({ ...before, ev: 'view.count', checked: 1_000, done: false });
    expect(count()).toEqual([1_001, null, null]);
    backend.push({ ...before, ev: 'view.count', matched: 501, checked: 1_001, total: 1_001 });
    expect(count()).toEqual([1_001, 501, null]);
    // One of another file says nothing about these.
    backend.push({ ev: 'file.changed', file: id + 1, what: 'changed', canSaveAs: true });
    expect(count()).toEqual([1_001, 501, null]);
  });

  it('when it changes', async () => {
    const { backend, place, count } = await counted();
    const event = { ev: 'file.changed', file: place.file.info.id, canSaveAs: true };
    // What was read is still right.
    backend.push({ ...event, what: 'gone' });
    expect(count()).toEqual([1_000, 500, 450]);
    backend.push({ ...event, what: 'changed' });
    expect(count()).toEqual([1_000, 500, null]);
  });

  it('when it is read again', async () => {
    const { session, place, count, counted: isCounted } = await counted();
    await session.reload(place.file);
    expect(count()[2]).toBeNull();
    await isCounted();
    expect(count()).toEqual([1_000, 500, null]);
  });

  it('when a filter above is another one', async () => {
    const { session, stages, change, count, counted: isCounted } = await counted();
    await change({ kind: 'rename', stage: 1, name: 'x' });
    expect(count()).toEqual([1_000, 500, 450]);
    await change(edit(2, 'n > 200'));
    expect(count()).toEqual([1_000, 500, null]);
    await stages.show(2);
    await isCounted();
    await stages.show(1);
    expect(count()).toEqual([1_000, 500, 400]);
    await stages.edit(1);
    await session.enterFilter('n > 0');
    expect(count()[2]).toBeNull();
    await isCounted();
    expect(count()).toEqual([1_000, 999, null]);
  });

  it('and a count with a filter in the bar is none of the stage', async () => {
    const { session, stages, place, count, counted: isCounted, backend } = await counted();
    await session.setFilter('n < 10');
    await isCounted();
    expect(count()).toEqual([1_000, 500, 450]);
    // Nor is one that was stopped.
    await stages.showRest(1);
    await isCounted();
    place.stageCounts.clear();
    backend.push({ ...place.count, ev: 'view.count', done: false, cancelled: true });
    expect(stages.countOf(place, place.stage)).toBeNull();
  });
});

it('a lost connection asks again', async () => {
  const { stages, place, backend, change, top, goTo, chain } = await show([add(ODD), add('n > 100', 1)]);
  await stages.show(2);
  await goTo(502);
  backend.sent.length = 0;
  backend.lose();
  await change(edit(1, 'n > 0'));
  await until(() => place.windows !== null && place.stages[0]?.text === 'n > 0', 'the new tree');
  await top('502');
  expect(backend.count('stages.get')).toBe(1);
  expect(chain()).toEqual([link('n > 0'), link('n > 100')]);
  expect(place.stage).toBe(2);

  // Without a connection nothing happens, and it is told.
  backend.lose();
  await expect(stages.rename(1, 'x')).rejects.toMatchObject({ code: 'disconnected' });
  await stages.remove(1);
  expect(place.stages).toHaveLength(2);
});

it('a copy is one filter', async () => {
  let text: string | null = null;
  vi.stubGlobal(
    'ClipboardItem',
    class {
      readonly data: Record<string, Promise<Blob>>;
      constructor(data: Record<string, Promise<Blob>>) {
        this.data = data;
      }
    },
  );
  vi.stubGlobal('navigator', {
    clipboard: {
      write: async ([item]: { data: Record<string, Promise<Blob>> }[]) => {
        text = (await (await item?.data['text/plain'])?.text()) ?? null;
      },
    },
  });
  const deep = `${'('.repeat(199)}a${')'.repeat(199)}`;
  const { stages, notices } = await show([add(ODD), add('$line > 5', 1, true), add(deep, undefined, true)]);
  await stages.copyAsFilter(2);
  expect(text).toBe('(odd == true) and (not ($line > 5))');
  expect(notices).toEqual([statusBar.copied]);
  text = null;
  await stages.copyAsFilter(3);
  expect(text).toBeNull();
  expect(notices.at(-1)).toBe('This chain is too long for one filter');
});

it('a session has the tree and the places', async () => {
  const { session, stages, place, goTo, backend, other } = await show([], {
    sessions: [{ name: 'work', files: [FILE], state: 'open' }],
  });
  const saved = () => backend.server.sessions.opened?.view.places[0];
  await session.setFilter(ODD);
  await stages.next();
  await goTo(302);
  await session.setFilter('n > 100');
  await stages.next();
  await stages.rename(2, 'large');
  await goTo(502);
  await other.ask('hello', {});
  window.dispatchEvent(new Event('visibilitychange'));
  await until(() => saved()?.stages?.[1]?.name === 'large', 'the saved tree');
  await until(() => saved()?.anchor?.id === place.anchor?.id, 'the place');
  expect(saved()).toMatchObject({
    stage: 2,
    stages: [
      { id: 1, text: ODD },
      { id: 2, parent: 1 },
    ],
  });
  expect(saved()?.stages?.[0]?.anchor?.id).toBe(place.left.get(1)?.anchor?.id);
  // A page that is loaded again.
  const again = await showView({}, {}, (own) => Object.assign(own, { server: backend.server }));
  shownViews.push(again);
  await until(() => again.numbers()[0] === '502', 'the place');
  expect(again.session.place).toMatchObject({ stage: 2, stages: place.stages });
});

it('a server without a page keeps the tree', () => {
  // The demo server is what the tests above compare with: it must not share lists with the page.
  const server = new DemoServer({ samples: [LINES] });
  const answer = server.stages.change(server.file(1), [], add(ODD));
  answer.stages.pop();
  expect(server.stages.get(server.file(1), [])).toHaveLength(1);
});

it('the stages of a list that the session did not tell of come when the user goes there', async () => {
  const lists = '/lists.json';
  const session = { name: 'work', files: [FILE, lists], state: 'open' as const };
  const shown = await show([], { sessions: [session] });
  const { backend } = shown;
  const [, file] = shown.session.files as [FileTab, FileTab];
  const { id } = backend.server.file(file.info.id).root.record(1);
  await shown.other.ask('stages.change', {
    ...{ file: file.info.id, container: [id] },
    change: add('. > 5'),
  });
  expect(shown.session.saved?.view.places).toEqual([]);
  shown.session.activate(file);
  shown.session.zoomTo([id]);
  await until(() => shown.session.place?.stages.length === 1, 'the stages');
  expect(shown.session.place).toMatchObject({ path: [id], stage: null });
  await shown.session.stages.show(1);
  expect(shown.session.place).toMatchObject({ stage: 1, count: { matched: 1 } });
});
