// One tab of each server: the demo server, and the real program on the files of
// `cargo xtask gen`.
import { mkdtemp, rm } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { generate, startProgram } from '../e2e/program.ts';
import { SAMPLE_FILES, type SampleFile, type SampleMember } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { createDemoTransport } from '../src/demo/transport.ts';
import type {
  Answers,
  ContainerPath,
  ErrorCode,
  FileId,
  RequestMessage,
  ViewCount,
  ViewOpenAnswer,
  ViewRecord,
  ViewWindowAnswer,
  WindowFrom,
} from '../src/protocol/index.ts';
import type { Fields, Op, ServerMessage, Transport } from '../src/transport.ts';

/** The number of records of each file. */
export const RECORDS = 2_000;
/** No answer and no event is waited for longer than this. */
const WAIT_TIME_MAX = 30_000;

export type Name = 'events' | 'users' | 'orders';

export type End = ViewWindowAnswer['end'];

export class Refused extends Error {
  readonly code: ErrorCode;
  readonly span: unknown;
  constructor(code: ErrorCode, message: string, span?: unknown) {
    super(message);
    this.code = code;
    this.span = span;
  }
}

export interface Tab {
  /** Waits until a container is indexed. Gives the number of its records. */
  indexed(file: FileId, container: ContainerPath): Promise<number>;
  ask<O extends Op>(op: O, fields: Fields<O>): Promise<Answers[O]>;
  /** Opens one of the three files and waits until it is indexed. */
  open(name: Name): Promise<FileId>;
  /** Opens a view on a container, and waits until its number of records is known. */
  view(file: FileId, container: ContainerPath): Promise<ViewOpenAnswer['view']>;
  /** Opens a view with a filter. */
  filtered(file: FileId, container: ContainerPath, text: string): Promise<ViewOpenAnswer['view']>;
  /** All records of a window, with those that come later, until the server says why it stops. */
  window(
    view: number,
    from: WindowFrom,
    dir: 1 | -1,
    count: number,
  ): Promise<{ records: ViewRecord[]; end: End }>;
  /** The count of a filtered view that is done. */
  counted(view: number): Promise<ViewCount>;
}

export interface Server {
  tab: Tab;
  /** The file name under which a download arrives. Only the program makes a file. */
  downloadName?(id: string): Promise<string>;
  /** Opens a file of a test by its path, and waits until it is indexed. */
  openPath?(path: string): Promise<FileId>;
  stop(): Promise<void>;
}

// ------------------------------------------------------------------- a tab

function tabOf(transport: Transport, paths: Record<Name, string>): Tab {
  const seen: ServerMessage[] = [];
  const waiting = new Set<() => void>();
  transport.onMessage((message) => {
    seen.push(message);
    for (const check of [...waiting]) check();
  });

  /** The first message that fits, one that has come already or one to come. */
  function wait(what: string, fits: (message: ServerMessage) => boolean): Promise<ServerMessage> {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        waiting.delete(check);
        reject(new Error(`No ${what} within ${WAIT_TIME_MAX} ms`));
      }, WAIT_TIME_MAX);
      const check = () => {
        const found = seen.find(fits);
        if (!found) return;
        clearTimeout(timer);
        waiting.delete(check);
        resolve(found);
      };
      waiting.add(check);
      check();
    });
  }

  let id = 0;
  async function ask<O extends Op>(op: O, fields: Fields<O>): Promise<Answers[O]> {
    id += 1;
    const re = id;
    transport.send({ id: re, op, ...fields } as unknown as RequestMessage);
    const message = await wait(`answer to ${op}`, (other) =>
      'ev' in other ? other.ev === 'error' && other.re === re : other.re === re,
    );
    if ('ev' in message && message.ev === 'error') {
      throw new Refused(message.code, message.message, message.span);
    }
    return message as unknown as Answers[O];
  }

  async function filtered(file: FileId, container: ContainerPath, text: string) {
    const { view } = await ask('view.open', { file, container, spec: { mode: 'filter', text } });
    return view;
  }

  async function window(view: number, from: WindowFrom, dir: 1 | -1, count: number) {
    const answer = await ask('view.window', { view, from, dir, count, inclusive: true });
    // The request number is that of the answer just given.
    const re = id;
    const records = [...answer.records];
    let { end } = answer;
    for (let late = 1; end === 'pending'; late++) {
      let left = late;
      const message = await wait(`late records ${late}`, (other) => {
        if (!('ev' in other) || other.ev !== 'view.records' || other.re !== re) return false;
        left -= 1;
        return left === 0;
      });
      if (!('ev' in message) || message.ev !== 'view.records') throw new Error('unreachable');
      records.push(...message.records);
      ({ end } = message);
    }
    return { records, end };
  }

  async function counted(view: number) {
    const done = await wait(
      `count of view ${view}`,
      (message) => 'ev' in message && message.ev === 'view.count' && message.view === view && message.done,
    );
    if (!('ev' in done) || done.ev !== 'view.count') throw new Error('unreachable');
    return done;
  }

  /** Until the index of a container is done. Gives the number of its records. */
  async function indexed(file: FileId, container: ContainerPath): Promise<number> {
    const path = JSON.stringify(container);
    const done = await wait(
      `index of ${path}`,
      (message) =>
        'ev' in message &&
        message.ev === 'index.progress' &&
        message.file === file &&
        message.done &&
        JSON.stringify(message.container) === path,
    );
    if (!('ev' in done) || done.ev !== 'index.progress') throw new Error('unreachable');
    return done.records;
  }

  async function view(file: FileId, container: ContainerPath) {
    const { view } = await ask('view.open', { file, container, spec: null });
    // A number of records means that the container is indexed, and no event follows.
    if (view.records !== null) return view;
    return { ...view, records: await indexed(file, container) };
  }

  return {
    indexed,
    ask,
    view,
    filtered,
    window,
    counted,
    open: async (name) => {
      const { file } = await ask('file.open', { path: paths[name] });
      if (file.records === null) await indexed(file.id, []);
      return file.id;
    },
  };
}

