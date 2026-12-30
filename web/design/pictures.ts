// `npm run pictures` takes the two pictures of the README, `docs/images/view-{light,dark}.png`, from
// the real program with generated records. It needs the release build of the program and of
// `xtask`; see `docs/contributing.md`. Two runs on one computer write the same bytes.
import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crc32, deflateSync, inflateSync } from 'node:zlib';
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

// ------------------------------------------------------------------ a small file

/** The pixels of a PNG of a screenshot: 8 bits, RGB or RGBA, not interlaced. */
function pixels(png: Buffer): { width: number; height: number; colors: Int32Array } {
  const [width, height] = [png.readUInt32BE(16), png.readUInt32BE(20)];
  const [depth, kind, interlace] = [png[24], png[25], png[28]];
  if (depth !== 8 || (kind !== 2 && kind !== 6) || interlace !== 0) {
    throw new Error(`a screenshot of another form: ${depth}, ${kind}, ${interlace}`);
  }
  const parts: Buffer[] = [];
  for (let at = 8; at < png.length; at += png.readUInt32BE(at) + 12) {
    if (png.toString('latin1', at + 4, at + 8) === 'IDAT') {
      parts.push(png.subarray(at + 8, at + 8 + png.readUInt32BE(at)));
    }
  }
  const bytes = kind === 2 ? 3 : 4;
  const line = width * bytes;
  const data = inflateSync(Buffer.concat(parts));
  const raw = Buffer.alloc(line * height);
  for (let y = 0; y < height; y += 1) {
    const filter = data[y * (line + 1)] as number;
    for (let x = 0; x < line; x += 1) {
      const at = y * line + x;
      const left = x >= bytes ? (raw[at - bytes] as number) : 0;
      const up = y > 0 ? (raw[at - line] as number) : 0;
      const corner = x >= bytes && y > 0 ? (raw[at - line - bytes] as number) : 0;
      const guess = left + up - corner;
      const [dl, du, dc] = [Math.abs(guess - left), Math.abs(guess - up), Math.abs(guess - corner)];
      const nearest = dl <= du && dl <= dc ? left : du <= dc ? up : corner;
      const add = [0, left, up, (left + up) >> 1, nearest][filter] as number;
      raw[at] = ((data[y * (line + 1) + 1 + x] as number) + add) & 255;
    }
  }
  const colors = new Int32Array(width * height);
  for (let i = 0; i < colors.length; i += 1) {
    colors[i] = raw.readUIntBE(i * bytes, 3);
  }
  return { width, height, colors };
}

const distance = (a: number, b: number) =>
  ((a >> 16) - (b >> 16)) ** 2 + (((a >> 8) & 255) - ((b >> 8) & 255)) ** 2 + ((a & 255) - (b & 255)) ** 2;

/**
 * The same picture with 256 colors at most, which are colors of the page: the most frequent ones,
 * of which none is almost another. So the flat colors stay as they are.
 */
function small(png: Buffer): Buffer {
  const { width, height, colors } = pixels(png);
  const counts = new Map<number, number>();
  for (const color of colors) counts.set(color, (counts.get(color) ?? 0) + 1);
  const frequent = [...counts].sort(([a, m], [b, n]) => n - m || a - b).map(([color]) => color);
  const palette: number[] = [];
  for (const apart of [48, 0]) {
    for (const color of frequent) {
      if (palette.length === 256) break;
      if (palette.every((other) => distance(color, other) > apart)) palette.push(color);
    }
  }
  const places = new Map<number, number>();
  const placeOf = (color: number): number => {
    let place = places.get(color);
    if (place === undefined) {
      place = 0;
      for (let i = 1; i < palette.length; i += 1) {
        if (distance(color, palette[i] as number) < distance(color, palette[place] as number)) place = i;
      }
      places.set(color, place);
    }
    return place;
  };
  const lines = Buffer.alloc((width + 1) * height);
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      lines[y * (width + 1) + 1 + x] = placeOf(colors[y * width + x] as number);
    }
  }
  const chunk = (name: string, data: Buffer): Buffer => {
    const out = Buffer.alloc(data.length + 12);
    out.writeUInt32BE(data.length, 0);
    out.write(name, 4, 'latin1');
    data.copy(out, 8);
    out.writeUInt32BE(crc32(out.subarray(4, data.length + 8)), data.length + 8);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 3, 0, 0, 0], 8);
  const table = Buffer.alloc(palette.length * 3);
  palette.forEach((color, i) => void table.writeUIntBE(color, i * 3, 3));
  return Buffer.concat([
    png.subarray(0, 8),
    chunk('IHDR', head),
    chunk('PLTE', table),
    chunk('IDAT', deflateSync(lines, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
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
        writeFileSync(join(ROOT, 'docs/images', `view-${colorScheme}.png`), small(taken));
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
