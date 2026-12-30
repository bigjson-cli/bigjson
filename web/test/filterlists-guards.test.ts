// @vitest-environment happy-dom
// What else the lists and the help promise: found by the review of the popup.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { filterHelp } from '../src/filterhelp.ts';
import { filterLists, shareWriter } from '../src/filterlists.ts';
import type { ProfileGetAnswer, Suggestion } from '../src/protocol/index.ts';
import * as popupTexts from '../src/texts/filter_popup.ts';
import * as syntax from '../src/texts/filter_syntax.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages, openLists, WRONG } from './lists-page.ts';

afterEach(closePages);

const suggestion = (text: string, group: Suggestion['group'] = 'values', share = 0.5): Suggestion => ({
  group,
  text,
  share,
  field: 'a',
});
const profile = (suggestions: Suggestion[]): ProfileGetAnswer => ({
  fields: [],
  suggestions,
  sampled: 100,
  whole: true,
});
const TURNED = 'a == "\u202ec"';

async function lists(suggestions = [suggestion('a == 1')]) {
  const page = await openLists({}, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? profile(suggestions) : undefined);
  });
  const part = filterLists({ session: page.session, draft: page.draft });
  document.body.append(part.host);
  part.changed();
  const q = <E extends Element = HTMLElement>(selector: string) => part.host.querySelector<E>(selector);
  const all = <E extends Element = HTMLButtonElement>(selector: string) => [
    ...part.host.querySelectorAll<E>(selector),
  ];
  const tab = (name: string) => all('[role="tab"]').find((t) => t.textContent === name) as HTMLButtonElement;
  const uses = () => all('.list button.use');
  await until(() => uses().length > 0, 'the list');
  return { ...page, part, q, all, tab, uses };
}

const click = (element: Element | undefined | null, shiftKey = false) =>
  element?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, shiftKey }));
const note = (q: (s: string) => HTMLElement | null) => {
  const found = q('.lists-note');
  return found?.hidden ? null : (found?.textContent ?? null);
};

describe('a filter that is too long for the tree', () => {
  const tooLong = async () => {
    const page = await lists();
    page.draft.state = { is: 'right' };
    page.draft.tree = null;
    page.part.changed();
    return page;
  };

  it('turns Suggested off with that sentence', async () => {
    const { uses, draft, q } = await tooLong();
    expect(note(q)).toBe(popupTexts.tooLong);
    expect(uses()[0]?.getAttribute('aria-disabled')).toBe('true');
    click(uses()[0]);
    expect(draft.add).not.toHaveBeenCalled();
  });

  it('turns the help off too, and its card says it', async () => {
    const { tab, all, draft, q } = await tooLong();
    click(tab(popupTexts.syntax));
    expect(q('.help .lists-note')?.textContent).toBe(popupTexts.tooLong);
    const line = all('.oper')[0] as HTMLButtonElement;
    line.focus();
    expect(q('.usage .tip')?.textContent).toBe(popupTexts.tooLong);
    click(line);
    expect(draft.add).not.toHaveBeenCalled();
  });
});

describe('a shift click in Recent that cannot add', () => {
  async function recent() {
    const page = await lists();
    await page.session.setFilter('n == 1');
    click(page.tab(popupTexts.recent));
    await until(() => page.uses().length === 1, 'the history');
    return page;
  }

  it('says why, and until then nothing', async () => {
    const { uses, draft, q, part } = await recent();
    draft.state = WRONG;
    part.changed();
    expect(note(q)).toBeNull();
    click(uses()[0], true);
    expect(note(q)).toBe(popupTexts.mendFirst);
    expect(draft.add).not.toHaveBeenCalled();
    draft.state = { is: 'right' };
    part.changed();
    expect(note(q)).toBeNull();
    draft.state = WRONG;
    part.changed();
    expect(note(q)).toBeNull();
  });

  it('forgets it with another tab', async () => {
    const { uses, draft, q, part, tab } = await recent();
    draft.state = WRONG;
    part.changed();
    click(uses()[0], true);
    click(tab(popupTexts.syntax));
    click(tab(popupTexts.recent));
    expect(note(q)).toBeNull();
  });
});

