// The cases of the query language (Queries reference, "The cases").
import { readFileSync } from 'node:fs';

/** One case. A field that is not needed is left out of the file. */
export interface QueryCase {
  query: string;
  /** Raw texts, valid JSON or not: records 1, 2, … of a list. */
  records: string[];
  /** `jsonl` when it is absent. */
  format?: 'jsonl' | 'json' | 'csv' | 'tsv';
  /** `omit` when it is absent. The value is JSON as text. */
  missing?: 'omit' | { value: string };
  /** On when it is absent. */
  guard?: boolean;
  /** Off when it is absent. */
  excel?: boolean;
  /** The bytes of the whole export, as text. Absent for an error. */
  expect?: string;
  /** 0 when it is absent. */
  skipped?: number;
  /** 0 when it is absent. */
  failed?: number;
  /** In UTF-16 units. Without the numbers when the error is about no place. */
  error?: { message: string; start?: number; end?: number };
  /** The names of the columns, when the case is about them. */
  columns?: string[];
  note: string;
  /** Whether a JavaScript engine gives the same. */
  js: boolean;
}

const SPECS = '../../../docs/superpowers/specs/';

export function readSpec(name: string): string {
  return readFileSync(new URL(SPECS + name, import.meta.url), 'utf8');
}

export const cases = JSON.parse(readSpec('2026-12-25-bigjson-queries-cases.json')) as readonly QueryCase[];
