// The draft of the filter popup: its steps, its state, and which box is wrong. The answers are
// those of the demo server; the test says when they come.
import { expect, it } from 'vitest';
import { type DraftHost, FilterDraft } from '../src/filterdraft.ts';
import { type Code, type Level, type Row, rowsOf, wordsOf, writtenOf } from '../src/filtertext.ts';
import { rightOf } from '../src/filtervalue.ts';
import { UI_FILTER_STEPS } from '../src/limits.ts';
import type { AnalyzeAnswer } from '../src/protocol/index.ts';
import * as texts from '../src/texts/filter_popup.ts';
import { answerFor, tokensOf } from './filters.ts';

/** As the session: a newer request ends the one before it, whose answer is `null`. */
class Host implements DraftHost {
  readonly asked: string[] = [];
  changes = 0;
  /** Set: answers wait here until the test lets them go. */
  held: (() => void)[] | null = null;
  /** The answer to a request that was replaced comes all the same. */
  isLate = false;
  #newest = 0;

  analyze(text: string, cursor: number): Promise<AnalyzeAnswer | null> {
    this.asked.push(text);
    this.#newest += 1;
    const id = this.#newest;
    return new Promise((resolve) => {
      const answer = () => resolve(this.isLate || id === this.#newest ? answerFor(text, cursor) : null);
      if (this.held) this.held.push(answer);
      else queueMicrotask(answer);
    });
  }
  changed(): void {
    this.changes += 1;
  }
}

function made(): { host: Host; draft: FilterDraft } {
  const host = new Host();
  return { host, draft: new FilterDraft(host) };
}
async function started(text: string): Promise<{ host: Host; draft: FilterDraft }> {
  const both = made();
  await both.draft.start(text);
  return both;
}

const treeOf = (draft: FilterDraft): Level => {
  if (!draft.tree) throw new Error(`There is no tree for ${draft.text}`);
  return draft.tree;
};
const appliedWords = (text: string) => wordsOf(text, tokensOf(text));

/** The tree with other words in one row, as the tree module makes it: all other nodes stay. */
function withRow(level: Level, at: number, change: Partial<Row> | Partial<Code>): Level {
  const target = allRows(level)[at];
  const within = (one: Level): Level => ({
    ...one,
    nodes: one.nodes.map((node) => {
      if ('nodes' in node) return within(node);
      return node === target ? ({ ...node, ...change } as Row | Code) : node;
    }),
  });
  return within(level);
}
/** Also those that are not finished. */
const allRows = (level: Level): (Row | Code)[] =>
  level.nodes.flatMap((node) => ('nodes' in node ? allRows(node) : [node]));
const typed = (value: string): Partial<Row> => ({
  right: rightOf({ op: '==', rightIs: 'value' }, value, []),
});
const ROW: Row = { not: false, field: '', op: '==', right: [], rightIs: 'value' };
const append = (level: Level, ...nodes: Level['nodes']): Level => ({
  ...level,
  nodes: [...level.nodes, ...nodes],
});
const wrongWords = ({ wrong, text }: FilterDraft) =>
  wrong && [wrong.box?.part, text.slice(wrong.start, wrong.end)];

it('the draft begins as the applied filter', async () => {
  const { draft, host } = made();
  expect(draft.state).toEqual({ is: 'empty' });
  expect(draft.tree).toEqual({ not: false, join: 'and', nodes: [] });
  const start = draft.start('a == 1 or b');
  expect(draft.state).toEqual({ is: 'asking' });
  expect(draft.isApplied(appliedWords('a == 1 or b'))).toBeNull();
  await start;
  expect(draft.state).toEqual({ is: 'right' });
  expect(treeOf(draft)).toMatchObject({ join: 'or', nodes: [{ field: 'a' }, { code: 'b' }] });
  expect(host.changes).toBe(2);
});

it('an edit keeps every other box', async () => {
  const tests = [
    ...["s == 'x'", 'n == 1.0', 'count(t, . == "a")   >= 2', "not (q in [1,  'two'])", 'a  >  b'],
    ...Array.from({ length: 15 }, (_, at) => `f${at} == "${at}"`),
  ];
  const { draft } = await started(tests.join(' and '));
  const before = allRows(treeOf(draft));
  expect(before).toHaveLength(20);
  await draft.setTree(withRow(treeOf(draft), 7, typed('new')));
  expect(draft.state).toEqual({ is: 'right' });
  const after = allRows(treeOf(draft));
  expect(after.filter((node, at) => node !== before[at])).toHaveLength(1);
  const lines = draft.text.split('\nand ');
  expect(lines).toEqual([
    ...["s == 'x'", 'n == 1.0', 'count(t, . == "a")   >= 2', "not (q in [1, 'two'])", 'a > b'],
    ...Array.from({ length: 15 }, (_, at) => `f${at} == "${at === 2 ? 'new' : at}"`),
  ]);
});

it.each<[field: string, hasOwnMessage: boolean]>([
  ['a == 1 or b', true],
  ['a or b', true],
  ['(a)', true],
  ['not a', true],
  ['a + 1', true],
  ['a) or (b', false],
  // Of these the server says what is wrong.
  ['a b', false],
  ['len(a', false],
  [')', false],
  ['"', false],
  ['a ==', false],
])('a field box is no filter: %s', async (field, isOurs) => {
  for (const at of [0, 1, 3]) {
    const { draft } = await started('x == 1 and (y == "é" or not (z in [1])) and w == 2');
    const lines = draft.text;
    await draft.setTree(withRow(treeOf(draft), at, { field }));
    const { state } = draft;
    if (state.is !== 'wrong') throw new Error(`${field} at ${at} is ${state.is}`);
    expect(state.box).toMatchObject({ part: 'field', node: { field } });
    expect(allRows(treeOf(draft)).indexOf(state.box?.node as Row)).toBe(at);
    expect(draft.text.slice(state.start, state.end)).toBe(field);
    // As one test of several, `a) or (b` can be a filter, and alone it is none.
    if (field !== 'a) or (b') expect(state.message === texts.noFieldName).toBe(isOurs);
    // The text of the others stays, and so does the way back.
    const name = ['x', 'y', 'z', 'w'][at] as string;
    await draft.setTree(withRow(treeOf(draft), at, { field: name }));
    expect(draft.state).toEqual({ is: 'right' });
    expect(appliedWords(draft.text)).toBe(appliedWords(lines));
  }
});

it('the box at the right can be wrong too', async () => {
  const { draft } = await started('a == 1 and b == 2 and c is string');
  const wrong = async (at: number, change: Partial<Row>) => {
    const tree = treeOf(draft);
    await draft.setTree(withRow(tree, at, change));
    const { state } = draft;
    const found = [
      state.is,
      wrongWords(draft),
      allRows(treeOf(draft)).indexOf(draft.wrong?.box?.node as Row),
    ];
    await draft.undo();
    return [...found, state.is === 'wrong' && state.message];
  };
  const other = (text: string): Partial<Row> => ({ rightIs: 'field', right: [{ is: 'field', text }] });
  expect(await wrong(0, other('b or c == 1'))).toEqual([
    'wrong',
    ['right', 'b or c == 1'],
    0,
    texts.noFieldName,
  ]);
  // A value where the switch says `field`.
  expect(await wrong(1, other('5'))).toEqual(['wrong', ['right', '5'], 1, texts.noFieldName]);
  expect((await wrong(0, other('len(b'))).slice(0, 3)).toEqual(['wrong', ['right', 'len(b'], 0]);
  // The server reads the whole row as code. The field at the left is one all the same.
  for (const text of ['b + 1', '(b)', '-b', 'len(b) * 2', 'json(b).c']) {
    expect(await wrong(1, other(text))).toEqual(['wrong', ['right', text], 1, texts.noFieldName]);
  }
  const kind = (text: string): Partial<Row> => ({ right: [{ is: 'kind', text }] });
  expect((await wrong(2, kind('strin'))).slice(0, 3)).toEqual(['wrong', ['right', 'strin'], 2]);
  expect(await wrong(2, kind('string or b == 1'))).toEqual([
    ...['wrong', ['right', 'string or b == 1'], 2],
    'Unknown type "string or b == 1"',
  ]);
  expect(draft.state).toEqual({ is: 'right' });
  // `exists` takes a path alone, and has nothing at its right.
  const exists = await wrong(0, { op: 'exists', field: 'len(a)', right: [] });
  expect(exists.slice(0, 3)).toEqual(['wrong', ['field', 'len(a)'], 0]);
});

it('two boxes that are right only together', async () => {
  const { draft } = await started('a == 1 and b == 2');
  await draft.setTree(withRow(withRow(treeOf(draft), 0, { field: '(a' }), 1, { field: 'b) and c' }));
  expect(answerFor(draft.text).error).toBeNull();
  expect(wrongWords(draft)).toEqual(['field', '(a']);
});

it('only the rows that are not known are asked about', async () => {
  const { draft, host } = await started(
    Array.from({ length: 300 }, (_, at) => `f${at} == ${at}`).join(' and '),
  );
  host.asked.length = 0;
  await draft.setTree(withRow(treeOf(draft), 299, typed('a')));
  expect(host.asked).toHaveLength(1);
  host.asked.length = 0;
  await draft.setTree(withRow(treeOf(draft), 3, { field: 'len(a' }));
  expect(host.asked.slice(1)).toEqual(['len(a == 3', 'len(a == 1']);
  expect(wrongWords(draft)).toEqual(['field', 'len(a']);
  // The caret moves: nothing is found out again.
  host.asked.length = 0;
  await draft.setText(draft.text, 3);
  expect(host.asked).toHaveLength(1);
  expect(draft.state.is).toBe('wrong');
});

it('too many rows for a tree are still looked at', async () => {
  const { draft } = await started(Array.from({ length: 499 }, (_, at) => `f${at} == ${at}`).join(' and '));
  const more = append(
    treeOf(draft),
    { ...ROW, field: 'x', ...typed('1') },
    { ...ROW, field: 'y', ...typed('2') },
  );
  await draft.setTree(more);
  expect(draft.answer).toMatchObject({ error: null });
  expect(draft.answer?.tree).toBeUndefined();
  expect(draft.state).toEqual({ is: 'right' });
  await draft.setTree(withRow(more, 500, { field: 'x or y' }));
  expect(wrongWords(draft)).toEqual(['field', 'x or y']);
  // Such a text without its tree has none.
  await draft.setText(`${writtenOf(more)} `);
  expect(draft.state).toEqual({ is: 'right' });
  expect(draft.tree).toBeNull();
});

it('a box of code stays whole', async () => {
  const { draft, host } = await started('x == 1 and count(t, . == "a") >= 2 and not (y + 1 > 2) and z == 3');
  await draft.setTree(withRow(treeOf(draft), 1, { code: 'a or b' }));
  expect(draft.text).toBe('x == 1\nand (a or b)\nand not (y + 1 > 2)\nand z == 3');
  expect(draft.state).toEqual({ is: 'right' });
  expect(host.asked.at(-1)).toBe('a or b');

  // Once alone, and not again while another box is used.
  host.asked.length = 0;
  await draft.setTree(withRow(treeOf(draft), 0, typed('5')));
  expect(host.asked).toEqual([draft.text]);
  expect(draft.state).toEqual({ is: 'right' });

  await draft.setTree(withRow(treeOf(draft), 1, { code: 'a) or (b' }));
  expect(draft.text).toContain('and (a) or (b)\n');
  expect(answerFor(draft.text).error).toBeNull();
  expect(wrongWords(draft)).toEqual(['code', 'a) or (b']);
  await draft.setTree(withRow(treeOf(draft), 2, { code: 'y +' }));
  await draft.setTree(withRow(treeOf(draft), 1, { code: 'c' }));
  expect(wrongWords(draft)).toEqual(['code', 'y +']);
  await draft.setTree(withRow(treeOf(draft), 2, { code: 'y == 1 or y == 2' }));
  expect(draft.state).toEqual({ is: 'right' });

  // A row behind the code is found, although the code is read as two rows.
  await draft.setTree(withRow(treeOf(draft), 3, { field: 'z or q' }));
  expect(wrongWords(draft)).toEqual(['field', 'z or q']);
  await draft.undo();

  // The parentheses go when the text is read again.
  await draft.setText(`${draft.text} `);
  expect(writtenOf(treeOf(draft))).toBe('x == 5\nand c\nand not (\n  y == 1\n  or y == 2\n)\nand z == 3');
});

it('code that moves is not typed', async () => {
  const { draft } = await started('a + 1 > 2 and b == 1');
  const { nodes } = treeOf(draft);
  await draft.setTree({ not: false, join: 'and', nodes: [{ not: true, join: 'or', nodes: [...nodes] }] });
  expect(draft.text).toBe(
    'not (\n  a + 1 > 2\n  or b == 1\n)'.replace(/^/, '(\n  ').replaceAll('\n', '\n').slice(4),
  );
  await draft.add('c + 1 > 2');
  expect(draft.text).not.toContain('(c');
});

it('steps of the draft', async () => {
  const { draft } = await started('a == 1 and b == 2');
  const edit = (at: number, value: string) =>
    draft.setTree(withRow(treeOf(draft), at, typed(value)), `box ${at}`);
  const now = () => draft.text.replaceAll('\n', ' ');
  for (const value of ['5', '55', '555']) await edit(0, value);
  for (const value of ['6', '66']) await edit(1, value);
  await draft.add('c');
  expect(now()).toBe('a == 555 and b == 66 and c');
  await draft.undo();
  expect(now()).toBe('a == 555 and b == 66');
  await draft.undo();
  expect(now()).toBe('a == 555 and b == 2');
  await draft.undo(true);
  expect(now()).toBe('a == 555 and b == 66');
  await draft.undo();
  await draft.undo();
  expect(now()).toBe('a == 1 and b == 2');
  await draft.undo();
  expect(now()).toBe('a == 1 and b == 2');
  await draft.undo(true);
  expect(now()).toBe('a == 555 and b == 2');
  // Typing in the same box after a step back is a step of its own, and nothing is left to redo.
  await edit(0, '7');
  await draft.undo(true);
  expect(now()).toBe('a == 7 and b == 2');
  await draft.undo();
  expect(now()).toBe('a == 555 and b == 2');
  await edit(1, '8');
  await draft.undo();
  await edit(1, '9');
  await draft.undo();
  expect(now()).toBe('a == 555 and b == 2');

  // The oldest step goes.
  await draft.start('n == 0');
  for (let n = 1; n <= UI_FILTER_STEPS + 1; n++)
    await draft.setTree(withRow(treeOf(draft), 0, typed(`${n}`)));
  for (let n = 0; n < UI_FILTER_STEPS + 5; n++) await draft.undo();
  expect(draft.text).toBe('n == 1');
});

it('typing in Code is one step', async () => {
  const { draft } = await started('a');
  for (const text of ['a ', 'a o', 'a or', 'a or b']) await draft.setText(text);
  await draft.setText('a or b', 2);
  await draft.setTree(append(treeOf(draft), { not: false, code: 'c' }));
  await draft.undo();
  expect(draft.text).toBe('a or b');
  await draft.undo();
  expect(draft.text).toBe('a');
});

it('undo before the answer', async () => {
  const { draft, host } = await started('a');
  host.held = [];
  const all = [draft.setText('b == 1'), draft.setTree({ not: false, join: 'and', nodes: [] }), draft.undo()];
  expect(draft.text).toBe('b == 1');
  for (const answer of host.held) answer();
  await Promise.all(all);
  expect(draft.state).toEqual({ is: 'right' });
  expect(treeOf(draft)).toMatchObject({ nodes: [{ field: 'b' }] });
});

it('the applied filter is no step', async () => {
  const { draft } = await started('a == 1');
  await draft.undo();
  expect(draft.text).toBe('a == 1');
  await draft.setTree(withRow(treeOf(draft), 0, typed('2')));
  await draft.undo();
  await draft.undo();
  expect(draft.text).toBe('a == 1');
  expect(draft.state).toEqual({ is: 'right' });
  // Another filter is applied: nothing of before can be taken back or done again.
  await draft.setText('a == 3');
  await draft.setTree(withRow(treeOf(draft), 0, typed('4')));
  await draft.undo();
  await draft.start('b');
  await draft.undo();
  expect(draft.text).toBe('b');
  await draft.undo(true);
  expect(draft.text).toBe('b');
});

it('a look into Code changes nothing', async () => {
  const text = 'a == 1 and (len( b )  > 2 or c  +  1 > 2)';
  const { draft } = await started(text);
  await draft.setTree(append(treeOf(draft), { ...ROW, field: 'd' }));
  await draft.undo();
  await draft.undo(true);
  const tree = treeOf(draft);
  await draft.layOut();
  expect(draft.text).toBe('a == 1\nand (\n  len(b) > 2\n  or c + 1 > 2\n)');
  await draft.setText(draft.text, 5);
  expect(draft.tree).toBe(tree);
  expect(draft.state).toEqual({ is: 'unfinished', field: 'd', wants: 'value' });
  expect(draft.wrong).toBeNull();
  expect(draft.isApplied(appliedWords(text.replace('( b )', '(b)')))).toBe(true);
  await draft.undo();
  expect(draft.text).toBe(text); // the first step back is the edit, not the layout
});

it('what is not laid out', async () => {
  const { draft, host } = await started('a  and  b ==');
  await draft.layOut();
  expect(draft.text).toBe('a  and  b ==');
  const long = Array.from({ length: 2_000 }, (_, at) => `f${at} == 1`).join(' and ');
  expect(long.length).toBeGreaterThan(20_000);
  await draft.setText(long);
  await draft.layOut();
  expect(draft.text).toBe(long);
  // Right behind a key: the layout waits for the answer.
  host.held = [];
  const [key, layout] = [draft.setText('a and b'), draft.layOut()];
  while (host.held.length > 0 || draft.text === 'a and b') {
    host.held.shift()?.();
    await Promise.resolve();
  }
  await Promise.all([key, layout]);
  expect(draft.text).toBe('a\nand b');
});

it('a list without a value', async () => {
  const { draft } = await started('a == 1');
  await draft.setTree(append(treeOf(draft), { ...ROW, field: 'status', op: 'in' }));
  expect(draft.text).toBe('a == 1');
  expect(draft.state).toEqual({ is: 'unfinished', field: 'status', wants: 'value' });
  await draft.start('status in []');
  expect(draft.state).toEqual({ is: 'right' });
  await draft.setTree(append(treeOf(draft), { ...ROW, field: 'b', op: 'exists' }));
  expect(draft.text).toBe('status in []\nand exists(b)');
  expect(draft.state).toEqual({ is: 'right' });
});

it('what an unfinished row wants', async () => {
  const { draft } = await started('a == 1');
  const base = treeOf(draft);
  const state = async (row: Partial<Row>) => {
    await draft.setTree(append(base, { not: true, join: 'or', nodes: [{ ...ROW, ...row }] }));
    return draft.state;
  };
  expect(await state(typed('x'))).toEqual({ is: 'unfinished', field: '', wants: 'field' });
  expect(await state({ field: 'b' })).toEqual({ is: 'unfinished', field: 'b', wants: 'value' });
  expect(await state({ field: 'b', rightIs: 'field' })).toEqual({
    is: 'unfinished',
    field: 'b',
    wants: 'other',
  });
  // A row that is wholly empty counts for nothing.
  expect(await state({})).toEqual({ is: 'right' });
  // What is wrong is known also beside a row that is not finished.
  await draft.setTree(append(withRow(base, 0, { field: 'a b' }), { ...ROW, field: 'b' }));
  expect(draft.state.is).toBe('unfinished');
  expect(wrongWords(draft)).toEqual(['field', 'a b']);
});

it('applied or not', async () => {
  const { draft } = await started('a and b');
  const words = appliedWords('a and b');
  await draft.layOut();
  expect(draft.isApplied(words)).toBe(true);
  await draft.setText('(a)and(b)');
  expect(draft.isApplied(words)).toBe(false);
  expect(draft.isApplied(appliedWords('( a ) and\n(b)'))).toBe(true);
  await draft.setText('a and c');
  expect(draft.isApplied(words)).toBe(false);
  expect(made().draft.isApplied('')).toBe(true);
  await draft.setText('  ');
  expect(draft.isApplied(words)).toBe(false);
  expect(draft.isApplied('')).toBe(true);
  expect(draft.state).toEqual({ is: 'empty' });
});

it('adding to an or', async () => {
  const added = async (text: string, more: string) => {
    const { draft } = await started(text);
    await draft.add(more);
    expect(draft.state).toEqual({ is: 'right' });
    return draft.text.replace(/\s+/g, ' ');
  };
  expect(await added('a or b', 'c == 1')).toBe('( a or b ) and c == 1');
  expect(await added('not (a and b)', 'c')).toBe('not ( a and b ) and c');
  expect(await added('a and b', 'c or d')).toBe('a and b and ( c or d )');
  expect(await added('a and b', 'not (c and d)')).toBe('a and b and not ( c and d )');
  expect(await added('a and b', 'c and d')).toBe('a and b and c and d');
  expect(await added('', 'c or d')).toBe('c or d');
  expect(await added('', 'c')).toBe('c');

  const { draft: single } = await started('a == 1');
  await single.setTree({ ...treeOf(single), join: 'or' });
  await single.add('c');
  expect(single.text).toBe('a == 1\nand c');

  const { draft } = await started('a');
  await draft.setTree(append(treeOf(draft), ROW, { ...ROW, field: 'open' }));
  await draft.add('c');
  expect(draft.text).toBe('a\nand c');
  expect(allRows(treeOf(draft))).toMatchObject([{ code: 'a' }, { field: 'open' }, { code: 'c' }]);
});

it('nothing is added to a draft with an error, and nothing that is none', async () => {
  const { draft } = await started('a ==');
  await draft.add('c');
  expect(draft.text).toBe('a ==');
  await draft.setText('a == 1');
  await draft.add('c ==');
  expect(draft.text).toBe('a == 1');
  await draft.setTree(withRow(treeOf(draft), 0, { field: 'a or b' }));
  await draft.add('c');
  expect(draft.text).toBe('a or b == 1');
});

it('adding while it is read', async () => {
  const { draft, host } = await started('');
  host.held = [];
  const all = [draft.setText('a'), draft.add('b == 1'), draft.add('c == 2')];
  let isDone = false;
  void Promise.all(all).then(() => {
    isDone = true;
  });
  for (let turn = 0; turn < 200 && !isDone; turn++) {
    host.held.shift()?.();
    await Promise.resolve();
  }
  expect(isDone).toBe(true);
  expect(draft.text).toBe('a\nand b == 1\nand c == 2');
  expect(draft.state).toEqual({ is: 'right' });
});

it('an old answer is dropped', async () => {
  const { draft, host } = await started('');
  host.isLate = true;
  host.held = [];
  const all = [draft.setText('a =='), draft.setText('b == 1'), draft.setText('b == 1', 1)];
  for (const answer of host.held.toReversed()) {
    answer();
    await Promise.resolve();
    await Promise.resolve();
  }
  await Promise.all(all);
  expect(draft.state).toEqual({ is: 'right' });
  expect(draft.text).toBe('b == 1');
  // The offers are those for the last caret.
  expect(draft.answer).toEqual(answerFor('b == 1', 1));

  // The question about one row is dropped with its edit.
  host.held = [];
  const tree = treeOf(draft);
  const edits = [draft.setTree(withRow(tree, 0, { field: 'a b' }))];
  host.held.shift()?.();
  for (let turn = 0; turn < 5; turn++) await Promise.resolve();
  expect(host.held).toHaveLength(1);
  expect(draft.state).toEqual({ is: 'asking' });
  edits.push(draft.setTree(tree));
  for (const answer of host.held.toReversed()) answer();
  await Promise.all(edits);
  expect(draft.state).toEqual({ is: 'right' });
  expect(draft.wrong).toBeNull();

  // Late by one question more: the one about the field.
  host.held = [];
  edits.push(draft.setTree(withRow(tree, 0, { field: 'a b' })));
  for (const _ of ['the whole text', 'the row alone']) {
    host.held.shift()?.();
    for (let turn = 0; turn < 5; turn++) await Promise.resolve();
  }
  expect(host.held).toHaveLength(1);
  edits.push(draft.setTree(tree));
  for (const answer of host.held.toReversed()) answer();
  await Promise.all(edits);
  expect(draft.state).toEqual({ is: 'right' });

  // So is the one about typed code, and that about a filter to add.
  host.held = null;
  await draft.start('a + 1 > 2 and b == 1');
  host.held = [];
  const first = draft.setTree(withRow(treeOf(draft), 0, { code: 'a +' }));
  host.held.shift()?.();
  for (let turn = 0; turn < 5; turn++) await Promise.resolve();
  const second = draft.setTree(withRow(treeOf(draft), 0, { code: 'c' }));
  host.held.shift()?.();
  for (let turn = 0; turn < 5; turn++) await Promise.resolve();
  expect(draft.state).toEqual({ is: 'asking' });
  const letGo = async (work: Promise<unknown>) => {
    let isDone = false;
    void work.then(() => {
      isDone = true;
    });
    for (let turn = 0; turn < 200 && !isDone; turn++) {
      host.held?.shift()?.();
      await Promise.resolve();
    }
    expect(isDone).toBe(true);
  };
  await letGo(Promise.all([first, second]));
  expect(draft.text).toBe('(c)\nand b == 1');
  expect(draft.state).toEqual({ is: 'right' });

  const adding = draft.add('d');
  while (host.asked.at(-1) !== 'd') await Promise.resolve();
  const edit = draft.setTree(withRow(treeOf(draft), 1, typed('2')));
  await letGo(Promise.all([adding, edit]));
  expect(draft.text).toBe('(c)\nand b == 2');
});

it('an edit right behind the last answer is not judged by it', async () => {
  // As many turns later as it takes: none of them may keep the verdict of before.
  for (let turns = 0; turns < 12; turns++) {
    const { draft, host } = await started('a == 1');
    const tree = treeOf(draft);
    host.held = [];
    const first = draft.setTree(withRow(tree, 0, typed('2')));
    host.held.shift()?.();
    for (let turn = 0; turn < turns; turn++) await Promise.resolve();
    host.held = null;
    const second = draft.setTree(withRow(tree, 0, { field: 'a b' }));
    await Promise.all([first, second]);
    expect(wrongWords(draft), `${turns}`).toEqual(['field', 'a b']);
  }
});

it('a draft of which too little is known is not laid out', async () => {
  const { draft, host } = await started('x == 1 and a == 1');
  host.held = [];
  const edit = draft.setTree(withRow(treeOf(draft), 1, { field: 'len( b' }));
  host.held.shift()?.();
  for (let turn = 0; turn < 5; turn++) await Promise.resolve();
  expect(host.asked.at(-1)).toBe('len( b == 1');
  void host.analyze('something else', 0); // the question about the row is lost
  for (const answer of host.held) answer();
  await edit;
  const { text } = draft;
  host.held = null;
  await draft.layOut();
  expect(draft.text).toBe(text);
});

it('the first text typed behind the applied filter can be undone', async () => {
  const { draft } = await started('a');
  await draft.setText('b');
  await draft.start('c');
  await draft.setText('d');
  await draft.undo();
  expect(draft.text).toBe('c');
});

it('a replaced question leaves the draft as it is', async () => {
  const { draft, host } = await started('a');
  host.held = [];
  const edit = draft.setText('b == 1');
  void host.analyze('something else', 0);
  for (const answer of host.held) answer();
  await edit;
  expect(draft.state).toEqual({ is: 'asking' });
  host.held = null;
  await draft.setText('b == 1', 2);
  expect(draft.state).toEqual({ is: 'right' });
  expect(rowsOf(treeOf(draft))).toHaveLength(1);
});

it('a filter from a list is a step of its own, also after typing and after another one', async () => {
  const { draft } = await started('n == 1');
  await draft.setText('n == 2');
  await draft.replace('n == 3');
  await draft.replace('n == 4');
  await draft.setText('n == 5');
  for (const before of ['n == 4', 'n == 3', 'n == 2', 'n == 1']) {
    await draft.undo();
    expect(draft.text).toBe(before);
  }
});

it('the same filter again is no step, and typing after it is one', async () => {
  const { draft } = await started('n == 1');
  await draft.setText('n == 2');
  await draft.replace('n == 2');
  await draft.setText('n == 3');
  await draft.undo();
  expect(draft.text).toBe('n == 2');
  await draft.undo();
  expect(draft.text).toBe('n == 1');
});

it('half of a pair never leaves the draft', async () => {
  const half = '\ud83d';
  const { host, draft } = await started(`a == "${half}"`);
  expect(draft.text).toBe('a == "\ufffd"');
  await draft.setText(`a == "${half}x\ude00" and b == "😀"`);
  expect(draft.text).toBe('a == "\ufffdx\ufffd" and b == "😀"');
  expect(draft.state.is).toBe('right');
  await draft.add(`c == "${half}"`);
  expect(draft.text).toContain('c == "\ufffd"');

  // In each box of the tree. A row that is whole stays the same node.
  const own: Row = {
    not: false,
    field: 'n',
    op: '==',
    rightIs: 'value',
    right: [{ is: 'number', text: '1' }],
  };
  const nodes: Level['nodes'] = [
    own,
    { ...own, field: `."${half}"` },
    { not: false, join: 'or', nodes: [{ ...own, right: [{ is: 'text', text: `"${half}"` }] }, own] },
    { not: false, code: `any(l, . == "${half}")` },
  ];
  await draft.setTree({ not: false, join: 'and', nodes });
  expect(draft.text.match(/\ufffd/g)).toHaveLength(3);
  expect(draft.state.is).toBe('right');
  expect(draft.tree?.nodes[0]).toBe(own);
  expect(host.asked.filter((text) => /\p{Surrogate}/u.test(text))).toEqual([]);

  // A value of the data with a lone half is written as an escape, and stays what it is.
  const right = rightOf({ op: '==', rightIs: 'value' }, half, ['string']);
  await draft.setTree({ not: false, join: 'and', nodes: [{ ...own, field: 'a', right }] });
  expect(draft.text).toBe('a == "\\ud83d"');
  expect(draft.state.is).toBe('right');
  expect((treeOf(draft).nodes[0] as Row).right).toBe(right);
});
