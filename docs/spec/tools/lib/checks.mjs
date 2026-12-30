// The checks of docs/spec/FORMAT.md, 1 to 5. The sixth, the page, is in check.mjs.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { lineOf, lockPath, namedFunctions } from './data.mjs';
import { statusEnum } from './facts.mjs';
import { list, stepsOf } from './map.mjs';
import { pictureLockPath, picturesOf, readLock } from './pictures.mjs';
import { idOf, quotes, words } from './words.mjs';

const ACTORS = ['person', 'command line', 'system'];
const TYPES = ['session', 'file', 'index', 'filter', 'export'];
const REASONS = ['other flow', 'never set by the code', 'not this kind'];
const OPTION = /(?<![\w-])--[a-z][a-z0-9-]*/g;
const DOTTED = /^[A-Za-z_][\w-]*(\.[A-Za-z_]\w*)+$/;

/** A field reference such as `LampInfo.state` or `session.files.path`. */
function wrongField(ref, map, facts) {
  if (facts.requests.has(ref) || facts.events.has(ref) || facts.constants.has(ref)) return null;
  const [first, ...rest] = ref.split('.');
  if ((map.sections.collections ?? []).some((row) => row.cells[0] === first)) {
    const unknown = rest.find((field) => !facts.fields.has(field) && !facts.constants.has(field));
    return unknown ? `no struct has a field \`${unknown}\`` : null;
  }
  if (!facts.types.has(first)) return `\`${first}\` is neither a collection nor a type`;
  let types = [first];
  for (const name of rest) {
    const fields = types.flatMap((type) => facts.types.get(type) ?? []).filter((f) => f.wire === name);
    if (!fields.length) return `${types[0]} has no field \`${name}\``;
    types = fields.flatMap((f) => f.types).filter((type) => facts.types.has(type));
  }
  return null;
}

function numbered(entries, name, report) {
  entries.forEach(({ n, line }, at) => {
    if (n !== at + 1) report(line, `${name(n)} stands where ${name(at + 1)} is expected`);
  });
}

