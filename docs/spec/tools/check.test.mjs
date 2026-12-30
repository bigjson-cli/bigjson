import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, unlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const MAP = 'docs/spec/lamps/map.md';
const FLOW = 'docs/flows/lamp.json';
const CODE = 'crates/bigjson/src/lamps.rs';
const made = [];
after(() => made.forEach((folder) => rmSync(folder, { recursive: true, force: true })));

const run = (tool, root, ...args) =>
  spawnSync(process.execPath, [join(here, tool), '--root', root, ...args], { encoding: 'utf8', timeout: 30_000 });
const read = (root, path) => readFileSync(join(root, path), 'utf8');
const write = (root, path, text) => writeFileSync(join(root, path), text);

function change(root, path, from, to) {
  const text = read(root, path);
  assert.ok(text.includes(from), `the fixture has no ${from}`);
  write(root, path, text.replace(from, () => to));
}

/** A copy of the fixture, with its lock and its page written. */
function project() {
  const root = mkdtempSync(join(tmpdir(), 'lamps-'));
  made.push(root);
  cpSync(join(here, 'fixture'), root, { recursive: true });
  for (const [tool, ...args] of [['lock.mjs', 'lamps'], ['lock.mjs', 'lamp', 'lamp-off.png'], ['page.mjs']]) {
    const done = run(tool, root, ...args);
    assert.equal(done.status, 0, done.stdout + done.stderr);
  }
  return root;
}

/** Breaks one fact and gives the output of the checker, which has to fail. */
function broken(path, from, to, { rebuild = true } = {}) {
  const root = project();
  change(root, path, from, to);
  if (rebuild) run('page.mjs', root);
  const done = run('check.mjs', root);
  assert.equal(done.status, 1, done.stdout + done.stderr);
  return done.stdout;
}

const says = (output, pattern) => assert.match(output, pattern);

test('the correct fixture gives no error', () => {
  const done = run('check.mjs', project());
  assert.equal(done.stdout, 'check: no error (1 map, 1 flow)\n');
  assert.equal(done.status, 0);
});

test('without a map it ends well and says so', () => {
  const root = project();
  rmSync(join(root, 'docs'), { recursive: true });
  const done = run('check.mjs', root);
  assert.equal(done.stdout, 'check: no error, and there is no map yet\n');
  assert.equal(done.status, 0);
});

test('a status that the code does not have', () => {
  says(broken(MAP, 'broken - closed', 'broken - closed\ndim - closed'), /map\.md:\d+: status `dim` is not a variant of LampState/);
});

test('a status of the code that is in no map', () => {
  says(broken('crates/bigjson/src/protocol/lamps.rs', '    Broken,', '    Broken,\n    Dim,'), /map\.md:\d+: status `dim` of LampState is not in the map/);
});

test('a status that the flow neither shows nor explains', () => {
  says(broken(FLOW, '"status": "lamp:broken", ', ''), /lamp\.json:\d+: status `lamp:broken` has no node and no reason in not_shown/);
});

test('a status in not_shown with a reason that is none of the three', () => {
  const root = project();
  change(root, FLOW, '"status": "lamp:broken", ', '');
  change(root, FLOW, '"not_shown": []', '"not_shown": [{ "value": "lamp:broken", "reason": "later" }]');
  says(run('check.mjs', root).stdout, /lamp\.json:\d+: the reason `later` is not one of/);
});

test('a status of a flow that the code does not have', () => {
  says(broken(FLOW, '"lamp:on"', '"lamp:dim"'), /lamp\.json:\d+: status `lamp:dim` is not a variant of LampState/);
});

test('open and closed as the transitions have them', () => {
  says(broken(MAP, 'broken - closed', 'broken - open'), /map\.md:\d+: status `broken` is closed: no transition leads on from it/);
});

test('a label that is no text of the catalogue', () => {
  says(broken(MAP, 'off "Off" open', 'off "Dark" open'), /map\.md:\d+: "Dark" is not a text of the catalogue/);
});

