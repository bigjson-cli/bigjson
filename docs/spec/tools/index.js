// `node --test docs/spec/tools/` runs this folder as a module: it brings in the tests.
for (const name of ['scanner', 'layout', 'check', 'lookup']) import(`./${name}.test.mjs`);
