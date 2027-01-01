// The JSON editor and Rename in a browser, on the demo page. The page is served by Vite
// from the sources, with a demo server of which the test holds a second connection: that is
// the other tab, and the way to break the connection.
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { createServer, type ViteDevServer } from 'vite';
import { expect, ONLY_CURRENT, rows, test } from './page.ts';

let vite: ViteDevServer;
let url: string;

test.beforeAll(async () => {
  const root = fileURLToPath(new URL('..', import.meta.url));
  vite = await createServer({ root, logLevel: 'silent', server: { port: 0, host: '127.0.0.1' } });
  await vite.listen();
  url = `${vite.resolvedUrls?.local[0]}demo.html`;
});

test.afterAll(async () => {
  await vite.close();
});

/** In the place of `src/demo/main.ts`. */
const MAIN = `
import { startApp } from '/src/app.ts';
import { boot } from '/src/boot.ts';
import { demoBackend } from '/src/demo/backend.ts';
import { DemoServer } from '/src/demo/server.ts';
import { createDemoTransport } from '/src/demo/transport.ts';

const sample = (name, texts) => ({
  dir: '/', name, kind: 'jsonl', sizeLabel: '',
  content: { count: texts.length, recordBytes: 200, make: (index) => ({ text: texts[index], valid: true }) },
});
const texts = ['{"level":"error","n":12}', ...Array.from({ length: 99 }, (_, n) => '{"n":' + n + '}')];
const server = new DemoServer({ samples: [sample('a.jsonl', texts), sample('b.jsonl', ['{"other":1}']), sample('c.jsonl', ['{"a":1,"b":2,"a":3}'])], sessions: [] });
const backend = demoBackend(server);
let transport;
const connect = backend.connect.bind(backend);
backend.connect = () => (transport = connect());
const other = createDemoTransport(server);
let id = 0;
window.otherTab = (op, fields) =>
  new Promise((resolve, reject) => {
    const own = ++id;
    const stop = other.onMessage((message) => {
      if (message.re !== own) return;
      stop();
      if (message.ev === 'error') reject(new Error(message.message));
      else resolve(message);
    });
    other.send({ id: own, op, ...fields });
  });
window.breakConnection = () => transport.close();
boot();
startApp(document.body, backend);
`;

interface Window_ {
  otherTab(op: string, fields: object): Promise<{ records?: unknown }>;
  breakConnection(): void;
}

const other = (page: Page, op: string, fields: object): Promise<unknown> =>
  page.evaluate(([op, fields]) => (window as unknown as Window_).otherTab(op as string, fields as object), [
    op,
    fields,
  ] as const);

const area = (page: Page) => page.getByRole('textbox', { name: 'Record as JSON' });
const more = (page: Page) =>
  page.getByRole('region', { name: 'Records' }).getByRole('button', { name: 'More' });
const first = (page: Page) => rows(page).first().locator('.code');

async function openDemo(page: Page): Promise<void> {
  await page.route('**/src/demo/main.ts*', (route) =>
    route.fulfill({ contentType: 'text/javascript', body: MAIN }),
  );
  await page.goto(url);
  await expect(first(page)).toContainText('level');
}

/** `Enter` on the line of the first record. */
async function edit(page: Page): Promise<void> {
  await first(page).click({ ...ONLY_CURRENT, position: { x: 2, y: 8 } });
  await page.keyboard.press('Enter');
  await expect(area(page)).toBeFocused();
}

test('a record is edited, a draft stays, a new one is written', async ({ page }) => {
  await openDemo(page);
  await edit(page);
  await expect(area(page)).toHaveValue('{\n  "level": "error",\n  "n": 12\n}');
  const draft = '{\n  "level": "warn",\n  "n": 12\n}';
  await area(page).fill(draft);

  // Another file and back.
  await page
    .getByRole('button', { name: /b\.jsonl/ })
    .first()
    .click();
  await expect(area(page)).toHaveCount(0);
  await page
    .getByRole('button', { name: /a\.jsonl/ })
    .first()
    .click();
  await expect(area(page)).toHaveValue(draft);

  // Another tab saves, and the connection breaks and comes back.
  const file = 1;
  await other(page, 'change.add', {
    file,
    change: { kind: 'insert', after: null, container: [], text: '{"new":1}' },
  });
  await other(page, 'save', { file });
  await expect(area(page)).toHaveValue(draft);
  await page.evaluate(() => (window as unknown as Window_).breakConnection());
  await expect(area(page)).toHaveValue(draft);
  await expect(page.locator('#viewport .flow:not(.waiting) .row').first()).toBeVisible();

  // Until the connection is back, `Apply` is refused and the draft stays.
  await expect(async () => {
    if ((await area(page).count()) > 0) await area(page).press('Control+Enter', { timeout: 1_000 });
    await expect(area(page)).toHaveCount(0, { timeout: 1_000 });
  }).toPass();
  await expect(page.locator('#viewport')).toBeFocused();
  const warned = rows(page).filter({ hasText: '"warn"' });
  await expect(warned).toHaveClass(/current/);

  // A new record below the current one.
  await warned.hover();
  await more(page).click();
  await page.getByRole('menuitem', { name: 'Insert record below' }).click();
  await expect(area(page)).toHaveValue('{\n  \n}');
  await page.keyboard.type('"added": true');
  await page.getByRole('button', { name: 'Apply' }).click();
  await expect(page.locator('#viewport .row.current .code')).toContainText('added');
});

