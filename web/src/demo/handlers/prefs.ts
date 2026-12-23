// The preferences of the demo: they are kept in memory, as long as the server runs.
import type { Prefs } from '../../protocol/index.ts';
import { type Handlers, Refusal } from '../handler.ts';
import type { DemoServer } from '../server.ts';

const stored = new WeakMap<DemoServer, Prefs>();

function prefsOf(server: DemoServer): Prefs {
  let prefs = stored.get(server);
  if (!prefs) {
    prefs = { theme: null, wrap: false, colours: true, depth: 2, stripFolded: false, history: [] };
    stored.set(server, prefs);
  }
  return prefs;
}

export default {
  'prefs.get': (_, { server }) => ({ ...prefsOf(server) }),

  'prefs.set': ({ key, value }, { server }) => {
    const prefs = prefsOf(server);
    if (!Object.hasOwn(prefs, key)) throw new Refusal('bad_request', `There is no preference \`${key}\`.`);
    Object.assign(prefs, { [key]: value });
    return {};
  },
} satisfies Handlers;
