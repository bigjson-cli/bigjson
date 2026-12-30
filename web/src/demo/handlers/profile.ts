import type { ContainerPath, FileId, ProfileGetAnswer } from '../../protocol/index.ts';
import * as terminal from '../../texts/terminal.ts';
import { type Call, type Handlers, Refusal } from '../handler.ts';
import type { Index } from '../indexing.ts';
import type { Follower } from '../pending.ts';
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
    // A reload makes that of the file anew. When the file is closed, the request ends with that.
    const index = () => server.index(server.file(id), path, path.length > 0 ? container : file.root);
    const next = () => nextStep([{ file, index: index() }], server, signal);
    if (container.kind === 'object') {
      while (!index().done) await next();
      return container.count > LISTED_MEMBERS_MAX
        ? profileList(rows(), container.count)
        : profileObject(rows());
    }
    // With no record known yet, the answer waits for the first ones.
    while (!index().done && index().records === 0) await next();
    const answer = profileList(rows(), index().records);
    if (!index().done) {
      afterAnswer(async () => {
        while (server.isOpen(file) && !index().done) await next();
        if (server.isOpen(file)) tab.send({ ev: 'profile.ready', file: id, container: path });
      });
    }
    return answer;
  },
} satisfies Handlers;

/**
 * Resolves when one of the indexes goes on, and when one of the files is closed or read again: its
 * index stands still from then on.
 */
async function nextStep(
  lists: readonly { file: DemoFile; index: Index }[],
  { pending: { followers } }: DemoServer,
  signal: AbortSignal,
): Promise<void> {
  let wake = () => {};
  const isOther = new Promise<void>((resolve) => {
    wake = resolve;
  });
  const follow: Follower = (id, touched) => {
    if (!touched && lists.some(({ file }) => file.info.id === id)) wake();
    return undefined;
  };
  followers.add(follow);
  try {
    await Promise.race([isOther, ...lists.flatMap(({ index }) => (index.done ? [] : [index.next(signal)]))]);
  } finally {
    followers.delete(follow);
  }
}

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
  const next = () => nextStep(lists(), server, signal);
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
