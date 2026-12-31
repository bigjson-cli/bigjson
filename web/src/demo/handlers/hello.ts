import { version } from '../../../package.json';
import type { Handlers } from '../handler.ts';
import { LIMITS } from '../limits.ts';

export default {
  // `version` is that of the page, so the page has no reason to reload.
  hello: (_, { server }) => ({
    version,
    run: server.run,
    limits: LIMITS,
    files: server.files,
    ...(server.showsFile && { showsFile: server.showsFile }),
    ...(server.sessions.opened && { session: server.sessions.opened }),
  }),
} satisfies Handlers;