function checkMap(map, facts, report) {
  const rows = (section) => map.sections[section] ?? [];
  for (const { line, msg } of map.errors) report(line, msg);
  if (map.said && map.said !== map.feature) report(1, `the map says \`${map.said}\`, its folder \`${map.feature}\``);
  map.lines.forEach((text, at) => {
    for (const [option] of text.matchAll(OPTION)) {
      if (!facts.options.has(option)) report(at + 1, `option \`${option}\` is not in the command line`);
    }
  });
  const catalogue = (line, message) => {
    if (message !== undefined && !facts.messages.has(message)) report(line, `"${message}" is not a text of the catalogue`);
  };
  const text = (line, id) => {
    const found = facts.texts.get(id);
    if (!found) report(line, `text \`${id}\` is not in the catalogue`);
    return found;
  };
  const known = (line, name) => {
    if (!facts.codes.has(name)) report(line, `error code \`${name}\` is not in the code`);
    return facts.codes.has(name);
  };
  const otherCode = (id, message, name) => `text ${id} has the code \`${message.code}\`, not \`${name}\``;
  /** The guard's code is that of its text, unless one of its functions sets it in its place. */
  const guardCode = (guard, id) => {
    const message = facts.texts.get(id);
    if (!message?.code || message.code === guard.code) return;
    const variant = facts.variants.get('ErrorCode').find((v) => v.wire === guard.code).name;
    if (guard.fns.some((name) => facts.functions.get(name)?.some((f) => f.sets.has(variant)))) return;
    report(guard.line, `${otherCode(id, message, guard.code)}, and ${guard.fns.map((n) => `\`${n}\``).join(', ')} sets no ErrorCode::${variant}`);
  };
  const field = (line, ref) => {
    const wrong = DOTTED.test(ref) && wrongField(ref, map, facts);
    if (wrong) report(line, wrong);
  };

  for (const { line, cells: [, place] } of rows('collections')) {
    for (const part of place.split('/')) {
      for (const chunk of part.split(/<[^>]*>/)) {
        const known = facts.constants.has(chunk) || (chunk.startsWith('.') && facts.constants.has(chunk.slice(1)));
        if (/[A-Za-z0-9]/.test(chunk) && !known) report(line, `file \`${chunk}\` is in no constant of the code`);
      }
    }
  }

  const states = statusEnum(facts, map.feature);
  const statuses = rows('statuses');
  const declared = new Set(statuses.map((row) => row.cells[0]));
  if (statuses.length && !states) report(statuses[0].line, `the code has no enum of the statuses of \`${map.feature}\``);
  for (const { line, cells: [status, label, openness] } of statuses) {
    catalogue(line, label);
    if (!states) continue;
    if (!states.codes.includes(status)) report(line, `status \`${status}\` is not a variant of ${states.name}`);
    const leads = map.blocks.some((block) => block.letter === 'T' && block.from.includes(status));
    if (leads && openness === 'closed') report(line, `status \`${status}\` is open: a transition leads on from it`);
    if (!leads && openness === 'open') report(line, `status \`${status}\` is closed: no transition leads on from it`);
  }
  for (const status of states?.codes ?? []) {
    if (!declared.has(status)) report(statuses[0]?.line ?? 1, `status \`${status}\` of ${states.name} is not in the map`);
  }

  const kinds = new Set(rows('kinds').map((row) => row.cells[0]));
  for (const { line, cells: [kind, label] } of rows('kinds')) {
    if (!facts.words.has(kind)) report(line, `kind \`${kind}\` is not in the code`);
    catalogue(line, label);
  }
  for (const { line, cells: [word] } of rows('terms')) {
    const lower = word.toLowerCase();
    if (![...facts.messages].some((message) => message.toLowerCase().includes(lower))) report(line, `"${word}" stands in no text of the catalogue`);
  }
  const guards = map.blocks.flatMap((block) => block.guards);
  for (const { line, cells: [name, message, id] } of rows('codes')) {
    const found = text(line, id);
    // A guard with this code is looked at where it stands.
    const guarded = guards.some((g) => g.code === name && g.texts.includes(id));
    if (name !== 'cli' && known(line, name) && found?.code && found.code !== name && !guarded) {
      report(line, `${otherCode(id, found, name)}, and no guard with this text has it`);
    }
    if (found && !found.forms.includes(message)) report(line, `the message is not that of text ${id}`);
  }

  numbered(map.blocks.filter((b) => b.letter === 'T'), (n) => `T-${n}`, report);
  numbered(map.blocks.filter((b) => b.letter === 'A'), (n) => `A-${n}`, report);
  for (const block of map.blocks) {
    const { props } = block;
    for (const status of [...block.from, ...(block.to ? [block.to] : [])]) {
      if (status !== 'none' && !declared.has(status)) report(block.line, `status \`${status}\` is not in the section statuses`);
    }
    if (!props.actor) report(block.line, `${block.id} has no actor`);
    else if (!ACTORS.includes(props.actor.value)) report(props.actor.line, `\`${props.actor.value}\` is none of: ${ACTORS.join(', ')}`);
    for (const address of list(props.api?.value ?? '')) {
      if (props.actor?.value !== 'command line') {
        if (!facts.requests.has(address)) report(props.api.line, `request \`${address}\` is not in the code`);
      } else if (!address.startsWith('-')) report(props.api.line, `the address of a block of the command line is an option, not \`${address}\``);
      else if (!facts.options.has(address)) report(props.api.line, `option \`${address}\` is not in the command line`);
    }
    if (props.read) {
      const found = /^([\w.]+)(?: \[(.*)\])?$/.exec(props.read.value);
      if (!found) report(props.read.line, 'this line cannot be read');
      else if (!facts.requests.has(found[1])) report(props.read.line, `request \`${found[1]}\` is not in the code`);
      else {
        const reach = facts.reach(facts.requests.get(found[1]));
        for (const name of (found[2] ?? '').split(',').map((n) => n.trim()).filter(Boolean)) {
          if (!reach.has(name)) report(props.read.line, `the answer of \`${found[1]}\` has no field \`${name}\``);
        }
      }
    }
    for (const item of list(props.w?.value ?? '')) field(props.w.line, item.split('=')[0].trim());
    for (const item of list(props.ev?.value ?? '')) {
      const event = item.replace(/\s*\(.*\)$/, '');
      if (!facts.events.has(event)) report(props.ev.line, `event \`${event}\` is not in the code`);
    }
    numbered(block.guards, (n) => `g${n}`, report);
    for (const guard of block.guards) {
      for (const kind of guard.kinds) if (!kinds.has(kind)) report(guard.line, `kind \`${kind}\` is not in the section kinds`);
      if (guard.unread) continue;
      for (const id of [...guard.texts, ...guard.pages]) text(guard.line, id);
      if (!guard.texts.length && guard.code !== 'page' && guard.code !== 'cli') report(guard.line, '`text -` is for a guard with the code `page` or `cli` only');
      if (guard.code === 'cli') {
        if (props.actor?.value !== 'command line') report(guard.line, '`cli` is for a block of the command line only');
      } else if (guard.code !== 'page' && known(guard.line, guard.code)) for (const id of guard.texts) guardCode(guard, id);
      for (const ref of guard.data) field(guard.line, ref);
    }
  }
  for (const [section, letter] of [['rules', 'R'], ['effects', 'E']]) {
    numbered(rows(section).map((row) => ({ n: Number(row.cells[0]), line: row.line })), (n) => `${letter}-${n}`, report);
  }
  const blocks = new Set(map.blocks.map((block) => block.id));
  for (const row of [...rows('rules'), ...rows('effects')]) {
    for (const step of stepsOf(row)) {
      if (!blocks.has(step)) report(row.line, `${row.text.split(' ')[0]} names the step \`${step}\`, which is not in the map`);
    }
  }
  for (const { line, cells: [ref] } of rows('fields')) {
    if (!DOTTED.test(ref)) report(line, `\`${ref}\` is not \`<collection or type>.<field>\``);
    else field(line, ref);
  }
  for (const { line, cells: [event, shown] } of rows('events')) {
    if (!facts.events.has(event)) report(line, `event \`${event}\` is not in the code`);
    if (shown !== 'nothing') catalogue(line, shown.slice(1, -1));
  }

  for (const [name, lines] of namedFunctions(map)) {
    const found = facts.functions.get(name) ?? [];
    const outer = facts.functions.inside.get(name);
    if (found.length === 0) report(lines[0], `function \`${name}\` does not exist${outer ? `: it stands inside of \`${outer}\`, name that one` : ''}`);
    if (found.length > 1) report(lines[0], `function \`${name}\` is ambiguous: ${found.length} functions have this name`);
  }
}

