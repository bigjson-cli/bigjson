// A condition means the same in the filter bar and in a query (one filter syntax, D 4): random
// conditions on random records, as the filter, as a step and as a method.
import { expect, it } from 'vitest';
import { compile } from '../src/demo/evaluate.ts';
import { write } from '../src/demo/queries/run.ts';
import { utf8Length } from '../src/demo/text.ts';
import { Asker, CONDITION_PARTS, conditionOf, type Test } from './queries/conditions.ts';
import { Chance, generateRecords, RECORD } from './queries/generate.ts';

/** Records in which the fields of the others are of other types, or are no fields at all. */
const ODD_RECORDS = [
  ...['null', 'true', '5', '"otter"', '[]', '{}', '[[1,"a"],{"qty":3}]'],
  '{"id":"7","qty":null,"tags":{"a":"urgent","b":5},"items":{"x":{"qty":2,"price":"9"},"y":7},"scores":5}',
  '{"items":[null,5,{"qty":[1,2]},{"price":-0.0}],"json":"[1, {\\"a\\": null}]","counts":[3],"user":[]}',
  '{ "ts" : "2026-02-30", "text": null, "extra": "", "json": "{", "tags": [ ], "none": 1e2, "rank": "4" }',
];
const RECORDS = [...generateRecords(3).slice(0, 12), ...ODD_RECORDS];

/** Whether the text of the record is looked at, which an item of a list has not. */
function searches(test: Test): boolean {
  if (test.is === 'search') return true;
  return Object.values(test).some((part: unknown) => {
    const parts: unknown[] = Array.isArray(part) ? part : [part];
    return parts.some(
      (one) => typeof one === 'object' && one !== null && 'is' in one && searches(one as Test),
    );
  });
}

/** `BIGJSON_RANDOM=20` makes twenty times as many. */
const TIMES = Number(process.env.BIGJSON_RANDOM ?? 1);

it(
  'a random condition says the same in the filter bar, in a step and in a method',
  () => {
    const chance = new Chance(41);
    const records = RECORDS.map((text, at) => ({ text, number: at + 1 }));
    const kept = (query: string): string => write(records, { format: 'jsonl', query }).text;
    const answers = new Set<string>();
    let methods = 0;
    for (let at = 0; at < 1_500 * TIMES; at++) {
      const wanted = CONDITION_PARTS[at % CONDITION_PARTS.length] as string;
      const asker = new Asker(chance, wanted, { place: 'record', names: [], record: RECORD });
      const asked = asker.condition(RECORD, chance.whole(0, 3));
      const text = conditionOf(asked);
      const { test } = compile(text);
      const matching = records.filter(({ text: raw, number }) =>
        test({ state: 'valid', value: JSON.parse(raw), line: number, bytes: utf8Length(raw), raw }),
      );
      const lines = matching.map(({ number }) => `${number}\n`).join('');
      answers.add(lines);
      expect(kept(`$.filter(${text}).map(r => $line)`), text).toBe(lines);
      if (searches(asked.test)) continue;
      // No path of a condition begins with the name `zz`.
      expect(kept(`$.flatMap(zz => [zz].filter(${text}).map(x => $line))`), text).toBe(lines);
      expect(kept(`$.map(zz => [zz].some(${text}) ? $line : undefined)`), text).toBe(lines);
      methods += 1;
    }
    // Not all of them say the same.
    expect(answers.size).toBeGreaterThan(200);
    expect(methods).toBeGreaterThan(1_000);
  },
  60_000 * TIMES,
);
