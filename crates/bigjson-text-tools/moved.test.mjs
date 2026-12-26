// The tests of moved.mjs: node --test crates/bigjson-text-tools/moved.test.mjs
// `cargo test` runs them too, where Node is there: tests/moved.rs.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), 'moved.mjs');
const TEXTS = 'crates/bigjson-text/texts/';

/** Runs the script in a repository with these files before and after. `null` deletes one. */
function moved(before, after) {
  const folder = mkdtempSync(join(tmpdir(), 'moved-'));
  try {
    const git = (...words) => execFileSync('git', words, { cwd: folder, encoding: 'utf8', timeout: 20_000 }).trim();
    const commit = (files) => {
      for (const [name, text] of Object.entries(files)) {
        const path = join(folder, name);
        mkdirSync(dirname(path), { recursive: true });
        if (text === null) rmSync(path);
        else writeFileSync(path, text);
      }
      git('add', '-A');
      git('-c', 'user.name=test', '-c', 'user.email=test@example.com', '-c', 'commit.gpgsign=false', 'commit', '-qm', 'x');
      return git('rev-parse', 'HEAD');
    };
    git('init', '-q');
    const base = commit(before);
    commit(after);
    const { status, stdout, stderr } = spawnSync(process.execPath, [script, base], {
      cwd: folder,
      encoding: 'utf8',
      timeout: 20_000,
    });
    return { status, out: stdout, err: stderr, rows: stdout.split('\n').filter((line) => /^\| .*:\d/.test(line)) };
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

const message = (name, text) => `[${name}]\nkind = "error"\ntext = "${text}"\n`;

test('a text that moved has a row with both places', () => {
  const { status, out, rows } = moved(
    { 'web/src/a.ts': "\ntell('The file is gone');\nother('stays here');\n" },
    {
      'web/src/a.ts': "import * as files from './texts/files.ts';\n\ntell(files.isGone);\nother('stays here');\n",
      [`${TEXTS}files.toml`]: message('is_gone', 'The file is gone'),
    },
  );
  assert.deepEqual(rows, ['| web/src/a.ts:2 | The file is gone | files.is_gone | web/src/a.ts:3 |']);
  assert.match(out, /^1 forms have the same words/);
  assert.doesNotMatch(out, /not in the catalogue|no string like it/);
  assert.equal(status, 0);
});

test('a place counts whatever its name, and a line that goes on is one', () => {
  const { rows } = moved(
    { 'crates/a/src/a.rs': 'f(format!("No file at {} \\\n         or {name}", path));\n' },
    {
      'crates/a/src/a.rs': 'f(files::not_found(path, name));\n',
      [`${TEXTS}files.toml`]: message('not_found', 'No file at {path} or {other}'),
    },
  );
  assert.deepEqual(rows, [
    '| crates/a/src/a.rs:1 | No file at {} or {} | files.not_found | crates/a/src/a.rs:1 |',
  ]);
});

test('one other letter is no pair', () => {
  const { out, rows } = moved(
    { 'web/src/a.ts': "tell('The file is gone');\n" },
    {
      'web/src/a.ts': "import * as files from './texts/files.ts';\ntell(files.isGone);\n",
      [`${TEXTS}files.toml`]: message('is_gone', 'The file is gonE'),
    },
  );
  assert.deepEqual(rows, []);
  assert.match(out, /no string like it is gone:\n {2}files\.is_gone: The file is gonE {3}\(web\/src\/a\.ts:2\)/);
  assert.match(out, /not in the catalogue:\n {2}The file is gone {3}\(web\/src\/a\.ts:1\)/);
});

test('both forms of a plural are paired, or left for a person', () => {
  const added =
    '[added]\nkind = "status"\none = "{count:record} was added"\nother = "{count:record} were added"\n';
  const now = "import * as files from './texts/files.ts';\ntell(files.added(n));\n";
  const whole = moved(
    { 'web/src/a.ts': 'tell(n === 1 ? `${r(n)} was added` : `${r(n)} were added`);\n' },
    { 'web/src/a.ts': now, [`${TEXTS}files.toml`]: added },
  );
  assert.deepEqual(whole.rows, [
    '| web/src/a.ts:1 | {} was added | files.added | web/src/a.ts:2 |',
    '| web/src/a.ts:1 | {} were added | files.added | web/src/a.ts:2 |',
  ]);
  const pieces = moved(
    { 'web/src/a.ts': "tell(`${r(n)} ${n === 1 ? 'was' : 'were'} added`);\n" },
    { 'web/src/a.ts': now, [`${TEXTS}files.toml`]: added },
  );
  assert.deepEqual(pieces.rows, []);
  assert.match(pieces.out, / {2}files\.added: \{\} was added .*\n {2}files\.added: \{\} were added /);
  assert.match(pieces.out, / {2}\{\} \{\} added {3}\(web\/src\/a\.ts:1\)/);
});

test('two messages that were exchanged show in the table', () => {
  const { status, rows } = moved(
    { 'crates/a/src/a.rs': '#[error("empty line")]\nEmpty,\n#[error("not valid UTF-8")]\nNotUtf8,\n' },
    {
      'crates/a/src/a.rs': 'Empty => json::NOT_UTF8,\nNotUtf8 => json::EMPTY,\n',
      [`${TEXTS}json.toml`]: message('empty', 'empty line') + message('not_utf8', 'not valid UTF-8'),
    },
  );
  assert.deepEqual(rows, [
    '| crates/a/src/a.rs:1 | empty line | json.empty | crates/a/src/a.rs:2 |',
    '| crates/a/src/a.rs:3 | not valid UTF-8 | json.not_utf8 | crates/a/src/a.rs:1 |',
  ]);
  assert.equal(status, 0);
});

test('a file that moved brings no noise and hides no text', () => {
  const rest = Array.from({ length: 30 }, (_, at) => `keep('stays as it is ${at}');\n`).join('');
  const { out, rows } = moved(
    { 'web/src/old.ts': `${rest}tell('The file is gone');\n` },
    {
      'web/src/old.ts': null,
      'web/src/new.ts': `import * as files from './texts/files.ts';\n${rest}tell(files.isGone);\n`,
      [`${TEXTS}files.toml`]: message('is_gone', 'The file is gone'),
    },
  );
  assert.deepEqual(rows, ['| web/src/old.ts:31 | The file is gone | files.is_gone | web/src/new.ts:32 |']);
  assert.doesNotMatch(out, /stays as it is/);
});

test('an area under another name is found', () => {
  const { status, rows } = moved(
    { 'crates/a/src/a.rs': '#[error("empty line")]\n', 'web/src/a.ts': "tell('Reload');\n" },
    {
      'crates/a/src/a.rs': 'use bigjson_text::{json as reasons};\nreasons::EMPTY\n',
      'web/src/a.ts': "import * as words from './texts/banners.ts';\ntell(words.reload);\n",
      [`${TEXTS}json.toml`]: message('empty', 'empty line'),
      [`${TEXTS}banners.toml`]: message('reload', 'Reload'),
    },
  );
  assert.deepEqual(rows, [
    '| web/src/a.ts:1 | Reload | banners.reload | web/src/a.ts:2 |',
    '| crates/a/src/a.rs:1 | empty line | json.empty | crates/a/src/a.rs:2 |',
  ]);
  assert.equal(status, 0);
});

test('a message that no code uses is named, and the exit code is 1', () => {
  const { status, err, rows } = moved(
    { 'web/src/a.ts': "tell('Reload');\n" },
    { 'web/src/a.ts': 'tell(other);\n', [`${TEXTS}banners.toml`]: message('reload', 'Reload') },
  );
  assert.deepEqual(rows, ['| web/src/a.ts:1 | Reload | banners.reload | nowhere |']);
  assert.match(err, /No use was found of: banners\.reload\./);
  assert.equal(status, 1);
});

test('quotes in patterns, comments, lifetimes and characters hide no text', () => {
  const use = "import * as banners from './texts/banners.ts';\n";
  for (const [file, line] of [
    ['a.ts', "if (a) return /[$`%!]/.test(t);"],
    ['a.ts', 'f(/[^"/]/);'],
    ['a.ts', "/* a sign ` in a comment */"],
    ['a.ts', "// a sign ` in a comment"],
    ['a.rs', "b('\"');"],
    ['a.rs', "b('\\'', '\"');"],
    ['a.rs', "fn a(x: &'static str)"],
  ]) {
    const isPage = file.endsWith('.ts');
    const text = `${line} tell("Reload", 'x');\n`.replace(/^(\/\/.*) tell/, '$1\ntell');
    // Signs that a wrong beginning would end at.
    const code = `${text}f(\`y\`, "'");\n`;
    const { rows } = moved(
      { [`web/src/${file}`]: code },
      {
        [`web/src/${file}`]: code.replace('"Reload"', isPage ? 'banners.reload' : 'banners::RELOAD') + use,
        [`${TEXTS}banners.toml`]: message('reload', 'Reload'),
      },
    );
    const at = `web/src/${file}:${text.split('\n').length - 1}`;
    assert.deepEqual(rows, [`| ${at} | Reload | banners.reload | ${at} |`], line);
  }
});
