// @vitest-environment happy-dom
// `Stages of before`, under `Recent` in the filter popup, on the demo server.
import { afterEach, expect, it } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { joinedText } from '../src/demo/stages.ts';
import { filterLists } from '../src/filterlists.ts';
import type { SessionStage } from '../src/protocol/index.ts';
import * as popupTexts from '../src/texts/filter_popup.ts';
import * as stageTexts from '../src/texts/stages.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { failure, type TestBackend, until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages, openLists, WRONG } from './lists-page.ts';
import { fileOf } from './view.ts';

afterEach(closePages);

const LINES: SampleFile = {
  ...fileOf(Array.from({ length: 1_000 }, (_, n) => JSON.stringify({ n }))),
  name: 'numbers.jsonl',
};
const OTHER: SampleFile = { ...fileOf(['{"n": 1}']), name: 'other.jsonl' };
const DEEP = `${'('.repeat(199)}n > 500${')'.repeat(199)}`;
const STAGES: SessionStage[] = [
  { id: 1, name: 'the late ones', text: 'n > 500', fraction: 0 },
  { id: 2, parent: 1, text: 'n < 900', fraction: 0 },
  { id: 3, text: 'n > 500', rest: true, fraction: 0 },
  { id: 4, text: DEEP, name: 'deep', rest: true, fraction: 0 },
  { id: 5, text: 'n == 1', name: ' \u202e ', fraction: 0 },
];

async function recent(stages = STAGES, prepare: (backend: TestBackend) => void = () => {}, stage?: number) {
  const place = { file: '/numbers.jsonl', container: [], fraction: 0, stages, ...(stage && { stage }) };
  const view = { active: '/numbers.jsonl', places: [place] };
  const files = ['/numbers.jsonl', '/other.jsonl'];
  const page = await openLists(
    { samples: [LINES, OTHER], sessions: [{ name: 'work', files, state: 'open', view }] },
    prepare,
  );
  const { session, draft, backend } = page;
  await settle();
  backend.sent.length = 0;
  const part = filterLists({ session, draft });
  document.body.append(part.host);
  const choose = async (name: string) => {
    [...part.host.querySelectorAll<HTMLElement>('[role="tab"]')].find((t) => t.textContent === name)?.click();
    await settle();
  };
  await choose(popupTexts.recent);
  const section = () => part.host.querySelector('.list section');
  const buttons = () => [...(section()?.querySelectorAll<HTMLButtonElement>('button.use') ?? [])];
  return {
    ...{ ...page, part, choose, section, buttons },
    labels: () => buttons().map(({ textContent }) => textContent),
    click: async (at: number, shiftKey = false) => {
      buttons()[at]?.dispatchEvent(new MouseEvent('click', { bubbles: true, shiftKey }));
      await settle();
    },
    file: (at: number) => {
      const file = session.files[at];
      if (!file) throw new Error('no such file');
      return file;
    },
  };
}

it('every stage is in recent, with its name or its text', async () => {
  const { section, labels, backend } = await recent();
  expect(section()?.querySelector('h2')?.textContent).toBe(viewBar.recentStages);
  // A rest stands behind its stage, and each one before those below it.
  expect(labels()).toEqual([
    ...['the late ones', 'n < 900', stageTexts.restOf('the late ones')],
    // A name with nothing to see is none.
    ...['deep', 'n == 1'],
  ]);
  expect(backend.count('stages.get')).toBe(1);
  expect(backend.count('stages.text')).toBe(0);
});

it('500 stages are there', async () => {
  const many = Array.from({ length: 500 }, (_, at) => ({ id: at + 1, text: `n == ${at}`, fraction: 0 }));
  const { labels } = await recent(many);
  expect(labels()).toEqual(many.map(({ text }) => text));
});

it('they stand below the history', async () => {
  const { session, part, section } = await recent();
  await session.setFilter('n == 7');
  await settle();
  const list = part.host.querySelector('.list') as HTMLElement;
  expect(list.firstElementChild?.textContent).toContain('n == 7');
  expect(list.lastElementChild).toBe(section());
});

it('a click puts the way into the draft, and nothing is applied', async () => {
  const { click, draft, backend, session } = await recent();
  await click(1);
  const way = [{ text: 'n > 500' }, { text: 'n < 900' }];
  expect(backend.requests('stages.text').map(({ within }) => within)).toEqual([way]);
  expect(draft.replace.mock.calls).toEqual([[joinedText(way)]]);
  await click(2, true);
  expect(draft.add.mock.calls).toEqual([[joinedText([{ text: 'n > 500', rest: true }])]]);
  expect(draft.replace).toHaveBeenCalledTimes(1);
  expect(session.place?.filter).toBeNull();
  expect(backend.count('view.open')).toBe(0);
});

it('a draft that is wrong takes nothing more, and says why', async () => {
  const { click, draft, part } = await recent();
  Object.assign(draft, { state: WRONG });
  await click(1, true);
  expect(draft.add).not.toHaveBeenCalled();
  expect(part.host.querySelector<HTMLElement>('.lists-note')).toMatchObject({
    hidden: false,
    textContent: popupTexts.mendFirst,
  });
  // To take its place is always possible.
  await click(1);
  expect(draft.replace).toHaveBeenCalledTimes(1);
});