test('a kind that the code does not have', () => {
  says(broken(MAP, 'given "From', 'lent "From'), /map\.md:\d+: kind `lent` is not in the code/);
  says(broken(MAP, 'g2 given page', 'g2 lent page'), /map\.md:\d+: kind `lent` is not in the section kinds/);
});

test('an option that the command line does not have', () => {
  says(broken(MAP, 'perm: not --read-only', 'perm: not --frozen'), /map\.md:\d+: option `--frozen` is not in the command line/);
});

test('a request that is not in the table', () => {
  says(broken(MAP, 'api: lamp.rename', 'api: lamp.paint'), /map\.md:\d+: request `lamp\.paint` is not in the code/);
});

test('an event that the server does not send', () => {
  says(broken(MAP, 'ev: lamp.updated', 'ev: lamp.painted'), /map\.md:\d+: event `lamp\.painted` is not in the code/);
});

test('a field that is not there', () => {
  says(broken(MAP, 'LampInfo.name |', 'LampInfo.colour |'), /map\.md:\d+: LampInfo has no field `colour`/);
  says(broken(MAP, 'lamp.usedAt=<now>', 'lamp.used_at=<now>'), /map\.md:\d+: no struct has a field `used_at`/);
  says(broken(MAP, '[name, state]', '[name, colour]'), /map\.md:\d+: the answer of `lamp\.list` has no field `colour`/);
  says(broken(MAP, 'LampInfo.state | LampState', 'Room.state | LampState'), /map\.md:\d+: `Room` is neither a collection nor a type/);
});

test('a file that the code does not write', () => {
  says(broken(MAP, '<name>/lamp.jsonl', '<name>/shade.jsonl'), /map\.md:\d+: file `shade\.jsonl` is in no constant of the code/);
});

test('a picture that is not there', () => {
  says(broken(FLOW, 'lamp-off.png', 'lamp-dim.png'), /lamp\.json:\d+: picture `lamp-dim\.png` is not in docs\/flows\/pictures/);
});

test('an error code that the code does not have', () => {
  says(broken(MAP, 'g1 * busy', 'g1 * tired'), /map\.md:\d+: error code `tired` is not in the code/);
});

test('an error code that is not that of the text', () => {
  says(broken(MAP, 'g1 * busy', 'g1 * not_found'), /map\.md:\d+: text lamps\.lamps_on has the code `busy`, not `not_found`, and `lamps::Lamps::switch_off` sets no ErrorCode::NotFound/);
  says(broken(MAP, 'busy | "{count:plain}', 'not_found | "{count:plain}'), /map\.md:\d+: text lamps\.lamps_on has the code `busy`, not `not_found`, and no guard with this text has it/);
  says(broken(MAP, 'text lamps.lamps_on | fn', 'text lamps.lamps_on; lamps.no_such_lamp | fn'), /text lamps\.no_such_lamp has the code `not_found`, not `busy`/);
});

test('an error code that a function of the guard sets in the place of that of the text', () => {
  const root = project();
  change(root, MAP, 'g1 * busy', 'g1 * not_found');
  change(root, MAP, 'busy | "{count:plain}', 'not_found | "{count:plain}');
  change(root, CODE, 'self.find(name)?.write("off")', 'self.find(name)?.write("off").map_err(|_| ErrorCode::NotFound)');
  run('lock.mjs', root, 'lamps');
  run('page.mjs', root);
  const done = run('check.mjs', root);
  assert.equal(done.status, 0, done.stdout);
});

test('`text -` and the codes of the page and of the command line', () => {
  says(broken(MAP, 'text lamps.lamps_on | fn', 'text - | fn'), /map\.md:\d+: `text -` is for a guard with the code `page` or `cli` only/);
  says(broken(MAP, 'g1 * cli', 'g1 * -'), /map\.md:\d+: error code `-` is not in the code/);
  says(broken(MAP, 'g1 * busy', 'g1 * cli'), /map\.md:\d+: `cli` is for a block of the command line only/);
  says(broken(MAP, '| text lamps.burnt | fn lamps::request', '| text lamps.nope | fn lamps::request'), /text `lamps\.nope` is not in the catalogue/);
});

