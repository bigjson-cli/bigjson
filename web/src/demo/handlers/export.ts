import type { ExportAnswer } from '../../protocol/index.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { matches } from '../passes.ts';
import type { DemoServer } from '../server.ts';

/** The paths that were written. Nothing is written in truth. */
const written = new WeakMap<DemoServer, Set<string>>();

export default {
  export: async (
    { view: id, format, path, overwrite = false, query, missing, guard, excel = false },
    { server, tab, signal },
  ): Promise<ExportAnswer> => {
    // As the program: ignored, any of them would give wrong numbers without a word.
    const isTable = format === 'csv' || format === 'tsv';
    if (isTable || query !== undefined || missing !== undefined || guard !== undefined || excel) {
      throw new Refusal('internal', 'This version of bigjson cannot do this yet.');
    }
    const { container, file, path: place, filter } = tab.view(id);
    const paths = written.get(server) ?? new Set();
    written.set(server, paths);
    if (path !== undefined) {
      const name = path.slice(path.lastIndexOf('/') + 1);
      if (server.files.some((open) => open.path === path)) {
        throw new Refusal('write_failed', `\`${name}\` is open here. Choose another name.`);
      }
      if (paths.has(path) && !overwrite) throw new Refusal('exists', `\`${name}\` exists. Replace it?`);
    }

    // It tests all records itself, so it needs no count.
    const index = server.index(file, place, container);
    let records = 0;
    let skipped = 0;
    for (let at = 0; !index.done || at < container.count; ) {
      await (at < index.records ? server.pace.next() : index.next(signal));
      // It is answered with this already. No file is left.
      if (signal.aborted) throw new Refusal('cancelled', 'The request was stopped.');
      for (const end = Math.min(at + server.pace.records, index.records); at < end; at++) {
        const record = container.record(at);
        if (filter && !matches(filter, record, at)) continue;
        if (format === 'json' && record.valid === false) skipped += 1;
        else records += 1;
      }
    }
    if (path === undefined) return { records, skipped, failed: 0, download: 'demo' };
    paths.add(path);
    return { records, skipped, failed: 0, path };
  },
} satisfies Handlers;
