// Looks at a page with axe-core. For the end-to-end tests alone: it is not in the build.
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import type { Page } from '@playwright/test';
import type * as Axe from 'axe-core';

export interface Finding {
  /** The name of the rule, such as `button-name`. */
  rule: string;
  /** The element, as a selector. One inside a shadow root has ` >>> ` between the two. */
  where: string;
  /** What is wrong with it, on one line. */
  what: string;
}

// WCAG 2.2 has no tag for level A in axe-core: it has no such rule.
const TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'];

const source = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8');

/**
 * What axe-core finds on the page as it is: WCAG 2.0 and 2.1 A and AA, 2.2 AA, and its
 * best practices. It is put in with `page.evaluate`, which the security policy of the
 * page does not see, so the policy stays on.
 *
 * With a modal dialog open, axe cannot tell the colours behind it: contrast is then the
 * business of `test/contrast.test.ts`. In general it tells only what it is sure of.
 */
export async function findings(page: Page): Promise<Finding[]> {
  // Until the page is loaded again, one is enough. The code has a value that cannot leave the page.
  if (!(await page.evaluate(() => 'axe' in window))) await page.evaluate(`${source}\n;undefined`);
  const results = await page.evaluate((tags) => {
    const { axe } = window as unknown as { axe: typeof Axe };
    return axe.run(document, { runOnly: { type: 'tag', values: tags }, resultTypes: ['violations'] });
  }, TAGS);
  return results.violations.flatMap(({ id, nodes }) =>
    nodes.map(({ target, failureSummary, html }) => ({
      rule: id,
      where: target.map((part) => [part].flat().join(' >>> ')).join(' in '),
      what: (failureSummary ?? html).replace(/\s+/g, ' ').trim(),
    })),
  );
}