it('a way that is too long says why on a click', async () => {
  // That was the stage on the screen, so the page has opened without a filter.
  const { click, draft, session, labels } = await recent(STAGES, undefined, 4);
  expect(session.notice).toBe(viewBar.stagesNotJoined);
  expect(session.place?.filter).toBeNull();
  await click(labels().indexOf('deep'));
  expect(session.notice).toBe(stageTexts.tooLongForOneFilter);
  expect(draft.replace).not.toHaveBeenCalled();
});

it('only the last click counts, and none after the popup is closed', async () => {
  const { click, draft, backend, part } = await recent();
  const answers: (() => void)[] = [];
  backend.reply = (message) => {
    if (message.op !== 'stages.text') return undefined;
    answers.push(() => backend.push({ re: message.id, text: `way ${answers.length}` }));
    return 'hold';
  };
  await click(0);
  await click(1);
  for (const answer of answers) answer();
  await settle();
  expect(draft.replace).toHaveBeenCalledTimes(1);
  await click(0);
  part.close();
  answers.at(-1)?.();
  await settle();
  expect(draft.replace).toHaveBeenCalledTimes(1);
});

it('a list without stages has no such group', async () => {
  const { section, session, file, buttons, draft, backend, click } = await recent();
  backend.reply = ({ op }) => (op === 'stages.text' ? 'hold' : undefined);
  await click(0);
  session.activate(file(1));
  expect(section()).toBeNull(); // at once: those of the other list are not its own
  await settle();
  expect(section()).toBeNull();
  backend.release();
  await settle();
  expect(draft.replace).not.toHaveBeenCalled();
  session.activate(file(0));
  await settle();
  expect(buttons()).toHaveLength(STAGES.length);
});

it('the newest list wins when the answers cross', async () => {
  const { session, file, backend, labels, part } = await recent();
  part.close();
  const held: number[] = [];
  backend.reply = (message) => {
    if (message.op !== 'stages.get') return undefined;
    held.push(message.id);
    return 'hold';
  };
  part.changed();
  await settle();
  session.activate(file(1));
  await settle();
  const [first] = held;
  const last = held.at(-1);
  expect(last).not.toBe(first);
  backend.push({ re: last, stages: [{ id: 1, text: 'its own' }] });
  backend.push({ re: first, stages: [{ id: 1, text: 'of the other list' }] });
  await settle();
  expect(labels()).toEqual(['its own']);
});

it('without an answer the history is there all the same', async () => {
  const { section, part } = await recent(STAGES, (backend) => {
    backend.reply = ({ op }) => (op === 'stages.get' ? failure('internal') : undefined);
  });
  expect(section()).toBeNull();
  expect(part.host.querySelector('.list')?.children.length).toBeGreaterThan(0);
});

it('they are asked for again when the popup is opened again', async () => {
  const { part, backend, buttons } = await recent();
  part.close();
  part.changed();
  await until(() => buttons().length > 0, 'the stages');
  expect(backend.count('stages.get')).toBe(2);
});

it('a list that is made again keeps the focus on the stage', async () => {
  const { session, buttons } = await recent();
  buttons()[2]?.focus();
  await session.setFilter('n == 7');
  await settle();
  expect(document.activeElement).toBe(buttons()[2]);
});

it('the share is that of the file', async () => {
  // 100 of the 1,000 are in the stage, and 60 pass the filter in it as well.
  const stages = [{ id: 1, text: 'n >= 900', fraction: 0 }];
  const { session } = await recent(stages, undefined, 1);
  await session.setFilter('n >= 900 and n < 960');
  await until(() => session.place?.count?.done === true, 'the count');
  expect(session.place?.count).toMatchObject({ matched: 60, checked: 1_000 });
  expect(document.querySelector('#st-count')?.textContent).toMatch(/ · 6% · /);
});

it('nothing names a stage but this group and its note', async () => {
  const { session, choose, section } = await recent(STAGES, undefined, 1);
  expect(session.notice).toBe(viewBar.stagesJoined);
  document.querySelector<HTMLElement>('#show-help')?.click();
  document.querySelector<HTMLElement>('#view-menu')?.click();
  const named = () => {
    const words: string[] = [document.body.textContent];
    for (const element of document.querySelectorAll('*')) {
      for (const { name, value } of element.attributes) {
        if (['id', 'class', 'title', 'aria-label', 'placeholder'].includes(name)) words.push(value);
      }
    }
    return words.flatMap((text) => text.match(/\S* ?stages?\b.{0,10}/gi) ?? []);
  };
  expect(section()?.textContent).toContain(viewBar.recentStages);
  await choose(popupTexts.suggested);
  // Only the note, which is on the screen still.
  expect(named().length).toBeLessThanOrEqual(1);
  for (const words of named()) expect(viewBar.stagesJoined).toContain(words);
  // What the page can say elsewhere.
  const areas = import.meta.glob<Record<string, unknown>>('../src/texts/*.ts', { eager: true });
  const said = Object.entries(areas).flatMap(([path, area]) =>
    Object.entries(area).flatMap(([name, text]) => (/stage/i.test(String(text)) ? [`${path} ${name}`] : [])),
  );
  // The server says the others, when it refuses a way or has no room for the trees.
  const allowed =
    /\/(stages|sessions)\.ts |filters\.ts tooManyStagePatterns$|view_bar\.ts (stagesJoined|stagesNotJoined|recentStages)$/;
  expect(said.filter((one) => !allowed.test(one))).toEqual([]);
});
