// Reads a map (docs/spec/FORMAT.md). A line that does not fit the form is an error, so that
// no fact passes unchecked.

export const SECTIONS = [
  'about', 'options', 'objects', 'collections', 'statuses', 'kinds', 'terms', 'codes',
  'transitions', 'actions', 'rules', 'effects', 'fields', 'events',
];

const HEAD = /^### ([TA])-(\d+)(?: ([\w,-]+)(?:>([\w-]+))?)?(?: "(.*)")?$/;
const IDS = '[\\w.-]+(?:; [\\w.-]+)*';
const GUARD = new RegExp(`^g(\\d+) (\\S+) (\\S+) \\| (.*) \\| (.*) \\| text (${IDS})(?: page (${IDS}))? \\| fn (.+)$`);
const KEYS = ['actor', 'when', 'api', 'perm', 'who', 'screen', 'fn', 'read', 'look', 'w', 'ev', 'fx'];

export const list = (field) => field.split(';').map((item) => item.trim()).filter(Boolean);

/** The steps for which a rule or an effect matters: what stands behind its `at`. */
export const stepsOf = (row) => list(row.cells[row.text.startsWith('R-') ? 3 : 4] ?? '');

const ROWS = {
  about: /^([^|]+?) \| (.+)$/,
  options: /^(--[\w-]+) \| (.+)$/,
  objects: /^([^|]+?) \| (.+)$/,
  collections: /^([\w.-]+)=(.+)$/,
  statuses: /^([\w-]+) (?:"(.*)"|-) (open|closed)$/,
  kinds: /^([\w.-]+) (?:"(.*)"|-) \| (.+)$/,
  terms: /^"(.+)" \| ([^|]+) \| (.+)$/,
  codes: /^([\w-]+) \| "(.*)" \| text ([\w.-]+)$/,
  rules: /^R-(\d+) \| (.+) \| fn (.+?)(?: \| at (.+))?$/,
  effects: /^E-(\d+) \| ([^|]+) \| (.+) \| fn (.+?)(?: \| at (.+))?$/,
  fields: /^([\w.-]+) \| ([^|]+) \| (.+)$/,
  events: /^([\w.-]+) \| (".*"|nothing) \| (.+)$/,
};

export function parseMap(text) {
  const map = { feature: null, release: null, sections: {}, blocks: [], lines: [], errors: [] };
  const wrong = (line, msg = 'this line cannot be read') => map.errors.push({ line, msg });
  let section = null;
  let block = null;
  const lines = text.split('\n');
  map.lines = lines;
  lines.forEach((raw, at) => {
    const line = at + 1;
    const value = raw.trimEnd();
    if (at === 0) {
      map.feature = /^# map: ([\w-]+)$/.exec(value)?.[1] ?? null;
      if (!map.feature) wrong(line, 'the first line is not `# map: <feature>`');
      return;
    }
    if (at === 1) {
      map.release = /^release bigjson=([0-9a-f]{40})$/.exec(value)?.[1] ?? null;
      if (!map.release) wrong(line, 'the second line is not `release bigjson=<full commit>`');
      return;
    }
    if (value === '') return;
    if (value.startsWith('## ')) {
      const name = value.slice(3);
      block = null;
      if (!SECTIONS.includes(name)) wrong(line, `there is no section \`${name}\``);
      else if (section && SECTIONS.indexOf(name) <= SECTIONS.indexOf(section)) wrong(line, `the section \`${name}\` is out of order`);
      section = name;
      map.sections[name] ??= [];
      return;
    }
    if (!SECTIONS.includes(section)) return wrong(line);
    if (section === 'transitions' || section === 'actions') {
      if (value.startsWith('### ')) {
        const head = HEAD.exec(value);
        const letter = section === 'actions' ? 'A' : 'T';
        // A transition leads from a status to one; an action names those in which it can be done.
        if (!head || head[1] !== letter || !head[3] || (letter === 'T') !== Boolean(head[4])) return wrong(line);
        const [, , n, from, to, label] = head;
        block = {
          id: `${letter}-${n}`, letter, n: Number(n), line,
          from: from?.split(',') ?? [], to: to ?? null, label: label ?? null,
          props: {}, guards: [], lines: [{ line, text: value }],
        };
        map.blocks.push(block);
        return;
      }
      if (!block) return wrong(line);
      block.lines.push({ line, text: value });
      const guard = GUARD.exec(value);
      if (guard) {
        const [, n, kinds, code, must, data, message, shown, functions] = guard;
        block.guards.push({ n: Number(n), line, kinds: kinds === '*' ? [] : kinds.split(','), code, must, data: list(data), texts: message === '-' ? [] : list(message), pages: list(shown ?? ''), fns: list(functions) });
        return;
      }
      const pair = /^(\w+): (.+)$/.exec(value);
      if (!pair || !KEYS.includes(pair[1]) || block.props[pair[1]]) {
        const counted = /^g(\d+) /.exec(value);
        if (counted) block.guards.push({ n: Number(counted[1]), line, unread: true, kinds: [], data: [], texts: [], pages: [], fns: [] });
        return wrong(line);
      }
      block.props[pair[1]] = { value: pair[2], line };
      return;
    }
    const found = ROWS[section].exec(value);
    if (!found) return wrong(line);
    map.sections[section].push({ line, cells: found.slice(1), text: value });
  });
  return map;
}
