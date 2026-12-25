// The JavaScript engine that the query language is compared with (Queries reference, "The
// cases").
import { runInNewContext } from 'node:vm';

/** What a JavaScript engine makes of the records, as JSONL. Throws what the engine throws. */
export function runInEngine(query: string, records: readonly string[]): string {
  const values = records.map((text): unknown => JSON.parse(text));
  const outputs = runInNewContext(`(${query}\n)`, { $: values }, { timeout: 10_000 }) as unknown[];
  return outputs
    .map((output): string | undefined => JSON.stringify(output))
    .filter((line) => line !== undefined)
    .map((line) => `${line}\n`)
    .join('');
}
