import { expect, it } from 'vitest';
import names from '../../npm/names.json';
import { START_COMMAND } from '../src/banner.ts';

it('the start command names the package', () => {
  expect(START_COMMAND).toBe(`npx ${names.package}`);
});
