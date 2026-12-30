// Stages of the demo server: chains as conditions and as texts, the rules of a tree, the
// requests, and what a session keeps. The rules are those of the program.
import { afterEach, describe, expect, it } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { compile, type Tested } from '../src/demo/evaluate.ts';
import { STAGE_DEPTH, STAGE_TEXTS_BYTES, STAGES } from '../src/demo/limits.ts';
import { DemoServer, type DemoSession } from '../src/demo/server.ts';
import { conditionOf, DemoStages, joinedText, makeSound } from '../src/demo/stages.ts';
import type {
  ContainerPath,
  SessionPlace,
  SessionStage,
  Stage,
  StageChange,
  StageFilter,
  StageId,
} from '../src/protocol/index.ts';
import { chainOf } from '../src/stages.ts';
import * as filters from '../src/texts/filters.ts';
import * as stageTexts from '../src/texts/stages.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { fileOf } from './view.ts';

const link = (text: string): StageFilter => ({ text });
const rest = (text: string): StageFilter => ({ text, rest: true });
/** What a refusal looks like, thrown by the server or told to a tab. */
const refusal = (code: string, message: unknown, more: object = {}) =>
  expect.objectContaining({ code, message, ...more });

// ------------------------------------------------------------------- chains

describe('a chain as text', () => {
  it.each([
    // The table of the phase plan, which the core runs too.
    ['level == "error"', '(not (level == "error") or $valid == false or $bytes > 67108864)'],
    ['"timeout"', '(not ("timeout") or $bytes > 67108864)'],
    ['$line > 5', '(not ($line > 5))'],
    [
      'level == "error" or "panic"',
      '(not (level == "error" or "panic") or $valid == false and not ($bytes < 0 or "panic") or $bytes > 67108864)',
    ],
    [
      'not (a or "x") and b',
      '(not (not (a or "x") and b) or $valid == false and not (not ($bytes >= 0 or "x") and $bytes < 0) or $bytes > 67108864)',
    ],
    [
      'not not a or "x"',
      '(not (not not a or "x") or $valid == false and not (not not $bytes < 0 or "x") or $bytes > 67108864)',
    ],
    // `$valid` and `$raw` need the record, also beside what is known without it.
    ['len($raw) == $bytes', '(not (len($raw) == $bytes) or $bytes > 67108864)'],
    ['$valid == ($line > 3)', '(not ($valid == ($line > 3)) or $bytes > 67108864)'],
    // Some tests are known of a record that is too large, and others are not.
    ['$line > 5 or "x"', '(not ($line > 5 or "x") or $bytes > 67108864 and not ($line > 5 or $bytes < 0))'],
    [
      '$line == 1 and not $valid or a',
      '(not ($line == 1 and not $valid or a) or $valid == false and not ($line == 1 and not $valid or $bytes < 0) ' +
        'or $bytes > 67108864 and not ($line == 1 and not $bytes >= 0 or $bytes < 0))',
    ],
    // Literals alone are known of a broken record, and not of one that is too large.
    ['1 == 1', '(not (1 == 1) or $bytes > 67108864)'],
    ['true or $line > 5', '(not (true or $line > 5) or $bytes > 67108864 and not ($bytes < 0 or $line > 5))'],
    // A text search inside a value counts, and a text or a pattern that is a value does not.
    ['("a" and $line > 2) == true', '(not (("a" and $line > 2) == true) or $bytes > 67108864)'],
    ['("a") == $line', '(not (("a") == $line))'],
    ['len("a") == $line', '(not (len("a") == $line))'],
    ['len(/x/) == $line', '(not (len(/x/) == $line))'],
    ['$bytes > len(("a"))', '(not ($bytes > len(("a"))))'],
    [
      'any("x", "a") or $line > 5',
      '(not (any("x", "a") or $line > 5) or $bytes > 67108864 and not ($bytes < 0 or $line > 5))',
    ],
    // Words and parentheses in names, texts, patterns and calls end no test.
    [
      '."and" == 1 and "x and (y"',
      '(not (."and" == 1 and "x and (y") or $valid == false and not ($bytes < 0 and "x and (y") or $bytes > 67108864)',
    ],
    [
      'a.or matches /( and |\\))/ || /[(/]/i',
      '(not (a.or matches /( and |\\))/ || /[(/]/i) or $valid == false and not ($bytes < 0 || /[(/]/i) or $bytes > 67108864)',
    ],
    [
      'any(a, b and c) or a not in [1, 2] or x is not string or "t"',
      '(not (any(a, b and c) or a not in [1, 2] or x is not string or "t") or $valid == false and not ' +
        '($bytes < 0 or $bytes < 0 or $bytes < 0 or "t") or $bytes > 67108864)',
    ],
    [
      '((a)) and !(!b) and (a == 1) != (b == 1) and "t"',
      '(not (((a)) and !(!b) and (a == 1) != (b == 1) and "t") or $valid == false and not ' +
        '((($bytes < 0)) and !(!$bytes < 0) and $bytes < 0 and "t") or $bytes > 67108864)',
    ],
    ['a == 1or"t"', '(not (a == 1or"t") or $valid == false and not ($bytes < 0or"t") or $bytes > 67108864)'],
  ])('the rest of %s', (text, expected) => {
    expect(joinedText([link('service == "pay"'), rest(text)])).toBe(`(service == "pay") and ${expected}`);
    expect(joinedText([rest(text)])).toBe(expected);
  });

  it('without a rest', () => {
    for (const text of [' a == 1 ', '\u{feff}\u{a0}a == 1\r\n\u{3000}']) {
      expect(joinedText([link(text)])).toBe('a == 1');
      expect(joinedText([link(text), rest(text)])).toMatch(/^\(a == 1\) and \(not \(a == 1\) or/);
    }
    expect(joinedText([link('a'), link('b or c')])).toBe('(a) and (b or c)');
  });

  it('a chain that does not compile has no text', () => {
    for (const within of [[], [link(' ')]]) {
      expect(() => joinedText(within)).toThrow(refusal('filter', filters.expectedFieldOrValue));
    }
    const wrong = refusal('filter', filters.expectedValueAfter('=='), {
      link: 1,
      span: { start: 4, end: 4 },
    });
    expect(() => joinedText([link('a'), rest('b ==')])).toThrow(wrong);
  });
});

const TOO_LARGE = 67_108_865;
/** Valid, broken and empty records, and one that is too large to test. */
const RECORDS: Tested[] = [
  ...['{"a":1,"b":1,"s":"error"}', '{"a":1,"b":2,"s":"timeout"}', '{"a":2}', '{"a":null}', '5'].map(
    (raw) => ({ state: 'valid' as const, value: JSON.parse(raw) as unknown, raw }),
  ),
  ...['{"a":1,"b":', 'panic: timeout', ''].map((raw) => ({ state: 'broken' as const, raw })),
].map((record, at) => ({ ...record, line: at + 1, bytes: record.raw.length }));
RECORDS.push({ state: 'large', line: RECORDS.length + 1, bytes: TOO_LARGE, raw: '' });
const TEXTS = [
  ...['a == 1', 'not (a == 1)', 'missing(b)', 's contains "time"', '"timeout"', '/pan+ic/i', 'not "timeout"'],
  ...[
    '$valid',
    '$valid == false',
    '$line > 5',
    '$bytes > 20',
    '$line > 8 or a == 1',
    's == "error" or "panic"',
  ],
  ...['a == 1 and (b == 1 or $line < 3)', 'not (a or "panic") and not ($line == 7 or b)'],
];
const LINKS = TEXTS.flatMap((text) => [link(text), rest(text)]);
const matching = (test: (record: Tested) => boolean) => RECORDS.filter(test).map(({ line }) => line);

it('a chain is its links one by one', () => {
  const through = ({ text, rest }: StageFilter) => {
    const alone = compile(text);
    return (record: Tested) => (alone.test(record) === true) !== (rest ?? false);
  };
  for (const [one, first] of LINKS.entries()) {
    for (const [two, second] of LINKS.entries()) {
      const third = LINKS[(one * 7 + two * 3) % LINKS.length] as StageFilter;
      const tests = [first, second, third].map(through);
      const expected = matching((record) => tests.every((test) => test(record)));
      const name = JSON.stringify([first, second, third]);
      const stages = conditionOf('', [first, second, third]);
      expect(
        matching((record) => stages?.test(record) === true),
        name,
      ).toEqual(expected);
      if (third.rest) continue;
      // The last one stands in the bar.
      const bar = conditionOf(third.text, [first, second]);
      expect(
        matching((record) => bar?.test(record) === true),
        name,
      ).toEqual(expected);
    }
  }
});

it('the text has the records of the chain', () => {
  for (const first of LINKS) {
    for (const second of LINKS) {
      const within = [first, second];
      const [chain, copy] = [conditionOf('', within), compile(joinedText(within))];
      const expected = matching((record) => chain?.test(record) === true);
      expect(
        matching((record) => copy.test(record) === true),
        JSON.stringify(within),
      ).toEqual(expected);
    }
  }
});

it('a record that is too large counts as in the program', () => {
  const large = RECORDS.at(-1) as Tested;
  const test = (within: StageFilter[]) => conditionOf('', within)?.test(large);
  // It is a match of a rest, and cannot be tested below that.
  expect(test([rest('a == 1')])).toBe(true);
  expect(test([rest('a == 1'), link('b == 1')])).toBeNull();
  // A test that says no is an answer.
  expect(test([link('a == 1'), link('$line < 2')])).toBe(false);
});

it('a wrong link is named', () => {
  const at = (link: number | undefined) =>
    refusal('filter', filters.expectedValueAfter('=='), { link, span: { start: 4, end: 4 } });
  expect(() => conditionOf('a', [link('a'), rest('b ==')])).toThrow(at(1));
  expect(() => conditionOf('b ==', [link('a')])).toThrow(at(undefined));
  expect(() => conditionOf('', [link(' ')])).toThrow(refusal('filter', filters.expectedFieldOrValue));
  expect(() => conditionOf('', [link('/(/')])).toThrow(refusal('regex', expect.any(String), { link: 0 }));
});

const patterns = (count: number, pattern = '/a/') => new Array(count).fill(pattern).join(' or ');

it('patterns count in the whole chain', () => {
  const tooMany = filters.tooManyStagePatterns(100);
  expect(conditionOf('', [link(patterns(60)), rest(patterns(40))])).not.toBeNull();
  const spanOf41 = { start: 40 * 7, end: 40 * 7 + 3 };
  expect(() => conditionOf('', [link(patterns(60)), link(patterns(41))])).toThrow(
    refusal('regex', tooMany, { link: 1, span: spanOf41 }),
  );
  expect(() => conditionOf(patterns(41), [link(patterns(60))])).toThrow(
    refusal('regex', tooMany, { link: undefined, span: spanOf41 }),
  );
  // Those of all links above count, and not only of the last one.
  const forty = link(patterns(40));
  const inThird = refusal('regex', tooMany, { link: 2, span: { start: 20 * 7, end: 20 * 7 + 3 } });
  expect(() => conditionOf('', [forty, forty, forty])).toThrow(inThird);
  expect(() => joinedText([forty, forty, forty])).toThrow(inThird);
  // One filter alone says it as the program does.
  expect(conditionOf(patterns(100), [])).not.toBeNull();
  const alone = filters.tooManyPatterns(100);
  expect(() => conditionOf(patterns(101), [])).toThrow(
    refusal('regex', alone, { span: { start: 700, end: 703 } }),
  );
});

it('a chain has limits', () => {
  const deep = (count: number) => new Array<StageFilter>(count).fill(link('a'));
  expect(conditionOf('a', deep(STAGE_DEPTH))).not.toBeNull();
  expect(() => conditionOf('', deep(STAGE_DEPTH + 1))).toThrow(
    refusal('stage_refused', stageTexts.chainTooDeep(20)),
  );
  // Each é has two bytes.
  const half = `"${'é'.repeat(STAGE_TEXTS_BYTES / 4 - 1)}"`;
  expect(conditionOf('', [link(half), link(half)])).not.toBeNull();
  expect(() => conditionOf('', [link(half), link(`${half} `)])).toThrow(
    refusal('filter', stageTexts.filtersTooLongTogether),
  );
});

it('the last link is marked', () => {
  const marks = (text: string, within: StageFilter[]) =>
    conditionOf(text, within)?.highlights.map((mark) => mark.kind === 'text' && mark.text);
  expect(marks('"c"', [link('"a"'), link('"b"')])).toEqual(['c']);
  expect(marks('', [link('"a"'), rest('"b"')])).toEqual(['b']);
  expect(marks('', [link('"a"'), link('x == 1')])).toEqual([]);
});

// ------------------------------------------------------------------ a tree

const NUMBERS = '/numbers.jsonl';
const LISTS = '/lists.json';
const SAMPLES: SampleFile[] = [
  { ...fileOf(Array.from({ length: 200 }, (_, n) => JSON.stringify({ n }))), name: 'numbers.jsonl' },
  {
    ...{ dir: '/', name: 'lists.json', kind: 'json', sizeLabel: '' },
    content: [
      { key: 'a', value: '[1, 2, 3, 4]' },
      { key: 'b', value: '[5, 6]' },
    ],
  },
];

/** The tree of one container, without requests. */
function aTree() {
  const server = new DemoServer({ samples: SAMPLES });
  const stages = new DemoStages(server);
  const file = server.file(1);
  const change = (step: StageChange) => stages.change(file, [], step);
  return {
    change,
    tree: () => stages.get(file, []),
    ids: () => stages.get(file, []).map(({ id }) => id),
    add: (text: string, parent?: StageId, isRest = false) =>
      change({ kind: 'add', text, ...(parent !== undefined && { parent }), ...(isRest && { rest: true }) })
        .stage as StageId,
    edit: (stage: StageId, text: string) => change({ kind: 'edit', stage, text }),
    rename: (stage: StageId, name?: string) =>
      change({ kind: 'rename', stage, ...(name !== undefined && { name }) }),
    remove: (stage: StageId) => change({ kind: 'delete', stage }),
  };
}
type Tree = ReturnType<typeof aTree>;

/** A refused change leaves the tree as it is. */
function refused(tree: Tree, run: () => unknown, code: string, message: string): void {
  const before = structuredClone(tree.tree());
  expect(run).toThrow(refusal(code, message));
  expect(tree.tree()).toEqual(before);
}

it('a stage gets an id of its own', () => {
  const tree = aTree();
  expect([tree.add('a'), tree.add('b', 1)]).toEqual([1, 2]);
  tree.remove(2);
  expect(tree.add('b', 1)).toBe(3);
  tree.remove(1);
  expect(tree.tree()).toEqual([]);
  expect(tree.add('a')).toBe(4);
  expect(tree.add('b', 4)).toBe(5);
  expect(tree.add('c')).toBe(6);
  expect(tree.add('d', 4)).toBe(7);
  expect(tree.tree()).toEqual([
    { id: 4, text: 'a' },
    { id: 5, parent: 4, text: 'b' },
    { id: 6, text: 'c' },
    { id: 7, parent: 4, text: 'd' },
  ]);
});

it('a stage is there once', () => {
  const tree = aTree();
  const first = tree.add('a == 1');
  expect(tree.add('\u{feff} a == 1\n')).toBe(first);
  expect(tree.tree()).toEqual([{ id: 1, text: 'a == 1' }]);
  const others = tree.add(' a == 1', undefined, true);
  expect(others).not.toBe(first);
  expect(tree.add('a == 1', undefined, true)).toBe(others);
  // Below another stage it is another one.
  expect(tree.add('a == 1', first)).toBe(3);
});

it('a stage and its rest have one filter', () => {
  const tree = aTree();
  tree.add('a');
  tree.add('a', undefined, true);
  tree.add('b');
  tree.add('a', 3);
  const texts = () => tree.tree().map(({ text }) => text);
  tree.edit(1, ' c ');
  expect(texts()).toEqual(['c', 'c', 'b', 'a']);
  tree.edit(2, 'd');
  expect(texts()).toEqual(['d', 'd', 'b', 'a']);
  tree.edit(1, 'd');
  expect(texts()).toEqual(['d', 'd', 'b', 'a']);
  for (const stage of [1, 2]) {
    refused(tree, () => tree.edit(stage, 'b '), 'stage_refused', stageTexts.sameFilter);
  }
  // Also when only the rest is there.
  tree.remove(1);
  refused(tree, () => tree.edit(3, 'd'), 'stage_refused', stageTexts.sameFilter);
});

it('deleting takes all below', () => {
  const tree = aTree();
  tree.add('a');
  tree.add('b', 1);
  tree.add('c', 2);
  tree.add('d', 3);
  tree.add('b', 1, true);
  tree.remove(2);
  expect(tree.ids()).toEqual([1, 5]);
});

it('names are checked', () => {
  const tree = aTree();
  tree.add('a');
  const name = () => tree.tree()[0]?.name;
  tree.rename(1, ' é'.repeat(32));
  expect(name()).toBe(' é'.repeat(32).trim());
  tree.rename(1, '😀'.repeat(64));
  expect(name()).toBe('😀'.repeat(64));
  for (const wrong of ['x'.repeat(65), 'a\nb', 'a\u{7f}']) {
    refused(tree, () => tree.rename(1, wrong), 'bad_name', stageTexts.nameLength(64));
  }
  tree.rename(1, '  ');
  expect(tree.tree()).toEqual([{ id: 1, text: 'a' }]);
  tree.rename(1, 'x');
  tree.rename(1);
  expect(tree.tree()).toEqual([{ id: 1, text: 'a' }]);
});

it('the limits hold', () => {
  const deep = aTree();
  for (let level = 1; level <= STAGE_DEPTH; level++) deep.add('a', level > 1 ? level - 1 : undefined);
  refused(deep, () => deep.add('a', STAGE_DEPTH), 'stage_refused', stageTexts.chainTooDeep(20));

  const wide = aTree();
  for (let n = 1; n <= STAGES; n++) wide.add(`n == ${n}`);
  const full = stageTexts.tooManyStages(500);
  refused(wide, () => wide.add('a'), 'stage_refused', full);
  expect(wide.add('n == 7')).toBe(7); // it is there

  const long = aTree();
  const text = (bytes: number) => `"${'x'.repeat(bytes - 2)}"`;
  long.add(text(STAGE_TEXTS_BYTES - 10));
  long.add('12345678');
  long.rename(2, 'é');
  const tooLong = stageTexts.filtersTooLong;
  refused(long, () => long.add('1'), 'stage_refused', tooLong);
  refused(long, () => long.edit(2, '123456789'), 'stage_refused', tooLong);
  refused(long, () => long.rename(2, 'éa'), 'stage_refused', tooLong);
  long.edit(2, '1234567');
  long.add('1');
});

it('a stage that is gone', () => {
  const tree = aTree();
  tree.add('a');
  for (const run of [
    () => tree.add('b', 2),
    () => tree.edit(2, 'b'),
    () => tree.rename(2, 'b'),
    () => tree.remove(2),
  ]) {
    refused(tree, run, 'stage_refused', stageTexts.gone);
  }
});

it('a wrong filter becomes no stage', () => {
  const tree = aTree();
  tree.add('a');
  const wrong = { start: 4, end: 4 };
  for (const run of [() => tree.add('a ==', 1), () => tree.edit(1, 'a ==')]) {
    expect(run).toThrow(
      refusal('filter', filters.expectedValueAfter('=='), { span: wrong, link: undefined }),
    );
  }
  expect(() => tree.add('/(/')).toThrow(refusal('regex', expect.any(String)));
  for (const run of [() => tree.add(' '), () => tree.edit(1, '')]) {
    refused(tree, run, 'filter', stageTexts.needsFilter);
  }
});

const kept = (id: number, text: string, more: Partial<SessionStage> = {}): SessionStage => ({
  ...{ id, text, fraction: 0 },
  ...more,
});

it('a strange tree is made sound', () => {
  const sound = (stages: SessionStage[]) => makeSound(stages).map(({ id }) => id);
  // No id, one that is there, one that no server gives.
  expect(sound([kept(0, 'a'), kept(1, 'b'), kept(1, 'c'), kept(1.5, 'd'), kept(2 ** 32, 'e')])).toEqual([1]);
  // The parent comes later, is not there, is itself, or went.
  expect(
    sound([
      ...[kept(2, 'a', { parent: 1 }), kept(1, 'a'), kept(3, 'a', { parent: 3 })],
      ...[kept(4, 'a', { parent: 2 }), kept(5, 'a', { parent: 1 })],
    ]),
  ).toEqual([1, 5]);
  const deep = Array.from({ length: 22 }, (_, n) => kept(n + 1, 'a', n > 0 ? { parent: n } : {}));
  expect(sound(deep)).toHaveLength(STAGE_DEPTH);
  // Doubles and blanks, and what is below them.
  expect(
    sound([
      ...[kept(1, 'a'), kept(2, ' a '), kept(3, 'a', { rest: true }), kept(4, 'x', { parent: 2 })],
      ...[kept(5, ' \n'), kept(6, 'x', { parent: 5 })],
    ]),
  ).toEqual([1, 3]);
  // A bad name goes, and its stage stays with its place.
  const anchor = { id: '7', line: 0, px: 0 };
  expect(makeSound([kept(1, 'a', { name: 'a\nb', anchor }), kept(2, 'b', { name: 'fine' })])).toEqual([
    kept(1, 'a', { anchor }),
    kept(2, 'b', { name: 'fine' }),
  ]);
  const long = 'x'.repeat(STAGE_TEXTS_BYTES / 2);
  expect(sound([kept(1, long), kept(2, `${long}y`), kept(3, 'a')])).toEqual([1]);
  expect(sound(Array.from({ length: 100_000 }, (_, n) => kept(n + 1, `n == ${n}`)))).toHaveLength(STAGES);
});

it('random steps keep a sound tree', () => {
  let seed = 7;
  const random = (below: number) => {
    seed = (seed * 48_271) % 2_147_483_647;
    return seed % below;
  };
  const tree = aTree();
  let taken = 0;
  for (let step = 0; step < 3_000; step++) {
    const stage = random(60);
    const text = ['a', 'b', 'c', ' a ', 'a ==', ''][random(6)] as string;
    const steps = [
      () => tree.add(text, stage || undefined, random(2) === 1),
      () => tree.add(text, tree.ids().at(-1), random(2) === 1),
      () => tree.edit(stage, text),
      () => tree.rename(stage, ['x', '', 'a\nb'][random(3)]),
      () => random(4) === 0 && tree.remove(stage),
    ];
    const before = structuredClone(tree.tree());
    try {
      steps[random(steps.length)]?.();
      taken += 1;
    } catch {
      expect(tree.tree()).toEqual(before);
    }
    const now = tree.tree();
    expect(makeSound(now.map((one) => ({ ...one, fraction: 0 })))).toEqual(
      now.map((one) => ({ ...one, fraction: 0 })),
    );
  }
  expect(taken).toBeGreaterThan(500);
});

// ------------------------------------------------------------ the requests

const tabs: TestTab[] = [];
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
});

