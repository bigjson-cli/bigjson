// @vitest-environment happy-dom
// The tree of the filter popup, on the draft and the demo server. The popup around it is a
// stand-in: it opens nothing, and notes what the tree asks of it.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { DemoServer } from '../src/demo/server.ts';
import { FilterDraft } from '../src/filterdraft.ts';
import { type FilterTree, filterTree } from '../src/filtertree.ts';
import * as texts from '../src/texts/filter_popup.ts';
import { connect } from './connect.ts';
import { button, press } from './panels-page.ts';
import { fileOf } from './view.ts';

const RECORDS = [
  '{"level":"error","service":"api","path":"/v1/orders/1","latency_ms":900,"timeout_ms":500,"code":"200","mixed":"1","user agent":"curl","tags":["a","5"],"ok":true}',
  '{"level":"info","service":"billing","path":"/v1/users/2","latency_ms":12,"timeout_ms":500,"code":"404","mixed":1,"user agent":"x","tags":["b"],"ok":false}',
  '{"level":"info","service":"auth","path":"/v1/users/3","latency_ms":15,"timeout_ms":700,"code":"404","mixed":2,"user agent":"x","tags":[],"ok":false}',
];

/** The filter of section 4 of the design, as printed there. */
const DESIGN = `level == "error"
and latency_ms > timeout_ms
and (
  service == "api"
  or path startswith "/v1/orders"
)`;

/** Requests without an answer yet. */
let running = 0;
/** Waits until everything has been answered, and an answer has asked for nothing more. */
async function settle(): Promise<void> {
  for (let calm = 0; calm < 3; calm = running > 0 ? 0 : calm + 1) {
    await new Promise((resolve) => setTimeout(resolve));
  }
}

const open: FilterTree[] = [];
afterEach(() => {
  for (const tree of open.splice(0)) tree.close();
  document.body.replaceChildren();
  vi.useRealTimers();
});

async function popup(text = '', options: { field?: string; records?: readonly string[] } = {}) {
  const { records = RECORDS, ...given } = options;
  const server = new DemoServer({ samples: [fileOf(records)] });
  const { ask: send } = connect(server);
  const ask: typeof send = (op, fields) => {
    running += 1;
    return send(op, fields).finally(() => {
      running -= 1;
    });
  };
  const [first] = (await ask('hello', {})).files;
  if (!first) throw new Error('No file is open.');
  const container = { file: first.id, container: [] };
  const profile = await ask('profile.get', container);
  let part: FilterTree | null = null;
  /** Lets a test hold back the answers. */
  const gate = { hold: null as Promise<void> | null, isLost: false };
  const draft = new FilterDraft({
    analyze: (text, cursor) => ask('analyze', { ...container, text, cursor, tree: true }).catch(() => null),
    changed: () => part?.changed(),
  });
  const apply = vi.fn(async () => {});
  const showCode = vi.fn();
  if (text) await draft.start(text);
  let newest = 0;
  const complete = async (asked: string, cursor: number) => {
    newest += 1;
    const own = newest;
    const answer = await ask('analyze', { ...container, text: asked, cursor }).catch(() => null);
    await gate.hold;
    return own === newest && !gate.isLost ? answer : null;
  };
  const around = { session: { fields: { profile }, complete }, draft, apply, showCode };
  part = filterTree(around, given);
  open.push(part);
  document.body.append(part.host);
  await settle();
  const { host } = part;
  const all = <E extends HTMLElement = HTMLInputElement>(name: string) => [
    ...host.querySelectorAll<E>(`[data-part="${name}"]`),
  ];
  const box = (name: 'field' | 'op' | 'value' | 'code', row = 0) => {
    const rows = [...host.querySelectorAll('.ft-row')];
    const found = rows[row]?.querySelector<HTMLInputElement>(`[data-part="${name}"]`);
    if (!found) throw new Error(`Row ${row} has no box ${name}.`);
    return found;
  };
  const type = async (words: string, into: HTMLInputElement = active()) => {
    into.focus();
    into.value = words;
    into.dispatchEvent(new Event('input', { bubbles: true }));
    await settle();
  };
  const key = async (...keys: string[]) => {
    for (const one of keys) {
      press(one);
      await settle();
    }
  };
  const offers = () => [...host.querySelectorAll('.ft-list:not([hidden]) .item .text')].map(said);
  const rows = () =>
    [...host.querySelectorAll('.ft-row')].map((row) =>
      [...row.querySelectorAll<HTMLInputElement>('[data-part]')]
        .map((one) => one.value || said(one))
        .join(' | '),
    );
  const click = async (name: string, within: ParentNode = host) => {
    button(name, within).click();
    await settle();
  };
  /** Opens the list of a box and takes the entry. */
  const choose = async (from: HTMLElement, entry: string) => {
    from.focus();
    from.click();
    await settle();
    const item = [...host.querySelectorAll<HTMLElement>('.ft-list .item')].find(
      (one) => said(one.querySelector('.text')) === entry,
    );
    if (!item) throw new Error(`The list has no ${entry}: ${offers().join(', ')}`);
    item.click();
    await settle();
  };
  return {
    ...{ host, draft, apply, showCode, all, box, type, key, offers, rows, click, choose, gate, part, around },
  };
}
const said = (element: Element | null) => element?.textContent?.trim() ?? '';
const active = () => document.activeElement as HTMLInputElement;
const partOf = () => active().dataset.part;
/** `Tab`, as a browser moves the focus when nobody takes the key. */
const goOn = async (host: HTMLElement) => {
  const isFree = press('Tab');
  await settle();
  if (!isFree) return;
  const stops = [...host.querySelectorAll<HTMLElement>('input, textarea, button')];
  stops[stops.indexOf(active()) + 1]?.focus();
};

