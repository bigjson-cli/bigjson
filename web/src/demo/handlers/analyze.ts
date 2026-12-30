import * as terminal from '../../texts/terminal.ts';
import { formOf } from '../form.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { complete, parse, QueryError, tokenize } from '../query.ts';
import { profileOf } from './query.ts';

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
  analyze: ({ file: id, container: path, text, cursor, tree: isTree, more }, { server }) => {
    if (more?.length) throw new Refusal('internal', terminal.notYet);
    const file = server.file(id);
    const rows = server.pending.rowsThere(file, path);
    const { container } = rows;
    const { records } = server.index(file, path, container);
    const known = { ...profileOf(rows, file.rev, records), kind: container.kind };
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
