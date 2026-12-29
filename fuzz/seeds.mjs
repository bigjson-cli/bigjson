// Writes the first corpus of the fuzz targets from the two case files of the references.
//
//   node fuzz/seeds.mjs [folder]     the folder is fuzz/corpus when it is left out
//
// What is in the folder already stays. A seed is named after its bytes.

import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const corpus = process.argv[2] ?? join(here, 'corpus');
const specs = join(here, '..', 'docs', 'superpowers', 'specs');
const cases = (name) => JSON.parse(readFileSync(join(specs, name), 'utf8'));
const conditions = cases('2026-12-23-bigjson-conditions-cases.json');
const queries = cases('2026-12-25-bigjson-queries-cases.json');

function seed(target, data) {
  const bytes = Buffer.from(data);
  const name = createHash('sha256').update(bytes).digest('hex').slice(0, 24);
  mkdirSync(join(corpus, target), { recursive: true });
  writeFileSync(join(corpus, target, name), bytes);
}

// A record of a case is a text, or an object that names it otherwise: those are left out.
const texts = (list) => list.filter((record) => typeof record === 'string');
const records = [
  ...texts(conditions.map((one) => one.record)),
  ...queries.flatMap((one) => texts(one.records)),
];

// Where the scanner and serde_json differ, and where documents end badly.
const edges = [
  '"\\udc00"',
  '["\\ud800\\u0041"]',
  '1e999',
  '{"$serde_json::private::Number":"x"}',
  `${'['.repeat(200)}${']'.repeat(200)}`,
  // One level deeper than the border at 64 in the scanner.
  `${'{"a":'.repeat(65)}1${'}'.repeat(65)}`,
  '\ufeff[1]',
  '[1,2',
  '{"a":1,}',
  '[1] 2',
  ' ',
  // Longer than the one line of a record, which is then cut.
  `{"a":"${'x'.repeat(5000)}"}`,
];
for (const text of [...records, ...edges]) {
  seed('scan', text);
  seed('document', text);
}
// Lists and objects of the records, so that documents have many records.
for (let at = 0; at < records.length; at += 9) {
  const some = records.slice(at, at + 9);
  seed('document', `[${some.join(',')}]`);
  seed('document', `[\n${some.join(',\n')}\n]\n`);
  seed('document', `{${some.map((record, index) => `"k${index}":${record}`).join(',')}}`);
}

// Conditions that are true on a fixed record of the target, in each shape of which
// `cannot_match` makes something: without a match it is never asked whether it holds. In
// the cases no text in quotes stands in an `or`.
for (const condition of [
  '"error" or "absent"',
  'level == "absent" or msg contains "out"',
  'level == "error" or level == "info"',
  'msg startswith "time" and b endswith "x"',
  'msg == "xay" or "absent"',
  '"level" and "absent" or a == 1',
  '$raw contains "items" or $raw contains "absent"',
  '("error") or ("absent") or ("none")',
  // True on the record that is not UTF-8, as it is read.
  '$raw contains "\ufffd"',
]) {
  seed('conditions', condition);
  seed('conditions', `${condition}\0!level == "absent"`);
}

// Chains at a limit: more regular expressions than a filter may have, at once in the chain
// and only in its joined text, where a rest is written twice.
const patterns = (count) => Array(count).fill('a matches /x/').join(' or ');
seed('conditions', `${patterns(60)}\0${patterns(60)}`);
// Only what can be answered without the record is written twice.
seed('conditions', `!${patterns(60).replaceAll('a matches', '$key matches')} or a == 1`);

conditions.forEach((one, at) => {
  seed('conditions', one.condition);
  // Chains of two and three.
  const next = conditions[(at + 1) % conditions.length].condition;
  if (at % 4 === 0) seed('conditions', `${one.condition}\0${next}`);
  if (at % 4 === 1) seed('conditions', `${one.condition}\0!${next}`);
  if (at % 4 === 2) seed('conditions', `!${one.condition}\0${next}\0!a == 1`);
});

// Each condition inside of a query, in a step and in a method.
for (const { condition, record } of conditions) {
  for (const query of [`$.filter(${condition})`, `$.map(r => [r, 1].filter(${condition}))`]) {
    seed('queries', query);
    seed('query_run', `${query}\0${record}`);
  }
}
for (const one of queries) {
  seed('queries', one.query);
  for (const record of texts(one.records)) {
    seed('query_run', `${one.query}\0${record}`);
  }
}
