// @vitest-environment happy-dom
// The chain above the filter bar, the button "Next stage" and `Ctrl Enter`.
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import type { TabPlace } from '../src/files.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import { until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { closePages, openPage } from './panels-page.ts';
import { fileOf } from './view.ts';

afterEach(closePages);

const LINES: SampleFile = {
  ...fileOf(Array.from({ length: 100 }, (_, n) => JSON.stringify({ n, odd: n % 2 === 1, d: n % 10 }))),
  name: 'numbers.jsonl',
};

async function show() {
  const page = await openPage({ samples: [LINES] });
  const { session, backend } = page;
  const place = session.place as TabPlace;
  const input = $('query') as HTMLInputElement;
  const type = (text: string) => {
    input.value = text;
    input.dispatchEvent(new InputEvent('input', { bubbles: true }));
  };
  /** Makes a stage of this filter. */
  const make = async (text: string) => {
    await session.setFilter(text);
    await session.stages.next();
    await settle();
  };
  const chain = $('stage-chain');
  const parts = () => [...chain.querySelectorAll<HTMLButtonElement>('button')];
  const labels = () => parts().map((part) => part.querySelector('.label')?.textContent ?? part.textContent);
  const next = $('next-stage') as HTMLButtonElement;
  const editing = () => chain.querySelector('[role="status"]')?.textContent ?? '';
  const key = (name: string, init: KeyboardEventInit = {}) =>
    input.dispatchEvent(
      new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init }),
    );
  return {
    ...{ session, backend, place, input, type, make, chain, parts, labels, next, editing, key },
    sent: (op: 'stages.change' | 'view.open') => backend.count(op),
  };
}

describe('the chain', () => {
  it('there is no chain without a stage', async () => {
    const { chain, make, session, labels } = await show();
    expect(chain.hidden).toBe(true);
    await make('odd == true');
    expect(chain.hidden).toBe(false);
    expect(labels()).toEqual([filterBar.allRecords, 'odd == true']);
    await session.stages.remove(1);
    await settle();
    expect(chain.hidden).toBe(true);
  });

  it('a part of the chain shows its stage', async () => {
    const { make, parts, place, session } = await show();
    await make('odd == true');
    await make('n > 50');
    const current = () => parts().map((part) => part.getAttribute('aria-current'));
    expect(current()).toEqual([null, null, 'true']);
    expect(parts().every((part) => part.type === 'button')).toBe(true);

    parts()[1]?.click();
    await settle();
    expect(place.stage).toBe(1);
    expect(current()).toEqual([null, 'true']);
    // A button is pressed with `Enter` by the browser: what that does is a click.
    parts()[0]?.click();
    await settle();
    expect(place.stage).toBeNull();
    expect(session.place?.filter).toBeNull();
  });

  it('a part has the whole filter as its tooltip, cut when it is very long', async () => {
    const { make, parts, session } = await show();
    const long = `d == 1 or n == ${'9'.repeat(5_000)}`;
    await make(long);
    await session.stages.showRest(1);
    await settle();
    const [, rest] = parts();
    expect(rest?.title.startsWith(filterBar.restOf('d == 1'))).toBe(true);
    expect((rest?.title.length ?? 0) < 1_100).toBe(true);
    expect((rest?.textContent?.length ?? 0) < 300).toBe(true);
  });

  it('a count is filled when it is known', async () => {
    const { backend, session, parts, place } = await show();
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'view.count';
    await session.setFilter('odd == true');
    await session.stages.next();
    await settle();
    const counts = () => parts().map((part) => part.querySelector('.count')?.textContent);
    expect(counts()).toEqual(['100', filterBar.countUnknown]);
    backend.letIn();
    await until(() => session.stages.countOf(place, 1) !== null, 'the count');
    expect(counts()).toEqual(['100', '50']);
  });

  it('a long chain keeps its ends', async () => {
    // Nothing is laid out here: every part is 100px wide, and the chain 400px.
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(function (this: HTMLElement) {
      return this.id === 'stage-chain' ? 400 : 0;
    });
    vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockImplementation(function (this: HTMLElement) {
      return this.querySelectorAll('button').length * 100;
    });
    const { make, labels, parts, place } = await show();
    for (let n = 0; n < 20; n++) await make(`n >= ${n}`);
    expect(place.stages.length).toBe(20);
    expect(labels()).toEqual([filterBar.allRecords, filterBar.middleStages, 'n >= 18', 'n >= 19']);

    const more = parts()[1] as HTMLButtonElement;
    expect(more.getAttribute('aria-label')).toBe(filterBar.moreStages(18));
    expect(more.getAttribute('aria-haspopup')).toBe('menu');
    more.click();
    const items = [...document.querySelectorAll<HTMLButtonElement>('.popover [role="menuitem"]')];
    expect(items.map((item) => item.querySelector('.text')?.textContent)).toEqual(
      Array.from({ length: 18 }, (_, n) => `n >= ${n}`),
    );
    items[2]?.click();
    await settle();
    expect(place.stage).toBe(3);
    expect(labels()).toEqual([filterBar.allRecords, 'n >= 0', 'n >= 1', 'n >= 2']);
  });

  it('the menu stays open while other parts are drawn anew', async () => {
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(function (this: HTMLElement) {
      return this.id === 'stage-chain' ? 300 : 0;
    });
    vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockImplementation(function (this: HTMLElement) {
      return this.querySelectorAll('button').length * 100;
    });
    const { make, parts, session } = await show();
    for (let n = 0; n < 4; n++) await make(`n >= ${n}`);
    const items = () => document.querySelectorAll('.popover [role="menuitem"]').length;
    parts()[1]?.focus();
    parts()[1]?.click();
    expect(items()).toBe(2);
    const item = document.activeElement;
    // The last part gets another label: all are drawn anew.
    await session.stages.rename(4, 'last one');
    await settle();
    expect(parts().at(-1)?.textContent).toContain('last one');
    expect(items()).toBe(2);
    expect(document.activeElement).toBe(item);
  });

  it('the focus is not lost', async () => {
    const { make, parts, chain, session } = await show();
    await make('odd == true');
    await make('n > 50');
    const top = parts()[0] as HTMLButtonElement;
    top.focus();
    top.click();
    await settle();
    expect(document.activeElement).toBe(parts()[0]);
    expect(chain.contains(document.activeElement)).toBe(true);

    // A part that goes away gives the focus to the current one.
    await session.stages.show(2);
    await settle();
    parts()[2]?.focus();
    await session.stages.remove(2);
    await settle();
    expect(document.activeElement).toBe(parts()[1]);

    await session.stages.remove(1);
    await settle();
    expect(document.activeElement).toBe($('viewport'));
  });
});