function checkLock(root, map, facts, report, reportLock) {
  const named = namedFunctions(map);
  const path = join(root, lockPath(map.feature));
  if (!existsSync(path)) {
    if (named.size) reportLock(1, `there is no lock: run lock.mjs ${map.feature}`);
    return;
  }
  const locked = new Map();
  readFileSync(path, 'utf8').split('\n').forEach((text, at) => {
    if (!text) return;
    const [name, print] = text.split(' ');
    locked.set(name, print);
    // A line that cannot be read may be the one that names it.
    if (!named.has(name) && !map.errors.length) reportLock(at + 1, `\`${name}\` is named nowhere in the map`);
  });
  for (const [name, lines] of named) {
    const found = facts.functions.get(name) ?? [];
    if (found.length !== 1) continue;
    if (!locked.has(name)) report(lines[0], `function \`${name}\` is not in the lock: run lock.mjs ${map.feature}`);
    else if (locked.get(name) !== found[0].print) {
      for (const line of lines) report(line, `function \`${name}\` has changed since the lock: read it again, correct this line, then run lock.mjs ${map.feature}`);
    }
  }
}

function checkFlow(root, flow, maps, facts, report) {
  for (const { line, msg } of flow.errors) report(line, msg);
  if (!flow.data) return;
  const { data, text } = flow;
  const nodeLine = (id, key) => lineOf(text, key ?? `"id": "${id}"`, `"id": "${id}"`);
  const { nodes, edges } = data;
  if (data.id !== flow.file) report(1, `the flow says \`${data.id}\`, its file \`${flow.file}\``);
  if (typeof data.name !== 'string' || !data.name) report(1, 'the flow has no name');
  for (const [option] of text.matchAll(OPTION)) {
    if (!facts.options.has(option)) report(lineOf(text, option), `option \`${option}\` is not in the command line`);
  }
  const types = new Set([...TYPES, ...maps.map((m) => statusEnum(facts, m.feature)?.singular).filter(Boolean)]);
  const byId = new Map();
  const shown = new Map();
  const features = new Set();
  const statusOf = (value, line) => {
    const [type, status] = String(value).split(':');
    const feature = maps.find((m) => statusEnum(facts, m.feature)?.singular === type)?.feature ?? `${type}s`;
    const states = statusEnum(facts, feature);
    if (!states) return report(line, `status \`${value}\`: the code has no enum of the statuses of \`${type}\``);
    if (!states.codes.includes(status)) return report(line, `status \`${value}\` is not a variant of ${states.name}`);
    features.add(feature);
  };
  for (const node of nodes) {
    const id = node.id;
    const line = nodeLine(id);
    if (byId.has(id)) report(line, `two nodes have the id \`${id}\``);
    byId.set(id, node);
    if (!node.name) report(line, `node \`${id}\` has no name`);
    if (node.status === undefined && !node.decision && !node.detail) report(line, `node \`${id}\` has no status and no detail`);
    for (const type of node.types ?? []) if (!types.has(type)) report(line, `type \`${type}\` is not a feature`);
    if (!node.types?.length) report(line, `node \`${id}\` has no types`);
    if (node.actor !== undefined && !ACTORS.includes(node.actor)) report(line, `\`${node.actor}\` is none of: ${ACTORS.join(', ')}`);
    if ((words(facts, node.detail) ?? '').length > 60) report(nodeLine(id, '"detail"'), `the detail of \`${id}\` has more than 60 characters`);
    if (node.status !== undefined) {
      statusOf(node.status, nodeLine(id, '"status"'));
      if (shown.has(node.status)) report(line, `status \`${node.status}\` has two nodes`);
      shown.set(node.status, id);
      if (!node.picture && !node.no_shot) report(line, `node \`${id}\` has neither a picture nor no_shot`);
    }
    if (node.picture && !existsSync(join(root, 'docs/flows/pictures', node.picture))) {
      report(nodeLine(id, '"picture"'), `picture \`${node.picture}\` is not in docs/flows/pictures`);
    }
    for (const ref of node.transitions ?? []) {
      const [feature, block] = String(ref).split(':');
      const map = maps.find((m) => m.feature === feature);
      if (!map?.blocks.some((b) => b.id === block)) report(lineOf(text, `"${ref}"`, `"id": "${id}"`), `transition \`${ref}\` is in no map`);
      else if (map.sections.statuses?.length) features.add(feature);
    }
  }
  if (!byId.has(data.root)) report(lineOf(text, '"root"'), `the root \`${data.root}\` is no node`);
  const next = new Map(nodes.map((node) => [node.id, []]));
  for (const edge of edges) {
    const line = lineOf(text, `"from": "${edge.from}", "to": "${edge.to}"`);
    for (const end of [edge.from, edge.to]) if (!byId.has(end)) report(line, `edge ${end === edge.to ? 'to' : 'from'} \`${end}\`, which is no node`);
    if (!edge.label) report(line, `edge from \`${edge.from}\` to \`${edge.to}\` has no label`);
    if (byId.has(edge.to)) next.get(edge.from)?.push(edge);
  }
  const reached = new Set([data.root]);
  for (const id of reached) for (const edge of next.get(id) ?? []) reached.add(edge.to);
  for (const node of nodes) {
    if (byId.has(data.root) && !reached.has(node.id)) report(nodeLine(node.id), `node \`${node.id}\` cannot be reached from the root`);
    if (node.decision && (next.get(node.id) ?? []).filter((e) => e.label).length < 2) {
      report(nodeLine(node.id), `decision \`${node.id}\` has fewer than two branches with labels`);
    }
  }
  // Words of the product are written with their ids, so that nobody has to look for them again.
  const quoted = (value, near, isEdge) => {
    const id = idOf(value);
    if (id !== null) {
      if (!facts.texts.has(id)) report(near, `text \`${id}\` is not in the catalogue`);
      return;
    }
    const ids = quotes(facts, value, isEdge);
    if (ids.length) report(near, `"${value}" is a text of the product: write it with its id, ${ids.map((each) => `"@${each}"`).join(' or ')}`);
  };
  quoted(data.name, 1, false);
  for (const node of nodes) for (const value of [node.name, node.detail]) quoted(value, nodeLine(node.id), false);
  for (const edge of edges) quoted(edge.label, lineOf(text, `"from": "${edge.from}", "to": "${edge.to}"`), true);
  const excused = new Set();
  for (const { value, reason } of data.not_shown) {
    const line = lineOf(text, `"${value}"`, '"not_shown"');
    statusOf(value, line);
    if (!REASONS.includes(reason)) report(line, `the reason \`${reason}\` is not one of: ${REASONS.join(', ')}`);
    if (shown.has(value)) report(line, `status \`${value}\` has a node and stands in not_shown`);
    excused.add(value);
  }
  for (const feature of features) {
    const states = statusEnum(facts, feature);
    for (const status of states?.codes ?? []) {
      const value = `${states.singular}:${status}`;
      if (!shown.has(value) && !excused.has(value)) report(lineOf(text, '"nodes"'), `status \`${value}\` has no node and no reason in not_shown`);
    }
  }
}

