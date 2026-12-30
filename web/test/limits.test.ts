// The page and its demo repeat numbers of the Rust core. They must stay the same.
import { readFile } from 'node:fs/promises';
import { beforeAll, describe, expect, it } from 'vitest';
import {
  BULK_CHANGES,
  BULK_PREVIEW,
  CHANGE_LIST,
  CHANGE_TEXT_BYTES,
  CHANGE_TEXT_CHARS,
  CHANGED_PATHS,
  COMPLETED_FIELDS,
  CONDITION_DEPTH,
  CONDITION_PATTERN_MAX_BYTES,
  DENSITY_PARTS,
  DRAW_CHECK_BYTES,
  FIELD_INDEX_BYTES,
  FIELD_INDEXES,
  FIELD_INDEXES_BYTES,
  FILTER_HISTORY_MAX,
  FORM_NODES,
  LIMITS,
  ONE_LINE_BYTES,
  PENDING_BYTES,
  PENDING_CHANGES,
  PREVIEW_OUTPUTS,
  PREVIEW_RECORDS,
  PREVIEW_TEXT_BYTES,
  PROGRESS_EVENTS_PER_SECOND,
  QUERY_BYTES,
  QUERY_COLUMN_NAMES_BYTES,
  QUERY_COLUMNS,
  QUERY_DEPTH,
  QUERY_FIELDS,
  QUERY_HISTORY_MAX,
  QUERY_OUTPUT_BYTES,
  QUERY_PATTERN_BYTES,
  QUERY_PATTERNS,
  QUERY_STEPS,
  QUERY_VALUE_DEPTH,
  SESSION_INDEX_FILE_BYTES,
  SESSION_NAME_CHARS,
  SESSION_UNUSED_AGE,
  STAGE_DEPTH,
  STAGE_NAME_CHARS,
  STAGE_TEXTS_BYTES,
  STAGES,
  TALLY_FILES,
  TALLY_FILES_AT_ONCE,
  TESTED_BYTES,
  TOUCHED_IDS,
  UNINDEXED_FIELDS,
  WINDOW_TEXT_BYTES,
} from '../src/demo/limits.ts';
import { DemoServer } from '../src/demo/server.ts';
import * as ui from '../src/limits.ts';
import type { Limits } from '../src/protocol/index.ts';
import { TestBackend, testClient, until } from './backend.ts';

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

/** Works out a constant: a number, another constant, a product of these, or a time, in milliseconds. */
function rust(name: string): number {
  const expression = expressions.get(name);
  if (expression === undefined) throw new Error(`${RUST_FILE} has no constant ${name}.`);
  const seconds = /^Duration::from_secs\(([\d_ *]+)\)$/.exec(expression)?.[1];
  if (seconds !== undefined) return product(seconds) * 1000;
  return product(expression);
}

function product(expression: string): number {
  return expression.split('*').reduce((product, part) => {
    const factor = part.trim();
    if (/^\d[\d_]*$/.test(factor)) return product * Number(factor.replaceAll('_', ''));
    if (/^[A-Z]\w*$/.test(factor)) return product * rust(factor);
    throw new Error(`${RUST_FILE}: this test cannot work out ${expression}.`);
  }, 1);
}

it.each(Object.entries(NAMES))('`%s` of `hello` is %s', (key, name) => {
  expect(LIMITS[key as keyof Limits]).toBe(rust(name));
});

