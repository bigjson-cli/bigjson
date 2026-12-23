import { type Call, type Handlers, Refusal } from '../handler.ts';

/** Tells every tab about the open files, after the answer. */
const tellAll = ({ server, afterAnswer }: Call) =>
  afterAnswer(() => server.sendToAll({ ev: 'files.updated', files: server.files }));

export default {
  'file.open': ({ path, as }, call) => {
    const open = call.server.files.find((file) => file.path === path);
    if (open) return { file: open };
    if (call.server.samples.some(({ dir }) => dir.startsWith(`${path.replace(/\/$/, '')}/`))) {
      throw new Refusal('is_folder', `\`${path}\` is a folder.`);
    }
    const sample = call.server.samples.find(({ dir, name }) => dir + name === path);
    if (sample && as && as !== sample.kind) {
      throw new Refusal('internal', `The demo server reads \`${sample.name}\` only as ${sample.kind}.`);
    }
    const file = call.server.openFile(path);
    tellAll(call);
    return { file: file.info };
  },

  'file.close': ({ file }, call) => {
    call.server.closeFile(file);
    tellAll(call);
    return {};
  },
} satisfies Handlers;
