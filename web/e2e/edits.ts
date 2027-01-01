// What the end-to-end tests of editing share: the keys and the menu of a line, the pending bar,
// and a second connection to the program, as another tab has one.
import { spawn } from 'node:child_process';
import { expect, type Locator, type Page } from '@playwright/test';
import type { Answers } from '../src/protocol/index.ts';
import * as common from '../src/texts/common.ts';
import * as pending from '../src/texts/pending.ts';
import * as records from '../src/texts/records.ts';
import type { Op } from '../src/transport.ts';
import { ONLY_CURRENT } from './page.ts';
import type { Program } from './program.ts';

/** More stops than the page has. */
const STOPS_MAX = 150;

export const current = (page: Page): Locator => page.locator('#viewport .flow .row.current');
export const picked = (page: Page): Locator => page.locator('#viewport .flow .picked');
export const field = (page: Page): Locator => page.locator('.value-input');
export const area = (page: Page): Locator => page.locator('.record-editor textarea');
export const drawer = (page: Page): Locator => page.locator('#drawer');
/** The group is there only while something is pending. */
export const bar = (page: Page): Locator => page.getByRole('group', { name: pending.bar });
export const toast = (page: Page, text: string | RegExp): Locator =>
  page.locator('.toast').filter({ hasText: text });
/** A value of a line, by its path in the record. */
export const value = (line: Locator, path: (string | number)[]): Locator =>
  line.locator(`[data-path='${JSON.stringify(path)}']`).first();

/** `null`: nothing is pending. */
export async function pendingIs(page: Page, count: number): Promise<void> {
  if (count === 0) await expect(bar(page)).toHaveCount(0);
  else await expect(page.locator('#pending-text')).toHaveText(pending.barCount(count));
}

const hasFocus = (it: Locator): Promise<boolean> =>
  it.evaluateAll((all) => all.some((element) => element === document.activeElement));

/** `Tab` until it has the focus. */
export async function tabTo(page: Page, to: Locator): Promise<void> {
  await expect(to.first()).toBeVisible();
  for (let stop = 0; stop < STOPS_MAX; stop++) {
    if (await hasFocus(to)) return;
    await page.keyboard.press('Tab');
  }
  throw new Error(`Tab does not lead to ${to}`);
}

/** An entry of the open menu, with the keys. */
export async function choose(page: Page, name: string): Promise<void> {
  const wanted = page.getByRole('menuitem', { name });
  await expect(wanted).toBeEnabled();
  const entries = await page.getByRole('menuitem').count();
  for (let step = 0; step <= entries; step++) {
    if (await hasFocus(wanted)) return page.keyboard.press('Enter');
    await page.keyboard.press('ArrowDown');
  }
  throw new Error(`↓ does not lead to ${name}`);
}

/** An entry of the menu of the current line, with the keys. */
export async function chooseOfLine(page: Page, name: string): Promise<void> {
  await expect(page.locator('#viewport')).toBeFocused();
  await page.keyboard.press('Shift+F10');
  await choose(page, name);
}

/** An entry of the menu `More` of a line, with the pointer. */
export async function clickOfLine(page: Page, line: Locator, name: string): Promise<void> {
  // At its bracket or its name. Only the first line of a record has a number.
  // Left of them can be a vertical line, which collapses what it belongs to.
  await line
    .locator('.code > :is(.k, .p)')
    .first()
    .click({ ...ONLY_CURRENT, position: { x: 2, y: 8 } });
  await page
    .getByRole('group', { name: records.lineActions })
    .getByRole('button', { name: common.more })
    .click();
  await page.getByRole('menuitem', { name }).click();
}

/** Writes another value into a line. A closed record stays closed: a double click would expand it. */
export async function editValue(
  page: Page,
  line: Locator,
  path: (string | number)[],
  text: string,
): Promise<void> {
  await value(line, path).click(ONLY_CURRENT);
  await page.keyboard.press('Enter');
  await expect(field(page)).toBeFocused();
  await field(page).fill(text);
  await field(page).press('Enter');
  await expect(field(page)).toHaveCount(0);
}

