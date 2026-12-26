import type { Handlers } from '../handler.ts';
import { LISTED_MEMBERS_MAX, profileList, profileObject } from '../profile.ts';

export default {
  'profile.get': async ({ file: id, container: path }, { server, tab, signal, afterAnswer }) => {
    const file = server.file(id);
    server.pending.noteProfile(file, path);
    // A change can come while the answer waits.
    const rows = () => server.pending.rowsThere(file, path);
    const { container } = rows();
    const index = server.index(file, path, container);
    if (container.kind === 'object') {
      while (!index.done) await index.next(signal);
      return container.count > LISTED_MEMBERS_MAX
        ? profileList(rows(), container.count)
        : profileObject(rows());
    }
    // With no record known yet, the answer waits for the first ones.
    while (!index.done && index.records === 0) await index.next(signal);
    const answer = profileList(rows(), index.records);
    if (!index.done) {
      afterAnswer(async () => {
        while (!index.done) await index.next(signal);
        tab.send({ ev: 'profile.ready', file: id, container: path });
      });
    }
    return answer;
  },
} satisfies Handlers;
