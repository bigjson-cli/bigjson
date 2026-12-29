// The JavaScript engine that the query language is compared with (Queries reference, "The
// cases").
import { createContext, runInNewContext, Script } from 'node:vm';
import { type Facts, helpers } from './helpers.ts';

const asLines = (outputs: readonly unknown[]): string =>
  outputs
    .map((output): string | undefined => JSON.stringify(output))
    .filter((line) => line !== undefined)
    .map((line) => `${line}\n`)
    .join('');

/** What a JavaScript engine makes of the records, as JSONL. Throws what the engine throws. */
export function runInEngine(query: string, records: readonly string[]): string {
  const values = records.map((text): unknown => JSON.parse(text));
  return asLines(runInNewContext(`(${query}\n)`, { $: values }, { timeout: 10_000 }) as unknown[]);
}

const known = new Map<string, Omit<Facts, 'line'>>();

/** What a record is for a condition. Nothing changes a value, so each record is read once. */
export function factsOf(text: string, at: number): Facts {
  let facts = known.get(text);
  if (!facts) {
    facts = { record: JSON.parse(text) as unknown, raw: text, bytes: Buffer.byteLength(text) };
    known.set(text, facts);
  }
  return { ...facts, line: at + 1 };
}

/**
 * The outputs of a query whose conditions are functions of JavaScript that call `C`. It runs for
 * one record at a time, as the language does: a condition can ask for the record in every step.
 */
export function outputsWithConditions(
  query: string,
  records: readonly string[],
  globals: Record<string, unknown> = {},
): unknown[] {
  const facts = factsOf('null', 0);
  const context = createContext({ $: [], C: helpers(facts), ...globals });
  const script = new Script(`(${query}\n)`);
  return records.flatMap((text, at) => {
    Object.assign(facts, factsOf(text, at));
    context.$ = [facts.record];
    return script.runInContext(context, { timeout: 10_000 }) as unknown[];
  });
}

/** The same as `runInEngine` for such a query. */
export const runWithConditions = (query: string, records: readonly string[]): string =>
  asLines(outputsWithConditions(query, records));
