// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from 'vitest';
import { giveSizes } from './view.ts';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const heard: string[] = [];

it('a timer runs in its test', async () => {
  giveSizes();
  const hear = (word: string) => heard.push(word);
  setTimeout(hear, 20, 'too late');
  setTimeout(hear, 0, 'in time');
  await new Promise((resolve) => setTimeout(resolve, 1));
  expect(heard).toEqual(['in time']);
});

it('and not after it', async () => {
  // Due later than the one of the test before, so that one would have run.
  await new Promise((resolve) => setTimeout(resolve, 40));
  expect(heard).toEqual(['in time']);
});
