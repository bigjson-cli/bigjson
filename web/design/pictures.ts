// `npm run pictures` takes the two pictures of the README, `docs/images/view-{light,dark}.png`, from
// the real program with generated records. It needs the release build of the program and of
// `xtask`; see `docs/contributing.md`. Two runs on one computer write the same bytes.
import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type Page } from '@playwright/test';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
const EXE = process.platform === 'win32' ? '.exe' : '';
const PROGRAM = process.env.BIGJSON_BIN ?? join(ROOT, 'target/release', `bigjson${EXE}`);
const XTASK = join(ROOT, 'target/release', `xtask${EXE}`);
const FILTER = 'level == "error" and latency_ms > 500';
/** So long anything here may take, in milliseconds. */
const PATIENCE = 60_000;

/** The program with the file of `folder` open, and the link that it prints. */
async function start(folder: string, data: string): Promise<{ link: string; end: () => void }> {
  const child = spawn(PROGRAM, ['--no-open', 'events.jsonl'], {
    cwd: folder,
    env: { ...process.env, BIGJSON_DATA_DIR: data },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  const end = () => void child.kill();
  const link = await new Promise<string>((resolve, reject) => {
    const late = setTimeout(() => reject(new Error('the program printed no link')), PATIENCE);
    child.once('error', reject);
    child.once('exit', (code) => reject(new Error(`the program ended with ${code}`)));
    child.stdout.on('data', (part: Buffer) => {
      const found = /http:\/\/\S+/.exec(part.toString());
      if (!found) return;
      clearTimeout(late);
      resolve(found[0]);
    });
  }).catch((error: unknown) => {
    end();
    throw error;
  });
  return { link, end };
}

/** The page with the filter applied and counted, and nothing that moves. */
async function show(page: Page, link: string): Promise<void> {
  await page.goto(link);
  await page.locator('#viewport [role=listitem]').first().waitFor();
  await page.locator('#filter-button').click();
  await page.getByRole('tab', { name: 'Code' }).click();
  await page.getByRole('textbox', { name: 'Filter as code' }).fill(FILTER);
  await page.getByRole('button', { name: /^Apply/ }).click();
  await page.locator('#st-records').waitFor();
  await page.getByText(/counted in/).waitFor();
  await page.getByText('indexed', { exact: true }).waitFor();
  await page.evaluate(async () => {
    await document.fonts.ready;
    (document.activeElement as HTMLElement | null)?.blur();
  });
  await page.mouse.move(999, 559);
}

/** How long the count took differs from run to run: the picture always says the same. */
async function still(page: Page): Promise<void> {
  await page.evaluate(() => {
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const text = node.textContent ?? '';
      const fixed = text.replace(/counted in [\d.,]+ (m?s)/, 'counted in 0.0 s');
      if (fixed !== text) node.textContent = fixed;
    }
  });
}

/** A screenshot once two in a row are the same: the marks beside the scrollbar come late. */
async function settled(page: Page): Promise<Buffer> {
  const until = Date.now() + PATIENCE;
  let last: Buffer = Buffer.alloc(0);
  while (Date.now() < until) {
    await page.waitForTimeout(500);
    await still(page);
    const next = await page.screenshot({ animations: 'disabled', caret: 'hide' });
    if (next.equals(last)) return next;
    last = next;
  }
  throw new Error('the page does not come to rest');
}

// ----------------------------------------------------------------------- the run

const folder = mkdtempSync(join(tmpdir(), 'bigjson-pictures-'));
try {
  execFileSync(XTASK, ['gen', '--records', '20000', '--out', 'events.jsonl'], { cwd: folder });
  const executablePath = process.env.BIGJSON_CHROMIUM;
  const browser = await chromium.launch(executablePath ? { executablePath } : {});
  try {
    for (const colorScheme of ['light', 'dark'] as const) {
      // A program of its own for each, so that neither sees what the other has done.
      const program = await start(folder, join(folder, `data-${colorScheme}`));
      try {
        const context = await browser.newContext({
          viewport: { width: 1000, height: 560 },
          deviceScaleFactor: 2,
          colorScheme,
          reducedMotion: 'reduce',
          locale: 'en-US',
          timezoneId: 'UTC',
        });
        const page = await context.newPage();
        page.setDefaultTimeout(PATIENCE);
        await show(page, program.link);
        const taken = await settled(page);
        // No picture names a folder of the computer that took it.
        if ((await page.locator('body').innerText()).includes(folder)) {
          throw new Error('the page shows the folder of the file');
        }
        writeFileSync(join(ROOT, 'docs/images', `view-${colorScheme}.png`), taken);
        await context.close();
      } finally {
        program.end();
      }
    }
  } finally {
    await browser.close();
  }
} finally {
  rmSync(folder, { recursive: true, force: true });
}
