// Takes the pictures of the flow "Life of a session" from the real program, with made-up data.
//
//   (cd web && npm ci && npm run build) && cargo build --release -p bigjson
//   node docs/spec/tools/pictures-session.mjs [name of a picture …]
//
// BIGJSON_BIN       the program, else target/release/bigjson
// BIGJSON_CHROMIUM  the browser, else the one that Playwright knows
// PICTURES_ROOT     a folder that must not exist: its paths are on the pictures. Else /data/demo
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const repository = fileURLToPath(new URL('../../..', import.meta.url));
const { chromium } = load('playwright');
const PROGRAM = process.env.BIGJSON_BIN ?? join(repository, 'target', 'release', 'bigjson');
const ROOT = process.env.PICTURES_ROOT ?? '/data/demo';
const PICTURES = join(repository, 'docs', 'flows', 'pictures');
const MOST_BYTES = 195_000;
/** Large enough that an export of it runs for some seconds. */
const LARGE_BYTES = 400 * 1024 * 1024;

/** From the packages of `web/`, else from the place where Node looks. */
function load(name) {
  for (const from of [join(repository, 'web', 'package.json'), import.meta.url]) {
    try {
      return createRequire(from)(name);
    } catch {
      // The next place.
    }
  }
  throw new Error(`No package ${name}`);
}

// ------------------------------------------------------------------ the program

const running = new Set();
process.on('exit', () => {
  for (const child of running) child.kill('SIGKILL');
});

/** Starts bigjson and waits for its link. */
async function start(folder, args, { piped = false } = {}) {
  const child = spawn(PROGRAM, ['--no-open', '--port', '0', ...args], {
    cwd: join(ROOT, 'logs'),
    env: { ...process.env, BIGJSON_DATA_DIR: join(ROOT, folder) },
    stdio: [piped ? 'pipe' : 'ignore', 'pipe', 'pipe'],
  });
  running.add(child);
  const ended = once(child, 'close').then(([code]) => {
    running.delete(child);
    return code;
  });
  let said = '';
  const link = new Promise((resolve) => {
    const read = (chunk) => {
      said += chunk;
      const found = /^(http:\/\/\S+\?t=\S+)$/m.exec(said)?.[1];
      if (found) resolve(found);
    };
    child.stdout.on('data', read);
    child.stderr.on('data', read);
  });
  const url = await Promise.race([
    link,
    ended.then((code) => {
      throw new Error(`bigjson ended with ${code}:\n${said}`);
    }),
  ]);
  return {
    url,
    input: child.stdin,
    stop: () => {
      // A signal of the system: Ctrl+C would ask first while a change is pending.
      child.kill('SIGTERM');
      return ended;
    },
  };
}

// ---------------------------------------------------------------- made-up data

const LEVELS = ['info', 'info', 'warn', 'info', 'error'];
const ROUTES = ['/orders', '/users', '/prices', '/search'];
const event = (n) =>
  JSON.stringify({
    time: `2026-03-${String((n % 28) + 1).padStart(2, '0')}T08:${String(n % 60).padStart(2, '0')}:00Z`,
    level: LEVELS[n % LEVELS.length],
    route: ROUTES[n % ROUTES.length],
    status: LEVELS[n % LEVELS.length] === 'error' ? 500 : 200,
    ms: (n * 37) % 900,
  });
const lines = (count, of) => `${Array.from({ length: count }, (_, at) => of(at + 1)).join('\n')}\n`;
const logs = (name) => join(ROOT, 'logs', name);

function writeFiles() {
  if (existsSync(ROOT))
    throw new Error(`${ROOT} exists: delete it, or name another folder with PICTURES_ROOT`);
  mkdirSync(join(ROOT, 'logs'), { recursive: true });
  mkdirSync(join(ROOT, 'archive'));
  writeFileSync(logs('events.jsonl'), lines(6, event));
  writeFileSync(
    logs('users.jsonl'),
    lines(8, (n) => JSON.stringify({ user: `user-${n}`, plan: n % 3 ? 'free' : 'team' })),
  );
  writeFileSync(
    logs('prices.jsonl'),
    lines(9, (n) => JSON.stringify({ sku: `sku-${n}`, price: (n * 7) % 100 })),
  );
  writeFileSync(logs('audit.jsonl'), lines(12, event));
}

function writeLarge() {
  const part = lines(20_000, event);
  const path = logs('large.jsonl');
  writeFileSync(path, '');
  while (statSync(path).size < LARGE_BYTES) writeFileSync(path, part, { flag: 'a' });
}

/** Makes a session from the command line, and ends. */
async function make(folder, name, ...files) {
  const program = await start(folder, ['--session', name, ...files.map(logs)]);
  await program.stop();
}

