// Starts the built program, and makes the files that it is given. The end-to-end
// tests and the contract test share it.
//
// Both need `cargo build --release -p bigjson` and, for the program to hold the
// page, `npm run build` before it.
import { type ChildProcess, execFileSync, spawn } from 'node:child_process';
import { appendFileSync, copyFileSync, existsSync, mkdirSync } from 'node:fs';
import { mkdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import type { Writable } from 'node:stream';
import { fileURLToPath } from 'node:url';
import { putFirst } from './first.ts';

/** The root of the repository. */
export const repository = fileURLToPath(new URL('../..', import.meta.url));

const PROGRAM =
  process.env.BIGJSON_BIN ??
  join(repository, 'target', 'release', process.platform === 'win32' ? 'bigjson.exe' : 'bigjson');

/** How long the program may take to print its link. It reads nothing before that. */
const LINK_TIME_MAX = 30_000;
/** How long `bigjson export` may take for the small files of a test. */
const EXPORT_TIME_MAX = 30_000;
/** How long it may take to end after it was asked to. */
const END_TIME_MAX = 5_000;
/** After its question it takes a second interrupt for a yes only when half a second has gone by. */
const YES_AFTER = 600;

export interface Generated {
  dataset?: 'events' | 'orders' | 'users';
  records?: number;
  /** As `cargo xtask gen --size`, such as `2GiB`. */
  size?: string;
}

/**
 * A file of `cargo xtask gen`, below `target/gen/`. It is made once: a run that
 * finds it takes it as it is. A test that changes a file copies it first.
 */
export function generate(name: string, { dataset = 'events', records, size }: Generated): string {
  const folder = join(repository, 'target', 'gen', 'tests');
  const amount = size ?? String(records);
  const path = join(folder, `${amount}-${name}`);
  if (existsSync(path)) return path;
  const half = `${path}.${process.pid}`;
  const limit = size ? ['--size', size] : ['--records', String(records)];
  execFileSync('cargo', ['xtask', 'gen', '--dataset', dataset, ...limit, '--out', half], {
    cwd: repository,
    stdio: 'pipe',
  });
  putFirst(half, path);
  return path;
}

/**
 * A copy of a generated file with one line more at its end. It is made once, under
 * another name, so that the tests that share the file do not see the line.
 */
export function withLastLine(path: string, name: string, line: string): string {
  const copy = join(dirname(path), name);
  if (existsSync(copy)) return copy;
  const half = `${copy}.${process.pid}`;
  copyFileSync(path, half);
  appendFileSync(half, `${line}\n`);
  putFirst(half, copy);
  return copy;
}

/** Names the folder of `large`. `setup.ts` deletes it after the run. */
export const LARGE_FOLDER = 'BIGJSON_E2E_LARGE';

/**
 * A file that is large enough for indexes on fields. It is made once in a run, for all
 * browsers. A test that changes it copies it first.
 */
export function large(): string {
  const folder = process.env[LARGE_FOLDER];
  if (!folder) throw new Error(`${LARGE_FOLDER} is not set: see playwright.config.ts`);
  const path = join(folder, 'large.jsonl');
  if (existsSync(path)) return path;
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  const half = `${path}.${process.pid}`;
  const args = ['xtask', 'gen', '--dataset', 'events', '--size', '300MiB', '--out', half];
  execFileSync('cargo', args, { cwd: repository, stdio: 'pipe' });
  putFirst(half, path);
  return path;
}

/** Takes a file out of the page cache. Only Linux can be asked for that. */
export function dropFromMemory(path: string): void {
  const dd = [`of=${path}`, 'oflag=nocache', 'conv=notrunc,fdatasync', 'count=0', 'status=none'];
  execFileSync('dd', dd);
}

export interface Program {
  /** The link that it printed, with the token. */
  readonly url: string;
  /** Its standard input, if it was started with `piped`. The caller ends it. */
  readonly input: Writable | null;
  /** The folder in which it keeps everything. */
  readonly data: string;
  /** All that it has printed. */
  said(): string;
  /** `Ctrl+C`, once. */
  interrupt(): void;
  /** It has ended by itself. */
  readonly ended: Promise<void>;
  /** Asks it to end, with a yes to its question, and waits until it has. A second call does nothing. */
  stop(): Promise<void>;
  /** Ends it at once, as a crash does: it can write nothing more. */
  kill(): Promise<void>;
}

export interface StartOptions {
  /** Its own folder for the cache, the copies and the preferences. */
  data: string;
  /** The folder in which it is started. */
  cwd?: string;
  files?: string[];
  /** Something is piped into it. */
  piped?: boolean;
  /** All of what is piped into it. */
  text?: string;
  /** `null`: the program chooses, as for a user. */
  port?: number | null;
  /** Further options of the command line, such as `--no-cache`. */
  args?: string[];
  /** Further variables of its environment. */
  env?: Record<string, string>;
}

/** What `bigjson export` has written, and how it ended. */
export interface Exported {
  code: number | null;
  out: Buffer;
  /** What it said on the error output. */
  said: string;
}

/** Runs `bigjson export` to its end. `data` as for `startProgram`. */
export async function runExport(data: string, args: string[], input = ''): Promise<Exported> {
  const child = spawn(PROGRAM, ['export', ...args], {
    env: { ...process.env, BIGJSON_DATA_DIR: join(data, 'data') },
    stdio: 'pipe',
  });
  const killAtOnce = () => child.kill('SIGKILL');
  process.once('exit', killAtOnce);
  const timer = setTimeout(killAtOnce, EXPORT_TIME_MAX);
  // It may end before it has read everything.
  child.stdin.on('error', () => {});
  child.stdin.end(input);
  const [out, said]: [Buffer[], Buffer[]] = [[], []];
  child.stdout.on('data', (chunk: Buffer) => out.push(chunk));
  child.stderr.on('data', (chunk: Buffer) => said.push(chunk));
  try {
    const code = await new Promise<number | null>((resolve, reject) => {
      child.once('error', reject);
      child.once('close', resolve);
    });
    return { code, out: Buffer.concat(out), said: Buffer.concat(said).toString().trimEnd() };
  } finally {
    clearTimeout(timer);
    process.off('exit', killAtOnce);
  }
}

export async function startProgram(options: StartOptions): Promise<Program> {
  const { data, files = [], port = 0, args: more = [] } = options;
  if (!existsSync(PROGRAM)) throw new Error(`No program at ${PROGRAM}: cargo build --release -p bigjson`);
  const cwd = options.cwd ?? join(data, 'start');
  await mkdir(cwd, { recursive: true });
  // Port 0: the system gives a free port, and none that a browser refuses.
  const args = ['--no-open', ...(port === null ? [] : ['--port', String(port)]), ...more, ...files];
  const child = spawn(PROGRAM, args, {
    cwd,
    env: { ...process.env, BIGJSON_DATA_DIR: join(data, 'data'), ...options.env },
    stdio: [options.piped ? 'pipe' : 'ignore', 'pipe', 'pipe'],
  });
  // It may end before it has read everything.
  child.stdin?.on('error', () => {});
  if (options.text !== undefined) child.stdin?.end(options.text);
  const ended = new Promise<void>((resolve) => child.once('close', () => resolve()));
  let said = '';
  for (const stream of [child.stdout, child.stderr]) {
    stream?.on('data', (chunk: Buffer) => {
      said += chunk.toString();
    });
  }
  const stop = () => end(child, ended, () => said);
  // A test run that is stopped leaves no program behind.
  const killAtOnce = () => child.kill('SIGKILL');
  process.once('exit', killAtOnce);
  void ended.then(() => process.off('exit', killAtOnce));
  const kill = async () => {
    killAtOnce();
    await ended;
  };
  try {
    return {
      url: await linkOf(child),
      input: child.stdin,
      data: join(data, 'data'),
      said: () => said,
      interrupt: () => void child.kill('SIGINT'),
      ...{ ended, stop, kill },
    };
  } catch (error) {
    await stop();
    throw error;
  }
}

function linkOf(child: ChildProcess): Promise<string> {
  let said = '';
  return new Promise((resolve, reject) => {
    const fail = (why: string) => reject(new Error(`bigjson ${why}:\n${said}`));
    const timer = setTimeout(() => fail('printed no link'), LINK_TIME_MAX);
    const read = (chunk: Buffer) => {
      said += chunk.toString();
      const link = /^(http:\/\/\S+\?t=\S+)$/m.exec(said)?.[1];
      if (!link) return;
      clearTimeout(timer);
      resolve(link);
    };
    child.stdout?.on('data', read);
    child.stderr?.on('data', read);
    child.once('error', (error) => fail(`did not start (${error.message})`));
    child.once('close', (code) => fail(`ended with ${code} and no link`));
  });
}

async function end(child: ChildProcess, ended: Promise<void>, said: () => string): Promise<void> {
  if (child.exitCode !== null || child.signalCode !== null) return;
  // On Windows the process is ended at once: there is no interrupt to send.
  child.kill('SIGINT');
  const yes = setTimeout(() => {
    if (said().includes('Press Ctrl+C again')) child.kill('SIGINT');
  }, YES_AFTER);
  const timer = setTimeout(() => child.kill('SIGKILL'), END_TIME_MAX);
  await ended;
  clearTimeout(yes);
  clearTimeout(timer);
}
