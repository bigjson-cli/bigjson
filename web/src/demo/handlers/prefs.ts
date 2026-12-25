// The preferences of the demo: they are kept in memory, as long as the server runs.
import type { HistoryEntry, PrefsSet } from '../../protocol/index.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { FILTER_BYTES, FILTER_HISTORY_BYTES, FILTER_HISTORY_MAX } from '../limits.ts';
import { isBlank, utf8Length } from '../text.ts';

const bytesWithStar = (history: HistoryEntry[]) =>
  history.reduce((sum, { text, starred }) => sum + (starred ? utf8Length(text) : 0), 0);

/** Drops the oldest filters without a star, as `drop_oldest` in `crates/bigjson/src/prefs.rs`. */
function withoutOldest(history: HistoryEntry[]): HistoryEntry[] {
  let bytes = bytesWithStar(history);
  let plain = 0;
  return history.filter(({ text, starred }) => {
    if (starred) return true;
    // Behind one that is dropped none is kept: the sums only grow.
    plain += 1;
    bytes += utf8Length(text);
    return plain <= FILTER_HISTORY_MAX && bytes <= FILTER_HISTORY_BYTES;
  });
}

function used(history: HistoryEntry[], text: string): HistoryEntry[] {
  if (isBlank(text)) return history; // no filter at all
  if (utf8Length(text) > FILTER_BYTES) throw new Refusal('filter', 'This filter is too long');
  const known = history.find((entry) => entry.text === text);
  if (!known?.starred && bytesWithStar(history) + utf8Length(text) > FILTER_HISTORY_BYTES) {
    throw new Refusal('filter', 'The filter history is full. Remove a starred filter first.');
  }
  return [known ?? { text, starred: false }, ...history.filter((entry) => entry !== known)];
}

/** The history after a used filter, a star or "Clear history". `null`: the change is about something else. */
function historyAfter(history: HistoryEntry[], change: PrefsSet): HistoryEntry[] | null {
  switch (change.key) {
    case 'historyUse':
      return withoutOldest(used(history, change.value));
    case 'historyStar': {
      const { text, starred } = change.value;
      return withoutOldest(history.map((entry) => (entry.text === text ? { text, starred } : entry)));
    }
    case 'historyClear':
      return history.filter(({ starred }) => starred);
    default:
      return null;
  }
}

export default {
  'prefs.get': (_, { server }) => ({
    ...server.prefs,
    // An open session has a history of its own.
    ...(server.sessions.current && { history: server.sessions.current.history }),
  }),

  'prefs.set': (change, { server }) => {
    if (change.key === 'queryUse' || change.key === 'queryStar' || change.key === 'queryClear') {
      throw new Refusal('internal', 'This version of bigjson cannot do this yet.');
    }
    const { prefs } = server;
    const kept = server.sessions.current ?? prefs;
    const history = historyAfter(kept.history, change);
    if (history) {
      kept.history = history;
      return {};
    }
    const { key, value } = change;
    // The histories change in steps.
    if (['history', 'queries'].includes(key) || !Object.hasOwn(prefs, key))
      throw new Refusal('bad_request', `There is no preference \`${key}\`.`);
    Object.assign(prefs, { [key]: value });
    return {};
  },
} satisfies Handlers;
