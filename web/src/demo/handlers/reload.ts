import { type Handlers, Refusal } from '../handler.ts';

export default {
  // The sample files never change, so a reload only ends the views, in all tabs.
  'file.reload': ({ file: id, as }, { server, afterAnswer }) => {
    const file = server.file(id);
    if (as && as !== file.info.kind) {
      throw new Refusal('internal', `The demo server reads \`${file.info.name}\` only as ${file.info.kind}.`);
    }
    server.closeViews(file);
    server.sessions.readAgain(file.info.path);
    afterAnswer(() => server.tellFiles());
    return { file: server.infoOf(file) };
  },
} satisfies Handlers;
