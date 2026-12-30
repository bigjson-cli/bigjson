// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the texts are queries
// Queries (design spec, section 11a): `bigjson export`, the server of the program, the demo
// server and a JavaScript engine say the same.
//
// The demo server writes nothing, so its bytes are those of `write`, on the records of the very
// file that the program reads.
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { type Exported, generate, runExport } from '../e2e/program.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { type ExportSettings, stepsOf, type Written, write } from '../src/demo/queries/run.ts';
import { childrenOf } from '../src/demo/text.ts';
import { suggestedName } from '../src/paths.ts';
import type { Completion, ContainerPath, ExportFormat, FileId } from '../src/protocol/index.ts';
import * as exporting from '../src/texts/exporting.ts';
import { runInEngine } from '../test/queries/engine.ts';
import { generateCases, generateRecords } from '../test/queries/generate.ts';
import { demo, program, RECORDS, Refused, type Server, type Tab } from './servers.ts';

let folder = '';
let servers: Server[] = [];
beforeAll(async () => {
  folder = await mkdtemp(join(tmpdir(), 'bigjson-queries-'));
  servers = [demo(), await program()];
});
afterAll(async () => {
  await Promise.all(servers.map((server) => server.stop()));
  await rm(folder, { recursive: true, force: true });
});

/** Runs the same requests against two servers, and checks that they answer the same. */
async function sameOn<T>(pair: readonly Server[], ask: (tab: Tab) => Promise<T>): Promise<T> {
  const [ofDemo, ofProgram] = await Promise.all(pair.map((server) => ask(server.tab)));
  expect(ofProgram).toEqual(ofDemo);
  return ofProgram as T;
}
const same = <T>(ask: (tab: Tab) => Promise<T>): Promise<T> => sameOn(servers, ask);

// ------------------------------------------------------------------ the files

type Dataset = 'events' | 'orders';

/** The file of a dataset, with the options that lead to its long list. */
const fileOf = (name: Dataset): string[] =>
  name === 'events'
    ? [generate('events.jsonl', { records: RECORDS })]
    : [generate('orders.json', { dataset: 'orders', records: RECORDS }), '--in', 'orders'];

/** The records of that list as they are written. */
function recordsOf(name: Dataset): string[] {
  const text = readFileSync(fileOf(name)[0] as string, 'utf8');
  if (name === 'events') return text.split('\n').slice(0, -1);
  const orders = childrenOf(text)?.find((member) => member.name === '"orders"');
  const list = text.slice(orders?.valueStart, orders?.end);
  return (childrenOf(list) ?? []).map(({ start, end }) => list.slice(start, end));
}

const isValid = (text: string): boolean => {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
};

/** Runs something for each of these, some at a time. */
async function forEach<T>(all: readonly T[], run: (one: T) => Promise<void>): Promise<void> {
  const left = [...all];
  const work = async () => {
    for (let one = left.shift(); one !== undefined; one = left.shift()) await run(one);
  };
  await Promise.all([work(), work(), work(), work()]);
}

// -------------------------------------------------------------- the command line

function optionsOf({ format, query, missing = 'omit', guard = true, excel = false }: ExportSettings) {
  return [
    ...['--format', format],
    ...(query === undefined ? [] : ['--query', query]),
    ...(missing === 'omit' ? [] : [`--missing=${missing.value}`]),
    ...(guard ? [] : ['--no-guard']),
    ...(excel ? ['--excel'] : []),
  ];
}

const exportOf = (file: readonly string[], settings: ExportSettings): Promise<Exported> =>
  runExport(folder, [...file, ...optionsOf(settings)]);

/** The sentence of the command for these numbers. */
function sentenceOf({ records, skipped, failed, firstFailed }: Omit<Written, 'text'>): string {
  const broken = skipped > 0 ? exporting.leftBroken(skipped) : undefined;
  const large =
    failed === 0
      ? undefined
      : firstFailed === null || firstFailed === undefined
        ? exporting.leftLarge(failed)
        : exporting.leftLargeFrom(failed, firstFailed);
  if (broken && large) return exporting.wroteLeftOutBoth(broken, records, large);
  const left = broken ?? large;
  return left ? exporting.wroteLeftOut(records, left) : exporting.wrote(records);
}

const asRecords = (texts: readonly string[]) => texts.map((text, at) => ({ text, number: at + 1 }));

/** Checks that the command writes what the demo makes of the same records, and says the same numbers. */
async function agree(file: readonly string[], texts: readonly string[], settings: ExportSettings) {
  const { text, ...numbers } = write(asRecords(texts), settings);
  const { code, out, said } = await exportOf(file, settings);
  const what = `${settings.query} ${JSON.stringify(settings)}`;
  expect({ code, said }, what).toEqual({ code: 0, said: sentenceOf(numbers) });
  // Not `toEqual`: the difference of two such texts takes a minute to print.
  const given = out.toString();
  let at = 0;
  while (at < text.length && text[at] === given[at]) at += 1;
  expect(given.slice(at, at + 80), what).toBe(text.slice(at, at + 80));
  expect(out.length, what).toBe(Buffer.byteLength(text));
  return { text, ...numbers };
}

// ------------------------------------------------------------------ the queries

interface Asked {
  query: string;
  isTable?: boolean;
  /**
   * The same in JavaScript: Node gives the same for records that are valid. The language itself,
   * or, for a query with a condition, a text that is written by hand from the reference.
   */
  js?: string;
}
const js = (query: string, inJs = query): Asked => ({ query, js: inJs });
const jsTable = (query: string, inJs = query): Asked => ({ query, isTable: true, js: inJs });

