import * as demo from '../../texts/demo.ts';
import { type Handlers, Refusal } from '../handler.ts';

export default {
  // The file is as it was, so a reload only ends the views, in all tabs, and the changes.
  'file.reload': ({ file: id, as, drop }, { server, afterAnswer }) => {
    const file = server.file(id);
    if (as && as !== file.info.kind) {
      throw new Refusal('internal', demo.readsOnlyAs(file.info.kind, file.info.name));
    }
    server.pending.mayBeDropped(file, drop);
    server.closeViews(file);
    server.pending.forget(id);
    file.onDisk = null;
    server.sessions.readAgain(file.info.path);
    afterAnswer(() => server.tellFiles());
    return { file: server.infoOf(file) };
  },
} satisfies Handlers;
