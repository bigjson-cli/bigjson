// The search of the page in the demo server: a link of a chain that is no condition. The tables
// are those of `tests/search.rs` in the core. `contract/filters.test.ts` asks the program itself.
import { afterEach, describe, expect, it } from 'vitest';
import type { SampleFile, SampleRecord } from '../src/demo/data.ts';
import { compile, type Tested } from '../src/demo/evaluate.ts';
import { STAGE_DEPTH, TESTED_BYTES } from '../src/demo/limits.ts';
import { type DemoOptions, DemoServer } from '../src/demo/server.ts';
import { conditionOf } from '../src/demo/stages.ts';
import { utf8Length } from '../src/demo/text.ts';
import type { Highlight, StageFilter } from '../src/protocol/index.ts';
import * as files from '../src/texts/files.ts';
import * as filters from '../src/texts/filters.ts';
import * as stages from '../src/texts/stages.ts';
import * as terminal from '../src/texts/terminal.ts';
import { until } from './backend.ts';
import { connect, type TestTab } from './connect.ts';
import { randomFrom } from './queries/filters.ts';
import { fileOf } from './view.ts';

const search = (text: string): StageFilter => ({ text, search: true });
const tested = (raw: string, key: string | undefined = 'a name'): Tested => {
  const facts = { line: 1, bytes: utf8Length(raw), raw, key };
  try {
    return { ...facts, state: 'valid', value: JSON.parse(raw) as unknown };
  } catch {
    return { ...facts, state: 'broken' };
  }
};
const conditionFor = (within: readonly StageFilter[], text = '') => {
  const condition = conditionOf(text, within);
  if (!condition) throw new Error('it has no condition');
  return condition;
};
const finds = (text: string, raw: string) => conditionFor([search(text)]).test(tested(raw));
const mark = (text: string, ignoreCase: boolean): Highlight => ({ kind: 'text', text, ignoreCase });