describe('a sign that turns the text around', () => {
  it('is none in Suggested and in Recent', async () => {
    const { uses, session, tab } = await lists([suggestion(TURNED)]);
    expect(uses()[0]?.querySelector('code')?.textContent).toBe('a == "\ufffdc"');
    await session.setFilter(TURNED);
    click(tab(popupTexts.recent));
    await until(() => uses()[0]?.textContent === 'a == "\ufffdc"', 'the history');
  });

  it('leaves the lines of a filter as they are', async () => {
    const { uses, session, tab } = await lists();
    await session.setFilter('n == 1\nand n == 2');
    click(tab(popupTexts.recent));
    await until(() => uses()[0]?.textContent === 'n == 1\nand n == 2', 'the history');
  });

  it('is none in what was typed into the search of the help', async () => {
    const { tab, q } = await lists();
    click(tab(popupTexts.syntax));
    const input = q<HTMLInputElement>('input') as HTMLInputElement;
    input.value = 'z\u202ez';
    input.dispatchEvent(new Event('input'));
    expect(q('.empty-note')?.textContent).toBe(syntax.nothing('z\ufffdz'));
  });
});

describe('the lists', () => {
  it('cut a long filter at 300 signs in Suggested and in Recent', async () => {
    const long = `a == "${'x'.repeat(400)}"`;
    const { uses, session, tab } = await lists([suggestion(long)]);
    const shown = () => uses()[0]?.querySelector('code')?.textContent ?? '';
    expect(shown().length).toBeLessThanOrEqual(301);
    await session.setFilter(long);
    click(tab(popupTexts.recent));
    await until(() => shown().startsWith('a == "x'), 'the history');
    expect(shown().length).toBeLessThanOrEqual(301);
  });

  it('make Suggested again only for another profile', async () => {
    const { uses, part } = await lists();
    const first = uses()[0];
    part.changed();
    expect(uses()[0]).toBe(first);
  });

  it('keep the focus when Suggested is made again', async () => {
    const { uses, session } = await lists();
    const place = session.place as NonNullable<typeof session.place>;
    uses()[0]?.focus();
    place.profile = profile([suggestion('b == 2')]);
    session.emit('profile');
    await settle();
    expect(document.activeElement).toBe(uses()[0]);
    expect(uses()[0]?.textContent).toContain('b == 2');
  });

  it('let the shares follow the index', async () => {
    const { uses, session } = await lists([suggestion('a == 1', 'values', 0.0005)]);
    const share = () => uses()[0]?.querySelector('span')?.textContent;
    const before = share();
    const place = session.place as NonNullable<typeof session.place>;
    Object.defineProperty(place, 'found', { get: () => 10_000_000, configurable: true });
    session.emit('index');
    await settle();
    expect(share()).not.toBe(before);
    expect(share()).toBe('5,000');
  });

  it('have one tab in the order of Tab, and a list that keys reach', async () => {
    const { all, tab, q } = await lists();
    expect(all('[role="tab"]').map((t) => t.tabIndex)).toEqual([0, -1, -1]);
    click(tab(popupTexts.recent));
    expect(all('[role="tab"]').map((t) => t.tabIndex)).toEqual([-1, 0, -1]);
    expect(q('.list')?.tabIndex).toBe(0);
    expect(q('.list')?.getAttribute('aria-labelledby')).toBe(tab(popupTexts.recent).id);
  });

  it('begin each list at its top', async () => {
    const { tab, q } = await lists();
    const list = q('.list') as HTMLElement;
    list.scrollTop = 50;
    click(tab(popupTexts.recent));
    expect(list.scrollTop).toBe(0);
  });

  it('stop listening when they are closed', async () => {
    const { part, session, backend, tab } = await lists();
    click(tab(popupTexts.recent));
    await settle();
    part.close();
    const asked = () => backend.sent.filter(({ op }) => op === 'prefs.get').length;
    const before = asked();
    session.emit('history');
    await settle();
    expect(asked()).toBe(before);
  });

  it('let Recent follow the applied filter', async () => {
    const { uses, session, tab } = await lists();
    await session.setFilter('n == 1');
    await session.setFilter('n == 2');
    click(tab(popupTexts.recent));
    await until(() => uses().length === 2, 'the history');
    await session.star('n == 1', true);
    await until(() => uses()[0]?.textContent === 'n == 2', 'the applied filter first');
    // To remove the filter changes no history: only the filter itself says it.
    await session.setFilter('');
    await until(() => uses()[0]?.textContent === 'n == 1', 'the starred one first');
  });

  it('give groups a heading of the second level', async () => {
    const { tab, q, part } = await lists();
    expect(part.host.querySelector('h1, h3, h4')).toBeNull();
    click(tab(popupTexts.syntax));
    expect(part.host.querySelector('h1, h3, h4')).toBeNull();
    expect(q('.items h2')).not.toBeNull();
  });
});