test('a message that is not copied exactly', () => {
  says(broken(MAP, '"There is no lamp {name}"', '"There is no lamp"'), /map\.md:\d+: the message is not that of text lamps\.no_such_lamp/);
});

test('a text that the catalogue does not have', () => {
  says(broken(MAP, 'text lamps.sure', 'text lamps.certain'), /map\.md:\d+: text `lamps\.certain` is not in the catalogue/);
});

test('a function that does not exist', () => {
  says(broken(MAP, 'fn lamps::checked', 'fn lamps::check_it'), /map\.md:\d+: function `lamps::check_it` does not exist/);
});

test('a function whose name fits several', () => {
  says(broken(CODE, 'pub struct Lamps;', 'fn checked() {}\npub struct Lamps;'), /map\.md:\d+: function `lamps::checked` is ambiguous: 2 functions have this name/);
});

test('a function that has changed since the lock: the lines that name it', () => {
  const output = broken(CODE, 'self.find(name)?.write("off")', 'self.find(name)?.write("out")');
  const lines = [...output.matchAll(/map\.md:(\d+): function `lamps::Lamps::switch_off` has changed since the lock/g)];
  assert.equal(lines.length, 2, output);
});

test('a comment changes no function', () => {
  const root = project();
  change(root, CODE, 'self.find(name)?.write("off")', '// dark\n        self.find(name)?.write("off")');
  assert.equal(run('check.mjs', root).status, 0);
});

test('a function that is not in the lock, and a line of the lock without a function', () => {
  const root = project();
  change(root, 'docs/spec/lamps/map.lock', 'lamps::checked ', 'lamps::gone ');
  const output = run('check.mjs', root).stdout;
  says(output, /map\.md:\d+: function `lamps::checked` is not in the lock/);
  says(output, /map\.lock:\d+: `lamps::gone` is named nowhere in the map/);
  unlinkSync(join(root, 'docs/spec/lamps/map.lock'));
  says(run('check.mjs', root).stdout, /map\.lock:1: there is no lock/);
});

test('the lock is sorted and has one line for each function', () => {
  const lines = read(project(), 'docs/spec/lamps/map.lock').trimEnd().split('\n');
  const names = lines.map((line) => line.split(' ')[0]);
  assert.deepEqual(names, [...new Set(names)].sort());
  assert.ok(names.includes('lampspanel#Panel.refresh'));
  assert.ok(lines.every((line) => /^\S+ [0-9a-f]{16}$/.test(line)));
});

test('gaps in the numbers', () => {
  says(broken(MAP, 'g2 given page', 'g3 given page'), /map\.md:\d+: g3 stands where g2 is expected/);
  says(broken(MAP, '### T-3', '### T-4'), /map\.md:\d+: T-4 stands where T-3 is expected/);
  says(broken(MAP, 'R-1 |', 'R-2 |'), /map\.md:\d+: R-2 stands where R-1 is expected/);
  says(broken(MAP, 'E-1 |', 'E-2 |'), /map\.md:\d+: E-2 stands where E-1 is expected/);
  says(broken(MAP, '### A-1', '### A-2'), /map\.md:\d+: A-2 stands where A-1 is expected/);
});

test('a step named by a rule or an effect that there is not', () => {
  says(broken(MAP, '| at T-1; T-2', '| at T-1; T-9'), /map\.md:\d+: R-2 names the step `T-9`, which is not in the map/);
  says(broken(MAP, 'Panel.refresh | at T-1', 'Panel.refresh | at A-7'), /map\.md:\d+: E-1 names the step `A-7`, which is not in the map/);
});

test('a line of a map that cannot be read is not passed over', () => {
  says(broken(MAP, 'who: any tab', 'whom: any tab'), /map\.md:\d+: this line cannot be read/);
  says(broken(MAP, '## rules', '## notes'), /map\.md:\d+: there is no section `notes`/);
});

