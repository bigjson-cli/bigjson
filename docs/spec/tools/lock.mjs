// Writes map.lock: the fingerprint of each function that a map names.
// node docs/spec/tools/lock.mjs <feature> [--ref <commit>] [--root <folder>]
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { main, readArgs, sourceOf } from './lib/args.mjs';
import { lockPath, mapsOf, namedFunctions } from './lib/data.mjs';
import { factsOf } from './lib/facts.mjs';

main((words) => {
  const options = readArgs(words);
  const map = mapsOf(options.root).find((each) => each.feature === options.rest[0]);
  if (!map || options.rest.length !== 1) throw new Error('usage: lock.mjs <feature>, a folder of docs/spec with a map.md');
  const { functions } = factsOf(sourceOf(options));
  const lines = [];
  const unfound = [];
  for (const [name, at] of namedFunctions(map)) {
    const found = functions.get(name) ?? [];
    if (found.length === 1) lines.push(`${name} ${found[0].print}\n`);
    else unfound.push(`${map.path}:${at[0]}: function \`${name}\` ${found.length ? 'is ambiguous' : 'does not exist'}`);
  }
  if (unfound.length) throw new Error(`${unfound.join('\n')}\nno lock was written`);
  writeFileSync(join(options.root, lockPath(map.feature)), lines.sort().join(''));
  process.stdout.write(`lock: ${lines.length} functions in ${lockPath(map.feature)}\n`);
});