// --------------------------------------------------------------- the servers

/** The sample files of the demo, with as many records as the generated ones. */
function samples(): SampleFile[] {
  const sample = (name: string): SampleFile => {
    const found = SAMPLE_FILES.find((file) => file.name.startsWith(name));
    if (!found) throw new Error(`No sample ${name}`);
    return found;
  };
  const shortened = (file: SampleFile): SampleFile => {
    if (!Array.isArray(file.content)) return { ...file, content: { ...file.content, count: RECORDS } };
    const member = ({ key, value }: SampleMember): SampleMember => {
      if (typeof value !== 'string') return { key, value: { ...value, count: RECORDS } };
      // The generator writes the real number of orders into `meta`.
      if (key !== 'meta') return { key, value };
      return { key, value: JSON.stringify({ ...JSON.parse(value), count: RECORDS }) };
    };
    return { ...file, content: file.content.map(member) };
  };
  return ['events', 'users', 'orders'].map((name) => shortened(sample(name)));
}

export function demo(): Server {
  const files = samples();
  const pathOf = (name: Name) => {
    const file = files.find((file) => file.name.startsWith(name));
    return `${file?.dir}${file?.name}`;
  };
  const transport = createDemoTransport(new DemoServer({ samples: files }));
  const paths = { events: pathOf('events'), users: pathOf('users'), orders: pathOf('orders') };
  return { tab: tabOf(transport, paths), stop: async () => transport.close() };
}

/** The page is answered with the cookie that every other request needs. */
function cookieOf(url: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const request = http.get(url, { agent: false, timeout: WAIT_TIME_MAX }, (response) => {
      response.resume();
      const cookie = response.headers['set-cookie']?.[0]?.split(';')[0];
      if (cookie) resolve(cookie);
      else reject(new Error(`No cookie from ${url}: status ${response.statusCode}`));
    });
    request.on('timeout', () => request.destroy(new Error(`No answer from ${url}`)));
    request.on('error', reject);
  });
}

/** The name in the `Content-Disposition` of a download, decoded. */
function nameOfDownload(url: string, id: string, cookie: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const { origin } = new URL(url);
    const options = { agent: false, timeout: WAIT_TIME_MAX, headers: { cookie } };
    const request = http.get(`${origin}/download/${id}`, options, (response) => {
      response.resume();
      const header = response.headers['content-disposition'] ?? '';
      const encoded = /filename\*=UTF-8''(.*)$/.exec(header)?.[1];
      if (encoded === undefined) reject(new Error(`No name: status ${response.statusCode}, ${header}`));
      else resolve(decodeURIComponent(encoded));
    });
    request.on('timeout', () => request.destroy(new Error(`No download from ${origin}`)));
    request.on('error', reject);
  });
}

/** A connection to the program, as the page makes it, with Node's `WebSocket`. */
async function connect(url: string, cookie: string): Promise<Transport> {
  const { host, origin } = new URL(url);
  const headers = { cookie, origin };
  // The types are those of a browser, which has no option for headers.
  const Socket = WebSocket as unknown as new (url: string, init: object) => WebSocket;
  const socket = new Socket(`ws://${host}/ws`, { headers });
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('No connection')), WAIT_TIME_MAX);
    socket.onopen = () => {
      clearTimeout(timer);
      resolve();
    };
    socket.onerror = () => reject(new Error('The connection was refused'));
  });
  const listeners = new Set<(message: ServerMessage) => void>();
  socket.onmessage = ({ data }) => {
    for (const listener of listeners) listener(JSON.parse(String(data)) as ServerMessage);
  };
  return {
    state: 'open',
    send: (message) => socket.send(JSON.stringify(message)),
    onMessage: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    onState: () => () => {},
    close: () => socket.close(),
  };
}

export async function program(): Promise<Server> {
  const paths = {
    events: generate('events.jsonl', { records: RECORDS }),
    users: generate('users.jsonl', { dataset: 'users', records: RECORDS }),
    orders: generate('orders.json', { dataset: 'orders', records: RECORDS }),
  };
  const data = await mkdtemp(join(tmpdir(), 'bigjson-contract-'));
  const running = await startProgram({ data, files: Object.values(paths) });
  const remove = async () => {
    await running.stop();
    await rm(data, { recursive: true, force: true, maxRetries: 5 });
  };
  try {
    const cookie = await cookieOf(running.url);
    const transport = await connect(running.url, cookie);
    const tab = tabOf(transport, paths);
    // A tab says hello first, or it gets no events.
    await tab.ask('hello', {});
    return {
      tab,
      downloadName: (id) => nameOfDownload(running.url, id, cookie),
      openPath: async (path) => {
        const { file } = await tab.ask('file.open', { path });
        if (file.records === null) await tab.indexed(file.id, []);
        return file.id;
      },
      stop: async () => {
        transport.close();
        await remove();
      },
    };
  } catch (error) {
    await remove();
    throw error;
  }
}