describe('the tree', () => {
  it('draws each kind of row', async () => {
    const page = await popup(
      `level == "error" and exists(code) and code in ["200", "404"] and latency_ms > timeout_ms
       and count(tags, . == "a") >= 2 and not (path contains "x")`,
    );
    expect(page.rows()).toEqual([
      'level | == | error',
      'code | exists',
      'code | in | 200, 404',
      'latency_ms | > | timeout_ms',
      'count(tags, . == "a") >= 2',
      'path | not contains | x',
    ]);
    const code = page.host.querySelector('.ft-code .badge') as HTMLElement;
    expect(code.title).toBe(texts.staysText);
    expect(page.draft.isApplied('')).toBe(false);
  });

  it('gives each value the switch that the answer has', async () => {
    const page = await popup(
      'level == path and level == "path" and code matches /x/ and code in ["a"] and code is uuid',
    );
    const words = [...page.host.querySelectorAll('.ft-row')].map((row) =>
      said(row.querySelector('.ft-switch .long')),
    );
    expect(words).toEqual([texts.isField, texts.isValue, '', '', '']);
  });

  it('draws six levels, and the seventh as code', async () => {
    const deep = (depth: number): string =>
      depth === 0 ? 'ok == true' : `(level == "l${depth}" ${depth % 2 ? 'and' : 'or'} ${deep(depth - 1)})`;
    const page = await popup(deep(7));
    expect(page.host.querySelectorAll('.ft-level')).toHaveLength(6);
    expect(page.all('code').map(({ value }) => value.replace(/\s+/g, ' '))).toEqual([
      '( level == "l1" and ok == true )',
    ]);
    const inside = page.host.querySelectorAll('.ft-level')[5] as HTMLElement;
    expect(() => button(texts.addLevel, inside)).toThrow();
    expect(() => button(texts.intoLevel, inside)).toThrow();
    expect(button(texts.addFilter, inside)).toBeTruthy();
  });

  it('leads to the code while the text has an error', async () => {
    const page = await popup('level ==');
    expect(said(page.host.querySelector('p'))).toBe(texts.hasError);
    await page.click(texts.goToCode);
    expect(page.showCode).toHaveBeenCalledOnce();
    await page.draft.setText('level == "a"');
    expect(page.rows()).toEqual(['level | == | a']);
  });

  it('says that 501 nodes are too long', async () => {
    const many = (count: number) => Array.from({ length: count }, (_, n) => `a == ${n}`).join(' and ');
    const page = await popup(many(500));
    expect(said(page.host.querySelector('p'))).toBe(texts.tooLong);
    await page.draft.setText(many(499));
    expect(page.rows()).toHaveLength(499);
  });

  it('shows names and values as text', async () => {
    const field = '."<b>\\n\u202ex"';
    const page = await popup(`${field} == "<img>\\n\u202ey" and code matches /a\nb/x`);
    expect(page.host.querySelector('img, b')).toBeNull();
    expect(page.box('field').value).toBe('."<b>\\n\\u202ex"');
    expect(page.box('value').value).toBe('"<img>\\n\\u202ey"');
    expect(page.box('code', 1).value).toBe('code matches /a\nb/x');
    // Typed as it stands, it means the same: the draft was not touched before.
    expect(page.draft.text).toContain(field);
    await page.type('"<img>\\n\\u202eyz"', page.box('value'));
    expect(page.draft.state.is).toBe('right');
    expect(page.draft.text).toContain(`${field} == "<img>\\n\\u202eyz"`);
  });
});

