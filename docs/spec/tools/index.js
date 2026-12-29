// `node --test docs/spec/tools/` runs this folder as a module: it brings in the tests.
for (const name of ['scanner', 'layout', 'check']) import(`./${name}.test.mjs`);
