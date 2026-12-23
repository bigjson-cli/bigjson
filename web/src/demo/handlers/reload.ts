import { type Handlers, Refusal } from '../handler.ts';

export default {
  // The sample files never change, so a reload only ends the views, in all tabs.
  'file.reload': ({ file: id, as }, { server, afterAnswer }) => {
    const file = server.file(id);
    if (as && as !== file.info.kind) {
      throw new Refusal('internal', `The demo server reads \`${file.info.name}\` only as ${file.info.kind}.`);
    }
    for (const tab of server.tabs) {
      for (const view of tab.views.values()) if (view.file === file) tab.views.delete(view.id);
    }
    afterAnswer(() => server.sendToAll({ ev: 'files.updated', files: server.files }));
    return { file: file.info };
  },
} satisfies Handlers;