test('a node that cannot be reached', () => {
  says(broken(FLOW, '{ "from": "old", "to": "broken", "label": "Yes" }', '{ "from": "old", "to": "off", "label": "Yes" }'), /lamp\.json:\d+: node `broken` cannot be reached from the root/);
});

test('a decision with one branch', () => {
  says(broken(FLOW, ',\n    { "from": "old", "to": "on", "label": "No" }', ''), /lamp\.json:\d+: decision `old` has fewer than two branches with labels/);
});

test('an edge to nowhere, and one without a label', () => {
  says(broken(FLOW, '"to": "broken"', '"to": "nowhere"'), /lamp\.json:\d+: edge to `nowhere`, which is no node/);
  says(broken(FLOW, '"label": "Time passes"', '"label": ""'), /lamp\.json:\d+: edge from `on` to `old` has no label/);
});

test('a transition that does not exist', () => {
  says(broken(FLOW, 'lamps:T-2', 'lamps:T-9'), /lamp\.json:\d+: transition `lamps:T-9` is in no map/);
});

test('a transition to a status that the map does not have', () => {
  says(broken(MAP, '### T-2 on>off', '### T-2 on>dim'), /map\.md:\d+: status `dim` is not in the section statuses/);
});

test('a page that is not built anew', () => {
  says(broken(FLOW, '"detail": "Dark"', '"detail": "Very dark"', { rebuild: false }), /index\.html:\d+: the page is not what the data gives: run page\.mjs/);
});

test('a commit is read in the place of the working tree', () => {
  const root = project();
  const git = (...args) => execFileSync('git', ['-C', root, '-c', 'user.name=a', '-c', 'user.email=a@example.com', ...args]);
  git('init', '-q');
  git('add', '.');
  git('commit', '-qm', 'one');
  change(root, CODE, 'name.len() <= 8', 'name.len() <= 9');
  assert.equal(run('check.mjs', root).status, 1);
  const done = run('check.mjs', root, '--ref', 'HEAD');
  assert.equal(done.status, 0, done.stdout + done.stderr);
  const wrong = run('check.mjs', root, '--ref', 'no-such-commit');
  assert.equal(wrong.status, 1);
  assert.match(wrong.stderr, /no commit `no-such-commit`/);
});