/** Of the kind that a user writes. */
const QUERIES: Record<Dataset, Asked[]> = {
  events: [
    jsTable('$.map(r => ({time: r.ts, who: r.user.id, level: r.level}))'),
    jsTable(
      '$.filter(level == "error" and latency_ms > 100)\n .map(r => ({time: r.ts, path: r.path}))',
      '$.filter(r => r.level == "error" && r.latency_ms > 100).map(r => ({time: r.ts, path: r.path}))',
    ),
    js('$.map(r => r)'),
    js('$.map(r => ({...r, tags: r.tags.length}))'),
    js('$.map(r => Object.keys(r))'),
    jsTable('$.map(r => ({trace: r.trace_id, user: {mail: r.user.email, plan: r.user.plan}}))'),
    jsTable('$.flatMap(r => (r.items ?? []).map(i => ({sku: i.sku, sum: i.qty * i.price})))'),
    js('$.flatMap(r => r.tags)'),
    js('$.map(r => `${r.method} ${r.path} -> ${r.status}`)'),
    js(
      '$.filter(tags contains "beta").map(r => r.msg.toUpperCase())',
      '$.filter(r => r.tags.includes("beta")).map(r => r.msg.toUpperCase())',
    ),
    jsTable('$.map(r => ({day: r.ts.slice(0, 10), hour: Number(r.ts.slice(11, 13))}))'),
    js('$.map(r => (r.items ?? []).reduce((sum, i) => sum + i.qty * i.price, 0))'),
    js('$.map(r => r.path.split("/").filter(. != ""))', '$.map(r => r.path.split("/").filter(p => p != ""))'),
    js(
      '$.filter(msg matches /time(d)? ?out/i).map(r => [r.msg, r.service])',
      '$.filter(r => /time(d)? ?out/i.test(r.msg)).map(r => [r.msg, r.service])',
    ),
    js('$.map(r => Object.fromEntries(Object.entries(r.user).map(e => [e[0].padStart(6, "_"), e[1]])))'),
    js(
      '$.filter(exists(items)).map(r => r.items.find(qty > 1) ?? "none")',
      '$.filter(r => "items" in r).map(r => r.items.find(i => i.qty > 1) ?? "none")',
    ),
    // The new forms, each beside what it says.
    js(
      '$.map(r => (r.items ?? []).filter(price > r.latency_ms / 10 or $index == 0).map(i => i.sku))',
      '$.map(r => (r.items ?? []).filter((i, at) => i.price > r.latency_ms / 10 || at == 0).map(i => i.sku))',
    ),
    js(
      '$.filter(sum(items, price * qty) > 200).map(r => r.items.length)',
      '$.filter(r => r.items && r.items.reduce((sum, i) => sum + i.price * i.qty, 0) > 200).map(r => r.items.length)',
    ),
    jsTable(
      '$.filter(any(items, price > $record.latency_ms) or any(user, $name == "email" and . is email)).map(r => ({id: r.user.id}))',
      '$.filter(r => (r.items ?? []).some(i => i.price > r.latency_ms) || /^[^@]+@[^@.]+[.][^@]+$/.test(r.user.email ?? "")).map(r => ({id: r.user.id}))',
    ),
    js(
      '$.map(r => r.path).filter(. startswith "/v" and len(.) > 12 or . contains "health")',
      '$.map(r => r.path).filter(p => (p.startsWith("/v") && p.length > 12) || p.includes("health"))',
    ),
    js(
      '$.filter(not (text(status) startswith "2") and number(text(status)) < 500).map(r => r.status)',
      '$.filter(r => !String(r.status).startsWith("2") && r.status < 500).map(r => r.status)',
    ),
    js(
      '$.map(r => ({text: JSON.stringify(r.user), n: r.status})).filter(json(text).plan != "free" and n >= 200).map(x => x.n)',
      '$.map(r => ({user: r.user, n: r.status})).filter(x => x.user.plan !== "free" && x.n >= 200).map(x => x.n)',
    ),
    js(
      '$.map(r => r.tags.some(. == "beta") ? r.tags.every(. != "eu") : null)',
      '$.map(r => r.tags.some(t => t == "beta") ? r.tags.every(t => t != "eu") : null)',
    ),
    { query: '$.filter("timeout" or $raw contains "beta").map(r => $line)' },
    {
      query: '$.filter($bytes > 200 and $line % 3 == 0 and ts >= 2026-12-01T00:30).map(r => [$line, $bytes])',
    },
    { query: '$.map(r => r.user).filter($record.level == "error" and $line > 10).map(u => u.id)' },
    { query: '$.map(r => ({line: $line, size: $bytes, key: $key, no: r.nothing}))', isTable: true },
    { query: '$.map(r => [r.nothing, {a: r.nothing}, is(r.trace_id, "string")])' },
    {
      query: '$.map(r => ({formula: `=${r.status}`, minus: -r.status, mail: "@" + r.user.id}))',
      isTable: true,
    },
    { query: '$.map(r => r.trace_id)' },
    { query: '$.map(r => ({"a,b": [r.level, r.nothing], "=c": r.user, d: null}))', isTable: true },
    { query: '$.filter(latency_ms is integer and level < "f").map(r => r.latency_ms / 7)' },
    { query: '$' },
  ],
  orders: [
    jsTable('$.map(o => ({id: o.id, city: o.shipping.address.city, total: o.total}))'),
    jsTable('$.flatMap(o => o.lines.map((l, i) => ({order: o.id, line: i + 1, sku: l.sku, n: l.qty})))'),
    js(
      '$.filter(any(lines, qty >= 3)).map(o => o.id)',
      '$.filter(o => o.lines.some(l => l.qty >= 3)).map(o => o.id)',
    ),
    js(
      '$.filter(all(lines, unit_price < 100)).map(o => o.lines.map(l => l.sku).join("+"))',
      '$.filter(o => o.lines.every(l => l.unit_price < 100)).map(o => o.lines.map(l => l.sku).join("+"))',
    ),
    js(
      '$.filter(total > sum(lines, qty * unit_price)).map(o => o.lines.filter(qty > 1 and not ($index == 0)).length)',
      '$.filter(o => o.total > o.lines.reduce((sum, l) => sum + l.qty * l.unit_price, 0)).map(o => o.lines.filter((l, i) => l.qty > 1 && i != 0).length)',
    ),
    js(
      '$.map(o => o.lines.find(unit_price * 2 > o.total)?.sku ?? o.lines.every(qty == 1))',
      '$.map(o => o.lines.find(l => l.unit_price * 2 > o.total)?.sku ?? o.lines.every(l => l.qty == 1))',
    ),
    jsTable('$.map(o => ({name: o.customer.name.toLowerCase().replaceAll(" ", "."), note: o.notes}))'),
    js('$.map(o => Math.round(o.total * 100) / 100 % 10)'),
    js('$.map(o => ({...o.customer, ...o.shipping.address}))'),
    js('$.map(o => JSON.parse(JSON.stringify(o.lines)).slice(-1))'),
    js('$.map(o => o.lines.concat(o.customer).length)'),
    js('$.map(o => o.lines.map(l => l.unit_price)).map(p => [Math.min(p[0], 50), p.at(-1)])'),
    jsTable('$.map(o => ({paid: o.status == "paid" ? o.total : 0, open: o.status != "paid"}))'),
    js('$.map(o => String(o.total).split(".")[1] || "00")'),
    js(
      '$.filter(customer.country == "JP" or total >= 500).map(o => [o.id, o.customer.country])',
      '$.filter(o => o.customer.country == "JP" || o.total >= 500).map(o => [o.id, o.customer.country])',
    ),
    js('$.flatMap(o => [o.id, o.lines.length])'),
    {
      query: '$.map(o => ({when: o.created_at, ok: is(o.created_at, "date-time"), n: $line}))',
      isTable: true,
    },
    { query: '$.map(o => ({notes: o.notes, none: o.none, gap: `${o.none}`}))', isTable: true },
    { query: '$.filter(lines[0] == lines[0] and lines[-1].qty > 0).map(o => o.lines[1])' },
  ],
};
const DATASETS = ['events', 'orders'] as const;
const ALL = DATASETS.flatMap((name) => QUERIES[name].map((asked) => ({ name, ...asked })));

