import type { StorageGetAnswer } from '../../protocol/index.ts';
import type { Handlers } from '../handler.ts';
import { FIELD_INDEXES_BYTES } from '../limits.ts';
import type { DemoServer } from '../server.ts';

function storageOf({ sessions }: DemoServer): StorageGetAnswer {
  const each = sessions.storage();
  return {
    folder: sessions.folder,
    ...sessions.outside,
    sessions: each,
    fieldIndexes: each.reduce((sum, { fieldIndexes }) => sum + fieldIndexes, 0),
    fieldIndexesMax: FIELD_INDEXES_BYTES,
    unused: sessions.unused,
  };
}

export default {
  'storage.get': (_, { server }) => storageOf(server),

  'storage.clear': ({ what }, { server }) => {
    const freed = storageOf(server)[what];
    if (what === 'unused') server.sessions.clearUnused();
    else server.sessions.outside[what] = 0;
    return { freed };
  },
} satisfies Handlers;
