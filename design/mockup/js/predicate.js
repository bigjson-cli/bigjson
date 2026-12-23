// Turns the description of what the view shows into a test on a record. The
// description is plain data, so the page and the counting worker share it.
import { compile } from './query.js';
import { Meta } from './record.js';
import { recordErrors, violationKind } from './schema.js';

/**
 * @param spec  null (show everything)
 *            | { mode: 'filter', text }
 *            | { mode: 'schema', schema, show: 'violations' | 'matches', kind: string | null }
 * @returns {{ inspect(rec, id): { pass: boolean, kinds: string[] } } | null}
 *          `kinds` are the kinds of schema violation found in the record
 */
export function makePredicate(spec) {
  if (!spec) return null;
  return spec.mode === 'filter' ? filterPredicate(spec) : schemaPredicate(spec);
}

function filterPredicate({ text }) {
  const query = compile(text);
  if (!query.ok) throw new Error(query.error.message);
  return { inspect: (rec, id) => ({ pass: query.test(rec.value, new Meta(rec, id)), kinds: [] }) };
}

function schemaPredicate({ schema, show, kind }) {
  return {
    inspect(rec) {
      const kinds = [...new Set(recordErrors(schema, rec).map(violationKind))];
      const pass = kind ? kinds.includes(kind) : kinds.length > 0 === (show === 'violations');
      return { pass, kinds };
    },
  };
}