describe('an edit', () => {
  it.each(['"', "'"])('is quick with a long quote %s that is never closed', async (quote) => {
    const page = await popup();
    const words = `.${quote}${`\\${quote}`.repeat(100_000)}`;
    const start = performance.now();
    await page.type(words, page.box('field'));
    // It takes some milliseconds; it was seven seconds.
    expect(performance.now() - start).toBeLessThan(2_000);
    expect(page.box('field').value).toBe(words);
  });

  it('builds the filter of the design by keyboard alone', async () => {
    const page = await popup();
    const pick = async (words: string, into = active()) => {
      await page.type(words, into);
      await page.key('ArrowDown', 'Tab');
    };
    page.part.focus();
    await pick('lev');
    expect([partOf(), page.box('field').value]).toEqual(['op', 'level']);
    await goOn(page.host);
    await goOn(page.host);
    await pick('err');
    expect(page.draft.text).toBe('level == "error"');
    const press_ = async (name: string, at = -1) => {
      const found = [...page.host.querySelectorAll('button')].filter((one) => said(one) === name).at(at);
      found?.focus();
      found?.click();
      await settle();
    };
    await press_(texts.addFilter);
    expect(partOf()).toBe('field');
    await pick('late');
    await page.key('ArrowDown', 'ArrowDown', 'ArrowDown', 'Tab');
    expect([page.box('op', 1).textContent, partOf()]).toEqual(['>', 'value']);
    await pick('timeo');
    await press_(texts.addLevel);
    await page.type('service');
    await goOn(page.host);
    await goOn(page.host);
    await goOn(page.host);
    await page.type('api');
    page.box('field', 3).focus();
    await page.type('path');
    await goOn(page.host);
    await page.key('ArrowDown');
    while (said(page.host.querySelector('.ft-list [aria-selected="true"] .text')) !== 'startswith') {
      await page.key('ArrowDown');
    }
    await page.key('Tab');
    await page.type('/v1/orders');
    expect(page.draft.text).toBe(DESIGN);
    await page.key('Enter');
    expect(page.apply).toHaveBeenCalledOnce();
  });

  it('writes a choice from a list as the filter has it', async () => {
    const page = await popup();
    await page.choose(page.box('field'), '."user agent"');
    expect(partOf()).toBe('field');
    await page.choose(page.box('value'), 'curl');
    expect(page.draft.text).toBe('."user agent" == "curl"');
    await page.choose(page.box('value'), 'level');
    expect(page.draft.text).toBe('."user agent" == level');
    expect(said(page.host.querySelector('.ft-switch .long'))).toBe(texts.isField);
    await page.choose(page.box('op'), 'in');
    expect(page.box('value').value).toBe('');
    await page.choose(page.box('value'), 'curl');
    await page.choose(page.box('value'), 'x');
    expect(page.draft.text).toBe('."user agent" in ["curl", "x"]');
    expect(page.box('value').value).toBe('curl, x');
    page.box('value').focus();
    await page.key('ArrowDown');
    expect(page.offers()).toEqual([]);
    await page.type('curl, y', page.box('value'));
    await page.type('curl, X', page.box('value'));
    await page.key('ArrowUp', 'Enter');
    expect(page.draft.text).toBe('."user agent" in ["curl", "x"]');
    expect(page.apply).not.toHaveBeenCalled();
  });

  it('takes a function around a field', async () => {
    const page = await popup();
    await page.choose(page.box('field'), 'len(value)');
    expect(page.box('field').value).toBe('len(');
    expect(page.offers()).toContain('tags');
    await page.type('len(ta');
    await page.key('ArrowDown', 'Enter');
    expect(page.box('field').value).toBe('len(tags)');
    await page.key('ArrowDown');
    expect(page.offers().some((label) => /^(any|all|count|sum|exists|missing)\(/.test(label))).toBe(false);
  });

  it('offers the comparisons that fit the field', async () => {
    const page = await popup('ok == true and level == "a" and latency_ms > 1 and tags contains "a"');
    const offered = async (row: number) => {
      page.box('op', row).focus();
      page.box('op', row).click();
      await settle();
      const found = page.offers();
      await page.key('Escape');
      expect(page.offers()).toEqual([]);
      return found;
    };
    const always = ['is', 'is not', 'exists', 'missing'];
    const ofText = ['contains', 'not contains', 'icontains', 'startswith', 'endswith', 'matches'];
    const order = ['>', '>=', '<', '<='];
    expect(await offered(0)).toEqual(['==', '!=', ...always]);
    expect(await offered(1)).toEqual(['==', '!=', ...ofText, 'in', 'not in', ...always]);
    expect(await offered(2)).toEqual(['==', '!=', ...order, 'in', 'not in', ...always]);
    expect(await offered(3)).toEqual(['==', '!=', 'contains', 'not contains', ...always]);
    const every = ['==', '!=', ...order, ...ofText, 'in', 'not in', ...always];
    await page.type('unknown', page.box('field', 0));
    expect(await offered(0)).toEqual(every);
    for (const words of ['', 'len(', 'a b']) {
      await page.type(words, page.box('field', 0));
      expect(await offered(0)).toEqual(every);
    }
  });

  it('keeps the value with another comparison', async () => {
    const page = await popup('mixed == 1');
    const change = async (op: string) => {
      await page.choose(page.box('op'), op);
      return page.draft.text;
    };
    expect(await change('>')).toBe('mixed > 1');
    expect(await change('contains')).toBe('mixed contains 1');
    expect(await change('exists')).toBe('exists(mixed)');
    expect(await change('contains')).toBe('mixed contains 1');
    expect(await change('not contains')).toBe('not (mixed contains 1)');
    expect(await change('in')).toBe('mixed in [1]');
    expect(await change('matches')).toBe('mixed matches /1/');
    expect(await change('is')).toBe('');
    expect(page.draft.state).toMatchObject({ is: 'unfinished', wants: 'value' });
    await page.choose(page.box('value'), 'number');
    expect(await change('is not')).toBe('mixed is not number');
    expect(await change('==')).toBe('');
    const list = await popup('mixed in [1, 2]');
    await list.choose(list.box('op'), '==');
    expect(list.draft.text).toBe('mixed == 1');
  });

  it('knows an empty list from an empty box', async () => {
    const page = await popup('code in []');
    expect(page.draft.state.is).toBe('right');
    await page.type('4', page.box('value'));
    await page.type('', page.box('value'));
    expect(page.draft.state).toMatchObject({ is: 'unfinished', wants: 'value' });
    expect(page.draft.text).toBe('');
  });

  it('reads a value by the types that the sample has seen', async () => {
    const page = await popup('code == "a" and mixed == "a" and tags contains "a"');
    for (const row of [0, 1, 2]) await page.type('5', page.box('value', row));
    // `tags` has texts alone, and `contains` asks for its items.
    expect(page.draft.text).toBe('code == "5"\nand mixed == 5\nand tags contains "5"');
  });

  it('finds the types of a field of the items of a record that is a list', async () => {
    const records = ['[{"id":"4"},{"id":"5"}]', '[["x"]]'];
    for (const field of ['.[].id', '.[*].id']) {
      const page = await popup(`${field} == "a"`, { records });
      await page.type('5', page.box('value'));
      expect(page.draft.text).toBe(`${field} == "5"`);
    }
  });

  it('is one step for a box', async () => {
    const page = await popup('level == "a" and code == "b"');
    await page.type('x', page.box('value'));
    await page.type('xy', page.box('value'));
    await page.type('z', page.box('value', 1));
    await page.draft.undo();
    expect(page.draft.text).toBe('level == "xy"\nand code == "b"');
    await page.draft.undo();
    expect(page.draft.text).toBe('level == "a" and code == "b"');
    expect(page.rows()).toEqual(['level | == | a', 'code | == | b']);
  });

  it.each(['mixed', 'code'])('keeps a number of %s with a line break in it', async (field) => {
    for (const gap of ['\n', '\t', ' \n ']) {
      const page = await popup(`${field} in [-${gap}5, 3]`);
      expect(page.box('value').value).toBe('- 5, 3');
      await page.type('- 5, 4', page.box('value'));
      // `code` has texts alone, so what is new there is one. What was there stays a number.
      expect(page.draft.text).toBe(`${field} in [- 5, ${field === 'code' ? '"4"' : '4'}]`);
      expect(page.draft.state.is).toBe('right');
    }
  });

  it('reads what is in the quotes of a value', async () => {
    const page = await popup();
    await page.type('path', page.box('field'));
    for (const [words, pattern] of [
      ['"1"', '/1/'],
      [`'a"b\\'c'`, `/a"b'c/`],
    ] as const) {
      await page.choose(page.box('op'), '==');
      await page.type(words, page.box('value'));
      await page.choose(page.box('op'), 'matches');
      expect(page.draft.text).toBe(`path matches ${pattern}`);
    }
  });

  it('changes nothing with a choice that is there already', async () => {
    const text = '(level=="a")&&(code == "b")';
    const page = await popup(text);
    await page.click('and');
    await page.choose(page.box('op'), '==');
    expect(partOf()).toBe('op');
    expect(page.draft.text).toBe(text);
    await page.type('c', page.box('value'));
    await page.draft.undo();
    // There was one step, and no other.
    expect(page.draft.text).toBe(text);
  });

  it('turns the switch, and empties the box', async () => {
    const page = await popup('level == "error"');
    await page.click(texts.toField);
    expect(page.draft.state).toMatchObject({ is: 'unfinished', wants: 'other' });
    expect([partOf(), active().value]).toEqual(['value', '']);
    expect(page.offers()).toContain('path');
    await page.key('ArrowDown', 'Enter');
    expect(page.draft.text).toMatch(/^level == [a-z]/);
  });

  it('gives back the words of before when they are typed again', async () => {
    const page = await popup('code == 200 and level == "a"');
    await page.type('20', page.box('value'));
    expect(page.draft.text).toContain('code == "20"');
    await page.type('200', page.box('value'));
    expect(page.draft.text).toContain('code == 200\n');
  });

  it('makes and takes levels', async () => {
    const page = await popup('level == "a" and code == "b"');
    await page.click(texts.addLevel);
    expect(page.host.querySelectorAll('.ft-row')).toHaveLength(4);
    const inner = () => page.host.querySelectorAll<HTMLElement>('.ft-level')[1] as HTMLElement;
    expect(button('or', inner()).getAttribute('aria-pressed')).toBe('true');
    expect(inner().getAttribute('aria-label')).toBe(texts.oneIsEnough);
    await page.type('path');
    await page.type('c', page.box('value', 2));
    expect(page.draft.text).toBe('level == "a"\nand code == "b"\nand (\n  path == "c"\n)');
    await page.click('not', inner());
    expect(page.draft.text).toContain('and not (\n');
    expect(inner().getAttribute('aria-label')).toBe(texts.noOneMayPass);
    await page.click('or');
    expect(page.draft.text).toMatch(/^level == "a"\nor code/);
    await page.click(texts.removeEmpty, inner());
    await page.click(texts.removeRow('path'), inner());
    expect(page.host.querySelectorAll('.ft-level')).toHaveLength(1);
    await page.click(texts.intoLevel);
    expect(page.rows()).toEqual(['level | == | a', ' | == | ', 'code | == | b']);
    expect([partOf(), active() === page.box('field', 1)]).toEqual(['field', true]);
    expect(button('and', inner()).getAttribute('aria-pressed')).toBe('true');
    await page.click(texts.removeLevel);
    await page.click(texts.removeRow('code'));
    // The top stays, with an empty row.
    expect(page.rows()).toEqual([' | == | ']);
    expect(page.draft.state.is).toBe('empty');
  });

  it('never loses the focus', async () => {
    const page = await popup('a == 1 and (b == 2 or c == 3) and d == 4');
    await page.click(texts.removeRow('d'));
    expect(active()).toBe(page.box('value', 2));
    await page.click('not', page.host.querySelectorAll<HTMLElement>('.ft-level')[1]);
    expect(said(active())).toBe('not');
    await page.click(texts.removeRow('a'));
    expect(active()).toBe(page.box('field', 0));
    await page.click(texts.removeLevel);
    expect(active()).toBe(page.box('field', 0));
    await page.click(texts.removeEmpty);
    expect(active()).toBe(page.box('field', 0));
    await page.type('x');
    await page.type('1', page.box('value'));
    await page.draft.undo();
    expect(active()).toBe(page.box('value'));
    await page.draft.undo();
    await page.draft.undo();
    expect(page.host.contains(active())).toBe(true);
    // The draft has no tree for a moment.
    page.box('field').focus();
    const settled = page.draft.setText('z == 1');
    expect(said(page.host.querySelector('p'))).toBe(texts.reading);
    await settled;
    expect(active()).toBe(page.box('field'));
  });

  it('does not pull the focus back when it has gone on', async () => {
    const page = await popup('level == "a"');
    const other = document.createElement('button');
    document.body.append(other);
    page.box('field').focus();
    const settled = page.draft.setText('z == 1');
    other.focus();
    await settled;
    expect(page.rows()).toEqual(['z | == | 1']);
    expect(active()).toBe(other);
  });

  it('draws no other row for a key', async () => {
    const page = await popup(Array.from({ length: 300 }, (_, n) => `level == "l${n}"`).join(' and '));
    const rows = [...page.host.querySelectorAll('.ft-row')];
    const boxes = page.all('value');
    const seen: MutationRecord[] = [];
    const observer = new MutationObserver((records) => seen.push(...records));
    observer.observe(page.host, { subtree: true, childList: true });
    await page.type('new', page.box('value', 150));
    seen.push(...observer.takeRecords());
    const drawn = seen.filter(({ target }) => !(target as Element).closest('.ft-list'));
    expect(drawn).toEqual([]);
    expect([...page.host.querySelectorAll('.ft-row')]).toEqual(rows);
    expect(page.all('value').every((box, at) => box === boxes[at])).toBe(true);
    await page.draft.undo();
    observer.disconnect();
    expect(page.all('value').filter((box, at) => box !== boxes[at])).toEqual([page.box('value', 150)]);
    expect(page.box('value', 150).value).toBe('l150');
  });

  it('leaves every other box as it was', async () => {
    const others = `a == 'x' and b == 1.0 and count(tags, . == "a") >= 2 and not (not (c == "y") or d == 5e1)`;
    const page = await popup(`level == "a" and ${others}`);
    await page.type('b', page.box('value'));
    for (const words of [
      `a == 'x'`,
      'b == 1.0',
      'count(tags, . == "a") >= 2',
      'not (c == "y")',
      'd == 5e1',
    ]) {
      expect(page.draft.text).toContain(words);
    }
  });

  it('edits a row of code', async () => {
    const page = await popup('count(tags, . == "a") >= 2 and level == "a"');
    await page.type('count(tags, . == "b") >= 3', page.box('code'));
    expect(page.draft.text).toContain('count(tags, . == "b") >= 3');
    expect(page.draft.state.is).toBe('right');
    await page.key('Enter');
    expect(page.apply).toHaveBeenCalledOnce();
  });

  it('leaves the box of code alone while somebody types, and shows no parentheses of its own', async () => {
    const page = await popup('count(tags, . == "a") >= 2 and level == "a"');
    const box = page.box('code');
    await page.type('code == "1" or ok == true', box);
    expect(page.draft.text).toBe('(code == "1" or ok == true)\nand level == "a"');
    expect([active() === box, page.box('code') === box]).toEqual([true, true]);
    await page.type('b', page.box('value', 1));
    await page.type('ok == true', page.box('code'));
    await page.draft.undo();
    expect(page.box('code').value).toBe('code == "1" or ok == true');
  });

  it('makes a row for a field that was clicked', async () => {
    const plain = await popup('level == "a"', { field: 'code' });
    plain.part.focus();
    expect(plain.rows()).toEqual(['level | == | a', 'code | == | ']);
    expect(active()).toBe(plain.box('value', 1));
    const either = await popup('level == "a" or level == "b"', { field: 'code' });
    expect(either.host.querySelectorAll('.ft-level')).toHaveLength(2);
    await either.type('1', either.box('value', 2));
    expect(either.draft.text).toBe('(\n  level == "a"\n  or level == "b"\n)\nand code == "1"');
    const negated = await popup('not (level == "a" and code == "b")', { field: 'ok' });
    expect(negated.host.querySelectorAll('.ft-level')).toHaveLength(2);
    // A second click finds the row that waits for its value, and another field gets one of its own.
    const twice = await popup('level == "a"', { field: 'code' });
    twice.part.close();
    const second = filterTree(twice.around, { field: 'code' });
    open.push(second);
    twice.host.replaceChildren(second.host);
    second.focus();
    expect(twice.rows()).toEqual(['level | == | a', 'code | == | ']);
    expect(active()).toBe(twice.box('value', 1));
    second.close();
    const full = filterTree(twice.around, { field: 'level' });
    open.push(full);
    twice.host.replaceChildren(full.host);
    expect(twice.rows()).toEqual(['level | == | a', 'code | == | ', 'level | == | ']);
    // Nothing is missing in this one.
    const whole = await popup('exists(code)', { field: 'code' });
    expect(whole.rows()).toHaveLength(2);
    const empty = await popup('', { field: 'code' });
    expect(empty.rows()).toEqual(['code | == | ']);
    // An empty row counts for nothing, and goes.
    await empty.type('1', empty.box('value'));
    await empty.click(texts.addFilter);
    empty.part.close();
    const again = filterTree(empty.around, { field: 'ok' });
    open.push(again);
    expect([...again.host.querySelectorAll('.ft-row')]).toHaveLength(2);
    // The one that was closed draws no more.
    expect(empty.rows()).toHaveLength(2);
    expect(empty.rows()[1]).toBe(' | == | ');
  });
});

describe('a list', () => {
  const MANY = JSON.stringify(
    Object.fromEntries([
      ['a (b)', 'x'],
      ['c\u202ed', 'x'],
      ...Array.from({ length: 250 }, (_, n) => [`f${n}`, n]),
    ]),
  );

  it('ends a function around a name with parentheses', async () => {
    const page = await popup('', { records: [MANY] });
    await page.type('len(."a', page.box('field'));
    await page.key('ArrowDown', 'Enter');
    expect(page.box('field').value).toBe('len(."a (b)")');
  });

  it('draws 200 entries, and shows a sign that turns the text as an escape', async () => {
    const page = await popup('', { records: [MANY] });
    page.box('field').focus();
    page.box('field').click();
    await settle();
    expect(page.offers()).toHaveLength(200);
    expect(page.offers()).toContain('."c\\u202ed"');
  });

  it('goes when its box loses the focus, and not for a press on it', async () => {
    const page = await popup('level == "a"');
    page.box('field').focus();
    await page.key('ArrowDown');
    const list = page.host.querySelector('.ft-list') as HTMLElement;
    for (const type of ['pointerdown', 'mousedown']) {
      expect(list.dispatchEvent(new Event(type, { bubbles: true, cancelable: true }))).toBe(false);
    }
    expect(page.offers()).not.toEqual([]);
    page.box('value').focus();
    expect(page.offers()).toEqual([]);
  });

  it('follows its box when something scrolls', async () => {
    const page = await popup('level == "a"');
    const box = page.box('field');
    let top = 100;
    box.getBoundingClientRect = () => new DOMRect(10, top, 200, 30);
    box.focus();
    await page.key('ArrowDown');
    const list = page.host.querySelector('.ft-list') as HTMLElement;
    expect(list.style.top).toBe('133px');
    top = 60;
    page.host.dispatchEvent(new Event('scroll'));
    expect(list.style.top).toBe('93px');
  });

  it('never puts an entry in place of what was typed after it', async () => {
    const page = await popup('service in ["a"]');
    await page.type('ap', page.box('value'));
    expect(page.offers()).toEqual(['api']);
    const old = page.host.querySelector<HTMLElement>('.ft-list .item');
    // From here on no answer comes.
    page.gate.isLost = true;
    await page.type('one, two, bil', page.box('value'));
    expect(page.offers()).toEqual([]);
    await page.key('ArrowDown', 'Enter');
    old?.click();
    await settle();
    expect(page.box('value').value).toBe('one, two, bil');
    expect(page.draft.text).toBe('service in ["one", "two", "bil"]');
    page.gate.isLost = false;
    await page.type('one, two, bil', page.box('value'));
    await page.key('ArrowDown', 'Enter');
    expect(page.draft.text).toBe('service in ["one", "two", "billing"]');
  });

  it('takes no entry before the page has heard of the new text', async () => {
    const page = await popup('service in ["a"]');
    await page.type('ap', page.box('value'));
    const box = page.box('value');
    box.value = 'one, two';
    page.host.querySelector<HTMLElement>('.ft-list .item')?.click();
    await settle();
    expect([page.box('value') === box, box.value]).toEqual([true, 'one, two']);
  });

  it('takes no entry for a box that was drawn anew', async () => {
    const page = await popup('service == "a"');
    await page.type('ap', page.box('value'));
    const old = page.host.querySelector<HTMLElement>('.ft-list .item');
    await page.draft.undo();
    old?.click();
    await settle();
    expect(page.draft.text).toBe('service == "a"');
  });

  it('does not offer what stands there already', async () => {
    const page = await popup('service == "a"');
    await page.type('ap', page.box('value'));
    expect(page.offers()).toEqual(['api']);
    await page.type('api', page.box('value'));
    expect(page.offers()).toEqual([]);
  });

  it('drops an answer for another text of the box', async () => {
    const page = await popup('level == "a"');
    let letIn = () => {};
    page.gate.hold = new Promise((resolve) => {
      letIn = resolve;
    });
    const box = page.box('field');
    box.focus();
    box.click();
    box.value = 'lev';
    letIn();
    await settle();
    expect(page.offers()).toEqual([]);
  });

  it('drops an answer that comes too late', async () => {
    const page = await popup('level == "a"');
    let letIn = () => {};
    page.gate.hold = new Promise((resolve) => {
      letIn = resolve;
    });
    page.box('field').focus();
    page.box('field').click();
    page.box('value').focus();
    letIn();
    await settle();
    expect(page.offers()).toEqual([]);
  });

  it('closes on Esc before the popup sees the key', async () => {
    const page = await popup('level == "a"');
    const heard = vi.fn();
    document.body.addEventListener('keydown', heard);
    page.box('field').focus();
    await page.key('ArrowDown');
    expect(active().getAttribute('aria-expanded')).toBe('true');
    heard.mockClear();
    await page.key('Escape');
    expect([active().getAttribute('aria-expanded'), heard.mock.calls.length]).toEqual(['false', 0]);
    await page.key('Escape');
    expect(heard).toHaveBeenCalledOnce();
    document.body.removeEventListener('keydown', heard);
  });

  it('chooses nothing by itself, so Enter applies', async () => {
    const page = await popup();
    page.part.focus();
    await page.type('le');
    expect(page.offers()).toContain('level');
    await page.key('Enter');
    expect(page.apply).toHaveBeenCalledOnce();
    expect(page.box('field').value).toBe('le');
  });
});

describe('Enter', () => {
  it('is no key of the tree with Ctrl, nor while a letter is composed', async () => {
    const page = await popup('level == "a"');
    page.box('value').focus();
    for (const more of [{ ctrlKey: true }, { metaKey: true }, { isComposing: true }]) {
      active().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, ...more }));
    }
    expect(page.apply).not.toHaveBeenCalled();
  });
});