describe('next stage', () => {
  it('next stage is off with an empty bar', async () => {
    const { next, type, session } = await show();
    expect(next.disabled).toBe(true);
    type('odd == true');
    expect(next.disabled).toBe(false);
    type('   ');
    expect(next.disabled).toBe(true);
    await session.setFilter('odd == true');
    expect(next.disabled).toBe(false);
    expect(next.title).toBe(filterBar.makeStage);
  });

  it('makes a stage of what stands in the bar, and keeps the focus', async () => {
    const { next, type, place, input } = await show();
    type('odd == true');
    next.focus();
    next.click();
    await settle();
    expect(place.stage).toBe(1);
    expect(next.disabled).toBe(true);
    expect(document.activeElement).toBe(input);
  });

  it('next stage is off while a stage is edited', async () => {
    const { make, session, next, key, type, place, input, sent } = await show();
    await make('odd == true');
    await session.stages.edit(1);
    await settle();
    type('n > 3');
    expect(next.disabled).toBe(true);
    const before = [sent('stages.change'), sent('view.open')];
    key('Enter', { ctrlKey: true });
    key('Enter', { metaKey: true });
    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'n', bubbles: true, cancelable: true }));
    await settle();
    expect([sent('stages.change'), sent('view.open')]).toEqual(before);
    expect([input.value, place.editing]).toEqual(['n > 3', 1]);
  });

  it('ctrl enter makes a stage', async () => {
    const { key, type, place, sent } = await show();
    type('odd == true');
    key('Enter');
    await settle();
    expect(place.stages).toEqual([]);
    type('n > 3');
    key('Enter', { ctrlKey: true });
    await settle();
    expect(place.stages.map(({ text }) => text)).toEqual(['n > 3']);
    type('d == 1');
    key('Enter', { metaKey: true });
    await settle();
    expect(place.stages.map(({ text }) => text)).toEqual(['n > 3', 'd == 1']);
    expect(sent('stages.change')).toBe(2);
    // With Shift or Alt it is another key.
    type('d == 2');
    key('Enter', { ctrlKey: true, shiftKey: true });
    key('Enter', { ctrlKey: true, altKey: true });
    await settle();
    expect(sent('stages.change')).toBe(2);
  });

  it('nothing but what Enter does while the completion list is open', async () => {
    const { key, type, input, place, sent } = await show();
    type('odd == tr');
    input.setSelectionRange(9, 9);
    input.focus();
    key(' ', { ctrlKey: true });
    await until(() => input.getAttribute('aria-expanded') === 'true', 'the list');
    const before = input.value;
    key('Enter', { ctrlKey: true });
    await settle();
    // `Enter` there takes the completion, and no stage is made.
    expect(input.value).not.toBe(before);
    expect([place.stages, sent('stages.change')]).toEqual([[], 0]);
  });

  it('no list of completions comes after the stage is made', async () => {
    const { key, type, input, backend, place } = await show();
    // The list is answered before the stage, while its text still stands in the bar.
    backend.reply = ({ op }) => (op === 'analyze' || op === 'stages.change' ? 'hold' : undefined);
    input.focus();
    type('odd == tr');
    input.setSelectionRange(9, 9);
    await until(() => backend.count('analyze') > 0, 'the question');
    type('odd == true');
    // In the name of the field, where there is something to offer.
    input.setSelectionRange(2, 2);
    await settle();
    key('Enter', { ctrlKey: true });
    backend.release();
    await settle();
    expect(place.stages.length).toBe(1);
    expect(input.getAttribute('aria-expanded')).toBe('false');
  });

  it('a filter that does not parse makes no stage', async () => {
    const { key, type, place, input, sent } = await show();
    type('n >');
    key('Enter', { ctrlKey: true });
    await settle();
    expect([sent('stages.change'), place.stages, input.value]).toEqual([0, [], 'n >']);
    expect($('filter-error').hidden).toBe(false);
  });
});

