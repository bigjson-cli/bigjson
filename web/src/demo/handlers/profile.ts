import type { Handlers } from '../handler.ts';
import { LISTED_MEMBERS_MAX, profileList, profileObject } from '../profile.ts';
import { follow } from './view.ts';

export default {
  'profile.get': async ({ file: id, container: path }, { server, tab, signal, afterAnswer }) => {
    const file = server.file(id);
    const container = follow(file.root, path);
    const index = server.index(file, path, container);
    if (container.kind === 'object') {
      while (!index.done) await index.next(signal);
      return container.count > LISTED_MEMBERS_MAX
        ? profileList(container, container.count)
        : profileObject(container);
    }
    // With no record known yet, the answer waits for the first ones.
    while (!index.done && index.records === 0) await index.next(signal);
    const answer = profileList(container, index.records);
    if (!index.done) {
      afterAnswer(async () => {
        while (!index.done) await index.next(signal);
        tab.send({ ev: 'profile.ready', file: id, container: path });
      });
    }
    return answer;
  },
} satisfies Handlers;
