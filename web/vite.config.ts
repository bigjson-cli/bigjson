import { defineConfig } from 'vitest/config';

// `index.html` is the only page of the build. `npm run dev` serves every HTML
// file of this folder, so also `demo.html`.
export default defineConfig({
  build: {
    outDir: 'dist',
    assetsDir: 'assets',
    // No file becomes a `data:` URL: the page's security policy allows them for
    // pictures only.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
  test: {
    include: ['test/**/*.test.ts'],
  },
});