function start(sessions: DemoSession[] = []) {
  const server = new DemoServer({ samples: SAMPLES, sessions });
  const [tab, other] = [connect(server), connect(server)];
  tabs.push(tab, other);
  return { server, tab, other };
}
const treeOf = async (tab: TestTab, file = 1, container: ContainerPath = []) =>
  (await tab.ask('stages.get', { file, container })).stages;
const add = (tab: TestTab, text: string, file = 1, container: ContainerPath = []) =>
  tab.ask('stages.change', { file, container, change: { kind: 'add', text } });
const told = (tab: TestTab) => tab.events.filter(({ ev }) => ev === 'stages.updated');

it('a second tab hears of a change', async () => {
  const { tab, other } = start();
  const changes: StageChange[] = [
    { kind: 'add', text: 'n > 1' },
    { kind: 'edit', stage: 1, text: 'n > 2' },
    { kind: 'rename', stage: 1, name: 'more' },
    { kind: 'delete', stage: 1 },
  ];
  const answers: Stage[][] = [];
  for (const change of changes) {
    const answer = await tab.ask('stages.change', { file: 1, container: [], change });
    expect('stage' in answer).toBe(change.kind === 'add');
    answers.push(answer.stages);
  }
  await settle();
  expect(answers.map((stages) => stages.length)).toEqual([1, 1, 1, 0]);
  expect(told(other)).toEqual(
    answers.map((stages) => ({ ev: 'stages.updated', file: 1, container: [], stages })),
  );
  expect(told(tab)).toEqual([]);
});

