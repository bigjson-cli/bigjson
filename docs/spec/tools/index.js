// `node --test docs/spec/tools/` runs this folder as a module: it brings in the tests.
for (const name of ['scanner', 'layout', 'check', 'lookup', 'page.browser']) import(`./${name}.test.mjs`);
