// The preferences of the demo: they are kept in memory, as long as the server runs.
import type { HistoryEntry, Prefs, PrefsSet } from '../../protocol/index.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { FILTER_BYTES, FILTER_HISTORY_MAX } from '../limits.ts';
import type { DemoServer } from '../server.ts';
import { utf8Length } from '../text.ts';

const stored = new WeakMap<DemoServer, Prefs>();

function prefsOf(server: DemoServer): Prefs {
  let prefs = stored.get(server);
  if (!prefs) {
    prefs = { theme: null, wrap: false, colours: true, depth: 2, stripFolded: false, history: [] };
    stored.set(server, prefs);
  }
  return prefs;
}

/** The history after a used filter, a star or "Clear history". `null`: the change is about something else. */
function historyAfter(history: HistoryEntry[], change: PrefsSet): HistoryEntry[] | null {
  switch (change.key) {
    case 'historyUse': {
      const { value: text } = change;
      if (utf8Length(text) > FILTER_BYTES) throw new Refusal('filter', 'This filter is too long');
      const known = history.find((entry) => entry.text === text);
      const all = [known ?? { text, starred: false }, ...history.filter((entry) => entry !== known)];
      let plain = 0;
      return all.filter(({ starred }) => {
        if (!starred) plain += 1;
        return starred || plain <= FILTER_HISTORY_MAX;
      });
    }
    case 'historyStar': {
      const { text, starred } = change.value;
      return history.map((entry) => (entry.text === text ? { text, starred } : entry));
    }
    case 'historyClear':
      return history.filter(({ starred }) => starred);
    default:
      return null;
  }
}

export default {
  'prefs.get': (_, { server }) => ({ ...prefsOf(server) }),

  'prefs.set': (change, { server }) => {
    const prefs = prefsOf(server);
    const history = historyAfter(prefs.history, change);
    if (history) {
      prefs.history = history;
      return {};
    }
    const { key, value } = change;
    if (key === ('history' as string) || !Object.hasOwn(prefs, key))
      throw new Refusal('bad_request', `There is no preference \`${key}\`.`);
    Object.assign(prefs, { [key]: value });
    return {};
  },
} satisfies Handlers;
