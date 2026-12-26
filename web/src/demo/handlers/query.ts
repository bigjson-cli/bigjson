import type { ProfileGetAnswer } from '../../protocol/index.ts';
import type { Container } from '../containers.ts';
import type { Handlers } from '../handler.ts';
import type { DemoRows } from '../overlay.ts';
import { profileList } from '../profile.ts';
import { analyzeQuery, type Profile } from '../queries/analysis.ts';

/** The profiles that were taken for queries, with the number of records they know. */
const taken = new WeakMap<Container, { records: number; rev: number; profile: ProfileGetAnswer }>();

/** What is known of the fields of a container of which so many records are known. */
export function profileOf(rows: DemoRows, rev: number, records: number): Profile {
  const { container } = rows;
  let known = taken.get(container);
  if (known?.records !== records || known.rev !== rev) {
    known = { records, rev, profile: profileList(rows, records) };
    taken.set(container, known);
  }
  return known.profile;
}

export default {
  // A newer one ends the older ones of its tab: `DemoTab.receive`.
  'query.analyze': ({ file: id, container: path, text, cursor, format }, { server }) => {
    const file = server.file(id);
    const rows = server.pending.rowsThere(file, path);
    const { container } = rows;
    const { records } = server.index(file, path, container);
    const isTable = format === 'csv' || format === 'tsv';
    return analyzeQuery(text, cursor, container.kind, isTable, profileOf(rows, file.rev, records));
  },
} satisfies Handlers;