it.each([
  ['TESTED_RECORD_MAX_BYTES', TESTED_BYTES],
  ['ONE_LINE_MAX_BYTES', ONE_LINE_BYTES],
  ['WINDOW_MAX_TEXT_BYTES', WINDOW_TEXT_BYTES],
  ['DRAW_CHECK_MAX_BYTES', DRAW_CHECK_BYTES],
  ['CONDITION_MAX_DEPTH', CONDITION_DEPTH],
  ['CONDITION_PATTERN_MAX_BYTES', CONDITION_PATTERN_MAX_BYTES],
  ['COMPLETED_FIELDS_MAX', COMPLETED_FIELDS],
  ['FORM_NODES_MAX', FORM_NODES],
  ['DENSITY_PARTS', DENSITY_PARTS],
  ['PROGRESS_EVENTS_PER_SECOND', PROGRESS_EVENTS_PER_SECOND],
  ['FILTER_HISTORY_MAX', FILTER_HISTORY_MAX],
  ['FIELD_INDEX_MIN_BYTES', FIELD_INDEX_BYTES],
  ['FIELD_INDEXES_MAX', FIELD_INDEXES],
  ['FIELD_INDEXES_MAX_BYTES', FIELD_INDEXES_BYTES],
  ['UNINDEXED_FIELDS_MAX', UNINDEXED_FIELDS],
  ['SESSION_INDEX_MIN_FILE_BYTES', SESSION_INDEX_FILE_BYTES],
  ['SESSION_NAME_MAX_CHARS', SESSION_NAME_CHARS],
  ['SESSION_UNUSED_AGE', SESSION_UNUSED_AGE],
  ['QUERY_MAX_BYTES', QUERY_BYTES],
  ['QUERY_MAX_DEPTH', QUERY_DEPTH],
  ['QUERY_PATTERNS_MAX', QUERY_PATTERNS],
  ['QUERY_PATTERN_MAX_BYTES', QUERY_PATTERN_BYTES],
  ['QUERY_COLUMNS_MAX', QUERY_COLUMNS],
  ['QUERY_COLUMN_NAMES_MAX_BYTES', QUERY_COLUMN_NAMES_BYTES],
  ['QUERY_MAX_STEPS', QUERY_STEPS],
  ['QUERY_OUTPUT_MAX_BYTES', QUERY_OUTPUT_BYTES],
  ['QUERY_VALUE_MAX_DEPTH', QUERY_VALUE_DEPTH],
  ['QUERY_FIELDS_MAX', QUERY_FIELDS],
  ['QUERY_HISTORY_MAX', QUERY_HISTORY_MAX],
  ['PREVIEW_RECORDS_MAX', PREVIEW_RECORDS],
  ['PREVIEW_OUTPUTS_MAX', PREVIEW_OUTPUTS],
  ['PREVIEW_TEXT_MAX_BYTES', PREVIEW_TEXT_BYTES],
  ['STAGE_DEPTH_MAX', STAGE_DEPTH],
  ['STAGES_MAX', STAGES],
  ['STAGE_TEXTS_MAX_BYTES', STAGE_TEXTS_BYTES],
  ['STAGE_NAME_MAX_CHARS', STAGE_NAME_CHARS],
  ['CHANGE_TEXT_MAX_BYTES', CHANGE_TEXT_BYTES],
  ['PENDING_CHANGES_MAX', PENDING_CHANGES],
  ['BULK_CHANGES_MAX', BULK_CHANGES],
  ['PENDING_MAX_BYTES', PENDING_BYTES],
  ['CHANGE_LIST_MAX', CHANGE_LIST],
  ['TOUCHED_IDS_MAX', TOUCHED_IDS],
  ['CHANGED_PATHS_MAX', CHANGED_PATHS],
  ['BULK_PREVIEW_RECORDS', BULK_PREVIEW],
  ['CHANGE_TEXT_MAX_CHARS', CHANGE_TEXT_CHARS],
  ['TALLY_FILES_MAX', TALLY_FILES],
  ['TALLY_FILES_AT_ONCE', TALLY_FILES_AT_ONCE],
])('%s is the same in the demo', (name, value) => {
  expect(value).toBe(rust(name));
});

it('the limits are those of the program', async () => {
  const client = testClient(new TestBackend(new DemoServer({ samples: [] })));
  await until(() => client.hello !== null, 'the answer to hello');
  const sent = [client.hello?.limits.rawEdit, client.hello?.limits.duplicate];
  client.close();
  expect([ui.CHANGE_TEXT_MAX_BYTES, ui.DUPLICATE_MAX_BYTES]).toEqual(sent);
  // `hello` does not send how long a list of changes is.
  expect(ui.CHANGE_LIST_MAX).toBe(CHANGE_LIST);
  expect([...sent, CHANGE_LIST]).toEqual([1_048_576, 16_777_216, 1_000]);
});

describe('limits equal the Rust file', () => {
  it('all nineteen are there', () => {
    expect(Object.keys(ui)).toHaveLength(19);
  });

  it.each(Object.entries(ui))('%s', (name, value) => {
    expect(value).toBe(rust(name));
  });
});
