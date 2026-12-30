import type { Handlers } from '../handler.ts';

export default {
  'index.list': ({ file, container }, { server }) => server.fields.list(server.file(file), container),

  'index.create': ({ file: id, container, fields }, { server, afterAnswer }) => {
    const file = server.file(id);
    server.fields.create(file, container, fields);
    afterAnswer(() => {
      // With steps, the page sees the start too.
      if (server.indexing) server.fields.tell(file, container);
      void server.fields.build(file, container);
    });
    return {};
  },

  // The file is as it was: only the views and the changes go, and all indexes begin again.
  'index.rebuild': ({ file: id, drop }, { server, afterAnswer }) => {
    const file = server.file(id);
    server.pending.mayBeDropped(file, drop);
    server.fields.needSession();
    server.fields.startAgain(file);
    server.readAgain(file);
    afterAnswer(() => {
      server.tellFiles();
      server.fields.resume();
    });
    return {};
  },

  'index.stop': ({ file: id, container }, { server, afterAnswer }) => {
    const file = server.file(id);
    server.fields.stop(file, container);
    afterAnswer(() => server.fields.tell(file, container));
    return {};
  },

  'index.delete': ({ file: id, container, fields }, { server, afterAnswer }) => {
    const file = server.file(id);
    if (server.fields.delete(file, container, fields)) {
      afterAnswer(() => {
        server.fields.tell(file, container);
        server.tellFiles();
      });
    }
    return {};
  },
} satisfies Handlers;
