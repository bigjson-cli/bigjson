import type { Handlers } from '../handler.ts';
import { saveFile } from '../saving.ts';

export default {
  save: ({ file, force = false }, call) => saveFile(call.server.file(file), { force, target: null }, call),

  'save.as': async ({ file, path, overwrite = false }, call) => {
    const target = { path, overwrite };
    return { file: (await saveFile(call.server.file(file), { force: false, target }, call)).file };
  },
} satisfies Handlers;
