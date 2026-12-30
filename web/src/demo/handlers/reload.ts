import * as demo from '../../texts/demo.ts';
import { type Handlers, Refusal } from '../handler.ts';

export default {
  // It ends the views, in all tabs, and the changes. Without `DemoServer.rewrite` the file is as it was.
  'file.reload': ({ file: id, as, drop }, { server, afterAnswer }) => {
    const file = server.file(id);
    if (as && as !== file.info.kind) {
      throw new Refusal('internal', demo.readsOnlyAs(file.info.kind, file.info.name));
    }
    server.pending.mayBeDropped(file, drop);
    server.closeViews(file);
    server.takeWritten(file);
    server.pending.forget(id);
    file.onDisk = null;
    server.sessions.readAgain(file.info.path);
    afterAnswer(() => server.tellFiles());
    return { file: server.infoOf(file) };
  },
} satisfies Handlers;
