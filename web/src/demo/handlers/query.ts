import type { ProfileGetAnswer } from '../../protocol/index.ts';
import type { Container } from '../containers.ts';
import type { Handlers } from '../handler.ts';
import { LISTED_MEMBERS_MAX, profileList } from '../profile.ts';
import { analyzeQuery, type Profile } from '../queries/analysis.ts';
import { follow } from './view.ts';

/** The profiles that were taken for queries, with the number of records they know. */
const taken = new WeakMap<Container, { records: number; profile: ProfileGetAnswer }>();

/** The few members of an object have no fields in common, so nothing is known of them. */
const NO_FIELDS: Profile = { fields: [], whole: true };

/** What is known of the fields of a container of which so many records are known. */
export function profileOf(container: Container, records: number): Profile {
  if (container.kind === 'object' && records <= LISTED_MEMBERS_MAX) return NO_FIELDS;
  let known = taken.get(container);
  if (known?.records !== records) {
    known = { records, profile: profileList(container, records) };
    taken.set(container, known);
  }
  return known.profile;
}

export default {
  // A newer one ends the older ones of its tab: `DemoTab.receive`.
  'query.analyze': ({ file: id, container: path, text, cursor, format }, { server }) => {
    const file = server.file(id);
    const container = follow(file.root, path);
    const { records } = server.index(file, path, container);
    const isTable = format === 'csv' || format === 'tsv';
    return analyzeQuery(text, cursor, container.kind, isTable, profileOf(container, records));
  },
} satisfies Handlers;
