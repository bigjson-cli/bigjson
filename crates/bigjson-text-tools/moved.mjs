// Shows a reviewer what a move has done with each text:
//   node crates/bigjson-text-tools/moved.mjs origin/main
// It takes the strings that are gone from the code since then, and the forms of the
// catalogue that are new, and pairs those with the same words. It prints a row for each
// pair: where the words stood, the message, and where that is used now. Two messages that
// were exchanged show only there, so a person reads the rows. Then comes what has no pair.
// Texts in `///` comments never have one: for those, compare the output of --help.
import { execFileSync } from 'node:child_process';

const git = (...words) => execFileSync('git', words, { encoding: 'utf8', maxBuffer: 1 << 28 });
const base = git('merge-base', process.argv[2] ?? 'origin/main', 'HEAD').trim();
// Without a look for files that moved: git would name only the new place of one.
const changed = git('diff', '--name-only', '--no-renames', base, 'HEAD').split('\n').filter(Boolean);
const at = (commit, file) => {
  try {
    return execFileSync('git', ['show', `${commit}:${file}`], { encoding: 'utf8', stdio: 'pipe' });
  } catch {
    return '';
  }
};

// Comments, and in Rust a character and in TypeScript a pattern, can hold a quote that
// begins no string. They stand first and are read past.
const PAST = /\/\/[^\n]*|\/\*[\s\S]*?\*\//;
const CHARACTER = /'(?:\\u\{[^}]*\}|\\x..|\\.|[^'\\\n])'/;
const PATTERN = /(?<=(?:[(,=:[!&|?{};>+]|\b(?:return|case))\s*)\/(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\n[])+\//;
const DOUBLE = /"((?:[^"\\]|\\[\s\S])*)"/;
const either = (...ways) => new RegExp(ways.map(({ source }) => source).join('|'), 'g');
const RUST = either(PAST, CHARACTER, /r#"([\s\S]*?)"#/, DOUBLE);
const PAGE = either(PAST, PATTERN, DOUBLE, /'((?:[^'\\\n]|\\.)*)'/, /`((?:[^`\\]|\\[\s\S])*)`/);

/** Every string of a file. Places become `{}`, line ends in a Rust string go. */
function strings(code, file) {
  const found = [];
  for (const match of code.matchAll(file.endsWith('.rs') ? RUST : PAGE)) {
    const text = match.slice(1).find((group) => group !== undefined);
    if (text !== undefined) found.push({ text: plain(text), line: code.slice(0, match.index).split('\n').length });
  }
  return found;
}

const plain = (text) =>
  text
    .replace(/\\\n\s*/g, '')
    .replace(/\\u\{?([0-9a-fA-F]{4})\}?/g, (_, code) => String.fromCodePoint(Number.parseInt(code, 16)))
    .replace(/\\n/g, '\n')
    .replace(/\\(.)/g, '$1')
    .replace(/\{\{/g, '\u0001')
    .replace(/\}\}/g, '\u0002')
    .replace(/\$?\{[^{}]*\}/g, '{}')
    .replaceAll('\u0001', '{')
    .replaceAll('\u0002', '}');

const isWords = (text) => /[A-Za-z]{2}/.test(text.replaceAll('{}', ''));
const isCode = (file) => /\.(rs|ts)$/.test(file) && !/\/(test|tests|e2e|contract|texts|areas)(\/|\.)/.test(file);

/** The strings of a file that are not in the other version of it. */
function without(file, commit, other) {
  const there = new Map();
  for (const { text } of strings(at(other, file), file)) there.set(text, (there.get(text) ?? 0) + 1);
  return strings(at(commit, file), file).filter(({ text }) => {
    const left = there.get(text) ?? 0;
    there.set(text, left - 1);
    return left <= 0 && isWords(text);
  });
}