/** Each format with each of the settings that says something about it. */
function settingsFor({ query, isTable = false }: Asked): ExportSettings[] {
  const missing = [
    'omit',
    { value: 'null' },
    { value: '"-"' },
    { value: '{"none": [1.0, "=x"]}' },
  ] satisfies ExportSettings['missing'][];
  if (query === '$')
    return [
      { format: 'jsonl', query },
      { format: 'json', query },
    ];
  return missing.flatMap((missing): ExportSettings[] => [
    { format: 'jsonl', query, missing },
    { format: 'json', query, missing },
    ...(isTable
      ? (['csv', 'tsv'] as const).flatMap((format) => [
          { format, query, missing },
          { format, query, missing, guard: false, excel: true },
        ])
      : []),
  ]);
}

describe('four that must agree', () => {
  it('the program and the demo write the same', { timeout: 180_000 }, async () => {
    expect(ALL).toHaveLength(52);
    const texts = { events: recordsOf('events'), orders: recordsOf('orders') };
    expect([texts.events.length, texts.orders.length]).toEqual([RECORDS, RECORDS]);
    let [outputs, skipped] = [0, 0];
    const runs = ALL.flatMap(({ name, ...asked }) =>
      settingsFor(asked).map((settings) => ({ name, settings })),
    );
    await forEach(runs, async ({ name, settings }) => {
      const made = await agree(fileOf(name), texts[name], settings);
      outputs += made.records;
      skipped += made.skipped;
    });
    expect(outputs).toBeGreaterThan(100_000);
    expect(skipped).toBeGreaterThan(100);
  });

  it('the numbers of the two servers are equal', async () => {
    const filters = { events: 'level == "error" or $valid == false', orders: 'total > 100' };
    for (const { name, query, isTable = false } of ALL) {
      const records = await same(async (tab) => {
        const { file, container } = await listOf(tab, name);
        const answers = [];
        for (const text of ['', filters[name]]) {
          const view = text ? await tab.filtered(file, container, text) : await tab.view(file, container);
          // In the folder in which each server was started.
          const path = 'numbers';
          for (const format of ['json', ...(isTable ? ['csv' as const] : [])] as const) {
            const settings = { view: view.id, path, overwrite: true, format, query };
            const { records, skipped, failed } = await tab.ask('export', settings);
            answers.push({ records, skipped, failed });
          }
        }
        return answers;
      });
      expect(
        records.reduce((sum, answer) => sum + answer.records, 0),
        query,
      ).toBeGreaterThan(0);
    }
  });

  it('the program writes what JavaScript makes', async () => {
    const those = ALL.filter(({ js }) => js !== undefined);
    expect(those).toHaveLength(39);
    // A file without the broken lines, which are no records to the engine.
    const valid = recordsOf('events').filter(isValid);
    expect(valid.length).toBeLessThan(RECORDS);
    const events = join(folder, 'valid.jsonl');
    await writeFile(events, valid.map((line) => `${line}\n`).join(''));
    const files = { events: [events], orders: fileOf('orders') };
    const texts = { events: valid, orders: recordsOf('orders') };
    await forEach(those, async ({ name, query, js = query }) => {
      const { code, out } = await exportOf(files[name], { format: 'jsonl', query });
      const expected = runInEngine(js, texts[name]).split('\n');
      const lines = out.toString().split('\n');
      expect(code, query).toBe(0);
      expect(lines.length, query).toBeGreaterThan(20);
      const wrong = expected.findIndex((line, at) => line !== lines[at]);
      expect([lines[wrong], lines.length], query).toEqual([expected[wrong], expected.length]);
    });
  });

  it('new random queries agree', { timeout: 180_000 }, async () => {
    // To see a failure again: BIGJSON_QUERY_SEED=<seed> npm run contract
    const seed = Number(process.env.BIGJSON_QUERY_SEED ?? Math.floor(Math.random() * 2 ** 31));
    console.log(`The seed of the random queries is ${seed}.`);
    const records = generateRecords(seed);
    const cases = generateCases(seed, 200, records);
    expect(cases).toHaveLength(200);
    const file = join(folder, 'random.jsonl');
    await writeFile(file, records.map((line) => `${line}\n`).join(''));
    const wrong: unknown[] = [];
    await forEach(cases, async ({ query, expect: wanted }) => {
      const { out, said } = await exportOf([file], { format: 'jsonl', query });
      if (out.toString() !== wanted) wrong.push({ query, wanted, program: out.toString(), said });
      const { text } = write(asRecords(records), { format: 'jsonl', query });
      if (text !== wanted) wrong.push({ query, wanted, demo: text });
    });
    expect(wrong, `seed ${seed}`).toEqual([]);
  });
});