// One broken line each: [name, file, from, to, the message].
const OTHERS = [
  ['a map in the folder of another feature', MAP, '# map: lamps', '# map: rooms', /map\.md:1: the map says `rooms`, its folder `lamps`/],
  ['a status that has a way on and is closed', MAP, 'on "On" open', 'on "On" closed', /status `on` is open: a transition leads on from it/],
  ['a term that no text has', MAP, '"lamp" | Lamp', '"lantern" | Lamp', /"lantern" stands in no text of the catalogue/],
  ['a block without an actor', MAP, 'actor: system\n', '', /map\.md:\d+: T-3 has no actor/],
  ['an action with an arrow', MAP, '### A-1 off,on', '### A-1 off>on', /map\.md:\d+: this line cannot be read/],
  ['an action without its statuses', MAP, '### A-1 off,on ', '### A-1 ', /map\.md:\d+: this line cannot be read/],
  ['an action in a status that is not there', MAP, '### A-1 off,on', '### A-1 off,dim', /status `dim` is not in the section statuses/],
  ['a block of the command line with a request', MAP, 'api: --lamp', 'api: lamp.list', /the address of a block of the command line is an option, not `lamp\.list`/],
  ['a short option that the command line does not have', MAP, 'api: --lamp', 'api: -z', /option `-z` is not in the command line/],
  ['an option as the address of a person', MAP, 'api: lamp.rename', 'api: --lamp', /request `--lamp` is not in the code/],
  ['a second text of a guard that is not there', MAP, 'sure_title; lamps.word_on', 'sure_title; lamps.word_dim', /text `lamps\.word_dim` is not in the catalogue/],
  ['a node without a status and without a detail', FLOW, '"detail": "It is in the list", ', '', /node `start` has no status and no detail/],
  ['an actor that is none', MAP, 'actor: system', 'actor: nobody', /`nobody` is none of: person, command line, system/],
  ['a read of another form', MAP, 'read: lamp.list [name, state]', 'read: the list of lamps', /map\.md:\d+: this line cannot be read/],
  ['a read of a request that is not there', MAP, 'read: lamp.list', 'read: lamp.all', /request `lamp\.all` is not in the code/],
  ['a field without its collection', MAP, 'lamp.usedAt | number', 'usedAt | number', /`usedAt` is not `<collection or type>\.<field>`/],
  ['an event of the events that is not there', MAP, 'lamp.gone | nothing', 'lamp.lost | nothing', /event `lamp\.lost` is not in the code/],
  ['a flow that is no JSON', FLOW, '"not_shown": []', '"not_shown": [', /lamp\.json:\d+: this is no JSON/],
  ['a flow with the id of another', FLOW, '"id": "lamp", "name"', '"id": "room", "name"', /the flow says `room`, its file `lamp`/],
  ['a flow without a name', FLOW, '"name": "Life of a lamp", ', '', /the flow has no name/],
  ['an option of a flow that is not there', FLOW, '"Dark"', '"Dark with --dim"', /lamp\.json:\d+: option `--dim` is not in the command line/],
  ['a status of a kind that the code does not know', FLOW, '"lamp:on"', '"room:on"', /status `room:on`: the code has no enum of the statuses of `room`/],
  ['two nodes of one id', FLOW, '{ "id": "old"', '{ "id": "on"', /two nodes have the id `on`/],
  ['a node without a name', FLOW, '"name": "Broken", ', '', /node `broken` has no name/],
  ['a type that is no feature', FLOW, '["lamp", "file"]', '["lamp", "room"]', /type `room` is not a feature/],
  ['a node without types', FLOW, '["lamp", "file"]', '[]', /node `on` has no types/],
  ['an actor of a node that is none', FLOW, '"actor": "system", "decision"', '"actor": "cat", "decision"', /lamp\.json:\d+: `cat` is none of/],
  ['a detail that is too long', FLOW, '"Dark"', `"${'dark '.repeat(13)}"`, /the detail of `off` has more than 60 characters/],
  ['two nodes of one status', FLOW, '"lamp:broken"', '"lamp:off"', /status `lamp:off` has two nodes/],
  ['a state without a picture or a reason', FLOW, ', "no_shot": "dark"', '', /node `broken` has neither a picture nor no_shot/],
  ['a root that is no node', FLOW, '"root": "start"', '"root": "begin"', /the root `begin` is no node/],
  ['a status with a node and in not_shown', FLOW, '"not_shown": []', '"not_shown": [{ "value": "lamp:on", "reason": "other flow" }]', /status `lamp:on` has a node and stands in not_shown/],
];

for (const [name, path, from, to, message] of OTHERS) {
  test(name, () => says(broken(path, from, to), message));
}

test('statuses of a feature for which the code has no enum', () => {
  const root = project();
  mkdirSync(join(root, 'docs/spec/rooms'));
  write(root, 'docs/spec/rooms/map.md', `# map: rooms\nrelease bigjson=${'a'.repeat(40)}\n\n## statuses\nfree - closed\n`);
  says(run('check.mjs', root).stdout, /rooms\/map\.md:5: the code has no enum of the statuses of `rooms`/);
});

test('a status of a map that no flow knows', () => {
  const root = project();
  unlinkSync(join(root, FLOW));
  unlinkSync(join(root, 'docs/flows/index.html'));
  says(run('check.mjs', root).stdout, /map\.md:\d+: status `lamp:off` is in no flow and without a reason/);
});

test('a function inside of another one is named by the outer one', () => {
  const root = project();
  change(root, CODE, 'name.len() <= 8', 'fn short() {}\n    name.len() <= 8');
  change(root, MAP, 'fn lamps::checked', 'fn lamps::short');
  says(run('check.mjs', root).stdout, /function `lamps::short` does not exist: it stands inside of `lamps::checked`, name that one/);
});

const part = (page, pattern) => [...page.matchAll(pattern)].map((m) => m[1]);

