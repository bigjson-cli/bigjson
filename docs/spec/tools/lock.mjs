// Writes a lock. Of a map: the fingerprint of each function that it names. Of a flow: what
// each picture that is named can show, so it is run only for pictures that were looked at.
// node docs/spec/tools/lock.mjs <feature> [--ref <commit>] [--root <folder>]
// node docs/spec/tools/lock.mjs <flow> <picture> … [--ref <commit>] [--root <folder>]
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { main, readArgs, sourceOf } from './lib/args.mjs';
import { flowsOf, lockPath, mapsOf, namedFunctions } from './lib/data.mjs';
import { factsOf } from './lib/facts.mjs';
import { pictureLockPath, picturesOf, readLock } from './lib/pictures.mjs';

const USAGE = 'usage: lock.mjs <feature>, a folder of docs/spec with a map.md, or lock.mjs <flow> <picture> …';

function lockPictures(options, flow, maps) {
  const named = options.rest.slice(1).map((path) => basename(path));
  if (!named.length) throw new Error(`name the pictures that you looked at: lock.mjs ${flow.file} <picture> …`);
  const pictures = picturesOf(flow.data, maps, factsOf(sourceOf(options)));
  const unknown = named.filter((picture) => !pictures.has(picture));
  if (unknown.length) throw new Error(`no node of this flow has the picture ${unknown.join(', ')}; no lock was written`);
  const path = join(options.root, pictureLockPath(flow.file));
  const locked = readLock(existsSync(path) ? readFileSync(path, 'utf8') : '');
  const lines = [];
  for (const [picture, { items }] of pictures) {
    const kept = named.includes(picture) ? items : locked.get(picture)?.items;
    for (const [key, print] of kept ?? []) lines.push(`${picture} ${key} ${print}\n`);
    if (named.includes(picture) && !items.size) process.stdout.write(`lock: ${picture} belongs to no step, so nothing watches it\n`);
  }
  writeFileSync(path, lines.sort().join(''));
  process.stdout.write(`lock: ${named.join(', ')} in ${pictureLockPath(flow.file)}\n`);
}

main((words) => {
  const options = readArgs(words);
  const maps = mapsOf(options.root);
  // A flow can have the name of a feature. Only a flow has pictures.
  const map = options.rest.length === 1 && maps.find((each) => each.feature === options.rest[0]);
  if (!map) {
    const flow = flowsOf(options.root).find((each) => each.file === options.rest[0] && each.data);
    if (!flow) throw new Error(USAGE);
    return lockPictures(options, flow, maps);
  }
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
