import { defineConfig } from 'vitest/config';

// `npm run contract`: the demo server and the real program answer the same
// requests. It needs the built program: see `e2e/program.ts`.
export default defineConfig({
  test: {
    include: ['contract/**/*.test.ts'],
    // The files are generated and indexed before the first request.
    hookTimeout: 180_000,
    testTimeout: 60_000,
  },
});
