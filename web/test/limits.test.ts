// The demo repeats numbers of the Rust core. They must stay the same.
import { readFile } from 'node:fs/promises';
import { beforeAll, expect, it } from 'vitest';
import { DRAW_CHECK_BYTES, LIMITS, ONE_LINE_BYTES, WINDOW_TEXT_BYTES } from '../src/demo/limits.ts';
import type { Limits } from '../src/protocol/index.ts';

const RUST_FILE = 'crates/bigjson-core/src/limits.rs';

/** The Rust constant for each limit that `hello` sends. */
const NAMES: Record<keyof Limits, string> = {
  windowRecords: 'WINDOW_MAX_RECORDS',
  openWhole: 'WHOLE_TEXT_MAX_BYTES',
  copy: 'COPY_MAX_BYTES',
  rawEdit: 'RAW_EDIT_MAX_BYTES',
  duplicate: 'DUPLICATE_MAX_BYTES',
  keepIds: 'KEPT_IDS_MAX',
  hash: 'IDENTITY_PART_BYTES',
  message: 'MESSAGE_MAX_BYTES',
};

const expressions = new Map<string, string>();

beforeAll(async () => {
  const source = await readFile(new URL(`../../${RUST_FILE}`, import.meta.url), 'utf8').catch(() => {
    throw new Error(`${RUST_FILE} is not there. Part 1 of the plan for phase 0 writes it.`);
  });
  for (const [, name, expression] of source.matchAll(/^pub const (\w+): \w+ = ([^;]+);/gm)) {
    expressions.set(name as string, expression as string);
  }
});

/** Works out a constant: a number, another constant, or a product of these. */
function rust(name: string): number {
  const expression = expressions.get(name);
  if (expression === undefined) throw new Error(`${RUST_FILE} has no constant ${name}.`);
  return expression.split('*').reduce((product, part) => {
    const factor = part.trim();
    if (/^\d[\d_]*$/.test(factor)) return product * Number(factor.replaceAll('_', ''));
    if (/^[A-Z]\w*$/.test(factor)) return product * rust(factor);
    throw new Error(`${RUST_FILE}: this test cannot work out ${name} = ${expression}.`);
  }, 1);
}

it.each(Object.entries(NAMES))('`%s` of `hello` is %s', (key, name) => {
  expect(LIMITS[key as keyof Limits]).toBe(rust(name));
});

it.each([
  ['ONE_LINE_MAX_BYTES', ONE_LINE_BYTES],
  ['WINDOW_MAX_TEXT_BYTES', WINDOW_TEXT_BYTES],
  ['DRAW_CHECK_MAX_BYTES', DRAW_CHECK_BYTES],
])('%s is the same in the demo', (name, value) => {
  expect(value).toBe(rust(name));
});
