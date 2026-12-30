import type { ContainerPath, FileId, ProfileGetAnswer } from '../../protocol/index.ts';
import * as terminal from '../../texts/terminal.ts';
import { type Call, type Handlers, Refusal } from '../handler.ts';
import { LISTED_MEMBERS_MAX, profileList, profileLists, profileObject } from '../profile.ts';
import type { DemoFile, DemoServer } from '../server.ts';

export default {
  'profile.get': async ({ file: id, container: path, more = [] }, call) => {
    if (more.length > 0) return profileOfFiles([...new Set([id, ...more])], path, call);
    const { server, tab, signal, afterAnswer } = call;
    const file = server.file(id);
    server.pending.noteProfile(file, path);
    // A change can come while the answer waits.
    const rows = () => server.pending.rowsThere(file, path);
    const { container } = rows();
    const index = server.index(file, path, container);
    if (container.kind === 'object') {
      while (!index.done) await index.next(signal);
      return container.count > LISTED_MEMBERS_MAX
        ? profileList(rows(), container.count)
        : profileObject(rows());
    }
    // With no record known yet, the answer waits for the first ones.
    while (!index.done && index.records === 0) await index.next(signal);
    const answer = profileList(rows(), index.records);
    if (!index.done) {
      afterAnswer(async () => {
        while (!index.done) await index.next(signal);
        tab.send({ ev: 'profile.ready', file: id, container: path });
      });
    }
    return answer;
  },
} satisfies Handlers;

/** The files of a request about several. Throws a `Refusal` unless all of them are lists. */
export function listsOf(server: DemoServer, ids: readonly FileId[], path: ContainerPath): DemoFile[] {
  const files = ids.map((id) => server.file(id));
  if (path.length > 0 || files.some(({ root }) => root.kind !== 'list')) {
    // not a text: no page of ours asks for it
    throw new Refusal('bad_request', terminal.messageUnreadable('several files, and one is no list'));
  }
  return files;
}

/** The fields of the records of several files together. One that is closed meanwhile is left out. */
async function profileOfFiles(
  ids: readonly FileId[],
  path: ContainerPath,
  { server, tab, signal, afterAnswer }: Call,
): Promise<ProfileGetAnswer> {
  const files = listsOf(server, ids, path);
  const lists = () =>
    files
      .filter((file) => server.isOpen(file))
      .map((file) => ({ file, index: server.index(file, [], file.root) }));
  const areDone = () => lists().every(({ index }) => index.done);
  const next = () => Promise.race(lists().flatMap(({ index }) => (index.done ? [] : [index.next(signal)])));
  // As for one: with no record known yet, the answer waits for the first ones.
  while (!areDone() && lists().every(({ index }) => index.records === 0)) await next();
  const answer = profileLists(
    lists().map(({ file, index }) => ({ rows: server.pending.rowsThere(file, []), count: index.records })),
  );
  if (!areDone()) {
    afterAnswer(async () => {
      while (!areDone()) await next();
      tab.send({ ev: 'profile.ready', file: files[0]?.info.id ?? 0, container: [] });
    });
  }
  return answer;
}
