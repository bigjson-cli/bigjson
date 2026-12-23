import type { ProfileGetAnswer } from '../../protocol/index.ts';
import type { Container } from '../containers.ts';
import type { Handlers } from '../handler.ts';
import { profileList } from '../profile.ts';
import { complete, parse, QueryError, tokenize } from '../query.ts';
import { follow } from './view.ts';

/** The profiles that were taken for completion, with the number of records they know. */
const taken = new WeakMap<Container, { records: number; profile: ProfileGetAnswer }>();

/** The members of an object have no fields in common, so nothing is known of them. */
const NO_FIELDS = { fields: [], whole: true };

function profileOf(container: Container, records: number): Pick<ProfileGetAnswer, 'fields' | 'whole'> {
  if (container.kind === 'object') return NO_FIELDS;
  let known = taken.get(container);
  if (known?.records !== records) {
    known = { records, profile: profileList(container, records) };
    taken.set(container, known);
  }
  return known.profile;
}

function errorOf(text: string) {
  try {
    parse(text);
    return null;
  } catch (error) {
    if (!(error instanceof QueryError)) throw error;
    const { start, end, message } = error;
    return { start, end, message };
  }
}

export default {
  // A newer one ends the older ones of its tab: `DemoTab.receive`.
  analyze: ({ file: id, container: path, text, cursor }, { server }) => {
    const file = server.file(id);
    const container = follow(file.root, path);
    const { records } = server.index(file, path, container);
    const tokens = tokenize(text).map(({ start, end, type }) => ({ start, end, type }));
    return {
      tokens,
      // An empty input is no mistake.
      error: tokens.length > 0 ? errorOf(text) : null,
      completions: complete(text, Math.min(cursor, text.length), profileOf(container, records)),
    };
  },
} satisfies Handlers;