const sessions = (folder) => join(ROOT, folder, 'sessions');
const folderOf = (folder, name) => {
  const found = readdirSync(sessions(folder)).find((each) => {
    const state = readFileSync(join(sessions(folder), each, 'session.jsonl'), 'utf8').split('\n')[0];
    return state.includes(`"name":${JSON.stringify(name)}`);
  });
  if (!found) throw new Error(`No session ${name}`);
  return join(sessions(folder), found);
};

/** The four sessions of most pictures: three that can be read, and one that cannot. */
async function makeAll(folder) {
  await make(folder, 'broken import', 'prices.jsonl');
  await make(folder, 'old audit', 'audit.jsonl');
  await make(folder, 'march import', 'users.jsonl', 'prices.jsonl');
  await make(folder, 'api errors', 'events.jsonl', 'users.jsonl', 'prices.jsonl');
  writeFileSync(join(folderOf(folder, 'broken import'), 'session.jsonl'), '{"format":1,"name":"broken imp\n');
}

/** What is in the place of the file that is written first, so no state can be written. */
const block = (session) => join(session, 'session.jsonl.new', 'x');

// ------------------------------------------------------------------- the page

const browser = await chromium.launch(
  process.env.BIGJSON_CHROMIUM ? { executablePath: process.env.BIGJSON_CHROMIUM } : {},
);

async function open(program, prepare = async () => {}) {
  const context = await browser.newContext({
    viewport: { width: 1280, height: 800 },
    deviceScaleFactor: 1.5,
    colorScheme: 'dark',
    reducedMotion: 'reduce',
  });
  const page = await context.newPage();
  page.setDefaultTimeout(15_000);
  await prepare(page);
  await page.goto(program.url);
  await page.locator('#session-button').waitFor();
  return page;
}

const dialog = (page, name) => page.getByRole('dialog', { name });
const row = (page) => page.locator('#viewport .flow .row').first();

async function pick(page, label) {
  await page.locator('#session-button').click();
  await page.getByRole('menuitem', { name: label }).click();
}

/** The dialog of all sessions, with one of them selected. */
async function list(page, name) {
  await pick(page, 'All sessions…');
  const option = dialog(page, 'Sessions').getByRole('option').filter({ hasText: name });
  await option.click();
  return option;
}

const wanted = process.argv.slice(2);
const has = (...names) => wanted.length === 0 || names.some((name) => wanted.includes(name));

/** Waits until the fonts are there and nothing moves, then takes the picture. */
async function take(page, name) {
  if (!has(name)) return;
  // No row is under the pointer: it rests on the empty part of the bar at the bottom.
  await page.mouse.move(640, 790);
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((each) => Number.isFinite(each.effect?.getComputedTiming().endTime ?? 0))
        .map((each) => each.finished.catch(() => {})),
    ),
  );
  const shot = () => page.screenshot({ type: 'png', animations: 'disabled', caret: 'hide' });
  let last = await shot();
  for (let times = 0; times < 20; times += 1) {
    const next = await shot();
    if (next.equals(last)) break;
    last = next;
  }
  let kind = 'png';
  // A screen full of records is too much for a PNG.
  for (const quality of [80, 70, 60, 50]) {
    if (last.length <= MOST_BYTES) break;
    kind = 'jpg';
    last = await page.screenshot({ type: 'jpeg', quality, animations: 'disabled', caret: 'hide' });
  }
  if (last.length > MOST_BYTES) throw new Error(`${name} has ${last.length} bytes`);
  for (const other of ['png', 'jpg']) rmSync(join(PICTURES, `session-${name}.${other}`), { force: true });
  writeFileSync(join(PICTURES, `session-${name}.${kind}`), last);
  console.log(`session-${name}.${kind}`, last.length);
}

async function finish(page, program) {
  await page.context().close();
  await program.stop();
}

// ---------------------------------------------------------------- the pictures

async function lists() {
  await makeAll('lists');
  const other = await start('lists', ['--session', 'old audit']);
  const program = await start('lists', []);
  const page = await open(program);
  await page.locator('#go-on').getByText('Continue with').waitFor();
  await take(page, 'none');
  for (const [name, picture] of [
    ['march import', 'free'],
    ['old audit', 'elsewhere'],
    ['broken-import', 'damaged'],
  ]) {
    await list(page, name);
    await take(page, picture);
    await page.keyboard.press('Escape');
  }
  // What is wrong with a name.
  await pick(page, 'New session…');
  await dialog(page, 'New session').getByRole('textbox', { name: 'Name' }).fill('March Import');
  await page.keyboard.press('Enter');
  await dialog(page, 'New session').getByRole('alert').waitFor();
  await take(page, 'name-refused');
  await page.keyboard.press('Escape');
  // The question, and what is left.
  await list(page, 'march import');
  const names = await dialog(page, 'Sessions').getByRole('option').locator('.name').allTextContents();
  await dialog(page, 'Sessions')
    .getByRole('button', { name: 'More' })
    .nth(names.indexOf('march import'))
    .click();
  await page.getByRole('menuitem', { name: 'Delete…' }).click();
  await dialog(page, 'Delete march import?').waitFor();
  await take(page, 'delete');
  await dialog(page, 'Delete march import?').getByRole('button', { name: 'Delete' }).click();
  await page.locator('.toast').filter({ hasText: 'Deleted march import' }).waitFor();
  await dialog(page, 'Sessions')
    .getByRole('option')
    .filter({ hasText: 'march import' })
    .waitFor({ state: 'detached' });
  await take(page, 'deleted');
  await finish(page, program);
  await other.stop();
}

