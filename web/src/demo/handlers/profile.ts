import type { ContainerPath, FileId, ProfileGetAnswer } from '../../protocol/index.ts';
import * as texts from '../../texts/files.ts';
import * as terminal from '../../texts/terminal.ts';
import { type Call, type Handlers, Refusal } from '../handler.ts';
import type { Index } from '../indexing.ts';
import { TALLY_FILES } from '../limits.ts';
import type { Follower } from '../pending.ts';
import { LISTED_MEMBERS_MAX, profileList, profileLists, profileObject } from '../profile.ts';
import type { DemoFile, DemoServer } from '../server.ts';

/** So many common profiles are kept. The program keeps as many. */
const COMMON_KEPT = 8;

export default {
  'profile.get': async ({ file: id, container: path, more = [] }, call) => {
    const { server, tab, signal, afterAnswer } = call;
    const several = listsOf(server, id, path, more);
    if (several) return profileOfFiles(several, call);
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

/** Several files, as a request names them. */
interface Several {
  /** Each of them once, also those that are not open. */
  ids: readonly FileId[];
  /** Those that are open. */
  files: DemoFile[];
}

/**
 * The files of a request about several, or `null` when it is about one. The records of one that is
 * an object are the values of its keys. Throws a `Refusal` when a list inside of a file is named.
 * Those that are not open are left out.
 */
export function listsOf(
  server: DemoServer,
  file: FileId,
  path: ContainerPath,
  more: readonly FileId[],
): Several | null {
  if (more.length === 0) return null;
  const ids = [...new Set([file, ...more])];
  const files = ids.flatMap((id) => (server.hasFile(id) ? [server.file(id)] : []));
  if (path.length > 0 || ids.length > TALLY_FILES) {
    // not a text: no page of ours asks for it
    throw new Refusal(
      'bad_request',
      terminal.messageUnreadable('several files, one of them not whole, or too many'),
    );
  }
  return ids.length > 1 ? { ids, files } : null;
}

/** The last files whose common profile somebody has asked for, of each server. */
const asked = new WeakMap<DemoServer, string[]>();

/** Whether the common profile of these files is one of the last. `analyze` makes none. */
export const isAsked = (server: DemoServer, ids: readonly FileId[]): boolean =>
  asked.get(server)?.includes(ids.join()) ?? false;

/** The fields of the records of several files together. One that is closed meanwhile is left out. */
async function profileOfFiles(
  { ids, files }: Several,
  { server, tab, signal, afterAnswer }: Call,
): Promise<ProfileGetAnswer> {
  const lists = () =>
    files
      .filter((file) => server.isOpen(file))
      .map((file) => ({ file, index: server.index(file, [], file.root) }));
  const areDone = () => lists().every(({ index }) => index.done);
  const next = () => nextStep(lists(), server, signal);
  // As for one: with no record known yet, the answer waits for the first ones.
  while (!areDone() && lists().every(({ index }) => index.records === 0)) await next();
  if (lists().length === 0) throw new Refusal('not_open', texts.fileNotOpen);
  const key = ids.join();
  const others = asked.get(server)?.filter((other) => other !== key) ?? [];
  asked.set(server, [key, ...others].slice(0, COMMON_KEPT));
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
