import * as demo from '../../texts/demo.ts';
import * as files from '../../texts/files.ts';
import { type Call, type Handlers, Refusal } from '../handler.ts';

/** Tells every tab about the open files, after the answer. */
const tellAll = ({ server, afterAnswer }: Call) => afterAnswer(() => server.tellFiles());

/** Its missing files are others now. */
const tellSession = ({ server, afterAnswer }: Call) =>
  afterAnswer(() => server.sendToAll({ ev: 'session.updated', session: server.sessions.opened }));

export default {
  'file.open': ({ path, as }, call) => {
    const open = call.server.files.find((file) => file.path === path);
    if (open) return { file: open };
    if (call.server.samples.some(({ dir }) => dir.startsWith(`${path.replace(/\/$/, '')}/`))) {
      throw new Refusal('is_folder', files.isFolder(path.replace(/(.)\/$/, '$1')));
    }
    const sample = call.server.samples.find(({ dir, name }) => dir + name === path);
    if (sample && as && as !== sample.kind) {
      throw new Refusal('internal', demo.readsOnlyAs(sample.kind, sample.name));
    }
    const file = call.server.openFile(path);
    const wasMissing = call.server.sessions.added(path);
    tellAll(call);
    if (wasMissing) tellSession(call);
    return { file: call.server.infoOf(file) };
  },

  'file.close': ({ file, drop }, call) => {
    const open = call.server.file(file);
    call.server.pending.mayBeDropped(open, drop);
    const { path } = open.info;
    call.server.closeFile(file);
    call.server.sessions.removed(path);
    tellAll(call);
    return {};
  },
} satisfies Handlers;