describe('an edit', () => {
  it('an edit is announced', async () => {
    const { make, session, editing, key, type } = await show();
    await make('odd == true');
    expect(editing()).toBe('');
    await session.stages.edit(1);
    await settle();
    expect(editing()).toBe(`${filterBar.editing}odd == true${filterBar.editingKeys}`);
    key('Escape');
    await settle();
    expect(editing()).toBe('');

    await session.stages.edit(1);
    await settle();
    type('n > 3');
    key('Enter');
    await until(() => editing() === '', 'the line to go');
  });

  it('Esc leaves an edit and gives the focus to the records', async () => {
    const { make, session, key, input, place } = await show();
    await make('odd == true');
    await session.stages.edit(1);
    await settle();
    input.focus();
    key('Escape');
    await settle();
    expect([place.editing, input.value]).toEqual([null, '']);
    expect(document.activeElement).toBe($('viewport'));
  });
});

/** Nothing is laid out here: every part is 100px wide, and the chain 300px. */
function narrowChain() {
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(function (this: HTMLElement) {
    return this.id === 'stage-chain' ? 300 : 0;
  });
  vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockImplementation(function (this: HTMLElement) {
    return this.querySelectorAll('button').length * 100;
  });
}

const menuItems = () => [...document.querySelectorAll<HTMLButtonElement>('.popover [role="menuitem"]')];
const hints = () => menuItems().map((item) => item.querySelector('.hint')?.textContent);

describe('the menu of the middle parts', () => {
  const long = async () => {
    narrowChain();
    const page = await show();
    for (let n = 0; n < 4; n++) await page.make(`n >= ${n * 10}`);
    for (let id = 1; id <= 4; id++) await page.session.stages.show(id);
    await settle();
    const more = () => page.parts()[1] as HTMLButtonElement;
    return { ...page, more };
  };

  it('has the counts of now, and stays open while they come', async () => {
    const { more, session, backend, place } = await long();
    more().focus();
    more().click();
    expect(hints()).toEqual(['100', '90']);
    const first = menuItems()[0] as HTMLButtonElement;

    // The file has grown: what was counted is forgotten, also in the menu.
    backend.push({ ev: 'file.changed', file: place.file.info.id, what: 'grown' });
    await settle();
    expect(hints()).toEqual([filterBar.countUnknown, filterBar.countUnknown]);
    expect(menuItems()[0]).toBe(first);
    session.emit('count');
    session.emit('index');
    expect(menuItems()[0]).toBe(first);
    expect(document.activeElement).toBe(first);
  });

  it('is made from what is known when it is opened', async () => {
    const { more, backend, place } = await long();
    backend.push({ ev: 'file.changed', file: place.file.info.id, what: 'grown' });
    await settle();
    more().click();
    expect(hints()).toEqual([filterBar.countUnknown, filterBar.countUnknown]);
  });

  it('closes when a stage in it has another name', async () => {
    const { more, session } = await long();
    more().focus();
    more().click();
    await session.stages.rename(1, 'first');
    await settle();
    expect(menuItems()).toEqual([]);
    expect(document.activeElement).toBe(more());
  });
});