it('a stage that is there is no news', async () => {
  const { tab, other } = start();
  const first = await add(tab, 'n > 1');
  await settle();
  expect(told(other)).toHaveLength(1);
  expect(await add(other, 'n > 1 ')).toMatchObject({ stage: first.stage, stages: first.stages });
  await expect(add(other, 'n >')).rejects.toEqual(refusal('filter', expect.any(String)));
  const same: StageChange = { kind: 'edit', stage: 1, text: 'n > 1' };
  await other.ask('stages.change', { file: 1, container: [], change: same });
  await settle();
  expect(told(tab)).toEqual([]);
  expect(told(other)).toHaveLength(1);
});

it('trees belong to a container', async () => {
  const { server, tab } = start();
  const lists = [0, 1].map((at) => [server.rootOf(LISTS)?.record(at).id ?? '']);
  await add(tab, 'n > 1');
  await add(tab, '. > 1', 2, lists[0]);
  await add(tab, '. > 2', 2, lists[1]);
  const texts = async (file: number, container: ContainerPath = []) =>
    (await treeOf(tab, file, container)).map(({ text }) => text);
  expect(await texts(1)).toEqual(['n > 1']);
  expect(await texts(2)).toEqual([]);
  expect(await texts(2, lists[0])).toEqual(['. > 1']);
  expect(await texts(2, lists[1])).toEqual(['. > 2']);
});