async function opened() {
  await makeAll('opened');
  const program = await start('opened', []);
  const held = { is: false, waiting: [] };
  const page = await open(program, (each) =>
    each.routeWebSocket(/\/ws$/, (socket) => {
      const server = socket.connectToServer();
      server.onMessage((message) => (held.is ? held.waiting.push(message) : socket.send(message)));
      held.release = () => {
        held.is = false;
        for (const message of held.waiting.splice(0)) socket.send(message);
      };
    }),
  );
  const start_ = page.locator('#go-on button').filter({ hasText: 'api errors' });
  await start_.waitFor();
  // The answer of the program is held back for as long as the picture needs.
  held.is = true;
  await start_.click();
  await page.locator('.opening-session').filter({ hasText: 'Opening api errors…' }).waitFor();
  await take(page, 'switch');
  held.release();
  await row(page).waitFor();
  await page.locator('#files .file').nth(2).waitFor();
  await page.locator('#session-button').click();
  await page.getByRole('menuitem', { name: 'Leave the session' }).waitFor();
  await take(page, 'open');
  await page.getByRole('menuitem', { name: 'New session…' }).click();
  await dialog(page, 'New session').waitFor();
  await take(page, 'new');
  await page.keyboard.press('Escape');
  if (has('not-saved', 'ask-unsaved')) {
    mkdirSync(block(folderOf('opened', 'api errors')), { recursive: true });
    await page.locator('#search').fill('sku-');
    await page.keyboard.press('Enter');
    // The filter goes into the state within some seconds.
    await page
      .locator('.toast')
      .filter({ hasText: 'The session cannot be saved' })
      .waitFor({ timeout: 20_000 });
    await take(page, 'not-saved');
    await pick(page, 'Leave the session');
    await dialog(page, 'The session cannot be saved').waitFor();
    await page.locator('.toast').waitFor({ state: 'detached', timeout: 20_000 });
    await take(page, 'ask-unsaved');
    rmSync(dirname(block(folderOf('opened', 'api errors'))), { recursive: true });
    await page.keyboard.press('Escape');
  }
  await program.stop();
  await page
    .locator('.banner.connection')
    .filter({ hasText: 'bigjson has stopped' })
    .waitFor({ timeout: 60_000 });
  // No ring around the button that opened the menu before.
  await page.evaluate(() => document.activeElement?.blur());
  await take(page, 'ended');
  await page.context().close();
}

async function files() {
  await make('files', 'api errors', 'events.jsonl', 'users.jsonl', 'prices.jsonl');
  // One is somewhere else now, and one is another file.
  renameSync(logs('prices.jsonl'), join(ROOT, 'archive', 'prices.jsonl'));
  writeFileSync(
    logs('events.jsonl'),
    lines(5, (n) => event(n + 7)),
  );
  writeFileSync(
    logs('users.jsonl'),
    lines(7, (n) => JSON.stringify({ user: `user-${n + 40}`, plan: 'team' })),
  );
  const program = await start('files', ['--session', 'api errors']);
  const page = await open(program);
  await page.locator('.banner.since').waitFor();
  await take(page, 'changed');
  await page.locator('.banner.since button').click();
  await page.locator('.missing-open').click();
  await page.getByRole('menuitem', { name: 'Find it…' }).waitFor();
  await take(page, 'missing');
  await finish(page, program);
  renameSync(join(ROOT, 'archive', 'prices.jsonl'), logs('prices.jsonl'));
  // Another user has another secret, and gets the folder as it is.
  mkdirSync(join(ROOT, 'shared'));
  cpSync(sessions('files'), sessions('shared'), { recursive: true });
  const theirs = await start('shared', ['--session', 'api errors']);
  const other = await open(theirs);
  await other.locator('.banner.held').waitFor();
  await take(other, 'held');
  await finish(other, theirs);
}