describe('a key that is held', () => {
  const held = (target: Element, key: string, init: KeyboardEventInit = {}) => {
    const event = new KeyboardEvent('keydown', {
      key,
      bubbles: true,
      cancelable: true,
      repeat: true,
      ...init,
    });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };

  it('makes no stage and shows none', async () => {
    const { make, parts, next, type, input, sent } = await show();
    await make('odd == true');
    const before = sent('stages.change');
    type('n > 3');
    expect(held(input, 'Enter', { ctrlKey: true })).toBe(true);
    // The browser would click the button with each repeat.
    expect(held(parts()[0] as Element, 'Enter')).toBe(true);
    expect(held(next, 'Enter')).toBe(true);
    expect(held(document.body, 'n')).toBe(true);
    await settle();
    expect(sent('stages.change')).toBe(before);
  });

  it('is still typed into a field', async () => {
    const { input } = await show();
    expect(held(input, 'n')).toBe(false);
    expect(held(input, 'N', { shiftKey: true })).toBe(false);
  });

  it('does not choose from the menu that it has opened', async () => {
    narrowChain();
    const { make, parts } = await show();
    for (let n = 0; n < 4; n++) await make(`n >= ${n}`);
    parts()[1]?.click();
    expect(held(menuItems()[0] as Element, 'Enter')).toBe(true);
  });
});

describe('Ctrl Enter is only that of the filter', () => {
  it('not while a letter is being put together', async () => {
    const { key, type, sent } = await show();
    type('odd == true');
    key('Enter', { ctrlKey: true, isComposing: true });
    await settle();
    expect(sent('stages.change')).toBe(0);
  });

  it('not on a button of the bar', async () => {
    const { type, sent } = await show();
    type('odd == true');
    $('filter-help').dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true, cancelable: true }),
    );
    await settle();
    expect(sent('stages.change')).toBe(0);
  });
});

describe('a name that turns the direction of text', () => {
  const NAME = '\u202egnp.x';

  it('stands without its marks in the chain and in the line about an edit', async () => {
    const { make, session, parts, editing } = await show();
    await make('odd == true');
    await session.stages.rename(1, NAME);
    await session.stages.edit(1);
    await settle();
    expect(parts()[1]?.textContent).not.toContain('\u202e');
    expect(editing()).toBe(`${filterBar.editing}\ufffdgnp.x${filterBar.editingKeys}`);
  });
});

describe('when the last file is closed by another tab', () => {
  const gone = async (focus: (page: Awaited<ReturnType<typeof show>>) => HTMLElement) => {
    const page = await show();
    await page.make('odd == true');
    page.type('n > 3');
    focus(page).focus();
    const other = connect(page.backend.server);
    await other.ask('file.close', { file: page.place.file.info.id });
    await settle();
    other.transport.close();
    return document.activeElement;
  };

  it('the focus goes from the chain to what opens a file', async () => {
    expect(await gone(({ parts }) => parts()[0] as HTMLElement)).toBe($('empty-open'));
  });

  it('and from Next stage', async () => {
    expect(await gone(({ next }) => next)).toBe($('empty-open'));
  });

  it('and from the tree', async () => {
    expect(await gone(() => $('stage-tree').querySelector('li') as HTMLElement)).toBe($('empty-open'));
  });
});

describe('room for all parts again', () => {
  it('closes the menu of the middle parts', async () => {
    let width = 300;
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(function (this: HTMLElement) {
      return this.id === 'stage-chain' ? width : 0;
    });
    vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockImplementation(function (this: HTMLElement) {
      return this.querySelectorAll('button').length * 100;
    });
    const { make, parts, labels, session } = await show();
    for (let n = 0; n < 4; n++) await make(`n >= ${n}`);
    parts()[1]?.focus();
    parts()[1]?.click();
    expect(menuItems().length).toBe(2);
    width = 900;
    // The next time that the chain is drawn anew; the parts in the menu are as before.
    await session.stages.rename(4, 'last');
    await settle();
    expect(labels()).toEqual([filterBar.allRecords, 'n >= 0', 'n >= 1', 'n >= 2', 'last']);
    expect(menuItems()).toEqual([]);
    expect(parts()).toContain(document.activeElement);
  });
});

it('the line about an edit isolates the name', async () => {
  const { make, session, chain, editing } = await show();
  await make('odd == true');
  await session.stages.edit(1);
  await settle();
  expect(chain.querySelector('[role="status"] bdi')?.textContent).toBe('odd == true');
  expect(editing()).toBe(`${filterBar.editing}odd == true${filterBar.editingKeys}`);
});

it('the line about an edit is written only when it is another text', async () => {
  const { make, session, chain, type } = await show();
  await make('odd == true');
  await session.stages.edit(1);
  await settle();
  const name = () => chain.querySelector('[role="status"] bdi');
  const before = name();
  expect(before).not.toBeNull();
  type('n > 3');
  await settle();
  expect(name()).toBe(before);
});
