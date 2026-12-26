// The demo is for development and tests. It must not be in the shipped build
// (design spec, section 15).
import { expect, it } from 'vitest';
import { buildPages } from './build.ts';

it('the build holds no demo code', async () => {
  const { files, sources } = await buildPages();
  // First that the list of sources works at all.
  expect(sources.some((path) => path.endsWith('/web/src/main.ts'))).toBe(true);
  expect(sources.filter((path) => path.includes('/src/demo/'))).toEqual([]);

  const names = [...files.keys()];
  expect(names.filter((name) => name.includes('demo'))).toEqual([]);
  // Names of sample files stay in the code when a build shortens everything else.
  const withSamples = names.filter((name) =>
    /clickstream-2026|createDemoTransport/.test(files.get(name) ?? ''),
  );
  expect(withSamples).toEqual([]);
  // The end-to-end tests look at the page with it. Its links to its own rules are in it, too.
  const withAxe = names.filter((name) => /axe-core|dequeuniversity/.test(files.get(name) ?? ''));
  expect(withAxe).toEqual([]);
}, 60_000);