it('a file has so many lists with stages', async () => {
  const server = new DemoServer({ samples: [fileOf(Array.from({ length: 102 }, () => '[1,2]'))] });
  const tab = connect(server);
  const list = (at: number): ContainerPath => [server.file(1).root.record(at).id];
  for (let at = 0; at < 100; at++) await add(tab, '. > 1', 1, list(at));
  const full = refusal('stage_refused', stageTexts.tooManyLists(100));
  await expect(add(tab, '. > 1', 1, list(100))).rejects.toEqual(full);
  // What cannot be read is told first. A list with stages takes more.
  await expect(add(tab, '. >', 1, list(100))).rejects.toMatchObject({ code: 'filter' });
  await add(tab, '. > 2', 1, list(7));
  for (const stage of [1, 2]) {
    await tab.ask('stages.change', { file: 1, container: list(7), change: { kind: 'delete', stage } });
  }
  await add(tab, '. > 1', 1, list(100));
  await expect(add(tab, '. > 1', 1, list(7))).rejects.toEqual(full);
});

it('a closed file has no tree', async () => {
  const { tab } = start([work([])]);
  await add(tab, 'n > 1');
  await tab.ask('file.reload', { file: 1 });
  await tab.ask('index.rebuild', { file: 1 });
  expect(await treeOf(tab)).toHaveLength(1);
  await tab.ask('file.close', { file: 1 });
  await expect(treeOf(tab)).rejects.toEqual(refusal('not_open', expect.any(String)));
  const { file } = await tab.ask('file.open', { path: NUMBERS });
  expect(await treeOf(tab, file.id)).toEqual([]);
});

