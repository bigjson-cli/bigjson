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
  assert.match(out, /\nfx: the files are lit \(files\)\n$/);
  none('step', 'lamps', 'T-9');
  none('step', 'lamps', 'paint');
});

test('a message is found as a user saw it, with values in the places of its names', () => {
  const out = answer('code', 'lamps', 'There is no lamp Desk 4 (left)');
  assert.match(out, /^"There is no lamp \{name\}" \(text lamps\.no_such_lamp, not_found\)\n {2}T-1 g1 "Switch on": the lamp is there\n$/);
  // The form for one, also where the map has that for several; with a full stop.
  assert.match(answer('code', 'lamps', '1 lamp is on.'), /T-2 g1 "Switch off": no export needs the light/);
  assert.match(answer('code', 'lamps', '1,204 lamps are on'), /T-2 g1/);
  assert.match(answer('code', 'lamps', 'Switch "Desk" on?'), /T-1 g2 "Switch on": the user has said yes/);
  // Inside of a longer text of the screen.
  assert.match(answer('code', 'lamps', 'Error: There is no lamp Desk'), /T-1 g1/);
  none('code', 'lamps', 'The disk is full');
  none('code', 'lamps', 'lamp');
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

test('a text is found in one feature and in all', () => {
  const out = answer('find', 'lamps', 'BURNS');
  assert.equal(out, 'T-3: when: the bulb burns out\n');
  assert.match(answer('find', 'lamps', 'no lamp'), /codes: not_found \| "There is no lamp \{name\}"/);
  assert.match(answer('find-all', 'the bulb burns'), /^lamps T-3: when: the bulb burns out\n$/);
  none('find', 'lamps', 'elephant');
  none('find-all', 'elephant');
});

test('a wrong call says how the tool is called', () => {
  const done = ask('paint');
  assert.equal(done.status, 1);
  assert.match(done.stderr, /usage: lookup\.mjs/);
});