// ------------------------------------------------------------------- the limits

/** A record with values of 16 KiB, so that a round of work on them takes many steps. */
function largeRecord(rounds: number): string {
  const count = 8 * 1024;
  const text = 'x'.repeat(16 * 1024 - 2);
  const members = Array.from({ length: 1_024 }, (_, at) => `"m${at}":1`).join();
  const words = Array(300).fill('true,false,null').join();
  return `{"rounds": ${rounds}, "s": "${text}", "e": "${text}\\u0061", "l": [${Array(count).fill(1).join()}], "o": {${members}}, "w": [${words}]}`;
}

/**
 * Operations on them. `v.t` and `v.ml` are a text and a list that the query has made. One that takes
 * few steps stands beside one that takes 9,300: so there are some 1,000 rounds, and a KiB that is
 * not counted still shows.
 */
const beside = (body: string) => `[${body}, v.l.at(-1)]`;
const HEAVY = [
  // Names of objects, those that are there and those that are not.
  // `true`, `false` and `null` of the record, and small texts that are made.
  'v.w.map(x => JSON.stringify(x))',
  'v.w.map(x => JSON.parse(JSON.stringify([])))',
  ...['v.o.none', '"none" in v.o', 'v.o["m" + "1023"]'].map(beside),
  ...['Object.keys(v.o)', 'Object.entries(v.o)', '({...v.o, a: 1})', 'JSON.stringify(v.mo)'],
  // The children of large values.
  ...['v.l.length', 'v.l[8000]'].map(beside),
  ...['v.l.slice(1)', 'v.l.includes(2)', 'v.l.map(x => x)', 'v.ml.join("")', 'v.l == v.ml'],
  ...['is(v.l, "unique")', 'v.t.split("x")'],
  // Texts and what is looked for in them.
  ...['v.t.includes(v.t)', 'v.t.replaceAll(v.t, "ab")', 'v.t.length', 'v.e == v.t'].map(beside),
  ...['`${v.e}${v.t}`', 'v.t.toUpperCase()', '"a".padStart(20000, v.t)'].map(beside),
];

describe('limits', () => {
  it('a record breaks the limit of work in both at once', { timeout: 180_000 }, async () => {
    const wrong: unknown[] = [];
    // One after the other: the demo works on this thread, and nothing else runs meanwhile.
    for (const [at, body] of HEAVY.entries()) {
      const query = `$.map(r => ({n: r.rounds, t: r.s + "xx", e: r.e, l: r.l, o: r.o, w: r.w, ml: r.l.map(x => x), mo: {...r.o}}))
        .map(v => " ".padStart(v.n).split("").map(x => [${body}].length).length)`;
      const steps = (rounds: number) => stepsOf(query, largeRecord(rounds));
      const round = (steps(96) - steps(32)) / 64;
      const most = Math.floor((10_000_000 - steps(32)) / round) + 32;
      // The rounds are not whole steps, so where they end is not known to the round.
      const near = Math.ceil(most / 1_500);
      const texts = [1, most - near, most + near, 2].map(largeRecord);
      const file = join(folder, `heavy-${at}.jsonl`);
      await writeFile(file, texts.map((text) => `${text}\n`).join(''));
      const { text, ...numbers } = write(asRecords(texts), { format: 'jsonl', query });
      const wanted = { records: 3, skipped: 0, failed: 1, firstFailed: 3 };
      const { out, said } = await exportOf([file], { format: 'jsonl', query });
      const isRight =
        text === `1\n${most - near}\n2\n` &&
        out.toString() === text &&
        said === sentenceOf(wanted) &&
        JSON.stringify(numbers) === JSON.stringify(wanted);
      if (!isRight) wrong.push({ body, most, round, program: { out: out.toString(), said }, text, numbers });
    }
    expect(wrong).toEqual([]);
  });
});

// ------------------------------------------------------------------- the servers

/** The path of the long list of `orders.json`: the id of the member is the server's own. */
async function listOf(tab: Tab, name: Dataset): Promise<{ file: FileId; container: ContainerPath }> {
  const file = await tab.open(name);
  const top = await tab.view(file, []);
  if (name === 'events') return { file, container: [] };
  const { records } = await tab.window(top.id, { fraction: 0 }, 1, 10);
  const member = records.find(({ key }) => key === 'orders');
  if (!member) throw new Error('No member `orders`');
  return { file, container: [member.id] };
}