test('the page draws what goes on, and makes a stub of what goes back', () => {
  const page = read(project(), 'docs/flows/index.html');
  const lines = part(page, /<path class="edge" (data-from="[^"]*" data-to="[^"]*")/g);
  const stubs = part(page, /<g class="stub" role="button" tabindex="0" (data-from="[^"]*" data-to="[^"]*")/g);
  assert.deepEqual(stubs.sort(), ['data-from="old" data-to="on"', 'data-from="on" data-to="off"']);
  assert.equal(lines.length + stubs.length, JSON.parse(read(here, 'fixture/docs/flows/lamp.json')).edges.length);
  assert.match(page, /aria-label="Switch off → Off"/);
  assert.match(page, /<g class="come" role="button" tabindex="0" data-node="off"[^>]*>.*?>1 more comes here</s);
});

test('the panel says where a step comes from and where it goes, each a button', () => {
  const page = read(project(), 'docs/flows/index.html');
  const panel = /<template data-for="on">([\s\S]*?)<\/template>/.exec(page)[1];
  const [, comes, goes] = /Comes from([\s\S]*?)Goes on to([\s\S]*?)<\/nav>/.exec(panel);
  assert.deepEqual(part(comes, /data-goto="([^"]*)"/g), ['off', 'old']);
  assert.deepEqual(part(goes, /data-goto="([^"]*)"/g), ['off', 'old']);
  assert.match(comes, /<button type="button" class="goto" data-goto="old">Is the bulb old\? → No<\/button>/);
  assert.match(goes, /<button type="button" class="goto" data-goto="off">Switch off → Off<\/button>/);
});