it('a view shows a stage', async () => {
  const { tab } = start();
  const within = [link('n >= 50'), rest('n < 150')];
  const { view } = await tab.ask('view.open', {
    ...{ file: 1, container: [] },
    spec: { mode: 'filter', text: 'n != 199', within },
  });
  await settle();
  expect(tab.events.at(-1)).toMatchObject({ ev: 'view.count', view: view.id, matched: 49, done: true });
});

it('a chain that is too long for one filter', async () => {
  const { tab } = start();
  const copy = (within: StageFilter[]) => tab.ask('stages.text', { within });
  expect((await copy([link('a'), rest('$line > 5')])).text).toBe('(a) and (not ($line > 5))');
  const refusedCopy = refusal('filter', stageTexts.tooLongForOneFilter);
  // The patterns stand in the copy twice, the parentheses get three more, the text is there twice.
  const onText = `${patterns(60)} or a`;
  const deep = `${'('.repeat(199)}a${')'.repeat(199)}`;
  const long = `"${'x'.repeat(600_000)}" or a`;
  for (const text of [onText, deep, long]) {
    await expect(copy([rest(text)])).rejects.toEqual(refusedCopy);
  }
  await expect(copy([link('a ==')])).rejects.toEqual(refusal('filter', expect.any(String), { link: 0 }));
});

