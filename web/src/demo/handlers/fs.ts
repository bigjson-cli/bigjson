// The disk of the demo: the folders of the preview, with the sample files of the
// server at their places. Only the sample files can be opened.
import type { FsEntry, FsListAnswer } from '../../protocol/index.ts';
import * as files from '../../texts/files.ts';
import * as paths from '../../texts/paths.ts';
import { layOut } from '../containers.ts';
import type { SampleFile } from '../data.ts';
import { type Handlers, Refusal } from '../handler.ts';
import type { DemoServer } from '../server.ts';

/** `limits.rs`: FOLDER_ENTRIES_MAX and PATH_COMPLETIONS_MAX. */
const LIST_MAX = 10_000;
const COMPLETE_MAX = 20;
/** The folder in which the demo was "started". */
export const START = '/var/log/shop';

const day = (month: number, date: number, year = 2026) => Date.UTC(year, month - 1, date, 12);
const KB = 1000;
const MB = 1000 * KB;
const GB = 1000 * MB;

/** Files beside the samples: name, size and date, as in the preview. */
const OTHERS: readonly (readonly [string, number, number])[] = [
  ['/data/exports/refunds-2026.jsonl', 4.1 * MB, day(12, 18)],
  ['/data/exports/export.log', 88 * KB, day(12, 20)],
  ['/mnt/archive/clickstream-2025.jsonl', 388 * GB, day(1, 2)],
  ['/mnt/archive/README.txt', 1.2 * KB, day(3, 9, 2025)],
  ['/Users/you/Downloads/response.json', 2.3 * MB, day(12, 19)],
  ['/Users/you/Downloads/embeddings.ndjson', 7.8 * GB, day(12, 11)],
  ['/Users/you/Downloads/invoice.pdf', 212 * KB, day(12, 3)],
  ['/Users/you/projects/fixtures.json', 640 * KB, day(12, 15)],
  ['/var/log/shop/events-2026-10.jsonl', 498 * MB, day(11, 1)],
  ['/var/log/shop/events-2026-11.jsonl', 541 * MB, day(12, 1)],
  ['/var/log/shop/nginx.conf', 6 * KB, day(8, 14)],
];

/** The recent files of the preview. The third one is gone. */
const RECENT = [
  '/var/log/shop/events-2026-12.jsonl',
  '/data/exports/orders.json',
  '/Users/you/Downloads/embeddings-old.ndjson',
  '/mnt/archive/clickstream-2026.jsonl',
];

interface Disk {
  /** Full path of every file. */
  files: Map<string, { size: number; mtime: number }>;
  folders: Set<string>;
}

const disks = new WeakMap<readonly SampleFile[], Disk>();

const parentOf = (path: string): string => path.slice(0, path.lastIndexOf('/')) || '/';
const nameOf = (path: string): string => path.slice(path.lastIndexOf('/') + 1);

/** The disk of a server, with what was saved there. */
export function diskOf(server: DemoServer): Disk {
  const { files, folders } = sampleDisk(server);
  return { folders, files: new Map([...files, ...server.saved]) };
}

function sampleDisk(server: DemoServer): Disk {
  let disk = disks.get(server.samples);
  if (disk) return disk;
  disk = { files: new Map(), folders: new Set(['/', START]) };
  for (const [path, size, mtime] of OTHERS) disk.files.set(path, { size: Math.round(size), mtime });
  for (const sample of server.samples) {
    disk.files.set(sample.dir + sample.name, { size: layOut(sample).size, mtime: day(12, 21) });
  }
  for (const path of disk.files.keys()) {
    for (let folder = parentOf(path); !disk.folders.has(folder); folder = parentOf(folder)) {
      disk.folders.add(folder);
    }
  }
  for (const folder of [...disk.folders]) {
    for (let at = folder; at !== '/'; at = parentOf(at)) disk.folders.add(at);
  }
  disks.set(server.samples, disk);
  return disk;
}

const isJson = (name: string): boolean => /\.(json|jsonl|ndjson)$/i.test(name);
const byName = (a: string, b: string): number => a.localeCompare(b, 'en');

