// The preferences of the demo: they are kept in memory, as long as the server runs.
import type { HistoryEntry, PrefsSet } from '../../protocol/index.ts';
import type { Text } from '../../text.ts';
import * as filters from '../../texts/filters.ts';
import * as queries from '../../texts/queries.ts';
import * as terminal from '../../texts/terminal.ts';
import { type Handlers, Refusal } from '../handler.ts';
import {
  FILTER_BYTES,
  FILTER_HISTORY_BYTES,
  FILTER_HISTORY_MAX,
  QUERY_BYTES,
  QUERY_HISTORY_BYTES,
  QUERY_HISTORY_MAX,
} from '../limits.ts';
import { isAll } from '../queries/parser.ts';
import { isBlank, utf8Length } from '../text.ts';

/** What is different between the two histories. */
interface Rules {
  /** The code of a refusal. */
  of: 'filter' | 'query';
  tooLong: Text;
  isFull: Text;
  /** Whether a text asks for no more than all records: it is not kept, and no mistake. */
  isNothing: (text: string) => boolean;
  /** Longest text. */
  textBytes: number;
  /** Most entries without a star. */
  most: number;
  /** Most that all texts take together. */
  bytes: number;
}

const RULES: Record<'history' | 'queries', Rules> = {
  history: {
    of: 'filter',
    tooLong: filters.tooLong,
    isFull: filters.historyFull,
    isNothing: isBlank,
    textBytes: FILTER_BYTES,
    most: FILTER_HISTORY_MAX,
    bytes: FILTER_HISTORY_BYTES,
  },
  queries: {
    of: 'query',
    tooLong: queries.tooLong,
    isFull: queries.historyFull,
    isNothing: isAll,
    textBytes: QUERY_BYTES,
    most: QUERY_HISTORY_MAX,
    bytes: QUERY_HISTORY_BYTES,
  },
};

const bytesWithStar = (history: HistoryEntry[]) =>
  history.reduce((sum, { text, starred }) => sum + (starred ? utf8Length(text) : 0), 0);

/** Drops the oldest texts without a star, as `drop_oldest` in `crates/bigjson/src/prefs.rs`. */
function withoutOldest(history: HistoryEntry[], { most, bytes: mostBytes }: Rules): HistoryEntry[] {
  let bytes = bytesWithStar(history);
  let plain = 0;
  return history.filter(({ text, starred }) => {
    if (starred) return true;
    // Behind one that is dropped none is kept: the sums only grow.
    plain += 1;
    bytes += utf8Length(text);
    return plain <= most && bytes <= mostBytes;
  });
}

function used(history: HistoryEntry[], text: string, rules: Rules): HistoryEntry[] {
  const { of, tooLong, isFull, textBytes, bytes, isNothing } = rules;
  if (isNothing(text)) return history;
  if (utf8Length(text) > textBytes) throw new Refusal(of, tooLong);
  const known = history.find((entry) => entry.text === text);
  if (!known?.starred && bytesWithStar(history) + utf8Length(text) > bytes) {
    throw new Refusal(of, isFull);
  }
  return [known ?? { text, starred: false }, ...history.filter((entry) => entry !== known)];
}

/**
 * Changes a history after a used text, a star or "Clear history". `false`: the change is about
 * something else.
 */
function changeHistory(kept: Record<'history' | 'queries', HistoryEntry[]>, change: PrefsSet): boolean {
  const list = change.key.startsWith('query') ? 'queries' : 'history';
  const rules = RULES[list];
  const history = kept[list];
  const put = (next: HistoryEntry[]) => {
    kept[list] = withoutOldest(next, rules);
    return true;
  };
  switch (change.key) {
    case 'historyUse':
    case 'queryUse':
      return put(used(history, change.value, rules));
    case 'historyStar':
    case 'queryStar': {
      const { text, starred } = change.value;
      return put(history.map((entry) => (entry.text === text ? { text, starred } : entry)));
    }
    case 'historyClear':
    case 'queryClear':
      return put(history.filter(({ starred }) => starred));
    default:
      return false;
  }
}

export default {
  'prefs.get': (_, { server }) => {
    // An open session has histories of its own.
    const { history, queries } = server.sessions.current ?? server.prefs;
    return { ...server.prefs, history, queries };
  },

  'prefs.set': (change, { server }) => {
    const { prefs } = server;
    if (changeHistory(server.sessions.current ?? prefs, change)) return {};
    const { key, value } = change;
    // The histories change in steps.
    if (['history', 'queries'].includes(key) || !Object.hasOwn(prefs, key))
      // not a text: the words of the library with which the program reads a message
      throw new Refusal('bad_request', terminal.messageUnreadable(`unknown variant \`${key}\``));
    Object.assign(prefs, { [key]: value });
    return {};
  },
} satisfies Handlers;
