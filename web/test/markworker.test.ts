// The worker that tries the patterns of a filter: its own module, and its place in
// the build. How the page uses it is in `marks.test.ts`.
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { MarkJob } from '../src/marks.ts';
import { buildPages } from './build.ts';

describe('the worker', () => {
  /** The module of the worker, with what it says to the page. */
  async function startWorker() {
    vi.resetModules();
    const said: unknown[] = [];
    vi.stubGlobal('postMessage', (message: unknown) => said.push(message));
    vi.stubGlobal('onmessage', null);
    await import('../src/markworker.ts');
    expect(said.splice(0)).toEqual([{ ready: true }]);
    return (text: string, ...patterns: [pattern: string, flags?: string][]): string[] => {
      const job: MarkJob = {
        ...{ id: 7, text },
        patterns: patterns.map(([source, flags = '']) => ({ pattern: source, flags })),
      };
      (globalThis as unknown as { onmessage(event: object): void }).onmessage({ data: job });
      const [answer] = said.splice(0) as [{ id: number; places: [number, number][] }];
      expect(answer.id).toBe(7);
      return answer.places.map(([start, end]) => text.slice(start, end));
    };
  }
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('a pattern with flags', async () => {
    const find = await startWorker();
    expect(find('"Timeout time out"', ['time ?out', 'i'])).toEqual(['Timeout', 'time out']);
    expect(find('"Timeout time out"', ['time ?out'])).toEqual(['time out']);
    expect(find('"a1 b2"', ['a\\d'], ['b\\d'])).toEqual(['a1', 'b2']);
    // One that the flag `u` does not allow is tried without it.
    expect(find('"a-b"', ['a\\-b'])).toEqual(['a-b']);
    expect(find('"😀"', ['^".']).map(({ length }) => length)).toEqual([3]);
  });

  it('a pattern that the browser does not know', async () => {
    const find = await startWorker();
    expect(find('"x a"', ['(?x) a'])).toEqual([]);
    expect(find('"x a"', ['x a', 'x'])).toEqual([]);
    expect(find('"x a"', ['(?x) a'], ['a'])).toEqual(['a']); // the others still count
  });

  it('an empty match marks nothing', async () => {
    const find = await startWorker();
    expect(find('"baab"', ['a*'])).toEqual(['aa']);
    expect(find('"baab"', ['$'])).toEqual([]);
    expect(find('a '.repeat(3_000), ['a'])).toHaveLength(1_000);
    expect(find('a'.repeat(4_000), ['a'])).toEqual(['a'.repeat(4_000)]); // one place
    expect(find('b'.repeat(4_000), ['a*'])).toEqual([]);
  });
});

describe('the build', () => {
  it('the build has the worker as a file', async () => {
    const { files } = await buildPages();
    const workers = [...files.keys()].filter((name) => name.includes('markworker'));
    expect(workers).toEqual([expect.stringMatching(/^assets\/markworker-[\w-]+\.js$/)]);
    const page = [...files].filter(([name]) => name !== workers[0]).map(([, text]) => text);
    const calls = page.flatMap((text) => text.match(/new Worker\(.{0,200}/g) ?? []);
    expect(calls).toHaveLength(1);
    expect(calls[0]).toContain(workers[0]);
    expect(calls[0]?.slice(0, calls[0].indexOf(workers[0] as string))).not.toMatch(/blob:|data:/);
    expect(page.join('')).not.toContain('createObjectURL');
  }, 60_000);
});