describe('the editor and the preview', () => {
  /** Each `|` is a cursor. */
  const TEXTS: Record<Dataset, string[]> = {
    events: [
      '|',
      '$|',
      '$.|',
      '$.map(r => r.|)',
      '$.map(r => ({id: r.use|',
      '$.map(r => r.items.map(x => x.|',
      '$.map(r => ({a: r.user})).map(x => x.a.|',
      '$.map(r => is(r.ts, |',
      '$.filter(level != "info").map(r => ({t: r.ts, l: r.level}))|',
      '$.map(r => ({...r, a: 1}))|',
      '$.map(r => ({a: 1, "a": 2, b: {c: r.x}}))|',
      '$.map(r => ({"a.b": 1, a: {b: 2}}))|',
      '$.map(r => r.lev|el)',
      '$.map(r => r.path.|',
      '$.map(r => r.tags.in|',
      '$.map(r => (|',
      '$.map(r => `a${r.|',
      '$.map(r => {level: r.level})|',
      '$.map(r => x.level)|',
      '$.map(r => r.a =|= 1',
      '$.map(r => r.msg.test(/(/))|',
      '$.map(r => /tim(e)/i.test(r.msg)) // done|',
      '$.flatMap(r => r.items.map(i => ({sku: i.sku}))).filter(sk|u)',
      // Each new form, and what is wrong with it.
      '$.filter(any(items, price > $record.latency_ms and $index < 2) or any(user, $name == "plan"))|',
      '$.map(r => r.items.filter(sum(., price * qty) >= 1.5 or r.tags contains "eu"))|',
      '$.filter(json(msg).a[0].b == number(text(.[0])) and missing(json(msg)))|',
      '$.map(r => ({a: r.level})).filter($record.level != a and $valid and /x/i or "y")|',
      '$.map(r => r.items.some(r => r.qty > 1))|',
      '$.filter((a, b) => a)|',
      '$.filter(level == "error" || user.pl|an matches /^f/).map(r => r.user)',
      '$.filter($index == 0)|',
      '$.map(r => r.items.every($name == "a" and $foo))|',
      '$.filter(a[1)|',
      '$.filter(level ==).map(r => x)|',
      '$.filter(level == "error).map(r => r.a)|',
      '$.map(r => r.items.find(price >)|',
      '$.filter()|',
      '$.filter(user-agent == 1).map(r => "\\q")|',
      '$.map(r => "\\q").filter(a # b)|',
      '$.filter(level = "error" /* a */)|',
      '$.filter(text(level).a == 1)|',
      '$.map(r => r.items.filter(a == /x/g))|',
      '$.filter(level is strng)|',
      '$.map(r => r.level == undefined)|',
      '$.filter(a == 1,)|',
      // The minus of a list and of a position belongs to a number, and `matches` takes a pattern.
      '$.filter(n in [- x, 5])|',
      '$.filter(n in [1, -"a"])|',
      '$.filter(a[-] == 2)|',
      '$.filter(a[-x] == 2)|',
      '$.filter($record[-] == 2)|',
      '$.filter(a[-1.5] == 2)|',
      '$.filter(a matches /^.$/-1)|',
      '$.filter(a matches /x/ + "b")|',
      '$.filter(a matches )|',
      '$.filter(a matches ("b"))|',
      '$.filter(/x/ate-tim)|',
      '$.filter(/x/i-1)|',
      '$.filter(r$index => r.a)|',
      '$.filter(a$b => a)|',
    ],
    orders: ['$.map(o => o.shipping.address.|', '$.map(o => ({l: o.lines[0].|})'],
  };

  it('an analysis of a query is equal', async () => {
    let [columns, errors, offers] = [0, 0, 0];
    expect(TEXTS.events.length + TEXTS.orders.length).toBe(61);
    for (const name of DATASETS) {
      for (const marked of TEXTS[name]) {
        const cursor = marked.indexOf('|');
        // The other bars of a query stand in pairs.
        const text = marked.slice(0, cursor) + marked.slice(cursor + 1);
        for (const format of ['jsonl', 'csv'] as const) {
          const answer = await same(async (tab) => {
            const { file, container } = await listOf(tab, name);
            await tab.view(file, container);
            // The program does not wait for it, and offers no fields before.
            await tab.ask('profile.get', { file, container });
            const asked = { file, container, text, cursor, format };
            const { tokens, error, columns, whole, completions } = await tab.ask('query.analyze', asked);
            return { text, tokens, error, columns, whole, labels: completions.map(({ label }) => label) };
          });
          columns += answer.columns?.length ?? 0;
          errors += answer.error ? 1 : 0;
          offers += answer.labels.length;
        }
      }
    }
    expect(Math.min(columns, errors)).toBeGreaterThan(5);
    expect(offers).toBeGreaterThan(100);
  });

  /** What stands before the cursor in a condition. The first two are those of the design. */
  const TYPED: Record<Dataset, string[]> = {
    events: [
      'exists($record.lev',
      'any(items, $record.pl',
      ...['any(items, $record.i', 'any(items, $record.items[0].pr', 'any(items, price > $record.lat'],
      ...[
        'any(items, owner == $record.us',
        'any(items, $record.user.pl',
        'any(items, $record.level ',
        'exists($record.level',
      ],
      ...['', 'lev', 'us', 'em', 'user.', 'user.pl', '.us', 'items[*].pr', 'items[].pr', 'items[0].', '."us'],
      ...[
        'level ',
        'level',
        'level =',
        'level == ',
        'level == "er',
        'level == $rec',
        'level in [',
        'level in ',
      ],
      ...['level is ', 'level is not ', 'level is da', 'level not ', 'level contains ', 'tags contains '],
      ...['level == "a" ', 'level == "a" a', 'level == "a" and ', 'not ', '(', '(level == "a") ', 'items '],
      ...[
        'any(',
        'any(it',
        'any(items, ',
        'any(items, pr',
        'any(items, price ',
        'any(items, $',
        'any(items, $i',
      ],
      ...['any(user, ', 'any(user, $n', 'any(user, $name ', 'any(user, $name == ', 'any(user, . == '],
      ...['all(items, price > 1) ', 'count(items, qty > 1) ', 'sum(items, ', 'sum(items, price * q'],
      ...['sum(items, price) ', 'any(items[*].sku, ', 'any(items, any(tags, ', 'count(tags, . == '],
      ...[
        'json(',
        'json(msg)',
        'json(msg) ',
        'json(msg).',
        'json(msg).le',
        'json(msg).a == ',
        'number(msg) ',
      ],
      ...[
        'any(json(msg).items, ',
        'text(status) ',
        'len(',
        'len(tags) ',
        'missing(',
        'missing(tr',
        'exists($',
      ],
      ...[
        '$',
        '$l',
        'line',
        '$line ',
        '$raw ',
        '$valid == ',
        '$record',
        '$record.',
        '$record.lev',
        '$index ',
      ],
      ...['status + ', '1 + status ', 'status / 2 ', '-', 'latency_ms ', 'level matches ', 'level == lev'],
      ...[
        '"level',
        '/lev',
        '.',
        '.[0].',
        'user."pl',
        'level == "a" or user.email ',
        'nothing ',
        'nothing.a == ',
      ],
      // A `.` alone, a name in quotes and an open path.
      ...['. ', '. == ', '."user-agent" ', '."user-agent" == ', 'items[*].', 'items[*]. ', '$record[-'],
      // Brackets that hold no step end no path.
      ...['a[.] ', 'a[b.] ', 'level in [.5] ', 'a[-1] ', 'a[1] ', 'a[1.*] '],
    ],
    orders: [
      ...[
        '',
        'cust',
        'customer.',
        'shipping.address.c',
        'any(lines, ',
        'any(lines, u',
        'lines[*].',
        '$k',
        '$key ',
      ],
      ...['any(customer, ', 'any(shipping, ', 'any(shipping, ci', 'any(shipping, $name == "a" and address.'],
      ...['sum(lines, qty * u', 'any(lines, qty > $record.to', 'status == ', 'customer.country in ["'],
    ],
  };
  /** Where such a condition can stand, and the offers that only a query has. */
  const WHERE = [
    '$.filter(',
    '$.map(zz => zz).filter(',
    '$.map(zz => [zz].some(',
    '$.map(zz => zz.items.filter(',
  ];
  WHERE.push('$.map(zz => ({a: zz.user, items: zz.items})).filter(', '$.flatMap(zz => zz.lines).filter(');

  it('the offers in a condition are equal, in the filter bar and in a query', {
    timeout: 120_000,
  }, async () => {
    for (const name of DATASETS) {
      const answers = await same(async (tab) => {
        const { file, container } = await listOf(tab, name);
        await tab.view(file, container);
        // Until it is there, the fields can be of any type.
        await tab.ask('profile.get', { file, container });
        // The shares are those of the made-up file, and the largest value is another one.
        const told = (from: number, completions: readonly Completion[]) =>
          completions.map(({ detail, from: start, to, ...offer }) => ({
            ...offer,
            ...(offer.kind === 'value' ? {} : { detail: detail?.replace(/ · .*/, '') }),
            ...{ from: start - from, to: to - from },
          }));
        const answers: Record<string, ReturnType<typeof told>>[] = [];
        // One after the other: a newer one ends an older one.
        for (const text of TYPED[name]) {
          const bar = await tab.ask('analyze', { file, container, text, cursor: text.length });
          const answer = { bar: told(0, bar.completions) };
          for (const before of WHERE) {
            const query = before + text;
            const place = { file, container, text: query, cursor: query.length, format: 'jsonl' as const };
            const { completions } = await tab.ask('query.analyze', place);
            Object.assign(answer, { [before]: told(before.length, completions) });
          }
          answers.push(answer);
        }
        return answers;
      });
      const offers = (text: string, where: string) => answers[TYPED[name].indexOf(text)]?.[where];
      for (const [at, text] of TYPED[name].entries()) {
        expect([text, answers[at]?.['$.filter(']]).toEqual([text, answers[at]?.bar]);
      }
      if (name === 'orders') continue;
      for (const where of ['bar', ...WHERE.slice(0, 3)]) {
        // Nothing is put behind a field that is the argument of a call.
        const field = { label: '$record.level', insert: '$record.level', kind: 'field', detail: 'str' };
        expect([where, offers('exists($record.lev', where)]).toMatchObject([where, [field]]);
        // A path is found by its parts, and not only by its beginning.
        expect([where, offers('any(items, $record.pl', where)]).toMatchObject([
          where,
          [{ label: '$record.user.plan', insert: '$record.user.plan ' }],
        ]);
      }
      expect(answers.filter(({ bar }) => bar && bar.length > 0).length).toBeGreaterThan(70);
    }
  });

  it('a preview is equal', async () => {
    const previews: [Dataset, string, ExportSettings][] = [
      ['events', '', { format: 'jsonl', query: '$.map(r => ({time: r.ts, who: r.user.id}))' }],
      ['events', 'level == "error"', { format: 'csv', query: '$.map(r => ({m: r.msg, t: r.trace_id}))' }],
      ['events', '', { format: 'json', query: '$.filter(status == 503).map(r => r.path)' }],
      ['events', '', { format: 'json', query: '$.filter(status == 1)' }],
      ['events', '', { format: 'tsv', query: '$.filter(status == 1).map(r => ({a: r.b}))' }],
      ['events', '$valid == false', { format: 'jsonl', query: '$.map(r => r)' }],
      ['events', '', { format: 'jsonl', query: '$.map(r => "é".padStart(9000, r.level))' }],
      ['orders', '', { format: 'csv', query: '$.map(o => ({f: "=1", n: o.notes}))', guard: false }],
      ['orders', '', { format: 'csv', query: '$.map(o => ({f: "=1", n: o.x}))', missing: { value: '"-"' } }],
      ['orders', 'total > 500', { format: 'jsonl', query: '$.flatMap(o => o.lines)' }],
    ];
    const ends = new Set<string>();
    for (const [name, filter, settings] of previews) {
      const answer = await same(async (tab) => {
        const { file, container } = await listOf(tab, name);
        const view = filter ? await tab.filtered(file, container, filter) : await tab.view(file, container);
        const { re: _, ...answer } = (await tab.ask('export.preview', { view: view.id, ...settings })) as {
          re?: number;
          end: string;
        };
        return answer;
      });
      ends.add(answer.end);
    }
    expect([...ends].toSorted()).toEqual(['all', 'limit']);
  });

  it('a document whose top is an object is equal', async () => {
    // Its members are the records, and the last one is a list of 2,000 orders.
    const settings: ExportSettings[] = [
      { format: 'csv' },
      { format: 'tsv', query: '$', missing: { value: '"-"' } },
      { format: 'jsonl', query: '$.map(r => ({key: $key, n: r.length, rate: r.currency}))' },
      { format: 'json', query: '$.filter($key == "orders").flatMap(r => r.slice(1990)).map(o => o.id)' },
      { format: 'csv', query: '$.map(r => ({key: $key, count: r.count, first: r[0].id}))' },
      { format: 'jsonl', query: '$.map(r => is(r, "array") ? r.map(o => o.lines.length) : r)' },
    ];
    const filters = ['', '$key != "meta"', 'currency == "USD"', '$raw contains "Osaka"', 'count > 5'];
    const told: unknown[] = [];
    for (const filter of filters) {
      for (const one of settings) {
        const answer = await same(async (tab) => {
          const file = await tab.open('orders');
          const view = filter ? await tab.filtered(file, [], filter) : await tab.view(file, []);
          const path = 'top';
          const asked = { view: view.id, ...one };
          const preview = await tab.ask('export.preview', asked);
          const exported = await tab.ask('export', { ...asked, path, overwrite: true });
          const at = 'path' in exported && basename(exported.path);
          return { filter, one, preview: { ...preview, re: 0 }, exported: { ...exported, re: 0, path: at } };
        });
        told.push(answer.exported);
      }
    }
    expect(told).toContainEqual({ re: 0, records: 10, skipped: 0, failed: 0, path: 'top' });
    for (const text of ['', '$.map(r => r.', '$.map(r => r["', '$.map(r => ', '$.filter(source == ']) {
      const { labels } = await same(async (tab) => {
        const file = await tab.open('orders');
        await tab.view(file, []);
        const place = { file, container: [], cursor: text.length };
        const { completions, error } = await tab.ask('query.analyze', { ...place, text, format: 'csv' });
        return { error, labels: completions.map(({ label, detail, insert }) => ({ label, detail, insert })) };
      });
      expect(labels.length, text).toBeGreaterThan(0);
    }
  });

  it('a record too large for the filter is counted by both', async () => {
    // Above 64 MiB, so nobody reads it. Of the list only its size is looked at.
    const records = 30_000;
    const members = Array.from({ length: 30 }, (_, at) => ({ key: `k${at}`, value: '{"a":1}' }));
    const list = { count: records, recordBytes: 2_500, make: () => ({ text: '1', valid: true }) as const };
    const content = [...members.slice(0, 5), { key: 'large', value: list }, ...members.slice(5)];
    const sample: SampleFile = {
      ...{ dir: '/a/', name: 'large.json', sizeLabel: '' },
      kind: 'json',
      content,
    };
    const path = join(folder, 'large.json');
    const texts = content.map(({ key, value }) => {
      const text = typeof value === 'string' ? value : `[${`1${' '.repeat(2_498)},`.repeat(records)}1]`;
      return `"${key}":${text}`;
    });
    await writeFile(path, `{${texts.join(',')}}`);
    const [, server] = servers;
    const own = demo({}, [sample]);
    try {
      const answers = await Promise.all(
        [own, server].map(async (one) => {
          if (!one?.openPath) throw new Error('unreachable');
          const { tab } = one;
          const file = await one.openPath(one === own ? '/a/large.json' : path);
          const told: unknown[] = [];
          for (const [filter, query] of [
            ['a == 1', undefined],
            ['a == 1', '$.map(r => r.a)'],
            ['a == 1 and $key != "large"', undefined],
          ] as const) {
            const view = await tab.filtered(file, [], filter);
            for (const format of ['jsonl', 'json'] as const) {
              const asked = { view: view.id, format, ...(query && { query }) };
              const preview = await tab.ask('export.preview', asked);
              const written = { ...asked, path: 'out', overwrite: true };
              const { records, skipped, failed, firstFailed } = await tab.ask('export', written);
              told.push({ preview: { ...preview, re: 0 }, records, skipped, failed, firstFailed });
            }
          }
          return told;
        }),
      );
      expect(answers[1]).toEqual(answers[0]);
      expect(answers[1]?.map((one) => (one as { failed: number }).failed)).toEqual([1, 1, 1, 1, 0, 0]);
    } finally {
      await own.stop();
    }
  });

  it('a query that cannot be read is refused in the same way', async () => {
    const refused: ExportSettings[] = [
      { format: 'jsonl', query: '$.map(r => x)' },
      { format: 'csv', query: '$.map(r => r)' },
      { format: 'jsonl', query: '$.map(r => r)', missing: { value: 'x' } },
      { format: 'json', missing: { value: '' } },
      { format: 'jsonl', query: '$.map(r => r.no)', missing: { value: `"${'x'.repeat(256 * 1024 - 1)}"` } },
      { format: 'json', missing: { value: `"${'x'.repeat(256 * 1024 - 1)}"` } },
    ];
    for (const settings of refused) {
      await same(async (tab) => {
        const { file, container } = await listOf(tab, 'events');
        const view = await tab.view(file, container);
        const refusals = [];
        for (const op of ['export', 'export.preview'] as const) {
          const error = await tab.ask(op, { view: view.id, ...settings }).then(
            () => null,
            (error: unknown) => error,
          );
          if (!(error instanceof Refused)) throw new Error(`${op} is not refused: ${error}`);
          refusals.push({ code: error.code, message: error.message, span: error.span });
        }
        return refusals;
      });
    }
  });
});