// ------------------------------------------------------------- the session

const place = (container: ContainerPath, more: Partial<SessionPlace> = {}): SessionPlace => ({
  ...{ file: NUMBERS, container, fraction: 0 },
  ...more,
});
const work = (places: SessionPlace[]): DemoSession => ({
  ...{ name: 'work', files: [NUMBERS, LISTS], state: 'open' },
  view: { active: NUMBERS, places },
});
const at = (id: string) => ({ id, line: 0, px: 0 });
const saved = (server: DemoServer) => server.sessions.opened?.view.places;
const save = (tab: TestTab, ...places: SessionPlace[]) =>
  tab.ask('session.save', { view: { active: NUMBERS, places } });

it('a tree comes back', async () => {
  const stages = [
    kept(3, 'n > 1', { name: 'more', anchor: at('5'), fraction: 0.5 }),
    kept(5, 'n > 9', { parent: 3, rest: true }),
    kept(6, 'x', { parent: 4 }),
  ];
  const { server, tab } = start([work([place([], { stages, stage: 5 })])]);
  expect(await treeOf(tab)).toEqual([
    { id: 3, name: 'more', text: 'n > 1' },
    { id: 5, parent: 3, text: 'n > 9', rest: true },
  ]);
  // No id is given twice.
  const { stage, stages: tree } = await add(tab, 'n > 2');
  expect(stage).toBe(6);
  expect(chainOf(tree, 5)).toEqual([link('n > 1'), rest('n > 9')]);
  // Places are those of the message, and the tree is that of the server.
  await save(tab, place([], { stages: [kept(3, 'n > 1', { fraction: 0.7 })], stage: 6, filter: 'n < 5' }));
  expect(saved(server)).toEqual([
    place([], {
      stages: [
        kept(3, 'n > 1', { name: 'more', fraction: 0.7 }),
        kept(5, 'n > 9', { parent: 3, rest: true }),
        kept(6, 'n > 2'),
      ],
      ...{ stage: 6, filter: 'n < 5' },
    }),
  ]);
});

