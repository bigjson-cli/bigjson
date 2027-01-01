// @vitest-environment happy-dom
// What the user asked for last wins: a jump also leads to its place when the rows in which it was asked
// for give way to those of another search or filter.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { Editors } from '../src/editing.ts';
import type { FileTab } from '../src/files.ts';
import { failure, until } from './backend.ts';
import { settle } from './connect.ts';
import { fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

let open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const RECORDS = 900;
/** Every third record has `gold`, and neither the first nor the last one. */
const sample = (name: string): SampleFile => ({
  ...fileOf(
    Array.from(
      { length: RECORDS },
      (_, n) => `{"f":"${name}","n":${n},"p":"${n % 3 === 1 ? 'gold' : 'free'}"}`,
    ),
  ),
  name: `${name}.jsonl`,
});
const file = ({ session }: Shown, name: string) =>
  session.files.find(({ info }) => info.name === `${name}.jsonl`) as FileTab;
const rowsOf = (shown: Shown) =>
  shown.texts().map((text) => /"f":\s*"(\w)".*"n":\s*(\d+)/.exec(text)?.slice(1).join('') ?? text);
const top = (shown: Shown) => rowsOf(shown)[0];

function view({ session }: Shown, ...files: FileTab[]): void {
  const ids = files.map(({ info }) => info.id);
  session.choose({ files: ids, before: null, last: ids[0] as number });
}

/** The matches of `gold` in one file or in two, somewhere in the middle. */
async function amongMatches(names: readonly string[], by: 'search' | 'filter'): Promise<Shown> {
  const shown = await showView({ samples: ['a', 'b'].map(sample) });
  open.push(shown);
  await settle();
  view(shown, ...names.map((name) => file(shown, name)));
  await settle();
  if (by === 'search') void shown.session.setSearch('gold', { isNow: true });
  else void shown.session.setFilter('p == "gold"');
  await settle();
  shown.session.goTo({ fraction: 0.7 });
  await settle();
  expect(top(shown)).toMatch(names.length > 1 ? /^b\d{3}$/ : /^a\d{3}$/);
  return shown;
}

const CHANGES = {
  'the search is emptied': ['search', ({ session }: Shown) => void session.setSearch('', { isNow: true })],
  'the filter is taken away': ['filter', ({ session }: Shown) => void session.setFilter('')],
  'the filter is another one': ['filter', ({ session }: Shown) => void session.setFilter('n >= 0')],
} as const;

const viewOf = (shown: Shown) => shown.place().windows;
/** No frame is drawn while `run` is at work. */
async function withoutFrames(run: () => Promise<void>): Promise<void> {
  const frames: (() => void)[] = [];
  vi.stubGlobal('requestAnimationFrame', (frame: () => void) => frames.push(frame));
  await run();
  vi.stubGlobal('requestAnimationFrame', (frame: () => void) => setTimeout(frame));
  for (const frame of frames) frame();
}

/** How far the jump has got in the old rows when the new ones take their place. */
const STATES = {
  'on its way': async (shown: Shown, jump: () => void, change: () => void) => {
    const before = viewOf(shown);
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    jump();
    change();
    await until(() => viewOf(shown) !== before, 'the new view');
    shown.backend.release();
  },
  'answered, and not drawn': (shown: Shown, jump: () => void, change: () => void) =>
    withoutFrames(async () => {
      const before = viewOf(shown);
      jump();
      await settle();
      change();
      await until(() => viewOf(shown) !== before, 'the new view');
      await settle();
    }),
  'drawn in the old rows, which were about to go': async (
    shown: Shown,
    jump: () => void,
    change: () => void,
  ) => {
    shown.backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    change();
    await settle();
    jump();
    await settle();
    shown.backend.release();
  },
};

describe.each([['a'], ['a', 'b']])('with the files %s %s in view', (...given) => {
  const names = given.filter((name) => name !== undefined);
  describe.each(Object.entries(STATES))('a jump that is %s', (_, race) => {
    it.each(Object.keys(CHANGES) as (keyof typeof CHANGES)[])('goes on when %s', async (what) => {
      const [by, change] = CHANGES[what];
      const shown = await amongMatches(names, by);
      await race(
        shown,
        () => shown.key('Home'),
        () => change(shown),
      );
      await settle();
      expect(top(shown)).toBe('a0');
      expect(shown.place().anchor).toMatchObject({ line: 0, px: 0 });
    });

    it('leads to the last record, to a number and to a share', async () => {
      const last = names.at(-1);
      const shown = await amongMatches(names, 'search');
      const [, empty] = CHANGES['the search is emptied'];
      await race(
        shown,
        () => shown.key('End'),
        () => empty(shown),
      );
      await settle();
      expect(rowsOf(shown).at(-1)).toBe(`${last}${RECORDS - 1}`);

      void shown.session.setSearch('gold', { isNow: true });
      await settle();
      await race(
        shown,
        () => shown.session.goTo({ number: 300 }),
        () => empty(shown),
      );
      await settle();
      expect(top(shown)).toBe(`${last}299`);

      void shown.session.setSearch('gold', { isNow: true });
      await settle();
      await race(
        shown,
        () => shown.session.goTo({ fraction: 0.25 }),
        () => empty(shown),
      );
      await settle();
      expect(top(shown)).toBe(names.length > 1 ? 'a450' : 'a225');
    });
  });
});

const empty = ({ session }: Shown) => void session.setSearch('', { isNow: true });
/** The new view waits until `release`, and the old rows are still there. */
async function emptying(shown: Shown): Promise<void> {
  shown.backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  empty(shown);
  await settle();
}

it('a jump between the last key in the search and the new view leads there, too', async () => {
  const shown = await amongMatches(['a'], 'search');
  const before = viewOf(shown);
  void shown.session.setSearch('');
  shown.key('Home');
  await settle();
  expect(top(shown)).toBe('a1');
  expect(viewOf(shown)).toBe(before);
  void shown.session.setSearch('', { isNow: true });
  await settle();
  expect(top(shown)).toBe('a0');
});

it('the keys behind the jump are done in the new rows', async () => {
  const shown = await amongMatches(['a'], 'search');
  await STATES['on its way'](
    shown,
    () => {
      shown.host.focus();
      shown.key('Home');
      shown.key('ArrowDown');
      shown.key('ArrowDown');
    },
    () => empty(shown),
  );
  await settle();
  expect(top(shown)).toBe('a0');
  expect(shown.place().current?.id).toBe(shown.line(2).id);
});

it.each([
  ['the wheel', (shown: Shown) => void shown.wheel(7 * LINE), 'a22'],
  ['a click on a line', (shown: Shown) => shown.click(shown.rows()[3]?.querySelector('.code')), 'a1'],
])('%s after the jump wins over it', async (_, go, first) => {
  const shown = await amongMatches(['a'], 'search');
  await emptying(shown);
  shown.key('Home');
  await settle();
  go(shown);
  await settle();
  expect(top(shown)).toBe(first);
  shown.backend.release();
  await settle();
  expect(top(shown)).toBe(first);
});

it('a jump that has ended is not made again with a later view', async () => {
  const shown = await amongMatches(['a'], 'search');
  shown.session.goTo({ fraction: 0.5 });
  await settle();
  const first = top(shown);
  empty(shown);
  await settle();
  expect(top(shown)).toBe(first);
  // Nor one that was made while a filter was on its way that was refused, or called back.
  shown.session.goTo('first');
  await settle();
  void shown.session.setSearch('gold', { isNow: true });
  await settle();
  for (const end of ['refused', 'called back']) {
    shown.backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    void shown.session.setFilter('n >= 7');
    await settle();
    shown.key('End');
    await settle();
    if (end === 'called back') shown.session.callBackFilter();
    else {
      shown.backend.reply = ({ op }) => (op === 'view.open' ? failure('filter') : undefined);
      void shown.session.setFilter('n >= 8');
    }
    await settle();
    shown.backend.release();
    await settle();
    const before = top(shown);
    expect(before).not.toBe('a1');
    empty(shown);
    await settle();
    expect(top(shown), end).toBe(before);
    void shown.session.setSearch('gold', { isNow: true });
    await settle();
    shown.key('Home');
    await settle();
  }
});

describe('with two files in view, a record that a change leads to', () => {
  /** A record of each file that is listed before and after the search is emptied, far from both ends. */
  const RECORD = 700;
  /** It is the same in both files. */
  const id = '20476';

  for (const [state, race] of Object.entries(STATES)) {
    it.each(['a', 'b'])(`wins over the jump before it, which is ${state}: %s`, async (name) => {
      const shown = await amongMatches(['a', 'b'], 'search');
      const of = file(shown, name);
      let isThere: Promise<boolean> | null = null;
      await race(
        shown,
        () => {
          shown.key('Home');
          isThere = shown.session.goToRecord([], id, of);
        },
        () => empty(shown),
      );
      await settle();
      expect(await isThere).toBe(true);
      expect(rowsOf(shown)).toContain(`${name}${RECORD}`);
      expect(rowsOf(shown)).not.toContain('a0');
    });

    // There the jump comes last, see below.
    if (state === 'drawn in the old rows, which were about to go') continue;
    it.each(['a', 'b'])(
      `wins when the new rows are on their way, and the jump is ${state}: %s`,
      async (name) => {
        const shown = await amongMatches(['a', 'b'], 'search');
        const of = file(shown, name);
        let isThere: Promise<boolean> | null = null;
        await race(
          shown,
          () => shown.key('Home'),
          () => {
            empty(shown);
            isThere = shown.session.goToRecord([], id, of);
          },
        );
        await settle();
        expect(await isThere).toBe(true);
        expect(rowsOf(shown)).toContain(`${name}${RECORD}`);
        expect(rowsOf(shown)).not.toContain('a0');
      },
    );
  }

  it.each(['a', 'b'])('wins over the line of "Show in context" before it: %s', async (name) => {
    const shown = await amongMatches(['a', 'b'], 'search');
    shown.backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    void shown.session.showInContext(shown.line(4));
    await settle();
    const isThere = shown.session.goToRecord([], id, file(shown, name));
    await settle();
    shown.backend.release();
    await settle();
    expect(await isThere).toBe(true);
    expect(rowsOf(shown)).toContain(`${name}${RECORD}`);
  });

  it.each(['a', 'b'])('gives way to a jump after it: %s', async (name) => {
    const shown = await amongMatches(['a', 'b'], 'search');
    const of = file(shown, name);
    shown.backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    empty(shown);
    const isThere = shown.session.goToRecord([], id, of);
    await settle();
    shown.key('Home');
    await settle();
    shown.backend.release();
    await settle();
    expect(top(shown)).toBe('a0');
    // Else the page would say that the filter hides the record.
    expect(await isThere).toBe(true);
  });
});

describe('a jump stays with its list', () => {
  it.each(Object.keys(STATES).slice(0, 2) as (keyof typeof STATES)[])(
    'when another file is chosen alone: %s',
    async (state) => {
      const shown = await amongMatches(['a'], 'search');
      view(shown, file(shown, 'b'));
      await settle();
      shown.wheel(40 * LINE);
      await settle();
      const own = top(shown);
      expect(own).not.toBe('b1');
      view(shown, file(shown, 'a'));
      await settle();
      await STATES[state](
        shown,
        () => shown.key('Home'),
        () => view(shown, file(shown, 'b')),
      );
      await settle();
      expect(top(shown)).toBe(own);
    },
  );

  it('when one file of several is chosen alone', async () => {
    const shown = await amongMatches(['a', 'b'], 'search');
    const before = top(shown);
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    shown.key('End');
    view(shown, file(shown, 'b'));
    shown.backend.release();
    await settle();
    expect(top(shown)).toBe(before);
  });

  it('and the first row stays when a file is added', async () => {
    const shown = await amongMatches(['a'], 'search');
    const before = top(shown);
    await STATES['on its way'](
      shown,
      () => shown.key('End'),
      () => {
        view(shown, file(shown, 'a'), file(shown, 'b'));
        empty(shown);
      },
    );
    await settle();
    expect(top(shown)).toBe(before);
  });

  it('a jump after another file was chosen is made there', async () => {
    for (const names of [['b'], ['b', 'a']]) {
      const shown = await amongMatches(['a'], 'search');
      view(shown, file(shown, 'b'));
      await settle();
      shown.key('End');
      await settle();
      view(shown, file(shown, 'a'));
      await settle();
      shown.backend.reply = ({ op }) => (op === 'view.open' || op === 'view.window' ? 'hold' : undefined);
      view(shown, ...names.map((name) => file(shown, name)));
      shown.key('Home');
      await settle();
      shown.backend.release();
      await settle();
      expect(top(shown)).toMatch(/^[ab]1$/);
    }
  });
});

it('a jump after "Show in context" wins over the line', async () => {
  const shown = await amongMatches(['a'], 'search');
  shown.backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  void shown.session.showInContext(shown.line(4));
  await settle();
  shown.key('Home');
  await settle();
  shown.backend.release();
  await settle();
  expect(top(shown)).toBe('a0');
  expect(shown.session.place?.search).toBe('');
});

it('a record that is gone to after the jump wins over it', async () => {
  const shown = await amongMatches(['a'], 'search');
  const { id } = shown.line(5);
  const said = rowsOf(shown)[5];
  await STATES['on its way'](
    shown,
    () => shown.key('Home'),
    () => {
      empty(shown);
      void shown.session.goToRecord([], id);
    },
  );
  await settle();
  expect(rowsOf(shown)).toContain(said);
  expect(shown.place().current?.id).toBe(id);
});

describe('what the user does after the jump', () => {
  it('↓ in the old rows ends it', async () => {
    const shown = await amongMatches(['a'], 'search');
    await emptying(shown);
    shown.key('Home');
    await settle();
    for (let n = 0; n < 4; n++) shown.key('ArrowDown');
    await settle();
    const { id } = shown.place().current as { id: string };
    expect(id).toBe(shown.line(4).id);
    shown.backend.release();
    await settle();
    expect(shown.place().current?.id).toBe(id);
  });

  it('a click on a line ends it while it is on its way, too', async () => {
    const shown = await amongMatches(['a'], 'search');
    const before = top(shown);
    shown.backend.reply = ({ op }) => (op === 'view.window' || op === 'view.open' ? 'hold' : undefined);
    shown.key('Home');
    shown.click(shown.rows()[3]?.querySelector('.code'));
    empty(shown);
    shown.backend.release();
    await settle();
    expect(top(shown)).toBe(before);
  });

  /** A click as the mouse makes it: `detail` counts those that come fast one after the other. */
  function press(shown: Shown, part: () => Element | null | undefined, times = 1): void {
    for (let detail = 1; detail <= times; detail++) {
      const about = { detail, button: 0, bubbles: true, cancelable: true };
      // The row can have been drawn anew since the first one.
      for (const type of detail === 2 ? ['click', 'dblclick'] : ['click'])
        (part() ?? shown.host).dispatchEvent(new MouseEvent(type, about));
    }
  }
  const codeOf = (shown: Shown, row: number) => shown.rows()[row]?.querySelector('.code');

  it.each([
    ['a click that expands a record', (shown: Shown) => press(shown, () => codeOf(shown, 3)), 'open'],
    [
      'a click on the arrow',
      (shown: Shown) => press(shown, () => shown.rows()[3]?.querySelector('.fold')),
      'open',
    ],
    [
      'a click on a row without an arrow',
      async (shown: Shown) => {
        shown.session.toggleFold(shown.line(3));
        await settle();
        shown.key('Home');
        await settle();
        press(shown, () => codeOf(shown, 4));
      },
      'open',
    ],
  ])('%s ends it', async (_, go, kind) => {
    const shown = await amongMatches(['a'], 'search');
    await emptying(shown);
    shown.key('Home');
    await settle();
    const first = top(shown);
    const { id } = shown.line(3);
    await go(shown);
    await settle();
    expect(shown.line(3)).toMatchObject({ id, kind });
    const current = shown.place().current?.key;
    shown.backend.release();
    await settle();
    expect(top(shown)).toBe(first);
    expect(shown.place().current?.key).toBe(current);
  });

  it('a double click that waits for its line ends it', async () => {
    // The text of a record is so long that it is asked for when the record is expanded.
    const long = fileOf(
      Array.from({ length: 90 }, (_, n) => {
        const plan = n % 3 === 1 ? 'gold' : 'free';
        return `{"f":"a","n":${n},"p":"${plan}","t":"${'made up '.repeat(2_000)}"}`;
      }),
    );
    const shown = await showView({ samples: [long] });
    open.push(shown);
    const edit = vi.fn();
    shown.session.attachEditors({ editing: { edit } } as unknown as Editors);
    void shown.session.setSearch('gold', { isNow: true });
    await settle();
    await emptying(shown);
    shown.key('Home');
    await settle();
    expect(top(shown)).toBe('a1');
    shown.backend.reply = ({ op }) => (op === 'view.open' || op === 'record.get' ? 'hold' : undefined);
    press(shown, () => shown.rows()[3]?.querySelector('[data-path]:not(.p)'), 2);
    await settle();
    expect(shown.host.querySelector('.k-waiting')).not.toBeNull();
    expect(edit).not.toHaveBeenCalled();
    shown.backend.release();
    await settle();
    expect(top(shown)).toBe('a1');
  });

  it('a line that is shown for another reason ends it', async () => {
    const shown = await amongMatches(['a'], 'search');
    const line = shown.line(4);
    const said = rowsOf(shown)[4];
    await emptying(shown);
    shown.key('Home');
    await settle();
    shown.view.showLine?.(line);
    await settle();
    shown.backend.release();
    await settle();
    expect(rowsOf(shown)).toContain(said);
    expect(shown.place().current?.id).toBe(line.id);
  });
});

it.each(['first', 'then'])(
  'a file that cannot be opened has its row, and a jump (%s) leaves it',
  async (when) => {
    const shown = await showView({ samples: ['a', 'b'].map(sample) }, {}, (backend) => {
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    });
    open.push(shown);
    await settle();
    const a = file(shown, 'a');
    view(shown, a);
    if (when === 'first') shown.key('Home');
    view(shown, a, file(shown, 'b'));
    if (when === 'then') shown.key('Home');
    await settle();
    shown.backend.reply = (message) =>
      message.op === 'view.open' && message.file === a.info.id ? failure('internal') : undefined;
    const [asked] = shown.backend.requests('view.open').filter((one) => one.file === a.info.id);
    shown.backend.push({ re: asked?.id, ...failure('internal') });
    await settle();
    expect(shown.texts()[0]).toContain('a.jsonl');
    await until(() => rowsOf(shown).includes('b0'), 'the rows of b');
  },
);

it.each([
  ['a view that was on its way is not wanted any more', true],
  ['the text is as before when the pause ends', false],
])('a jump is over when no other view comes: %s', async (_, isNow) => {
  const shown = await amongMatches(['a'], 'search');
  const { session } = shown;
  shown.backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  void session.setSearch('goldx', { isNow });
  await settle();
  if (!isNow) void session.setSearch('gold');
  shown.key('End');
  await settle();
  const before = top(shown);
  void session.setSearch('gold');
  await until(() => !session.isViewComing, 'the end of the pause');
  shown.backend.release();
  await settle();
  empty(shown);
  await settle();
  expect(top(shown)).toBe(before);
});

it('a jump where nothing matches is over, and the place is kept', async () => {
  const shown = await amongMatches(['a'], 'search');
  const before = top(shown);
  void shown.session.setSearch('nobody has this', { isNow: true });
  await settle();
  expect(shown.rows()).toHaveLength(0);
  shown.key('Home');
  await settle();
  empty(shown);
  await settle();
  expect(top(shown)).toBe(before);
});

it('a jump does not come back with its file, when another one was chosen since', async () => {
  const shown = await amongMatches(['a'], 'search');
  const before = top(shown);
  shown.backend.reply = ({ op }) => (op === 'view.window' || op === 'view.open' ? 'hold' : undefined);
  shown.key('Home');
  view(shown, file(shown, 'b'));
  await settle();
  view(shown, file(shown, 'a'));
  shown.backend.release();
  await settle();
  expect(top(shown)).toBe(before);
});