/** The folders and then the files right in a folder. */
function entriesOf(disk: Disk, folder: string): FsEntry[] {
  const folders = [...disk.folders]
    .filter((path) => path !== '/' && parentOf(path) === folder)
    .map((path): FsEntry => ({ name: nameOf(path), kind: 'folder', size: null, mtime: null }));
  const files = [...disk.files]
    .filter(([path]) => parentOf(path) === folder)
    .map(([path, facts]): FsEntry => ({ name: nameOf(path), kind: 'file', ...facts }));
  return [...folders.sort((a, b) => byName(a.name, b.name)), ...files.sort((a, b) => byName(a.name, b.name))];
}

/** The whole path, as the program works it out. Another one than `/…` begins in its folder. */
export function absolute(path: string): string {
  const steps: string[] = [];
  for (const step of (path.startsWith('/') ? path : `${START}/${path}`).split('/')) {
    if (step === '..') steps.pop();
    else if (step !== '' && step !== '.') steps.push(step);
  }
  return `/${steps.join('/')}`;
}

/** Where a file is to be written. */
export interface NewFile {
  path: string;
  /** Its folder is there. */
  hasFolder: boolean;
  isFolder: boolean;
  /** Something is there. */
  exists: boolean;
}

/** The paths to which something was exported. Nobody can open them: nothing was written in truth. */
const exported = new WeakMap<DemoServer, Set<string>>();

/** Throws a `Refusal` when the path has no name of a file. */
export function newFile(server: DemoServer, given: string): NewFile {
  if (/(?:^|\/)\.{0,2}$/.test(given)) throw new Refusal('not_found', paths.noFileName);
  const disk = diskOf(server);
  const path = absolute(given);
  const isFolder = disk.folders.has(path);
  const exists = isFolder || disk.files.has(path) || Boolean(exported.get(server)?.has(path));
  return { path, hasFolder: disk.folders.has(parentOf(path)), isFolder, exists };
}

/** An export has written this file. */
export function noteExport(server: DemoServer, path: string): void {
  const paths = exported.get(server) ?? new Set();
  exported.set(server, paths.add(path));
}

export default {
  'fs.list': ({ path, all }, { server }): FsListAnswer => {
    const disk = diskOf(server);
    const folder = absolute(path);
    if (!disk.folders.has(folder)) {
      // As it was asked for: a file has no slash at its end.
      if (disk.files.has(path)) throw new Refusal('not_found', paths.notAFolder(path));
      throw new Refusal('not_found', files.notFound(path));
    }
    const entries = entriesOf(disk, folder).filter(
      ({ kind, name }) => all || kind === 'folder' || isJson(name),
    );
    return {
      path: folder,
      parent: folder === '/' ? null : parentOf(folder),
      entries: entries.slice(0, LIST_MAX),
      cut: entries.length > LIST_MAX,
    };
  },

  'fs.complete': ({ prefix }, { server }) => {
    const disk = diskOf(server);
    const folder = prefix.slice(0, prefix.lastIndexOf('/')) || '/';
    if (!prefix.startsWith('/') || !disk.folders.has(folder)) return { paths: [] };
    const base = folder === '/' ? '/' : `${folder}/`;
    const paths = entriesOf(disk, folder)
      .map(({ name, kind }) => `${base}${name}${kind === 'folder' ? '/' : ''}`)
      .filter((path) => path.startsWith(prefix) && path !== prefix);
    return { paths: paths.slice(0, COMPLETE_MAX) };
  },

  'fs.recent': (_, { server }) => {
    const disk = diskOf(server);
    return {
      files: RECENT.map((path) => ({
        path,
        name: nameOf(path),
        size: disk.files.get(path)?.size ?? null,
        mtime: disk.files.get(path)?.mtime ?? null,
      })),
    };
  },

  // The demo has no bytes to compare: a sample with the same name and size is taken to match.
  'fs.locate': ({ name, size, head, tail }, { server }) => ({
    matches: [...diskOf(server).files]
      .filter(([path, facts]) => nameOf(path) === name && facts.size === size)
      .map(([path]) => ({ path })),
    sure: head !== undefined && tail !== undefined,
  }),
} satisfies Handlers;