describe('the demo searches as the program', () => {
  it.each<[string, string, boolean]>([
    ['TIMED', '{"msg":"it timed out"}', true],
    ['it TIMED', '{"msg":"it timed out"}', true],
    // It is no regular expression, and no condition.
    ['a.c', '{"a":"abc"}', false],
    ['a.c', '{"a":"xA.Cx"}', true],
    ['(a|b)*', '{"a":"(a|b)*"}', true],
    ['a # b', '{"a":"a # b"}', true],
    ['^$[]{}+?-', '{"a":"^$[]{}+?-"}', true],
    ['msg == 1', '{"msg":1}', false],
    ['/x/', '{"a":"x"}', false],
    ['/x/', String.raw`{"a":"\/x/"}`, true],
    // With the escapes read.
    ['é', String.raw`{"a":"\u00e9"}`, true],
    ['É', String.raw`{"a":"\u00E9"}`, true],
    ['é', '{"a":"É"}', true],
    ['café 😀!', String.raw`{"a":"Caf\u00e9 \ud83d\ude00!"}`, true],
    ['a\nb', String.raw`{"a":"a\nb"}`, true],
    ['a\tB', String.raw`{"a":"a\tb"}`, true],
    ['\b\f\r', String.raw`{"a":"\b\f\r"}`, true],
    ['say "hi"', String.raw`{"a":"say \"hi\""}`, true],
    [String.raw`C:\new`, String.raw`{"a":"C:\\new"}`, true],
    ['\ufffdx', String.raw`{"a":"\ud83dx"}`, true],
    // As it is written.
    [String.raw`a\nb`, String.raw`{"a":"a\nb"}`, true],
    [String.raw`\u00E9`, String.raw`{"a":"\u00e9"}`, true],
    [String.raw`C:\\new`, String.raw`{"a":"C:\\new"}`, true],
    // Not across the two: each text is looked through by itself.
    ['\\n\u{e9}', String.raw`{"a":"\n\u00e9"}`, false],
    // Numbers, names, signs.
    ['12', '{"n":1234}', true],
    ['USER', '{"user_id":1}', true],
    ['"n":1', '{"n":12}', true],
    ['n: 1', '{"n":1}', false],
    // Blanks count.
    ['a  b', '{"a":"a b"}', false],
    [' b', '{"a":"ab"}', false],
    // Letter by letter.
    ['ß', '{"a":"SS"}', false],
    ['STRASSE', '{"a":"straße"}', false],
    // Records that are not valid.
    ['panic', 'Panic: at main.rs', true],
    ['é', String.raw`{"a":"\u00e9`, true],
    ['q', '', false],
    // The name of a member, and nothing that begins there and ends in the value.
    ['A Name', '1', true],
    ['name1', '1', false],
    ['"a name"', '1', false],
    // Only escapes are read, and the quotes of a text stay.
    ['"a\nb"', String.raw`"a\nb"`, true],
    ['\\u12\n', String.raw`\u12\n`, true],
    ['\\users\n', String.raw`\users\n`, true],
    ['\\u12é4\n', String.raw`\u12é4\n`, true],
    ['\\u+123\n', String.raw`\u+123\n`, true],
    ['aqb', String.raw`a\qb`, true],
    ['aUser', String.raw`a\User`, true],
    ['aéb', String.raw`a\éb`, true],
    ['a😀\n', String.raw`a\😀\n`, true],
    ['\n\\', '\\n\\', true],
    [String.raw`a\nb`, String.raw`a\\nb`, true],
    ['a\\\nb', String.raw`a\\\nb`, true],
    // Halves of pairs: two, then one that is whole.
    ['\ufffd\ufffd😀\ufffd', String.raw`\ud83d\ud83d\ud83d\ude00\ude00`, true],
    ['\ufffd\n\ufffd', String.raw`\ud83d\n\ude00`, true],
  ])('%j in %j', (text, raw, isFound) => {
    expect(finds(text, raw)).toBe(isFound);
  });

  it.each<[string, string, string, boolean]>([
    ['ORDER', 'my orders', '1', true],
    ['order', 'x', '{"Order":1}', true],
    ['order', 'x', '1', false],
    ['order', '', '1', false],
    ['order', '', '"order"', true],
    // Each on its own.
    ['ab', 'a', 'b', false],
    ['a1', 'a', '1', false],
    ['"a"', 'a', '1', false],
    // Its escapes are read once, and never again.
    ['a\nb', 'a\nb', '1', true],
    [String.raw`a\nb`, String.raw`a\nb`, '1', true],
    ['a\nb', String.raw`a\nb`, '1', false],
    [String.raw`\u00e9`, 'é', '1', false],
    // Any letter case, letter by letter.
    ['É', 'café', '1', true],
    ['ΟΔΟΣ', 'η οδος', '1', true],
    ['οδοσ', 'ΟΔΟς', '1', true],
    ['I', 'istanbul', '1', true],
    ['i', 'İstanbul', '1', false],
    ['İ', 'istanbul', '1', false],
    ['I', 'ırmak', '1', false],
    ['STRASSE', 'straße', '1', false],
    // A value that is broken or empty.
    ['order', 'orders', '[1,', true],
    ['order', 'orders', '', true],
    ['order', 'x', '[1,', false],
    ['a.c', 'abc', '1', false],
    [' b', 'a b', '1', true],
    [' b', 'ab', '1', false],
  ])('%j in the key %j or in %j', (text, key, raw, isFound) => {
    expect(conditionFor([search(text)]).test(tested(raw, key))).toBe(isFound);
  });

  it('a search and a filter are one `and`', () => {
    const random = randomFrom(3);
    const of = <T>(all: readonly T[]): T => all[Math.floor(random() * all.length)] as T;
    const PIECES = [
      ...['a', 'B', 'b', 'é', 'É', 'x', '1', '2', '.', '*', '(', '[', '|', '^', '$', '#', ' ', '-', '😀'],
      ...['ß', 'K', '\u{212a}', ':', ',', '/'],
    ];
    const pieces = (most: number) =>
      Array.from({ length: 1 + Math.floor(random() * most) }, () => of(PIECES)).join('');
    const filters = ['a == 1 or b', '$bytes > 12', 'exists(b)', '"b"', 'not (a matches /x/)', '$valid'];
    let found = 0;
    for (let left = 1_500; left > 0; left--) {
      const [text, filter] = [pieces(3), of(filters)];
      if (text.trim() === '') continue;
      const pattern = text.replace(/[!-/:-@[-`{-~]/g, '\\$&');
      const asOne = compile(`/${pattern}/i and (${filter})`);
      const [both, turned] = [
        conditionFor([search(text)], filter),
        conditionFor([{ text: filter }, search(text)]),
      ];
      const value = pieces(8);
      for (const raw of [`{"a":"${value}"}`, `{"b":"${value}","a":1}`, `{"${value}":[]}`, `{"a":"${value}`]) {
        const expected = asOne.test(tested(raw));
        if (expected) found += 1;
        expect([text, raw, both.test(tested(raw, ''))]).toEqual([text, raw, expected]);
        expect([text, raw, turned.test(tested(raw, ''))]).toEqual([text, raw, expected]);
      }
    }
    expect(found).toBeGreaterThan(300);
  });

  it('says nothing of a record that is too large', () => {
    const large: Tested = { state: 'large', line: 1, bytes: TESTED_BYTES + 1, raw: 'x' };
    expect(conditionFor([search('x')]).test(large)).toBeNull();
    expect(conditionFor([search('x')], '$line == 1').test(large)).toBeNull();
    expect(conditionFor([search('x')], '$line == 2').test(large)).toBe(false);
    // The key of a member is known.
    const member: Tested = { ...large, key: 'records' };
    expect(conditionFor([search('RECORD')]).test(member)).toBe(true);
    expect(conditionFor([search('RECORD')], '$line == 2').test(member)).toBe(false);
    expect(conditionFor([search('RECORD')], 'a == 1').test(member)).toBeNull();
    expect(conditionFor([search('meta')]).test(member)).toBeNull();
  });

  it('knows the key of a member that is too large', () => {
    const large: Tested = { state: 'large', line: 1, bytes: TESTED_BYTES + 1, raw: 'x', key: 'Orders' };
    expect(conditionFor([search('order')]).test(large)).toBe(true);
    expect(conditionFor([search('order')], 'a == 1').test(large)).toBeNull();
    expect(conditionFor([search('x')]).test(large)).toBeNull();
  });

  it('gives the marks of both, those of the search first', () => {
    const contains = 'msg contains "x"';
    const both = [mark('Q.', true), mark('x', false)];
    expect(conditionFor([search('Q.')], contains).highlights).toEqual(both);
    expect(conditionFor([search('Q.')]).highlights).toEqual(both.slice(0, 1));
    expect(conditionFor([{ text: contains }, search('Q.')]).highlights).toEqual(both.slice(0, 1));
    // Those of a link between them are left out.
    expect(conditionFor([search('Q.'), { text: '"no"' }], contains).highlights).toEqual(both);
  });

  it('refuses a long search as a long regular expression', () => {
    const [longest, signs] = ['7'.repeat(256 * 1024), '.'.repeat(128 * 1024)];
    expect(finds(longest, '[7]')).toBe(false);
    expect(finds(signs, '[7]')).toBe(false);
    for (const text of [`${longest}7`, `${signs}.`]) {
      expect(() => conditionOf('', [{ text: 'a' }, search(text)])).toThrow(
        expect.objectContaining({
          ...{ code: 'regex', message: filters.patternTooLarge, link: 1 },
          span: { start: 0, end: 0 },
        }),
      );
    }
  });

  it('finds a text that is longer than one expression of the browser', () => {
    // The beginning is there more than once, and its places overlap.
    const text = `${'aB😀'.repeat(900)}c`;
    expect(finds(text, `${'Ab😀'.repeat(901)}C`)).toBe(true);
    expect(finds(text, `${'ab😀'.repeat(899)}c`)).toBe(false);
    expect(finds(text, `${'ab😀'.repeat(950)}d`)).toBe(false);
    expect(finds('😀'.repeat(1_001), '😀'.repeat(1_002))).toBe(true);
    // The first character has two units. A step of one of them would find the same place for ever.
    expect(finds(`${'😀'.repeat(1_000)}x`, '😀'.repeat(1_002))).toBe(false);
  });

  it('takes no place of a regular expression', () => {
    const most = Array(100).fill('a matches /x/').join(' or ');
    expect(conditionFor([search('x')], most).test(tested('{"a":"x"}'))).toBe(true);
  });

  it('is none when it is only blanks, and keeps the place of a filter that is wrong', () => {
    expect(conditionOf(' ', [search(' \n')])).toBeNull();
    expect(conditionFor([search(' ')], 'a == 1').highlights).toEqual([]);
    expect(() => conditionOf('', [search(' '), { text: 'a ==' }])).toThrow(
      expect.objectContaining({ code: 'filter', link: 1 }),
    );
    expect(() => conditionOf('', [search('x'), { text: '' }])).toThrow(
      expect.objectContaining({ code: 'filter', link: 1 }),
    );
    expect(() => conditionOf('', Array(STAGE_DEPTH + 1).fill(search('x')))).toThrow(
      expect.objectContaining({ code: 'stage_refused' }),
    );
  });
});

// The tables are those of `tests/search_in.rs` in the core.
describe('a search in one value', () => {
  const at = (path: string, text: string): StageFilter => ({ text, search: true, in: { path } });
  const ofKey = (key: string, text: string): StageFilter => ({ text, search: true, in: { key } });

  it.each<[string, string, string, boolean]>([
    ['colour', 'RED', '{"colour":"dark red"}', true],
    ['colour', 'red', '{"colour":"blue","title":"red"}', false],
    // Its own name does not count, and a longer one is another field.
    ['colour', 'colour', '{"colour":"red"}', false],
    ['colour', 'red', '{"colours":"red"}', false],
    ['stock.berlin', '12', '{"stock":{"berlin":5123,"rome":7}}', true],
    ['stock.berlin', '7', '{"stock":{"berlin":5123,"rome":7}}', false],
    ['."a.b"', 'x', '{"a.b":"x"}', true],
    ['tags[0]', 'x', '{"tags":["x","y"]}', true],
    ['tags[0]', 'y', '{"tags":["x","y"]}', false],
    ['tags[-1]', 'y', '{"tags":["x","y"]}', true],
    ['tags[2]', 'y', '{"tags":["x","y"]}', false],
    // Any item.
    ['items[*].title', 'cup', '{"items":[{"title":"a"},{"title":"Cup"}]}', true],
    ['items[*].title', 'cup', '{"items":[{"title":"a"},{"name":"cup"}]}', false],
    ['items[*].title', 'cup', '{"items":[]}', false],
    ['items[*]', 'title', '{"items":[{"title":"a"}]}', true],
    ['a[*][*]', '2', '{"a":[1,[3,2]]}', true],
    ['a[*]', 'x', '{"a":{"b":"x"}}', false],
    // No match goes from one item into the next.
    ['items[*]', '1,2', '{"items":[1,2]}', false],
    ['items', '1,2', '{"items":[1,2]}', true],
    // A list and an object as a whole, with the names inside.
    ['a', 'BERLIN', '{"a":{"berlin":1}}', true],
    ['a', 'two', '{"a":["one",["two"]]}', true],
    ['a', '"b": 1', '{"a":{"b": 1}}', true],
    // Every other value, as it is written.
    ['a', '1.50', '{"a":1.50}', true],
    ['a', '1E3', '{"a" : 1e3 }', true],
    ['a', '1e3 ', '{"a" : 1e3 }', false],
    ['a', 'nul', '{"a":null}', true],
    ['a', '"red"', '{"a":"red"}', true],
    // No value.
    ['a', 'null', '{"b":null}', false],
    ['a.b', 'x', '{"a":"x"}', false],
    ['a', 'x', '"x"', false],
    ['__proto__', 'x', '{"a":"x"}', false],
    // The record itself.
    ['.', 'x', ' "x"', true],
    ['.[1]', 'x', '["a","x"]', true],
    // The last one of a name counts, as in a filter.
    ['a', 'old', '{"a":"old","a":"new"}', false],
    ['a', 'new', '{"a":"old","a":"new"}', true],
    // Blanks count.
    ['a', ' x', '{"a":"yx"}', false],
    // The escapes count both ways.
    ['a', 'É', String.raw`{"a":"caf\u00e9"}`, true],
    ['a', String.raw`\U00E9`, String.raw`{"a":"caf\u00e9"}`, true],
    ['a', 'a\nb', String.raw`{"a":"a\nb"}`, true],
    ['a', 'é', String.raw`{"a":{"\u00e9":1}}`, true],
    ['a', 'é', String.raw`{"a":"x","b":"\u00e9"}`, false],
    ['é', 'x', String.raw`{"\u00e9":"x"}`, true],
  ])('at %s: %j in %s', (path, text, raw, isFound) => {
    expect(conditionFor([at(path, text)]).test(tested(raw))).toBe(isFound);
  });

  it('is one member by its key', () => {
    const finds = (key: string, text: string, name: string | undefined, raw: string) =>
      conditionFor([ofKey(key, text)]).test({ ...tested(raw), key: name });
    expect(finds('meta', 'red', 'meta', '{"a":"Red"}')).toBe(true);
    expect(finds('meta', 'red', 'other', '{"a":"red"}')).toBe(false);
    expect(finds('meta', 'meta', 'meta', '1')).toBe(false);
    expect(finds('a.b', 'x', 'a.b', '"x"')).toBe(true);
    expect(finds('', 'x', '', '"x"')).toBe(true);
    // An item of a list has no key.
    expect(finds('meta', 'x', undefined, '"x"')).toBe(false);
  });

  it('says nothing of a record that is broken or too large', () => {
    const large: Tested = { state: 'large', line: 1, bytes: TESTED_BYTES + 1, raw: 'x', key: 'k' };
    for (const link of [at('a', 'red'), ofKey('k', 'red')]) {
      expect(conditionFor([link]).test(large)).toBeNull();
      expect(conditionFor([link], '$line == 2').test(large)).toBe(false);
      expect(conditionFor([link]).test(tested('{"a":"red"', 'k'))).not.toBe(true);
    }
    expect(conditionFor([ofKey('other', 'red')]).test(large)).toBe(false);
  });

  it('stands beside other links, and has the marks of a search', () => {
    const condition = conditionFor([at('a', 'RED'), search('blue')], 'n == 5');
    expect(condition.test(tested('{"a":"red","b":"blue","n":5}'))).toBe(true);
    expect(condition.test(tested('{"a":"blue","b":"red","n":5}'))).toBe(false);
    expect(condition.highlights).toEqual([mark('RED', true), mark('blue', true)]);
  });

  it('is refused when its path cannot be read, or when it is no search', () => {
    for (const path of ['', ' ', 'a ==', 'a == 1', '"x"', '$key', '$record.a', 'len(a)', '(a)']) {
      expect(() => conditionOf('', [{ text: 'n == 5' }, at(path, 'x')])).toThrow(
        expect.objectContaining({
          ...{ code: 'filter', message: filters.expectedFieldPath, link: 1 },
          span: { start: 0, end: path.length },
        }),
      );
    }
    expect(() => conditionOf('', [{ text: 'a', in: { path: 'a' } }])).toThrow(
      expect.objectContaining({ code: 'bad_request' }),
    );
    // Blanks alone are no search, wherever they look.
    expect(conditionOf('', [at('a ==', ' ')])).toBeNull();
    // Its path counts as a text.
    const most = 1024 * 1024;
    expect(conditionOf('', [ofKey('k'.repeat(most - 1), 'x')])).not.toBeNull();
    expect(() => conditionOf('', [ofKey('k'.repeat(most), 'x')])).toThrow(
      expect.objectContaining({ code: 'filter', message: stages.filtersTooLongTogether }),
    );
  });
});

// ---------------------------------------------------------------- the requests

const tabs: TestTab[] = [];
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
});
const start = (options: DemoOptions): TestTab => {
  const tab = connect(new DemoServer(options));
  tabs.push(tab);
  return tab;
};
const lines = (...texts: string[]) => fileOf(texts);
/** The last line is no JSON. */
function withBroken(...texts: string[]): SampleFile {
  const file = lines(...texts);
  if (Array.isArray(file.content)) throw new Error('it has lines');
  const { make, count } = file.content;
  const broken: SampleRecord = { text: texts.at(-1) ?? '', valid: false, reason: 'unexpected character' };
  return { ...file, content: { ...file.content, make: (at) => (at === count - 1 ? broken : make(at)) } };
}

it('a search narrows a view', async () => {
  const tab = start({
    samples: [withBroken('{"m":"One","n":1}', '{"m":"one","n":2}', '{"m":"two","n":1}', 'one {')],
  });
  const look = async (text: string, ...within: StageFilter[]) => {
    const { view } = await tab.ask('view.open', {
      ...{ file: 1, container: [], spec: { mode: 'filter', text, within } },
    });
    const window = { view: view.id, from: { fraction: 0 }, dir: 1, count: 10, inclusive: true } as const;
    const { records } = await tab.ask('view.window', window);
    const count = () =>
      tab.events.find((event) => event.ev === 'view.count' && event.view === view.id && event.done);
    const isCounted = within.some((one) => one.text.trim() !== '') || text.trim() !== '';
    if (isCounted) await until(() => count() !== undefined, 'the count');
    const counted = count();
    const matched = counted?.ev === 'view.count' ? [counted.matched, counted.broken] : null;
    return { numbers: records.map(({ number }) => number), matched, highlights: view.highlights };
  };
  const one = mark('ONE', true);
  expect(await look('', search('ONE'))).toEqual({ numbers: [1, 2, 4], matched: [3, 1], highlights: [one] });
  expect(await look('n == 1', search('ONE'))).toEqual({ numbers: [1], matched: [1, 0], highlights: [one] });
  // Its blanks count.
  expect(await look('', search('one '))).toMatchObject({ numbers: [4], matched: [1, 1] });
  expect(await look('', search('  '))).toEqual({ numbers: [1, 2, 3, 4], matched: null });
});

it('a chain as text has no search', async () => {
  const tab = start({ samples: [] });
  await expect(tab.ask('stages.text', { within: [{ text: 'a' }, search('x')] })).rejects.toMatchObject({
    code: 'bad_request',
    message: terminal.messageUnreadable('a search is no filter'),
  });
});

it('a bulk change names the search', async () => {
  const tab = start({ samples: [lines('{"m":"one"}', '{"m":"two"}')] });
  const path = `m${' '.repeat(500)}`;
  const within = [search('One'), { ...search('o'), in: { path } }];
  const sent = [search(' '), ...within];
  const { view } = await tab.ask('view.open', {
    ...{ file: 1, container: [], spec: { mode: 'filter', text: '', within: sent } },
  });
  await until(() => tab.events.some((event) => event.ev === 'view.count' && event.done), 'the count');
  const change = { kind: 'bulk', view: view.id, action: { op: 'remove', path: 'm' } } as const;
  await tab.ask('change.add', { file: 1, change });
  const { changes } = await tab.ask('change.list', { file: 1 });
  const shown = [within[0], { ...search('o'), in: { path: `${path.slice(0, 400)}…` } }];
  expect(changes).toMatchObject([{ where: { mode: 'filter', text: '', within: shown }, count: 1 }]);
});

describe('analyze', () => {
  const slow = () => start({ samples: [lines('{"a":1}')], delay: ({ op }) => (op === 'analyze' ? 20 : 0) });
  const asked = { file: 1, container: [], cursor: 0 };

  it('gives the tree when it is asked for', async () => {
    const tab = start({ samples: [lines('{"a":1}')] });
    const analyze = (text: string, tree?: boolean) =>
      tab.ask('analyze', { ...asked, text, ...(tree !== undefined && { tree }) });
    const row = { kind: 'row', field: 'a', op: '==', right: [{ is: 'number', text: '1' }] };
    expect((await analyze('a == 1', true)).tree).toEqual({
      ...{ start: 0, end: 6, kind: 'level', join: 'and' },
      nodes: [{ start: 0, end: 6, ...row }],
    });
    for (const text of ['a == 1', 'a ==', ' ', Array(501).fill('a').join(' or ')]) {
      expect(await analyze(text, text === 'a == 1' ? undefined : true)).not.toHaveProperty('tree');
    }
    expect(await analyze('a == 1', false)).not.toHaveProperty('tree');
  });

  it('a list does not replace the check', async () => {
    const tab = slow();
    const list = (text: string) => tab.ask('analyze', { ...asked, text });
    const check = (text: string) => tab.ask('analyze', { ...asked, text, tree: true });
    const stopped = { code: 'cancelled', message: files.stopped };
    const both = await Promise.all([list('a == '), check('a == 1')]);
    expect(both.map(({ tree }) => tree?.kind)).toEqual([undefined, 'level']);
    const older = [list('a'), check('a')].map((one) => expect(one).rejects.toMatchObject(stopped));
    await Promise.all([list('b'), check('b'), ...older]);
  });
});