function checkPictures(root, flow, maps, facts, report, reportLock) {
  if (!flow.data) return;
  const path = join(root, pictureLockPath(flow.file));
  const locked = readLock(existsSync(path) ? readFileSync(path, 'utf8') : '');
  const pictures = picturesOf(flow.data, maps, facts);
  for (const [picture, { line }] of locked) if (!pictures.has(picture)) reportLock(line, `no node has the picture ${picture}`);
  for (const [picture, { node, items }] of pictures) {
    // A node that names no step has nothing that could change.
    if (!items.size) continue;
    // A line that cannot be read may be the one that changes the items.
    if (maps.some((map) => map.errors.length)) continue;
    const at = lineOf(flow.text, '"picture"', `"id": "${node.id}"`);
    const lock = `run lock.mjs ${flow.file} ${picture}`;
    const before = locked.get(picture)?.items;
    if (!before) {
      report(at, `the picture ${picture} is not in the lock: look at it, then ${lock}`);
      continue;
    }
    const changed = [...new Set([...before.keys(), ...items.keys()])].filter((key) => before.get(key) !== items.get(key));
    if (changed.length) report(at, `the picture ${picture} can be old: look at it, take it again if it is, then ${lock} (changed: ${changed.join(', ')})`);
  }
}

export function checkData(root, facts, maps, flows) {
  const errors = [];
  const into = (file) => (line, msg) => errors.push({ file, line, msg });
  // Whatever goes wrong with one file is a finding like any other, and the rest is checked.
  const checked = (file, run) => {
    try {
      run();
    } catch (error) {
      into(file)(1, `this file could not be checked: ${error.message}`);
    }
  };
  for (const map of maps) {
    if (map.unreadable) {
      into(map.path)(1, 'this file cannot be read');
      continue;
    }
    checked(map.path, () => checkMap(map, facts, into(map.path)));
    checked(lockPath(map.feature), () => checkLock(root, map, facts, into(map.path), into(lockPath(map.feature))));
  }
  for (const flow of flows) {
    checked(flow.path, () => checkFlow(root, flow, maps, facts, into(flow.path)));
    checked(pictureLockPath(flow.file), () => checkPictures(root, flow, maps, facts, into(flow.path), into(pictureLockPath(flow.file))));
  }
  // A status of a map that no flow knows at all.
  const known = new Set(flows.flatMap(({ data }) => [...(data?.nodes ?? []).map((n) => n.status), ...(data?.not_shown ?? []).map((n) => n.value)]));
  const unread = flows.some((flow) => !flow.data);
  for (const map of unread ? [] : maps) {
    const states = statusEnum(facts, map.feature);
    for (const { line, cells: [status] } of map.sections.statuses ?? []) {
      const value = `${states?.singular}:${status}`;
      if (states?.codes.includes(status) && !known.has(value) && !errors.some((e) => e.msg.includes(`\`${value}\``))) {
        into(map.path)(line, `status \`${value}\` is in no flow and without a reason`);
      }
    }
  }
  return errors;
}
