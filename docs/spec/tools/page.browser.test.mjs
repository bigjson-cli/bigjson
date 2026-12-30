// What the page does when it is used. Without a browser on this machine, these are skipped.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
let browser = null;
let root = null;
let why = '';

before(async () => {
  try {
    browser = await createRequire(import.meta.url)('playwright').chromium.launch();
  } catch (error) {
    why = `no browser: ${error.message.split('\n')[0]}`;
    return;
  }
  root = mkdtempSync(join(tmpdir(), 'lamps-page-'));
  cpSync(join(here, 'fixture'), root, { recursive: true });
  const flow = join(root, 'docs/flows/lamp.json');
  // A long way down: from the first step to the last.
  writeFileSync(flow, readFileSync(flow, 'utf8').replace('"edges": [', '"edges": [ { "from": "start", "to": "broken", "label": "Dropped" },'));
  const made = spawnSync(process.execPath, [join(here, 'page.mjs'), '--root', root], { encoding: 'utf8', timeout: 30_000 });
  assert.equal(made.status, 0, made.stderr);
});

after(async () => {
  await browser?.close();
  if (root) rmSync(root, { recursive: true, force: true });
});

/** One page at a time, at the given size. */
function used(name, size, run) {
  test(name, { timeout: 30_000 }, async (t) => {
    if (!browser) return t.skip(why);
    const page = await browser.newPage({ viewport: size });
    page.setDefaultTimeout(5_000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    try {
      await page.goto(pathToFileURL(join(root, 'docs/flows/index.html')).href);
      await run(page);
      assert.deepEqual(errors, []);
    } finally {
      await page.close();
    }
  });
}

const WIDE = { width: 1440, height: 900 };
const dimmed = (page, selector) => page.$$eval(`${selector}.dim`, (all) => all.map((e) => e.dataset.node ?? `${e.dataset.from}>${e.dataset.to}`).sort());
const title = (page) => page.locator('.details h2').textContent();

used('an open step keeps its lines and neighbours, the rest is dimmed, until Esc', WIDE, async (page) => {
  await page.locator('.node[data-node="off"]').click();
  assert.deepEqual(await dimmed(page, '.step'), ['broken', 'old']);
  assert.ok((await dimmed(page, '.edge')).includes('on>old'));
  assert.ok(!(await dimmed(page, '.edge')).includes('off>on'));
  assert.ok((await dimmed(page, '.stub')).includes('old>on'));
  assert.ok(!(await dimmed(page, '.stub')).includes('on>off'));
  await page.keyboard.press('Escape');
  assert.deepEqual(await dimmed(page, '.step'), []);
  assert.ok(await page.locator('.details').isHidden());
});

used('a click beside an open step ends it, a click in its panel does not', WIDE, async (page) => {
  await page.locator('.node[data-node="off"]').click();
  await page.locator('.details p').first().click();
  assert.ok(await page.locator('.details').isVisible());
  await page.locator('.chart').click({ position: { x: 8, y: 8 } });
  assert.ok(await page.locator('.details').isHidden());
  assert.deepEqual(await dimmed(page, '.step'), []);
});

used('a stub, the count and the buttons of the panel open the other step, also by keys', WIDE, async (page) => {
  await page.locator('.stub[data-to="off"]').focus();
  await page.keyboard.press('Enter');
  assert.equal(await title(page), 'Off');
  await page.locator('.come[data-node="broken"]').click();
  assert.equal(await title(page), 'Broken');
  await page.locator('.details .goto[data-goto="old"]').focus();
  await page.keyboard.press('Enter');
  assert.equal(await title(page), 'Is the bulb old?');
});

used('a step that is opened from afar comes into view', { width: 900, height: 420 }, async (page) => {
  await page.locator('.stub[data-to="broken"]').click();
  const [card, chart] = await Promise.all([page.locator('.step[data-node="broken"]').boundingBox(), page.locator('.chart').boundingBox()]);
  assert.ok(card.y >= chart.y - 1 && card.y + card.height <= chart.y + chart.height + 1, 'the card is in the frame');
});

used('it opens readable at the start, and the whole flow fits its frame', { width: 390, height: 500 }, async (page) => {
  const sizes = () => page.$eval('.chart', (chart) => ({ all: chart.scrollHeight, seen: chart.clientHeight, scale: chart.querySelector('svg').clientWidth / chart.querySelector('svg').viewBox.baseVal.width }));
  const first = await sizes();
  assert.equal(first.scale, 1);
  assert.ok(first.all > first.seen);
  await page.getByRole('button', { name: 'Whole flow' }).click();
  const whole = await sizes();
  assert.ok(whole.scale < 1);
  assert.ok(whole.all <= whole.seen + 1, 'nothing is left to scroll to');
  assert.equal(await page.getByRole('button', { name: 'Whole flow' }).getAttribute('aria-pressed'), 'true');
  await page.getByRole('button', { name: 'Readable size' }).click();
  assert.equal((await sizes()).scale, 1);
});

used('a step that is clicked at the edge of the frame comes whole into view', { width: 900, height: 420 }, async (page) => {
  // Only the upper part of the card is in the frame.
  await page.$eval('.chart', (chart) => {
    const card = chart.querySelector('.step[data-node="on"] .card').getBoundingClientRect();
    chart.scrollBy(0, card.top + 30 - (chart.getBoundingClientRect().top + chart.clientHeight));
  });
  const at = await page.locator('.step[data-node="on"] .card').boundingBox();
  await page.mouse.click(at.x + at.width / 2, at.y + 12);
  assert.equal(await title(page), 'On');
  const [card, chart] = await Promise.all([page.locator('.step[data-node="on"] .card').boundingBox(), page.locator('.chart').boundingBox()]);
  assert.ok(card.y >= chart.y - 1 && card.y + card.height <= chart.y + chart.height + 1, 'the card is in the frame');
});