export type Answer = { ev?: string; code?: string; message?: string } & Record<string, unknown>;

export interface Socket {
  /** The answer, or the error, as the program sends it. */
  ask(op: Op, fields: object): Promise<Answer>;
  got<O extends Op>(op: O, fields: object): Promise<Answers[O]>;
  close(): void;
}

/** A connection of its own, with the cookie that the page has got for the link. */
export async function connect(page: Page, program: Program): Promise<Socket> {
  const cookies = await page.context().cookies(program.url);
  const headers = {
    cookie: cookies.map(({ name, value }) => `${name}=${value}`).join('; '),
    origin: new URL(program.url).origin,
  };
  const url = `ws://${new URL(program.url).host}/ws`;
  // Node's own takes headers, which the type of a browser does not know.
  const Socket = WebSocket as unknown as new (url: string, init: object) => WebSocket;
  const socket = new Socket(url, { headers });
  await new Promise<void>((resolve, reject) => {
    socket.addEventListener('open', () => resolve(), { once: true });
    socket.addEventListener('error', () => reject(new Error(`no connection to ${url}`)), { once: true });
  });
  const waiting = new Map<number, (answer: Answer) => void>();
  socket.addEventListener('message', ({ data }) => {
    const message = JSON.parse(String(data)) as Answer & { re?: number };
    if (message.re === undefined) return;
    waiting.get(message.re)?.(message);
    waiting.delete(message.re);
  });
  let last = 0;
  const ask = (op: Op, fields: object): Promise<Answer> =>
    new Promise((resolve) => {
      last += 1;
      waiting.set(last, resolve);
      socket.send(JSON.stringify({ id: last, op, ...fields }));
    });
  await ask('hello', {});
  return {
    ask,
    async got(op, fields) {
      const answer = await ask(op, fields);
      if (answer.ev === 'error') throw new Error(`${op}: ${answer.code}: ${answer.message}`);
      return answer as never;
    },
    close: () => socket.close(),
  };
}

/** Gives the open session an index on a field of its first file, as an earlier page did. */
export async function indexField(page: Page, program: Program, field: string): Promise<void> {
  const socket = await connect(page, program);
  await socket.got('index.create', { file: 1, container: [], fields: [field] });
  socket.close();
  await isIndexed(page, program, field);
}

/** Waits until the index on a field of the first file is ready. */
export async function isIndexed(page: Page, program: Program, field: string): Promise<void> {
  const socket = await connect(page, program);
  try {
    const states = async () => {
      const { fields } = await socket.got('index.list', { file: 1, container: [] });
      return fields.filter(({ path }) => path === field).map(({ state }) => state);
    };
    // A file that was written just now has to be on the disk first.
    await expect.poll(states, { timeout: 90_000 }).toEqual(['ready']);
  } finally {
    socket.close();
  }
}

export interface Held {
  release(): Promise<void>;
}

/**
 * Holds the next save of this file, until it is let go: the save opens the file for writing before
 * it writes, and a lease of another process makes that wait. Only Linux has leases.
 */
export async function hold(path: string): Promise<Held> {
  const lines = [
    'import fcntl,signal,sys',
    'signal.signal(signal.SIGIO, signal.SIG_IGN)',
    'f=open(sys.argv[1])',
    'fcntl.fcntl(f, fcntl.F_SETLEASE, fcntl.F_RDLCK)',
    'print("held",flush=True)',
    'sys.stdin.read()',
  ];
  const child = spawn('python3', ['-c', lines.join('\n'), path], { stdio: ['pipe', 'pipe', 'inherit'] });
  const ended = new Promise<void>((resolve) => child.once('close', () => resolve()));
  await new Promise<void>((resolve, reject) => {
    child.stdout.once('data', () => resolve());
    void ended.then(() => reject(new Error('no lease')));
  });
  return {
    async release() {
      child.stdin.end();
      await ended;
    },
  };
}

export const LINUX_ONLY = 'Only Linux has leases, which hold a save.';