test('no backtick of a map is shown, and a block of the command line has its option as title', () => {
  const root = project();
  change(root, FLOW, '["lamps:T-1", "lamps:A-1"]', '["lamps:T-1", "lamps:A-2"]');
  change(root, MAP, 'A-2 none "Name a lamp"', 'A-2 none');
  run('page.mjs', root);
  const page = read(root, 'docs/flows/index.html');
  assert.match(page, /the <span class="ui">Lamps<\/span> list/);
  assert.doesNotMatch(page.replace(/<(script|style)>[\s\S]*?<\/\1>/g, ''), /`/);
  assert.match(page, /<h3>--lamp<\/h3>/);
});

test('the page has the two buttons for its size', () => {
  const page = read(project(), 'docs/flows/index.html');
  assert.match(page, /<button type="button" class="size" data-size="whole" aria-pressed="false">Whole flow<\/button>/);
  assert.match(page, /<button type="button" class="size" data-size="readable" aria-pressed="true">Readable size<\/button>/);
});

test('the page shows the title of a question with its sentence, and where nothing is shown', () => {
  const page = read(project(), 'docs/flows/index.html');
  assert.match(page, /If not: “Switching on” \/ “On” — “Switch &#34;\{name\}&#34; on\?”/);
  assert.match(page, /If not: nothing is shown/);
});

test('a guard line that cannot be read still counts, and nothing follows from it', () => {
  const output = broken(MAP, '| text lamps.no_such_lamp | fn lamps::Lamps::find', '| text lamps.no_such_lamp');
  assert.match(output, /^docs\/spec\/lamps\/map\.md:\d+: this line cannot be read\ncheck: 1 error\n$/);
});

// A wrong shape is a line like every other finding, and the others come too.
const SHAPES = [
  ['a list in the place of the flow', /^\{/, '[{', /lamp\.json:\d+: this is no JSON/],
  ['not_shown that is no list', '"not_shown": []', '"not_shown": {}', /lamp\.json:\d+: `not_shown` is no list/],
  ['an entry of not_shown that is no object', '"not_shown": []', '"not_shown": [null]', /an entry of `not_shown` wants `value` and `reason`/],
  ['a node without an id', '"id": "broken", ', '', /lamp\.json:\d+: a node has no id/],
  ['a node that is no object', '"nodes": [', '"nodes": [ 7,', /a node is no object/],
  ['types that are no list', '["lamp", "file"]', '"lamp"', /lamp\.json:\d+: `types` of `on` is no list of texts/],
  ['transitions that are no list', '["lamps:T-2"]', '5', /`transitions` of `on` is no list of texts/],
  ['a picture that is no text', '"lamp-off.png"', '5', /`picture` of `off` is no text/],
  ['an edge that is no object', '"edges": [', '"edges": [ null,', /an edge wants `from` and `to`/],
  ['edges that are no list', '"edges": [', '"edges": 1, "old": [', /`edges` is no list/],
  ['no root', '"root": "start",', '', /`root` is no text/],
];

for (const [name, from, to, message] of SHAPES) {
  test(`wrong shape: ${name}`, () => {
    const root = project();
    const text = read(root, FLOW);
    write(root, FLOW, typeof from === 'string' ? text.replace(from, () => to) : text.replace(from, to));
    change(root, MAP, 'api: lamp.rename', 'api: lamp.paint');
    const done = run('check.mjs', root);
    assert.equal(done.status, 1);
    assert.equal(done.stderr, '');
    says(done.stdout, message);
    says(done.stdout, /request `lamp\.paint` is not in the code/);
  });
}

test('wrong shape: a map that cannot be read', () => {
  const root = project();
  mkdirSync(join(root, 'docs/spec/rooms/map.md'), { recursive: true });
  change(root, FLOW, '"Dark"', '"Dark with --dim"');
  const done = run('check.mjs', root);
  assert.equal(done.stderr, '');
  says(done.stdout, /docs\/spec\/rooms\/map\.md:1: this file cannot be read/);
  says(done.stdout, /option `--dim` is not in the command line/);
});

test('a flow that cannot be read makes no finding about the statuses of a map', () => {
  const output = broken(FLOW, '"not_shown": []', '"not_shown": [', { rebuild: false });
  assert.doesNotMatch(output, /is in no flow/);
});

test('a name of a folder that only a test joins to a path is refused', () => {
  const root = project();
  change(root, MAP, 'shelf=<data>/shelf', 'shelf=<data>/attic');
  says(run('check.mjs', root).stdout, /file `attic` is in no constant of the code/);
  change(root, CODE, 'mod tests {\n', 'mod tests {\n    fn here(data: &Path) -> PathBuf {\n        data.join("attic")\n    }\n');
  says(run('check.mjs', root).stdout, /file `attic` is in no constant of the code/);
});

const TEXTS = 'crates/bigjson-text/texts/lamps.toml';
const PANEL = 'web/src/lampspanel.ts';
const LOCK = 'docs/flows/lamp.lock';

test('a text of the product in a flow is written with its id, and the page shows its words', () => {
  const root = project();
  change(root, FLOW, '"label": "Make"', '"label": "@lamps.switch_now"');
  change(root, FLOW, '"name": "Broken"', '"name": "@lamps.word_off"');
  run('page.mjs', root);
  const done = run('check.mjs', root);
  assert.equal(done.status, 0, done.stdout);
  const page = read(root, 'docs/flows/index.html');
  assert.match(page, />Switch now</);
  assert.doesNotMatch(page, /@lamps\./);
});

test('an id that the catalogue does not have', () => {
  says(broken(FLOW, '"label": "Make"', '"label": "@lamps.gone"'), /lamp\.json:\d+: text `lamps\.gone` is not in the catalogue/);
  says(broken(FLOW, '"Dark"', '"@lamps.gone"'), /text `lamps\.gone` is not in the catalogue/);
});

test('two words or more that are a text of the product want its id', () => {
  says(broken(FLOW, '"label": "Make"', '"label": "Switch now"'), /lamp\.json:\d+: "Switch now" is a text of the product: write it with its id, "@lamps\.switch_now"/);
  says(broken(FLOW, '"name": "Broken"', '"name": "From the command line"'), /"From the command line" is a text of the product: write it with its id, "@lamps\.from_command_line"/);
});

test('one word wants an id only as the label of an edge that is the word of a button', () => {
  says(broken(FLOW, '"label": "Make"', '"label": "Dim"'), /"Dim" is a text of the product: write it with its id, "@lamps\.dim"/);
  // A name of a step may be a single word of a button or of a status, and a word for a screen reader is no quote.
  const root = project();
  change(root, FLOW, '"name": "Broken"', '"name": "Dim"');
  change(root, FLOW, '"label": "Make"', '"label": "Off"');
  change(root, FLOW, '"A lamp"', '"Nothing leads on"');
  run('page.mjs', root);
  const done = run('check.mjs', root);
  assert.equal(done.status, 0, done.stdout);
});

const old = /lamp\.json:\d+: the picture lamp-off\.png can be old: look at it, take it again if it is, then run lock\.mjs lamp lamp-off\.png/;

test('a picture can be old when a function, a text or a constant of its steps has changed', () => {
  says(broken(PANEL, 'name.length < 9', 'name.length < 10'), old);
  const byFunction = broken(PANEL, 'name.length < 9', 'name.length < 10');
  says(byFunction, /changed: function lampspanel#ask/);
  says(broken(TEXTS, 'Switch "{name}" on?', 'Light "{name}"?'), /changed: text lamps\.sure/);
  says(broken(PANEL, 'MOST_LAMPS = 3', 'MOST_LAMPS = 4'), /changed: constant MOST_LAMPS/);
});

test('a comment, or a text of no step of the node, leaves a picture as it is', () => {
  const root = project();
  change(root, PANEL, '  return name.length', '  // asked\n  return name.length');
  change(root, TEXTS, 'text = "Switch now"', 'text = "Switch at once"');
  run('lock.mjs', root, 'lamps');
  run('page.mjs', root);
  const done = run('check.mjs', root);
  assert.equal(done.status, 0, done.stdout);
});

test('a picture that is not locked, a line of the lock that no node has, and no lock at all', () => {
  const root = project();
  change(root, LOCK, 'lamp-off.png function', 'lamp-gone.png function');
  const output = run('check.mjs', root).stdout;
  says(output, /lamp\.lock:\d+: no node has the picture lamp-gone\.png/);
  says(output, old);
  unlinkSync(join(root, LOCK));
  says(run('check.mjs', root).stdout, /the picture lamp-off\.png is not in the lock: look at it, then run lock\.mjs lamp lamp-off\.png/);
});

test('a picture is locked only when it is named', () => {
  const root = project();
  change(root, PANEL, 'name.length < 9', 'name.length < 10');
  run('lock.mjs', root, 'lamps');
  const before = read(root, LOCK);
  const none = run('lock.mjs', root, 'lamp');
  assert.equal(none.status, 1);
  assert.match(none.stderr, /name the pictures that you looked at/);
  assert.equal(read(root, LOCK), before);
  const unknown = run('lock.mjs', root, 'lamp', 'lamp-dim.png');
  assert.equal(unknown.status, 1);
  assert.match(unknown.stderr, /no node of this flow has the picture lamp-dim\.png/);
  assert.equal(run('lock.mjs', root, 'lamp', 'docs/flows/pictures/lamp-off.png').status, 0);
  assert.notEqual(read(root, LOCK), before);
  assert.equal(run('check.mjs', root).status, 0);
});

test('a flow with the name of a feature: a picture that is named belongs to the flow', () => {
  const root = project();
  for (const end of ['json', 'lock']) {
    write(root, `docs/flows/lamps.${end}`, read(root, `docs/flows/lamp.${end}`));
    unlinkSync(join(root, `docs/flows/lamp.${end}`));
  }
  change(root, PANEL, 'name.length < 9', 'name.length < 10');
  const before = read(root, 'docs/flows/lamps.lock');
  assert.match(run('lock.mjs', root, 'lamps').stdout, /functions in docs\/spec\/lamps\/map\.lock/);
  assert.equal(read(root, 'docs/flows/lamps.lock'), before);
  const locked = run('lock.mjs', root, 'lamps', 'lamp-off.png');
  assert.equal(locked.status, 0, locked.stderr);
  assert.notEqual(read(root, 'docs/flows/lamps.lock'), before);
});