describe('the share', () => {
  const estimated: ProfileGetAnswer = {
    ...profile([]),
    fields: [{ path: 'a', numbers: { estimated: true } } as ProfileGetAnswer['fields'][number]],
  };

  it('is a count below a tenth of a percent', () => {
    expect(shareWriter(profile([]), 10_000)(suggestion('a == 1', 'values', 0.0005))).toBe('5');
  });

  it('is estimated for `field >` of a number that is, and for no other filter', () => {
    const write = shareWriter(estimated, 100);
    expect(write(suggestion('a > 5', 'numbers'))).toBe('≈50%');
    expect(write(suggestion('a == 5', 'numbers'))).toBe('50%');
  });
});

describe('the card', () => {
  async function help() {
    const page = await openLists();
    const part = filterHelp({ session: page.session, draft: page.draft });
    document.body.append(part.host);
    const lines = () => [...part.host.querySelectorAll<HTMLButtonElement>('.oper')];
    const card = () => part.host.querySelector<HTMLElement>('.usage') as HTMLElement;
    const items = part.host.querySelector('.items') as HTMLElement;
    return { ...page, part, lines, card, items };
  }
  const pointer = (type: string, target: EventTarget, pointerType = 'mouse') =>
    target.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerType }));
  const shown = (card: HTMLElement) => (card.hidden ? null : card.querySelector('.use')?.textContent);

  it('comes back to the line with the focus when the pointer has left another', async () => {
    const { lines, card, items } = await help();
    lines()[0]?.focus();
    const first = shown(card());
    vi.useFakeTimers();
    pointer('pointerover', lines()[1] as Element);
    vi.advanceTimersByTime(40);
    expect(shown(card())).not.toBe(first);
    pointer('pointerleave', items);
    vi.advanceTimersByTime(180);
    expect(shown(card())).toBe(first);
  });

  it('does not come back to a line that was clicked', async () => {
    const { lines, card, items } = await help();
    pointer('pointerdown', lines()[0] as Element);
    lines()[0]?.focus();
    vi.useFakeTimers();
    pointer('pointerover', lines()[1] as Element);
    vi.advanceTimersByTime(120);
    pointer('pointerleave', items);
    vi.advanceTimersByTime(180);
    expect(card().hidden).toBe(true);
  });

  it('forgets a line that the focus has left, also when a press brings it back', async () => {
    const { lines, card, items } = await help();
    lines()[0]?.focus();
    lines()[0]?.blur();
    pointer('pointerdown', lines()[0] as Element);
    lines()[0]?.focus();
    vi.useFakeTimers();
    pointer('pointerover', lines()[1] as Element);
    vi.advanceTimersByTime(120);
    pointer('pointerleave', items);
    vi.advanceTimersByTime(180);
    expect(card().hidden).toBe(true);
  });

  it('stays when the focus goes into it', async () => {
    const { lines, card } = await help();
    lines()[0]?.focus();
    card().querySelector('button')?.focus();
    expect(card().hidden).toBe(false);
  });

  it('goes with a scroll, or follows the line that has the focus', async () => {
    const { lines, card, items } = await help();
    vi.useFakeTimers();
    pointer('pointerover', lines()[1] as Element);
    vi.advanceTimersByTime(120);
    items.dispatchEvent(new Event('scroll'));
    expect(card().hidden).toBe(true);
    lines()[0]?.focus();
    items.dispatchEvent(new Event('scroll'));
    expect(card().hidden).toBe(false);
  });

  it('does not show for a finger that only rests on a line', async () => {
    const { lines, card } = await help();
    vi.useFakeTimers();
    pointer('pointerover', lines()[1] as Element, 'touch');
    vi.advanceTimersByTime(500);
    expect(card().hidden).toBe(true);
  });

  it('keeps Enter in the search there', async () => {
    const { part } = await help();
    const input = part.host.querySelector('input') as HTMLInputElement;
    const outside = vi.fn();
    document.body.addEventListener('keydown', outside);
    const event = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
    input.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    expect(outside).not.toHaveBeenCalled();
    document.body.removeEventListener('keydown', outside);
  });
});

describe('the real draft', () => {
  it('of more than 500 nodes is right and has no tree', async () => {
    const { FilterDraft } = await import('../src/filterdraft.ts');
    const { session } = await openLists();
    const draft = new FilterDraft({
      analyze: (text, cursor) => {
        const place = session.place as NonNullable<typeof session.place>;
        const fields = { file: place.file.info.id, container: place.path, text, cursor, tree: true };
        return session.client.request('analyze', fields);
      },
      changed: () => {},
    });
    await draft.setText(Array.from({ length: 501 }, () => 'n == 1').join(' or '));
    expect([draft.state.is, draft.tree]).toEqual(['right', null]);
  });
});
