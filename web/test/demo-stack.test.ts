// A condition of 200 levels is read and tested with little stack, also while nothing is
// compiled yet. The stack of a browser is about a megabyte, and the query around the
// condition takes its own share.
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { expect, it } from 'vitest';

const SCRIPT = `
const { compile } = await import('./src/demo/evaluate.ts');
const nested = (open, inner, close) => open.repeat(200) + inner + close.repeat(200);
for (const text of [nested('(', 'a', ')'), nested('any(a, ', 'b', ')'), nested('len(', 'a', ')')]) {
  compile(text).test({ state: 'valid', value: { a: 'x' }, line: 1, bytes: 1, raw: '{"a":"x"}' });
}
process.stdout.write('read');
`;

it('of two hundred levels takes less than 400 KB', () => {
  const flags = ['--stack-size=400', '--no-turbofan', '--no-sparkplug', '--no-maglev'];
  const out = execFileSync(
    process.execPath,
    [...flags, '--experimental-strip-types', '--input-type=module', '--eval', SCRIPT],
    { cwd: fileURLToPath(new URL('..', import.meta.url)), encoding: 'utf8', timeout: 60_000 },
  );
  expect(out).toBe('read');
}, 90_000);
