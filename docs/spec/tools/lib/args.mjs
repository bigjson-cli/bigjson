// The words of a tool's command line: `--root <folder>`, `--ref <commit>`, `--single <file>`.
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { diskSource, gitSource } from './source.mjs';

export function readArgs(words, known = ['--root', '--ref']) {
  const options = { root: resolve(dirname(fileURLToPath(import.meta.url)), '../../../..'), rest: [] };
  for (let i = 0; i < words.length; i++) {
    if (known.includes(words[i])) {
      if (words[i + 1] === undefined) throw new Error(`${words[i]} wants a value`);
      options[words[i].slice(2)] = words[++i];
    } else if (words[i].startsWith('--')) throw new Error(`there is no option ${words[i]}`);
    else options.rest.push(words[i]);
  }
  options.root = resolve(options.root);
  return options;
}

export const sourceOf = ({ root, ref }) => (ref === undefined ? diskSource(root) : gitSource(root, ref));

/** Ends the tool with the message of a failure, and with no trace. */
export function main(run) {
  try {
    process.exitCode = run(process.argv.slice(2)) ?? 0;
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exitCode = 1;
  }
}
