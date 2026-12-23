import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readdir, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const tool = fileURLToPath(new URL('write-files.mjs', import.meta.url));

// A fenced block with the File line before it.
const file = (path, body, fence = '```') => `**File: \`${path}\`**\n\n${fence}text\n${body}\n${fence}\n\n`;

const plan = [
  '# A plan\n\n',
  '### Task 1: First\n\n',
  '- [ ] **Step 1: Create**\n\n',
  file('a.txt', 'a1'),
  file('dir/b.txt', 'b1\nb2'),
  '- [x] **Step 2: Change**\n\n',
  file('a.txt', 'a2'),
  '- [ ] **Step 3: Run**\n\n```bash\ntrue\n```\n\n',
  '### Task 2: Second\n\n',
  '- [ ] **Step 1: Change again**\n\n',
  file('a.txt', 'a3'),
  '## Notes\n\n',
  file('notes.txt', 'n'),
].join('');

// Runs the tool on `text` in a fresh folder. `args` follow the plan's name.
async function run(t, text, ...args) {
  const root = await mkdtemp(join(tmpdir(), 'write-files-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  await writeFile(join(root, 'plan.md'), text);
  return again(root, ...args);
}

function again(root, ...args) {
  const r = spawnSync(process.execPath, [tool, 'plan.md', ...args], { cwd: root, encoding: 'utf8' });
  const read = (path) => readFile(join(root, path), 'utf8');
  return { root, read, status: r.status, out: r.stdout, err: r.stderr };
}

// The run failed: exit code 2, the message on one line, and no new file.
async function refused(r, message) {
  assert.equal(r.status, 2, r.err);
  assert.equal(r.err, `${message}\n`);
  assert.equal(r.out, '');
  assert.deepEqual(await readdir(r.root), ['plan.md']);
}

test('without --task it writes every block, and a later block wins', async (t) => {
  const r = await run(t, plan);
  assert.equal(r.status, 0, r.err);
  assert.equal(r.out, 'wrote a.txt (1 lines)\nwrote dir/b.txt (2 lines)\nwrote notes.txt (1 lines)\n3 files\n');
  assert.equal(await r.read('a.txt'), 'a3\n');
  assert.equal(await r.read('dir/b.txt'), 'b1\nb2\n');
  assert.equal(await r.read('notes.txt'), 'n\n');
});

test('--out chooses the folder', async (t) => {
  const r = await run(t, plan, '--out', 'x/y');
  assert.equal(r.status, 0, r.err);
  assert.equal(await r.read('x/y/dir/b.txt'), 'b1\nb2\n');
  assert.equal(existsSync(join(r.root, 'a.txt')), false);
});

test('a longer fence holds a three-backtick fence', async (t) => {
  const body = '# T\n\n```sh\nls\n```';
  const r = await run(t, file('README.md', body, '````'));
  assert.equal(r.status, 0, r.err);
  assert.equal(await r.read('README.md'), `${body}\n`);
});

test('line ends are LF, and blank lines at the end of a block are kept', async (t) => {
  const r = await run(t, file('a', 'x\n\n').replaceAll('\n', '\r\n'));
  assert.equal(r.status, 0, r.err);
  assert.equal(await r.read('a'), 'x\n\n\n');
  assert.equal(r.out, 'wrote a (3 lines)\n1 files\n');
});

test('--task writes the files of that task, not a later version', async (t) => {
  const r = await run(t, plan, '--task', '1');
  assert.equal(r.status, 0, r.err);
  assert.equal(r.out, 'wrote a.txt (1 lines)\nwrote dir/b.txt (2 lines)\n2 files\n');
  assert.equal(await r.read('a.txt'), 'a2\n');
  assert.equal(existsSync(join(r.root, 'notes.txt')), false);
});

test('--step writes the files of that step; a ticked box counts', async (t) => {
  const first = await run(t, plan, '--task', '1', '--step', '1');
  assert.equal(first.status, 0, first.err);
  assert.equal(await first.read('a.txt'), 'a1\n');
  const ticked = await run(t, plan, '--step', '2', '--task', '1');
  assert.equal(ticked.out, 'wrote a.txt (1 lines)\n1 files\n');
  assert.equal(await ticked.read('a.txt'), 'a2\n');
});

test('a heading of level 2 or 3 ends a task, a lower one only ends a step', async (t) => {
  const text = '### Task 1: T\n- [ ] **Step 1: S**\n' + file('a', '1') + '#### Detail\n' + file('b', '2') +
    '## After\n' + file('c', '3');
  const task = await run(t, text, '--task', '1');
  assert.equal(task.out, 'wrote a (1 lines)\nwrote b (1 lines)\n2 files\n');
  const step = await run(t, text, '--task', '1', '--step', '1');
  assert.equal(step.out, 'wrote a (1 lines)\n1 files\n');
});

test('headings, step lines and File lines inside a block do not count', async (t) => {
  const inner = '### Task 2: not a task\n- [ ] **Step 2: not a step**\n**File: `no`**\n## not a heading';
  const text = '### Task 1: T\n- [ ] **Step 1: S**\n  ```text\n## in an indented fence\n  ```\n' +
    file('doc.md', inner, '````') + file('a', '1');
  const r = await run(t, text, '--task', '1', '--step', '1');
  assert.equal(r.status, 0, r.err);
  assert.equal(r.out, 'wrote doc.md (4 lines)\nwrote a (1 lines)\n2 files\n');
  assert.equal(await r.read('doc.md'), `${inner}\n`);
});

test('--list prints tasks, steps and paths, and writes nothing', async (t) => {
  const r = await run(t, plan, '--list');
  assert.equal(r.status, 0, r.err);
  assert.equal(r.out, [
    'Task 1: First',
    '  Step 1: Create',
    '    a.txt',
    '    dir/b.txt',
    '  Step 2: Change',
    '    a.txt',
    '  Step 3: Run',
    'Task 2: Second',
    '  Step 1: Change again',
    '    a.txt',
    'Outside any step:',
    '  notes.txt (line 46)',
    '',
  ].join('\n'));
  assert.deepEqual(await readdir(r.root), ['plan.md']);
});

test('--list names blocks before the first step, under a subheading and between tasks', async (t) => {
  const text = '# P\n' + file('top', '1') + '### Task 1: T\n' + file('early', '2') +
    '- [ ] **Step 1: S**\n#### Sub\n' + file('sub', '3');
  const r = await run(t, text, '--list');
  assert.equal(r.out, 'Task 1: T\n  Step 1: S\nOutside any step:\n  top (line 2)\n  early (line 9)\n  sub (line 17)\n');
});

test('a block outside any step is written with its task and with the plan', async (t) => {
  const text = '### Task 1: T\n' + file('early', '1') + '- [ ] **Step 1: S**\n' + file('a', '2');
  const task = await run(t, text, '--task', '1');
  assert.equal(task.out, 'wrote early (1 lines)\nwrote a (1 lines)\n2 files\n');
  const step = await run(t, text, '--task', '1', '--step', '1');
  assert.equal(step.out, 'wrote a (1 lines)\n1 files\n');
});

test('--list with --task and --step shows only that part', async (t) => {
  const r = await run(t, plan, '--list', '--task', '1', '--step', '2');
  assert.equal(r.out, 'Task 1: First\n  Step 2: Change\n    a.txt\n');
});

const one = '### Task 1: T\n- [ ] **Step 1: S**\n';
const errors = [
  ['a File line at the end', one + '**File: `a`**\n', [], 'plan.md:3: no code block after the File line'],
  ['a File line followed by text', '**File: `a`**\n\ntext\n\n```\nx\n```\n', [], 'plan.md:1: no code block after the File line'],
  ['an indented fence after a File line', '**File: `a`**\n\n  ```\nx\n  ```\n', [], 'plan.md:1: no code block after the File line'],
  ['two File lines', '**File: `a`**\n' + file('b', 'x'), [], 'plan.md:1: no code block after the File line'],
  ['a File line in another form', file('a', 'x') + '**File: `b`** (new)\n', [], 'plan.md:7: this File line is not of the form **File: `path`**'],
  ['an open block', file('a', 'x') + '**File: `b`**\n\n```text\nx\n', [], 'plan.md:9: the code block is not closed'],
  ['an open block in the prose', file('a', 'x') + '````\n```\n', [], 'plan.md:7: the code block is not closed'],
  ['an absolute path', file('a', 'x') + file('/etc/x', 'x'), [], 'plan.md:7: the path is absolute: /etc/x'],
  ['a path that leaves the folder', file('a', 'x') + file('d/../../x', 'x'), [], 'plan.md:7: the path leaves the output folder: ../x'],
  ['a path that is the folder', file('a', 'x') + file('d/..', 'x'), [], 'plan.md:7: the path does not name a file: .'],
  ['a path that ends in a slash', file('d/', 'x'), [], 'plan.md:1: the path does not name a file: d/'],
  ['a file that is also a folder', file('a', 'x') + file('a/b', 'x'), [], 'plan.md:7: a is a file of the plan and a folder of a/b'],
  ['--step without --task', plan, ['--step', '1'], 'plan.md:1: --step needs --task'],
  ['a missing task', plan, ['--task', '9'], 'plan.md:1: the plan has no Task 9'],
  ['a missing step', plan, ['--task', '2', '--step', '9'], 'plan.md:34: Task 2 has no step 9'],
  ['a step without files', plan, ['--task', '1', '--step', '3'], 'plan.md:28: Task 1, step 3 writes no file'],
  ['a task without files', '### Task 1: T\n', ['--task', '1'], 'plan.md:1: Task 1 writes no file'],
  ['a plan without files', '# P\n', [], 'plan.md:1: the plan writes no file'],
  ['a task number twice', one + one, ['--task', '1'], 'plan.md:3: Task 1 occurs a second time'],
  ['a step number twice', one + '- [ ] **Step 1: again**\n', ['--task', '1', '--step', '1'], 'plan.md:3: Task 1, step 1 occurs a second time'],
  ['an unknown option', plan, ['--force'], 'plan.md:1: unknown option: --force'],
  ['a second plan', plan, ['other.md'], 'plan.md:1: unknown option: other.md'],
  ['an option without a value', plan, ['--task'], 'plan.md:1: --task needs a value'],
  ['an option as a value', plan, ['--out', '--list'], 'plan.md:1: --out needs a value'],
  ['an option twice', plan, ['--task', '1', '--task', '2'], 'plan.md:1: --task is given twice'],
];
test('it refuses a plan that it cannot read', async (t) => {
  const r = await run(t, plan, '--list');
  await rm(join(r.root, 'plan.md'));
  const bad = again(r.root);
  assert.equal(bad.status, 2);
  assert.equal(bad.err, 'plan.md:1: cannot read the plan: ENOENT\n');
});

for (const [name, text, args, message] of errors) {
  test(`it refuses ${name}`, async (t) => refused(await run(t, text, ...args), message));
}

test('it refuses a folder in the place of a file, and writes nothing', async (t) => {
  const r = await run(t, plan, '--list');
  await mkdir(join(r.root, 'out', 'dir', 'b.txt'), { recursive: true });
  const bad = again(r.root, '--out', 'out');
  assert.equal(bad.status, 2);
  assert.equal(bad.err, 'plan.md:13: a folder is in the place of the file: dir/b.txt\n');
  assert.equal(existsSync(join(r.root, 'out', 'a.txt')), false);
});

test('it refuses a file in the place of a folder, and writes nothing', async (t) => {
  const r = await run(t, plan, '--list');
  await mkdir(join(r.root, 'out'));
  await writeFile(join(r.root, 'out', 'dir'), 'mine');
  const bad = again(r.root, '--out', 'out');
  assert.equal(bad.status, 2);
  assert.equal(bad.err, 'plan.md:13: a file is in the place of a folder: dir\n');
  assert.equal(existsSync(join(r.root, 'out', 'a.txt')), false);
});

test('it refuses a link that leads out of the folder', async (t) => {
  const r = await run(t, file('a', 'x') + file('link/b', 'x'), '--list');
  await mkdir(join(r.root, 'out'));
  await mkdir(join(r.root, 'elsewhere'));
  await symlink(join(r.root, 'elsewhere'), join(r.root, 'out', 'link'));
  const bad = again(r.root, '--out', 'out');
  assert.equal(bad.status, 2);
  assert.equal(bad.err, 'plan.md:7: the path leaves the output folder: link/b\n');
  assert.deepEqual(await readdir(join(r.root, 'elsewhere')), []);
  assert.equal(existsSync(join(r.root, 'out', 'a')), false);
});