// ------------------------------------------------------------------- the tables

/** Reads the CSV on its standard input, and gives the cells as JSON. */
const READ_CSV = `
import csv, io, json, sys
text = sys.stdin.buffer.read().decode("utf-8")
json.dump(list(csv.reader(io.StringIO(text, newline=""), strict=True)), sys.stdout)
`;
const hasPython = spawnSync('python3', ['-I', '-c', '']).status === 0;
if (!hasPython) console.log('There is no python3 here, so no other program reads the CSV files.');

const readCsv = (file: Buffer): string[][] =>
  JSON.parse(execFileSync('python3', ['-I', '-c', READ_CSV], { input: file, timeout: 30_000 }).toString());

const SIGNS: Record<string, string> = { '\\\\': '\\', '\\t': '\t', '\\n': '\n', '\\r': '\r' };
/** A reader of TSV by the words of the reference, 12.3, and nothing of the demo. */
function readTsv(file: Buffer): string[][] {
  const lines = file.toString().split('\n');
  expect(lines.pop()).toBe('');
  return lines.map((line) =>
    line.split('\t').map((cell) =>
      cell.replace(/\\(.|$)/g, (written) => {
        const sign = SIGNS[written];
        if (sign === undefined) throw new Error(`${written} is no escape of TSV`);
        return sign;
      }),
    ),
  );
}