/** Strings that came into a file: they can have moved there from another one. */
const come = new Map();
for (const file of changed.filter(isCode)) {
  for (const { text } of without(file, 'HEAD', base)) come.set(text, (come.get(text) ?? 0) + 1);
}
/** The words that are gone, each with the places where they stood. */
const gone = new Map();
for (const file of changed.filter(isCode)) {
  for (const { text, line } of without(file, base, 'HEAD')) {
    const elsewhere = come.get(text) ?? 0;
    if (elsewhere > 0) come.set(text, elsewhere - 1);
    else gone.set(text, [...(gone.get(text) ?? []), `${file}:${line}`]);
  }
}

/** The forms of the catalogue at a commit: id and words. */
const forms = (commit) =>
  changed
    .filter((file) => file.startsWith('crates/bigjson-text/texts/'))
    .flatMap((file) => {
      const area = file.replace(/^.*\/|\.toml$/g, '');
      let name = '';
      return at(commit, file)
        .split('\n')
        .flatMap((line) => {
          name = /^\[(\w+)\]/.exec(line)?.[1] ?? name;
          const form = /^(?:text|one|other) = (?:"((?:[^"\\]|\\.)*)"|'([^'\n]*)')/.exec(line);
          return form ? [{ id: `${area}.${name}`, text: plain(form[1] ?? form[2]) }] : [];
        });
    });
const before = new Set(forms(base).map(({ id, text }) => `${id} ${text}`));
const made = forms('HEAD').filter(({ id, text }) => !before.has(`${id} ${text}`));

/** Where the code uses a message now. */
const now = changed.filter(isCode).map((file) => [file, at('HEAD', file).split('\n')]);
function uses(id) {
  const [area, name] = id.split('.');
  const camel = name.replace(/_(\w)/g, (_, first) => first.toUpperCase());
  return now.flatMap(([file, lines]) => {
    const whole = lines.join('\n');
    const isPage = file.endsWith('.ts');
    // The area can have another name in this file.
    const known = isPage
      ? [...whole.matchAll(new RegExp(`import \\* as (\\w+) from '[^']*/texts/${area}\\.ts'`, 'g'))]
      : [...whole.matchAll(new RegExp(`\\b${area} as (\\w+)`, 'g')), [area, area]];
    if (known.length === 0) return [];
    const names = known.map((match) => match[1]).join('|');
    const use = isPage
      ? new RegExp(`\\b(?:${names})\\.${camel}\\b`)
      : new RegExp(`\\b(?:${names})::(?:${name}|${name.toUpperCase()})\\b`);
    return lines.flatMap((line, at) => (use.test(line) ? [`${file}:${at + 1}`] : []));
  });
}

const pairs = made.filter(({ text }) => gone.has(text));
console.log(`${pairs.length} forms have the same words as before.\n`);
console.log('| Stood in | Words | Message | Used in |\n|---|---|---|---|');
const unused = [];
for (const { id, text } of pairs) {
  const words = text.replaceAll('|', '\\|');
  const places = uses(id).join(' ');
  if (places === '') unused.push(id);
  console.log(`| ${gone.get(text).join(' ')} | ${words} | ${id} | ${places || 'nowhere'} |`);
}
const paired = new Set(pairs.map(({ text }) => text));
const alone = made
  .filter(({ text }) => !gone.has(text))
  .map(({ id, text }) => `  ${id}: ${text}   (${uses(id).join(' ') || 'nowhere'})`);
const left = [...gone].filter(([text]) => !paired.has(text)).map(([text, places]) => `  ${text}   (${places.join(' ')})`);
if (alone.length > 0) console.log(`\nIn the catalogue, and no string like it is gone:\n${alone.join('\n')}`);
if (left.length > 0) console.log(`\nGone from the code, and not in the catalogue:\n${left.join('\n')}`);
if (unused.length > 0) {
  console.error(`\nNo use was found of: ${unused.join(', ')}. Without it an exchange cannot be seen.`);
  process.exitCode = 1;
}