it('a tree without a free id takes no stage', async () => {
  const { tab } = start([work([place([], { stages: [kept(2 ** 32 - 1, 'a')] })])]);
  await expect(add(tab, 'b')).rejects.toEqual(refusal('stage_refused', expect.any(String)));
  expect(await treeOf(tab)).toEqual([{ id: 2 ** 32 - 1, text: 'a' }]);
});

it('a tab that is behind brings nothing back', async () => {
  const stages = [kept(1, 'n > 1'), kept(2, 'n > 2', { parent: 1 })];
  const behind = place([], { stages, stage: 2 });
  const { server, tab, other } = start([work([behind])]);
  await treeOf(tab);
  await other.ask('stages.change', { file: 1, container: [], change: { kind: 'delete', stage: 2 } });
  await save(tab, behind);
  expect(saved(server)).toEqual([place([], { stages: [kept(1, 'n > 1')] })]);
});

/** A record of the first file that can hold a list, and a list of the second one. */
const [INSIDE, IN_LISTS] = [1, 2].map((file) => {
  const { id } = new DemoServer({ samples: SAMPLES, sessions: [] }).file(file).root.record(1);
  return [id];
}) as [ContainerPath, ContainerPath];

it('a tree of another tab stays', async () => {
  const tree = place([...INSIDE], {
    ...{ filter: 'x', stage: 1, anchor: at('9') },
    stages: [kept(1, 'n > 1', { anchor: at('3'), fraction: 0.2 })],
  });
  const first = place([]);
  const { server, tab, other } = start([work([first, tree])]);
  await other.ask('stages.change', {
    ...{ file: 1, container: INSIDE },
    change: { kind: 'add', text: 'n > 2' },
  });
  const now = { ...tree, stages: [...(tree.stages ?? []), kept(2, 'n > 2')] };
  // Without the file, and with only the top of it.
  await save(tab);
  expect(saved(server)).toEqual([first, now]);
  await save(tab, first);
  expect(saved(server)).toEqual([first, now]);
  // A tree for which there is no place: the file shows itself.
  await add(other, '$line > 1', 2, IN_LISTS);
  await save(tab, first);
  expect(saved(server)).toEqual([
    ...[first, now],
    { ...first, file: LISTS },
    { ...place(IN_LISTS, { stages: [kept(1, '$line > 1')] }), file: LISTS },
  ]);
});

