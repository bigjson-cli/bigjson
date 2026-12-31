import { formOf } from '../form.ts';
import type { Handlers } from '../handler.ts';
import { profileLists } from '../profile.ts';
import type { Profile } from '../queries/analysis.ts';
import { complete, parse, QueryError, tokenize } from '../query.ts';
import type { DemoFile, DemoServer } from '../server.ts';
import { isAsked, listsOf } from './profile.ts';
import { profileOf } from './query.ts';

/** The common profile that each server was asked for last: a request comes with each key. */
const taken = new WeakMap<DemoServer, { state: string; profile: Profile }>();

/** What is known of the fields of several files together. */
function profileOfFiles(server: DemoServer, files: readonly DemoFile[]): Profile {
  const lists = files.map((file) => {
    const count = server.index(file, [], file.root).records;
    return { id: file.info.id, rev: file.rev, rows: server.pending.rowsThere(file, []), count };
  });
  const state = JSON.stringify(lists.map(({ id, rev, count }) => [id, rev, count]));
  let known = taken.get(server);
  if (known?.state !== state) {
    known = { state, profile: profileLists(lists) };
    taken.set(server, known);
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
  // A newer one ends the older ones of its tab, with a tree or without: `DemoTab.receive`.
  analyze: ({ file: id, container: path, text, cursor, tree: isTree, more = [] }, { server }) => {
    const file = server.file(id);
    const rows = server.pending.rowsThere(file, path);
    const { container } = rows;
    const { records } = server.index(file, path, container);
    const several = listsOf(server, id, path, more);
    // Until the page has asked for the fields of all, those of the first one are known.
    const isKnown = several && isAsked(server, several.ids);
    const profile = isKnown ? profileOfFiles(server, several.files) : profileOf(rows, file.rev, records);
    // Beside an object, a record can have a name in whichever file it is.
    const hasNames = [container, ...(several?.files ?? []).map(({ root }) => root)].some(
      ({ kind }) => kind === 'object',
    );
    const known = { ...profile, kind: hasNames ? ('object' as const) : ('list' as const) };
    const tokens = tokenize(text).map(({ start, end, type }) => ({ start, end, type }));
    const tree = isTree ? formOf(text) : null;
    return {
      ...(tree && { tree }),
      tokens,
      // An empty input is no mistake.
      error: tokens.length > 0 ? errorOf(text) : null,
      completions: complete(text, Math.min(cursor, text.length), known),
    };
  },
} satisfies Handlers;