describe('a wrong row', () => {
  const FILTER = 'level == "a" and (code == "b" or path == "c")';
  const marked = (page: Awaited<ReturnType<typeof popup>>) => [
    ...page.host.querySelectorAll('[aria-invalid="true"]'),
  ];

  it.each(['a b', 'a == 1 or b', 'len(a', ')', 'a) or (b'])(
    'is marked for %s, and no other',
    async (words) => {
      const page = await popup(FILTER);
      const box = page.box('field', 1);
      await page.type(words, box);
      page.box('value', 0).focus();
      await settle();
      expect(marked(page)).toEqual([box]);
      const message = document.getElementById(box.getAttribute('aria-describedby') ?? '');
      expect(message?.closest('.ft-row')).toBe(box.closest('.ft-row'));
      expect(said(message)).not.toBe('');
      await page.type('code', box);
      expect(page.host.querySelector('[aria-invalid], [aria-describedby], .ft-wrong')).toBeNull();
    },
  );

  it('is marked at its value and at its code', async () => {
    const page = await popup('code is uuid and count(tags, . == "a") >= 2');
    await page.type('nonsense', page.box('value'));
    page.box('field').focus();
    await settle();
    expect(marked(page)).toEqual([page.box('value')]);
    await page.type('uuid', page.box('value'));
    await page.type('count(', page.box('code', 1));
    page.box('field').focus();
    await settle();
    expect(marked(page)).toEqual([page.box('code', 1)]);
  });

  it('stays marked for each key while another row is not finished', async () => {
    const page = await popup(FILTER);
    await page.type('a b', page.box('field', 1));
    page.box('value').focus();
    await settle();
    await page.type('', page.box('value'));
    expect(page.draft.state.is).toBe('unfinished');
    expect(marked(page)).toEqual([page.box('field', 1)]);
    const box = page.box('field', 2);
    box.value = 'pat';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    // Before the answer.
    expect(marked(page)).toEqual([page.box('field', 1)]);
    await settle();
    expect(marked(page)).toEqual([page.box('field', 1)]);
  });

  it('says a long message cut, and without signs that turn it', async () => {
    const page = await popup(FILTER);
    await page.type('a b', page.box('field', 1));
    const { wrong } = page.draft;
    const message = `\u202e${'x'.repeat(400)}`;
    Object.defineProperty(page.draft, 'wrong', { get: () => ({ ...wrong, message }) });
    page.box('value').focus();
    await settle();
    expect(said(page.host.querySelector('.ft-wrong'))).toBe(`\\u202e${'x'.repeat(194)}…`);
  });

  it('gets some time while somebody types', async () => {
    const page = await popup(FILTER);
    const timers = vi.spyOn(globalThis, 'setTimeout');
    await page.type('a b', page.box('field', 1));
    expect(marked(page)).toEqual([]);
    const waits = timers.mock.calls.filter(([, delay]) => delay === 800);
    timers.mockRestore();
    expect(waits).toHaveLength(1);
    const [[tell] = []] = waits;
    (tell as () => void)();
    expect(marked(page)).toEqual([page.box('field', 1)]);
    // Once it is said, it follows the typing.
    await page.type('a b c', page.box('field', 1));
    expect(marked(page)).toEqual([page.box('field', 1)]);
  });
});
