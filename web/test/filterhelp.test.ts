import { describe, expect, it } from 'vitest';
import { compile, type Tested } from '../src/demo/evaluate.ts';
import { SYNTAX } from '../src/filterhelp.ts';

const LINES = SYNTAX.flatMap((group) => group.lines);

function tested(raw: string): Tested {
  const record = { line: 1, bytes: new TextEncoder().encode(raw).length, raw };
  try {
    return { ...record, state: 'valid', value: JSON.parse(raw) };
  } catch {
    return { ...record, state: 'broken' };
  }
}

describe('every line of the help is right', () => {
  it('there are 45 lines in 8 groups', () => {
    expect(SYNTAX).toHaveLength(8);
    expect(LINES).toHaveLength(45);
  });

  it.each(LINES.map((line) => [line.op, line] as const))('%s', (_, { usage, yes, no }) => {
    const condition = compile(usage);
    for (const raw of yes) expect(condition.test(tested(raw)), raw).toBe(true);
    // A broken or missing value may not be answerable: it does not match then either.
    for (const raw of no) expect(condition.test(tested(raw)), raw).not.toBe(true);
  });

  it('only $line and $bytes have no records', () => {
    expect(LINES.filter(({ yes, no }) => !yes.length && !no.length).map(({ op }) => op)).toEqual([
      '$line',
      '$bytes',
    ]);
  });
});
