// Fails when a map, a flow or the flow page and the code differ (docs/spec/FORMAT.md).
// node docs/spec/tools/check.mjs [--ref <commit>] [--root <folder>]
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { main, readArgs, sourceOf } from './lib/args.mjs';
import { checkData } from './lib/checks.mjs';
import { flowsOf, mapsOf } from './lib/data.mjs';
import { factsOf } from './lib/facts.mjs';
import { build, PAGE } from './page.mjs';

const count = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;

main((words) => {
  const options = readArgs(words);
  const source = sourceOf(options);
  const maps = mapsOf(options.root);
  const flows = flowsOf(options.root);
  if (!maps.length && !flows.length && !existsSync(join(options.root, PAGE))) {
    process.stdout.write('check: no error, and there is no map yet\n');
    return 0;
  }
  const facts = factsOf(source);
  const errors = checkData(options.root, facts, maps, flows);
  const written = existsSync(join(options.root, PAGE)) ? readFileSync(join(options.root, PAGE), 'utf8') : null;
  let wanted = null;
  let built = true;
  try {
    if (flows.some((flow) => flow.data)) wanted = build({ root: options.root, source, facts, maps, flows });
  } catch (error) {
    built = false;
    errors.push({ file: PAGE, line: 1, msg: `the page cannot be built: ${error.message}` });
  }
  if (built && wanted !== written) {
    const differ = written?.split('\n').findIndex((line, at) => line !== wanted?.split('\n')[at]) ?? 0;
    errors.push({ file: PAGE, line: Math.max(0, differ) + 1, msg: 'the page is not what the data gives: run page.mjs' });
  }
  errors.sort((a, b) => a.file.localeCompare(b.file) || a.line - b.line);
  const lines = [...new Set(errors.map(({ file, line, msg }) => `${file}:${line}: ${msg}\n`))];
  process.stdout.write(lines.join(''));
  if (lines.length) {
    process.stdout.write(`check: ${count(lines.length, 'error')}\n`);
    return 1;
  }
  process.stdout.write(`check: no error (${count(maps.length, 'map')}, ${count(flows.length, 'flow')})\n`);
  return 0;
});
