import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const ask = (...args) =>
  spawnSync(process.execPath, [join(here, '../skill/lookup.mjs'), '--root', join(here, 'fixture'), ...args], { encoding: 'utf8', timeout: 30_000 });

function answer(...args) {
  const done = ask(...args);
  assert.equal(done.status, 0, done.stdout + done.stderr);
  return done.stdout;
}

function none(...args) {
  const done = ask(...args);
  assert.equal(done.stdout, 'not documented\n');
  assert.equal(done.status, 1);
}

test('features and steps are short lists', () => {
  assert.equal(answer('features'), 'lamps: 3 transitions, 2 actions\n');
  assert.equal(answer('steps', 'lamps'), [
    'T-1 off>on "Switch on" (person)',
    'T-2 on>off "Switch off" (person)',
    'T-3 off,on>broken (system: the bulb burns out)',
    'A-1 off,on "Rename" (person)',
    'A-2 none "Name a lamp" (command line)',
    '',
  ].join('\n'));
  none('steps', 'rooms');
});

test('a step comes whole, by its id or its label, with its messages in full', () => {
  const out = answer('step', 'lamps', 'switch on');
  assert.equal(out, answer('step', 'lamps', 'T-1'));
  assert.match(out, /^### T-1 off>on "Switch on"\nactor: person\n/);
  assert.match(out, /g1 \* not_found \|.*\n {3}message: "There is no lamp \{name\}"\n/);
  assert.match(out, /g2 given page \|.*\n {3}message: "Switch "\{name\}" on\?"\n/);
  assert.match(out, /\nfx: the files are lit \(files\)\n\nRules and effects for this step:\nR-2 \| of several lamps .* \| fn lamps::request \| at T-1; T-2\nE-1 \| switching on .* \| at T-1\n$/);
  none('step', 'lamps', 'T-9');
  none('step', 'lamps', 'paint');
});

test('a message is found as a user saw it, with values in the places of its names', () => {
  const out = answer('code', 'lamps', 'There is no lamp Desk 4 (left)');
  assert.match(out, /^"There is no lamp \{name\}" \(text lamps\.no_such_lamp, not_found\)\n {2}T-1 g1 "Switch on": the lamp is there\n/);
  // The form for one, also where the map has that for several; with a full stop.
  assert.match(answer('code', 'lamps', '1 lamp is on.'), /T-2 g1 "Switch off": no export needs the light/);
  assert.match(answer('code', 'lamps', '1,204 lamps are on'), /T-2 g1/);
  assert.match(answer('code', 'lamps', 'Switch "Desk" on?'), /T-1 g2 "Switch on": the user has said yes/);
  // Inside of a longer text of the screen.
  assert.match(answer('code', 'lamps', 'Error: There is no lamp Desk'), /T-1 g1/);
  none('code', 'lamps', 'The disk is full');
  none('code', 'lamps', 'lamp');
});

test('the rules of the steps that a message leads to come with it', () => {
  const out = answer('code', 'lamps', 'There is no lamp Desk');
  assert.match(out, /\nRules and effects for T-1:\nR-2 \| .*\nE-1 \| .*\n$/);
});

test('a message with a reason inside of it names both', () => {
  const out = answer('code', 'lamps', 'The lamp Desk cannot be used: its bulb is burnt');
  assert.match(out, /text lamps\.cannot_be_used, busy/);
  assert.match(out, /text lamps\.burnt, busy/);
});

test('a guard that shows nothing, and one with several texts', () => {
  assert.match(answer('step', 'lamps', 'A-1'), /text - \|.*\n {3}message: nothing is shown\n/);
  assert.match(answer('step', 'lamps', 'T-1'), /the page shows: "Switching on" \/ "On"\n/);
  assert.match(answer('code', 'lamps', 'Switching on'), /T-1 g2/);
  // By each of its messages.
  assert.match(answer('code', 'lamps', 'On'), /T-1 g2/);
  assert.match(answer('code', 'lamps', 'Switch "Desk" on?'), /T-1 g2/);
});

test('a dialog that is pasted as one is looked up sentence by sentence', () => {
  const out = answer('code', 'lamps', 'Switching on\nThe room gets warm. Switch "Desk" on?');
  assert.match(out, /^Not documented as a whole\. By its sentences:\n/);
  assert.match(out, /\nfound: Switching on\n"Switching on" \(text lamps\.sure_title\)\n {2}T-1 g2/);
  assert.match(out, /\nnot found: The room gets warm\.\n/);
  assert.match(out, /\nfound: Switch "Desk" on\?\n/);
  none('code', 'lamps', 'Nobody knows this. Nor that one.');
});

test('a sentence that a rule quotes, and one sentence of a text of two', () => {
  assert.match(answer('code', 'lamps', '3 lamps have the name Desk. The last one wins.'), /R-2 \| of several lamps/);
  assert.match(answer('code', 'lamps', 'Please look. 3 lamps have the name Desk.'), /found: 3 lamps have the name Desk\.\n[\s\S]*R-2 \|/);
});

test('find cuts each hit to a line, with its step, and counts them', () => {
  assert.equal(answer('find', 'lamps', 'BURNS'), 'T-3 (off,on>broken): when: the bulb burns out\n1 hit\n');
  assert.equal(answer('find-all', 'the bulb burns'), 'lamps T-3 (off,on>broken): when: the bulb burns out\n1 hit\n');
  const short = answer('find', 'lamps', 'the name');
  assert.ok(short.split('\n').every((line) => line.length <= 170), short);
  assert.match(short, /^R-2: …[^\n]*the name[^\n]*\n[\s\S]*\n\d+ hits\n$/);
  assert.match(answer('find', 'lamps', 'the name', '--full'), /R-2: R-2 \| of several .* \| at T-1; T-2\n/);
  none('find', 'lamps', 'elephant');
  none('find-all', 'elephant');
});

test('find matches the sentence behind a key, with real names, and prints it beside the key', () => {
  assert.match(answer('find', 'lamps', 'There is no lamp Desk', '--full'), /T-1 "Switch on": g1 .*text lamps\.no_such_lamp.*= "There is no lamp \{name\}"/);
  assert.match(answer('find', 'lamps', 'Switching on'), /T-1 "Switch on": .*Switching on/);
  const split = answer('find', 'lamps', 'Switching on. The room gets warm.');
  assert.match(split, /found: Switching on\.[\s\S]*not found: The room gets warm\./);
});

test('a word that begins with two dashes can be looked for', () => {
  assert.match(answer('find', 'lamps', '--read-only'), /options: --read-only/);
});

test('a wrong call says how the tool is called', () => {
  const done = ask('paint');
  assert.equal(done.status, 1);
  assert.match(done.stderr, /usage: lookup\.mjs/);
});