it('the last stage stays deleted', async () => {
  const { server, tab } = start([work([place(['1'], { stages: [kept(1, 'n > 1')], stage: 1 })])]);
  await tab.ask('stages.change', { file: 1, container: ['1'], change: { kind: 'delete', stage: 1 } });
  // The place is not moved any more, so the page does not name it.
  await save(tab, place([]));
  expect(saved(server)).toEqual([place([])]);
  expect(await treeOf(tab, 1, ['1'])).toEqual([]);
});

it('a strange tree of a tab is not kept', async () => {
  const { server, tab } = start([work([])]);
  await save(tab, place([], { stages: [kept(1, 'a'), kept(1, 'b')], stage: 9 }));
  expect(saved(server)).toEqual([place([], { stages: [kept(1, 'a')] })]);
});

it('only a list that is there gets stages', async () => {
  const { tab } = start([work([])]);
  const change = (step: StageChange, container: ContainerPath) =>
    tab.ask('stages.change', { file: 1, container, change: step });
  await expect(change({ kind: 'add', text: 'a' }, ['1'])).rejects.toMatchObject({ code: 'container_gone' });
  await expect(change({ kind: 'add', text: 'a ==' }, ['1'])).rejects.toMatchObject({ code: 'filter' });
  await expect(change({ kind: 'delete', stage: 1 }, ['1'])).rejects.toMatchObject({ code: 'stage_refused' });
  expect(await treeOf(tab, 1, ['1'])).toEqual([]);
  expect(await change({ kind: 'add', text: 'a' }, INSIDE)).toMatchObject({ stage: 1 });
});

it('a list whose last id is given takes no more stages', async () => {
  const place = { file: '/b.jsonl', container: [], fraction: 0 };
  const { samples } = new DemoServer();
  const path = `${samples[0]?.dir}${samples[0]?.name}`;
  const stages = [{ id: 0xffff_ffff, text: 'a == 1', fraction: 0 }];
  const view = { active: path, places: [{ ...place, file: path, stages }] };
  const tab = connect(new DemoServer({ sessions: [{ name: 'one', files: [path], state: 'open', view }] }));
  await expect(add(tab, 'b')).rejects.toEqual(refusal('stage_refused', stageTexts.noMoreIds));
  await expect(treeOf(tab)).resolves.toHaveLength(1);
});