test('a key gets a new name', async ({ page }) => {
  await openDemo(page);
  await first(page).click({ ...ONLY_CURRENT, position: { x: 2, y: 8 } });
  await page.keyboard.press('ArrowRight');
  await rows(page).nth(2).hover();
  await more(page).click();
  await page.getByRole('menuitem', { name: 'Rename key…' }).click();
  const field = page.getByRole('textbox', { name: 'New key' });
  await expect(field).toBeFocused();
  await field.fill('level');
  await field.press('Enter');
  await expect(page.locator('.popover')).toContainText('This object has this key already');
  await field.fill('count');
  await field.press('Enter');
  await expect(field).toHaveCount(0);
  await expect(rows(page).nth(2).locator('.code')).toContainText('"count": 12');
  await expect(page.locator('#viewport')).toBeFocused();
});

test('of two keys with one name the one of the line gets the new name', async ({ page }) => {
  await openDemo(page);
  await page
    .getByRole('button', { name: /c\.jsonl/ })
    .first()
    .click();
  await expect(first(page)).toContainText('"a":1');
  // The whole name counts, on one line, too: the second one is picked there.
  await first(page).locator(`[data-path='["a"]']`).nth(1).click(ONLY_CURRENT);
  await more(page).click();
  await page.getByRole('menuitem', { name: 'Rename key…' }).click();
  await page.getByRole('textbox', { name: 'New key' }).fill('c');
  await page.keyboard.press('Enter');
  await expect(first(page)).toContainText('{"a":1,"b":2,"c":3}');
  // And the first one on a line of its own, now that `a` is there once.
  await first(page).click({ ...ONLY_CURRENT, position: { x: 2, y: 8 } });
  await page.keyboard.press('ArrowRight');
  await rows(page).nth(1).hover();
  await more(page).click();
  await page.getByRole('menuitem', { name: 'Rename key…' }).click();
  await page.getByRole('textbox', { name: 'New key' }).fill('d');
  await page.keyboard.press('Enter');
  await expect(rows(page).nth(1).locator('.code')).toContainText('"d": 1');
  await expect(rows(page).nth(3).locator('.code')).toContainText('"c": 3');
});

test('in a low window `Apply` and the cursor can be seen', async ({ page }) => {
  // As a window of 1280 × 720 at 200 %.
  await page.setViewportSize({ width: 640, height: 360 });
  await openDemo(page);
  await edit(page);
  await area(page).fill(`[\n${'  1,\n'.repeat(40)}  2\n]`);
  await area(page).press('Control+End');
  await page.keyboard.type(' ');
  const view = page.locator('#viewport');
  const inView = async (locator: ReturnType<Page['locator']>) => {
    const [outer, inner] = [await view.boundingBox(), await locator.boundingBox()];
    if (!outer || !inner) return false;
    return inner.y >= outer.y && inner.y + inner.height <= outer.y + outer.height;
  };
  // The text area is on the screen as a whole, and scrolled to its end, where the cursor is.
  await expect.poll(() => inView(area(page))).toBe(true);
  const below = await area(page).evaluate((el: HTMLTextAreaElement) => {
    return el.scrollHeight - el.clientHeight - el.scrollTop;
  });
  // Less than a part of a line is missing below it.
  expect(below).toBeLessThan(6);
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  const apply = page.getByRole('button', { name: 'Apply' });
  await expect(apply).toBeFocused();
  await expect.poll(() => inView(apply)).toBe(true);
});