/** Changes one value of the first record, and waits until the change is pending. */
async function change(page) {
  await row(page).waitFor();
  await page.locator('#viewport .flow [data-path].n').first().dblclick();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type('12345');
  await page.keyboard.press('Enter');
  await page.getByRole('group', { name: 'Pending changes' }).waitFor();
}

async function changes() {
  await makeAll('changes');
  const program = await start('changes', ['--session', 'api errors']);
  const page = await open(program);
  await change(page);
  await pick(page, 'march import');
  await dialog(page, 'Discard the changes and switch?').waitFor();
  await take(page, 'ask-changes');
  await finish(page, program);

  if (!has('ask-saving')) return;
  if (!existsSync(logs('large.jsonl'))) writeLarge();
  const second = await start('changes', ['--session', 'large logs', logs('large.jsonl')]);
  // From the question on, nothing more of the program reaches the page: the save ends soon.
  let isHeld = false;
  const tab = await open(second, (each) =>
    each.routeWebSocket(/\/ws$/, (socket) => {
      socket.connectToServer().onMessage((message) => {
        if (!isHeld) socket.send(message);
      });
    }),
  );
  await change(tab);
  await tab.keyboard.press('ControlOrMeta+s');
  await pick(tab, 'march import');
  await dialog(tab, 'Stop the save and switch?').waitFor();
  isHeld = true;
  await take(tab, 'ask-saving');
  await finish(tab, second);
  // It has the change in it by now.
  rmSync(logs('large.jsonl'));
}

async function questions() {
  await makeAll('questions');
  // In a session, the copy of what is piped in stays; without one it is lost.
  const first = await start('questions', ['--session', 'live import', '--from-pipe'], { piped: true });
  first.input.write(lines(4, event));
  const live = await open(first);
  await live.locator('#files .file').filter({ hasText: 'stdin' }).waitFor();
  await pick(live, 'march import');
  await dialog(live, 'Switch anyway?').waitFor();
  await take(live, 'ask-input');
  await finish(live, first);

  const program = await start('questions', ['--from-pipe', logs('events.jsonl')], { piped: true });
  program.input.write(lines(4, event));
  const page = await open(program);
  await page.locator('#files .file').filter({ hasText: 'stdin' }).waitFor();
  await pick(page, 'Save as session…');
  await dialog(page, 'Save as session').getByRole('textbox', { name: 'Name' }).fill('from the pipe');
  await page.keyboard.press('Enter');
  await dialog(page, 'Save as session').getByText('Piped data is still arriving.').waitFor();
  await dialog(page, 'Save as session').getByRole('button', { name: 'Save without it' }).waitFor();
  await take(page, 'ask-pipe');
  await page.keyboard.press('Escape');
  program.input.end();
  await page.locator('#files .file').filter({ hasText: 'stdin' }).filter({ hasText: '4 records' }).waitFor();
  await pick(page, 'march import');
  await dialog(page, 'Switch anyway?').getByText('The piped data is in no session.').waitFor();
  await take(page, 'ask-piped');
  await finish(page, program);

  if (!has('ask-export')) return;
  if (!existsSync(logs('large.jsonl'))) writeLarge();
  const second = await start('questions', ['--session', 'large logs', logs('large.jsonl')]);
  const tab = await open(second);
  await row(tab).waitFor();
  // Another connection of the same page asks for the export.
  await tab.evaluate(
    () =>
      new Promise((done) => {
        const socket = new WebSocket(`ws://${location.host}/ws`);
        const send = (message) => socket.send(JSON.stringify(message));
        socket.onopen = () => send({ id: 1, op: 'hello' });
        socket.onmessage = ({ data }) => {
          const message = JSON.parse(data);
          if (message.re === 1) {
            send({ id: 2, op: 'view.open', file: message.files[0].id, container: [], spec: null });
          } else if (message.re === 2) {
            send({
              id: 3,
              op: 'export',
              view: message.view.id,
              format: 'jsonl',
              query: '$.map(r => ({ms: r.ms}))',
            });
            done();
          }
        };
      }),
  );
  await pick(tab, 'march import');
  await dialog(tab, 'Switch anyway?').waitFor();
  await take(tab, 'ask-export');
  await finish(tab, second);
}

mkdirSync(PICTURES, { recursive: true });
writeFiles();
try {
  if (has('none', 'free', 'elsewhere', 'damaged', 'name-refused', 'delete', 'deleted')) await lists();
  if (has('switch', 'open', 'new', 'not-saved', 'ask-unsaved', 'ended')) await opened();
  if (has('changed', 'missing', 'held')) await files();
  if (has('ask-changes', 'ask-saving')) await changes();
  if (has('ask-input', 'ask-pipe', 'ask-piped', 'ask-export')) await questions();
} finally {
  await browser.close();
  for (const child of running) child.kill('SIGKILL');
  rmSync(ROOT, { recursive: true, force: true });
}