describe('tables', () => {
  const odd = [
    ...['', ' ', ' a ', ',', '"', '""', '","', "'", '\t', '\\', '\\t', '\\\\n', '\n', '\r', '\r\n', '\n\n'],
    ...[
      'a,b',
      'say "no"',
      '=1+1',
      '+1',
      '-1',
      '@x',
      '-',
      '=\n"',
      'é',
      '😀',
      '\ufeff',
      '\u2028',
      '\u00a0',
      '\u0001',
    ],
    ...['null', 'true', '1.0', '{"a":1}', '#', ';', '|', 'a\\', 'x\ty\\nz\r'],
  ];
  // A reader takes the `'` away in front of these signs, so no text begins with both.
  const records = odd.map((text, at) => ({
    ...{ text, 'na,me "x"': odd[(at * 7 + 3) % odd.length], number: at / 4 - 2, list: [text, null, at] },
    ...(at % 3 === 0 ? {} : { nothing: at % 3 === 1 ? null : false }),
  }));
  const query =
    '$.map(r => ({text: r.text, "=na,me \\"x\\"\\t": r["na,me \\"x\\""], in: {number: r.number, list: r.list}, nothing: r.nothing}))';
  const single = '$.map(r => ({text: r.text}))';

  /** The cells that the outputs stand for. */
  function cellsOf(outputs: string): string[][] {
    const cell = (value: unknown): string => {
      if (value === undefined || value === null) return '';
      return typeof value === 'string' ? value : JSON.stringify(value);
    };
    return outputs
      .split('\n')
      .slice(0, -1)
      .map((line) => JSON.parse(line) as Record<string, unknown>)
      .map((output) => {
        if (Object.keys(output).length === 1) return [cell(output.text)];
        const inside = output.in as Record<string, unknown>;
        const row = [output.text, output['=na,me "x"\t'], inside.number, inside.list, output.nothing];
        return row.map(cell);
      });
  }

  it.skipIf(!hasPython)('tables are read back', async () => {
    const file = join(folder, 'odd.jsonl');
    await writeFile(file, records.map((record) => `${JSON.stringify(record)}\n`).join(''));
    const bytes = async (settings: ExportSettings) => {
      const { code, out, said } = await exportOf([file], settings);
      expect(code, said).toBe(0);
      return out;
    };
    for (const [text, head] of [
      [query, ['text', '=na,me "x"\t', 'in.number', 'in.list', 'nothing']],
      [single, ['text']],
    ] as const) {
      const cells = cellsOf((await bytes({ format: 'jsonl', query: text })).toString());
      expect(cells).toHaveLength(odd.length);
      for (const guard of [false, true]) {
        const withoutGuard = (rows: string[][]) =>
          guard ? rows.map((row) => row.map((cell) => cell.replace(/^'(?=[=+\-@\t\r])/, ''))) : rows;
        const csv = await bytes({ format: 'csv', query: text, guard });
        const tsv = await bytes({ format: 'tsv', query: text, guard });
        expect(withoutGuard(readCsv(csv)), `csv, guard ${guard}`).toEqual([head, ...cells]);
        expect(withoutGuard(readTsv(tsv)), `tsv, guard ${guard}`).toEqual([head, ...cells]);
        // With the guard no text and no name begins like a formula. Numbers may.
        for (const row of [...readCsv(csv), ...readTsv(tsv)]) {
          if (guard)
            for (const [at, cell] of row.entries()) if (at !== 2) expect(cell).not.toMatch(/^[=+\-@\t\r]/);
        }
      }
    }
  });
});

// -------------------------------------------------------- names and the history

describe('names and the history', () => {
  it('a name of an export is equal', async () => {
    const [, server] = servers;
    if (!server?.openPath || !server.downloadName) throw new Error('unreachable');
    for (const name of ['shop.events.jsonl', 'orders']) {
      const path = join(folder, name);
      await writeFile(path, '{"a":1}\n{"a":2}\n');
      const file = await server.openPath(path);
      for (const format of ['jsonl', 'json', 'csv', 'tsv'] satisfies ExportFormat[]) {
        for (const isFiltered of [false, true]) {
          const { tab } = server;
          const view = isFiltered ? await tab.filtered(file, [], 'a == 1') : await tab.view(file, []);
          const answer = await tab.ask('export', { view: view.id, format, query: '$.map(r => ({a: r.a}))' });
          if (!('download' in answer) || !answer.download) throw new Error('No download');
          const stored = await server.downloadName(answer.download);
          expect(stored).toBe(suggestedName(name, format, isFiltered));
          expect(stored).toBe(
            `${name.replace('.jsonl', '')}.${isFiltered ? 'filtered' : 'export'}.${format}`,
          );
        }
      }
    }
  });

  it('the history of queries is equal', async () => {
    const own = [demo(), await program()];
    try {
      const histories = await sameOn(own, async (tab) => {
        await tab.ask('hello', {});
        const histories: string[][] = [];
        const note = async () => {
          const { queries } = await tab.ask('prefs.get', {});
          histories.push(queries.map(({ text, starred }) => `${starred ? '*' : ''}${text}`));
        };
        const use = (value: string) => tab.ask('prefs.set', { key: 'queryUse', value });
        const star = (text: string, starred = true) =>
          tab.ask('prefs.set', { key: 'queryStar', value: { text, starred } });
        const create = async (name: string) =>
          (await tab.ask('session.create', { name, files: 'none', force: true })).session?.id ?? '';
        for (const text of ['$.map(r => 1)', '$.map(r => 2)', '$.map(r => 1)']) await use(text);
        await note();
        await star('$.map(r => 2)');
        await note();
        await tab.ask('prefs.set', { key: 'queryClear', value: {} });
        await note();
        const first = await create('first');
        await note();
        await use('$.map(r => 3)');
        await star('$.map(r => 2)', false);
        await note();
        await tab.ask('session.open', { session: null });
        await note();
        await tab.ask('session.open', { session: first });
        await note();
        // The history of filters is another one.
        expect((await tab.ask('prefs.get', {})).history).toEqual([]);
        return histories;
      });
      expect(histories).toEqual([
        ['$.map(r => 1)', '$.map(r => 2)'],
        ['$.map(r => 1)', '*$.map(r => 2)'],
        ['*$.map(r => 2)'],
        ['*$.map(r => 2)'],
        ['$.map(r => 3)', '$.map(r => 2)'],
        ['*$.map(r => 2)'],
        ['$.map(r => 3)', '$.map(r => 2)'],
      ]);
    } finally {
      await Promise.all(own.map((server) => server.stop()));
    }
  });
});
