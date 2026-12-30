// The designed screens are what the page shows. When a screen has changed on purpose,
// `npm run design -- -u` takes it again. See `design/README.md`.
import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { serialize } from './serialize.ts';
import { show } from './steps.ts';

type Section = {
  section: string;
  screens: { name: string; title: string; width?: number; height?: number }[];
};

const LIST = new URL('../../design/screens/screens.json', import.meta.url);
const sections: Section[] = JSON.parse(readFileSync(LIST, 'utf8'));

for (const { section, screens } of sections) {
  for (const { name, title, width = 1280, height = 800 } of screens) {
    test.describe(section, () => {
      test.use({ viewport: { width, height } });

      test(`${name}: ${title}`, async ({ page }) => {
        const errors: string[] = [];
        page.on('pageerror', (error) => errors.push(error.message));
        await show(page, name);
        const body = await page.evaluate(serialize);
        const pageClass = await page.evaluate(() => document.body.className);
        const style = section.endsWith('filter popup') ? 'FilterPopup.css' : 'screens.css';
        expect(errors).toEqual([]);
        expect(documentOf({ title, style, width, height, pageClass, body })).toMatchSnapshot(`${name}.html`);
      });
    });
  }
}

type Shown = { title: string; style: string; width: number; height: number; pageClass: string; body: string };

function documentOf({ title, style, width, height, pageClass, body }: Shown): string {
  const box = ['bj', pageClass].filter(Boolean).join(' ');
  return `<!doctype html>
<html lang="en" data-theme="dark">
<head>
<meta charset="utf-8">
<title>${title}</title>
<link rel="stylesheet" href="${style}">
<script src="../theme.js"></script>
</head>
<body>
<div class="${box}" style="width: ${width}px; height: ${height}px">
${body}
</div>
</body>
</html>
`;
}
