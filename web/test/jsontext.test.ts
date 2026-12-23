// The text of a record as tokens.
import { expect, it } from 'vitest';
import { SAMPLE_FILES, type SampleList } from '../src/demo/data.ts';
import { pathOf, type Token, tokensOf } from '../src/jsontext.ts';

const events = SAMPLE_FILES[0]?.content as SampleList;
const users = SAMPLE_FILES[2]?.content as SampleList;

const read = (text: string, isCut = false): Token[] => [...tokensOf(text, isCut)];
const joined = (tokens: Token[]) => tokens.map(({ text }) => text).join('');
const kinds = (tokens: Token[]) => tokens.map(({ kind }) => kind).join(' ');
/** The values with their paths. */
const values = (tokens: Token[]) =>
  tokens
    .filter(({ kind }) => !['space', 'comma', 'colon', 'name', 'close'].includes(kind))
    .map(({ text, at }) => [pathOf(at), text]);

it('tokens cover the text', () => {
  for (let index = 0; index < 100; index++) {
    for (const { text } of [events.make(index), users.make(index)]) {
      expect(joined(read(text))).toBe(text);
      expect(read(text).some(({ isCut }) => isCut)).toBe(false);
    }
  }
  const text = ' {"a": [1, true, null, "x\\"y"],\r\n "b": {}} ';
  expect(joined(read(text))).toBe(text);
  expect(kinds(read(text).filter(({ kind }) => kind !== 'space'))).toBe(
    'open name colon open number comma bool comma null comma string close comma name colon open close close',
  );
  expect(values(read(text))).toEqual([
    [[], '{'],
    [['a'], '['],
    [['a', 0], '1'],
    [['a', 1], 'true'],
    [['a', 2], 'null'],
    [['a', 3], '"x\\"y"'],
    [['b'], '{'],
  ]);
});

it('a text that was cut', () => {
  const text = `{"a\\u00e9":[1.5e3,"b\\"\\\\"], "c": {"d":false,"e":null}, "f":"${'x'.repeat(20)}"}`;
  for (let end = 1; end <= text.length; end++) {
    const tokens = read(text.slice(0, end), true);
    expect(joined(tokens)).toBe(text.slice(0, end));
    expect(tokens.map(({ isCut }) => isCut)).toEqual(tokens.map((_, i) => i === tokens.length - 1));
  }
  expect(read('', true)).toEqual([]);
});

it('numbers stay as they are written', () => {
  for (const number of ['1e400', '1.0', '9007199254740993', '-0', '1E+2']) {
    expect(read(number)).toMatchObject([{ kind: 'number', text: number }]);
  }
});

it('a name that occurs twice', () => {
  expect(values(read('{"a":1,"a":2}'))).toEqual([
    [[], '{'],
    [['a'], '1'],
    [['a'], '2'],
  ]);
});

it('a name is unescaped in the path', () => {
  expect(values(read('{"\\u0061\\n":1}'))[1]).toEqual([['a\n'], '1']);
});

it('deep nesting', () => {
  const tokens = read('['.repeat(100_000));
  expect(tokens).toHaveLength(100_000);
  expect(tokens.at(-1)?.at.depth).toBe(99_999);
  expect(pathOf(tokens.at(-1)?.at as Token['at'])).toHaveLength(99_999);
});

it('text that is not JSON', () => {
  const texts = [
    ']]}{"a" 1 "b"}',
    '{,,:}"',
    '"\\',
    'x\u00a0y\u0000 {[}]',
    '{1:2,[3]:4}',
    '{"\\q":1}',
    '\ufffd\ud800"\n"',
    '1 2 3',
  ];
  for (const text of texts) expect(joined(read(text))).toBe(text);
});

it('a stub stands for a value', () => {
  const stub = { path: ['b'], kind: 'array' as const, bytes: 300_000, children: 7 };
  const tokens = [...tokensOf(['{"a":1,"b":', stub, ',"c":2}'])];
  expect(tokens.find(({ kind }) => kind === 'stub')).toMatchObject({ stub, text: '' });
  expect(values(tokens).map(([path]) => path)).toEqual([[], ['a'], ['b'], ['c']]);
});
