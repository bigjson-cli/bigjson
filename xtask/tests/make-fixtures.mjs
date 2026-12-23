#!/usr/bin/env node
// Writes the files under xtask/tests/fixtures/ with the recipe itself, the
// preview's design/mockup/js/data.js. The Rust generator must write exactly the
// same lines. Run from the repository root:
//
//   node xtask/tests/make-fixtures.mjs
//
// <dataset>.jsonl     the records 0 to 199, one on each line
// <dataset>.rare.tsv  rarer records, as "<index><tab><record>": the first three
//                     of each kind below, and a few fixed places
import { mkdirSync, writeFileSync } from 'node:fs';
import { containerAt, datasetById } from '../../design/mockup/js/data.js';
import { FORMATS } from '../../design/mockup/js/formats.js';

const FIRST = 200;
const EACH = 3;
const SEARCHED = 100_000;

const RARE = {
  events: {
    fixed: [99_999],
    kinds: [
      (record) => !record.valid,
      (record) => record.valid && !('id' in record.value.user),
      (record) => record.valid && !FORMATS.email(record.value.user.email),
      (record) => record.valid && typeof record.value.latency_ms === 'string',
      (record) => record.valid && record.value.level === 'debug',
    ],
  },
  orders: {
    fixed: [99_999],
    kinds: [(record) => (record.value.notes?.length ?? 0) > 200],
  },
  // From about record 49,000 on, the recipe's last_seen is before created_at.
  users: { fixed: [48_209, 60_000, 99_999], kinds: [] },
  clickstream: { fixed: [99_999], kinds: [(record) => record.value.event === 'purchase'] },
};

const folder = new URL('fixtures/', import.meta.url);
mkdirSync(folder, { recursive: true });

for (const [id, rare] of Object.entries(RARE)) {
  const records = containerAt(datasetById(id), id === 'orders' ? 'orders' : '');
  const first = Array.from({ length: FIRST }, (_, i) => `${records.get(i).text}\n`);
  writeFileSync(new URL(`${id}.jsonl`, folder), first.join(''));

  const indexes = new Set(rare.fixed);
  for (const kind of rare.kinds) {
    let found = 0;
    for (let i = 0; i < SEARCHED && found < EACH; i++) {
      if (!kind(records.get(i))) continue;
      indexes.add(i);
      found += 1;
    }
    if (found < EACH) throw new Error(`${id}: fewer than ${EACH} records of a rare kind`);
  }
  const lines = [...indexes].sort((a, b) => a - b).map((i) => `${i}\t${records.get(i).text}\n`);
  writeFileSync(new URL(`${id}.rare.tsv`, folder), lines.join(''));
  console.log(`${id}: ${FIRST} first records, ${lines.length} rare records`);
}
