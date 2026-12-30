// @vitest-environment happy-dom
// The help under `Syntax`: its search, its groups and the card with the usage of a line.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { filterHelp, SYNTAX } from '../src/filterhelp.ts';
import * as popupTexts from '../src/texts/filter_popup.ts';
import * as texts from '../src/texts/filter_syntax.ts';
import { until } from './backend.ts';
import { closePages, openLists } from './lists-page.ts';

afterEach(closePages);

async function help() {
  const page = await openLists();
  const part = filterHelp({ session: page.session, draft: page.draft });
  document.body.append(part.host);
  part.changed();
  const q = <E extends Element = HTMLElement>(selector: string) => part.host.querySelector<E>(selector);
  const all = <E extends Element = HTMLElement>(selector: string) => [
    ...part.host.querySelectorAll<E>(selector),
  ];
  const lines = () => all<HTMLButtonElement>('.oper');
  const line = (op: string) => {
    const found = lines().find((l) => l.querySelector('code')?.textContent === op);
    if (!found) throw new Error(`No line ${op}`);
    return found;
  };
  const card = () => q('.usage') as HTMLElement;
  const type = (value: string) => {
    const input = q<HTMLInputElement>('input') as HTMLInputElement;
    input.value = value;
    input.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const jumps = () => all<HTMLButtonElement>('.jump button');
  return { ...page, part, q, all, lines, line, card, type, jumps };
}

const key = (name: string, target: EventTarget, options: KeyboardEventInit = {}) => {
  const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...options });
  target.dispatchEvent(event);
  return event;
};
const pointer = (type: string, target: EventTarget, pointerType = 'mouse', more: MouseEventInit = {}) =>
  target.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerType, ...more }));
const click = (target: Element, pointerType = 'mouse') => {
  pointer('pointerdown', target, pointerType);
  pointer('click', target, pointerType);
};
const later = (ms: number) => vi.advanceTimersByTime(ms);

describe('the search of the help', () => {
  it('shows 45 lines in their 8 groups', async () => {
    const { lines, all } = await help();
    expect(lines()).toHaveLength(45);
    expect(all('h3')).toHaveLength(8);
    expect(SYNTAX.map(({ title }) => title)).toEqual(all('h3').map((h) => h.textContent));
  });

  it.each([
    ['the text of the operator', 'icontains', ['icontains']],
    ['the explanation', 'larger or equal', ['>=']],
    ['the usage', 'trace_id exists', ['exists()']],
    ['the other words', 'regex', ['matches']],
    ['upper and lower case', 'REGEX', ['matches']],
  ])('finds by %s', async (_, typed, ops) => {
    const { type, lines } = await help();
    type(typed);
    expect(lines().map((l) => l.querySelector('code')?.textContent)).toEqual(ops);
  });

  it('finds by the name of the group, and every word has to be there', async () => {
    const { type, lines, q } = await help();
    type('dates day');
    expect(lines().map((l) => l.querySelector('code')?.textContent)).toEqual([
      '2026-12-15',
      '2026-12-15T09:00Z',
    ]);
    expect(q('[role="status"]')?.textContent).toBe(texts.found(2));
  });

  it('says that nothing was found', async () => {
    const { type, q, lines, jumps } = await help();
    type('zzz');
    expect(lines()).toHaveLength(0);
    expect(q('.empty-note')?.textContent).toBe(texts.nothing('zzz'));
    expect(q('[role="status"]')?.textContent).toBe(texts.found(0));
    expect(jumps().every((b) => b.disabled)).toBe(true);
  });

  it('is cleared by × and by Esc, which then stops there', async () => {
    const { type, q, lines } = await help();
    const input = q<HTMLInputElement>('input') as HTMLInputElement;
    type('regex');
    expect(q<HTMLElement>('.unfind')?.hidden).toBe(false);
    click(q('.unfind') as Element);
    expect(input.value).toBe('');
    expect(lines()).toHaveLength(45);
    type('regex');
    expect(key('Escape', input).defaultPrevented).toBe(true);
    expect(input.value).toBe('');
    expect(key('Escape', input).defaultPrevented).toBe(false);
  });

  it('↓ goes to the first line, ↑ on it goes back', async () => {
    const { q, lines } = await help();
    const input = q<HTMLInputElement>('input') as HTMLInputElement;
    input.focus();
    key('ArrowDown', input);
    expect(document.activeElement).toBe(lines()[0]);
    key('ArrowDown', lines()[0] as Element);
    expect(document.activeElement).toBe(lines()[1]);
    key('ArrowUp', lines()[1] as Element);
    key('ArrowUp', lines()[0] as Element);
    expect(document.activeElement).toBe(input);
  });
});

describe('the groups', () => {
  const layout = (all: <E extends Element>(s: string) => E[]) => {
    all<HTMLElement>('h3').forEach((h, i) => {
      Object.defineProperty(h, 'offsetHeight', { value: 26, configurable: true });
      Object.defineProperty(h.nextElementSibling as Element, 'offsetTop', {
        value: i * 100 + 26,
        configurable: true,
      });
    });
  };

  it('a button scrolls to its group and the group at the top is marked', async () => {
    const { all, jumps, q } = await help();
    layout(all);
    const items = q('.items') as HTMLElement;
    items.dispatchEvent(new Event('scroll'));
    expect(jumps()[0]?.getAttribute('aria-current')).toBe('true');
    click(jumps()[3] as Element);
    expect(items.scrollTop).toBe(300);
    expect(jumps()[3]?.getAttribute('aria-current')).toBe('true');
    items.scrollTop = 210;
    items.dispatchEvent(new Event('scroll'));
    expect(jumps()[2]?.getAttribute('aria-current')).toBe('true');
    expect(all('[aria-current]')).toHaveLength(1);
  });

  it('a group without a result is off', async () => {
    const { type, jumps } = await help();
    type('regex');
    expect(jumps().map((b) => b.disabled)).toEqual([true, false, true, true, true, true, true, true]);
  });

  it('a group that cannot be brought to the top stays marked', async () => {
    const { all, jumps, q } = await help();
    layout(all);
    const items = q('.items') as HTMLElement;
    let top = 0;
    // The list ends at 250: the last groups cannot reach its top.
    Object.defineProperty(items, 'scrollTop', {
      get: () => top,
      set: (value) => {
        top = Math.min(value, 250);
      },
      configurable: true,
    });
    click(jumps()[7] as Element);
    expect(jumps()[7]?.getAttribute('aria-current')).toBe('true');
  });

  it('has the names of the groups', async () => {
    const { jumps, q } = await help();
    expect(jumps().map((b) => b.textContent)).toEqual(SYNTAX.map(({ title }) => title));
    expect(q('.jump')?.getAttribute('aria-label')).toBe(texts.goTo);
  });
});

describe('the card', () => {
  it('shows on the pointer and stays while it is on the card', async () => {
    const { line, card } = await help();
    vi.useFakeTimers();
    pointer('pointerover', line('matches'));
    later(120);
    expect(card().hidden).toBe(false);
    expect(card().textContent).toContain('msg matches /time(d)? ?out/i');
    expect(card().textContent).toContain(texts.thisMatches);
    expect(card().textContent).toContain('{"msg": "Timeout after 30 s"}');
    expect(card().textContent).toContain(popupTexts.clickToAdd);
    expect(line('matches').getAttribute('aria-describedby')).toBe(card().id);
    pointer('pointerleave', line('matches').closest('.items') as Element);
    pointer('pointerenter', card());
    later(1000);
    expect(card().hidden).toBe(false);
    pointer('pointerleave', card());
    later(180);
    expect(card().hidden).toBe(true);
    expect(line('matches').hasAttribute('aria-describedby')).toBe(false);
  });

  it('shows with the focus and goes with it', async () => {
    const { line, card } = await help();
    line('==').focus();
    expect(card().hidden).toBe(false);
    line('==').blur();
    expect(card().hidden).toBe(true);
  });

  it('shows with the focus of a key also after a press that ended elsewhere', async () => {
    const { line, card, q } = await help();
    pointer('pointerdown', line('=='));
    pointer('pointerdown', document.body);
    key('Tab', q('input') as Element);
    line('!=').focus();
    expect(card().hidden).toBe(false);
  });

  it('has no records for $line', async () => {
    const { line, card } = await help();
    line('$line').focus();
    expect(card().querySelector('dl')).toBeNull();
  });

  it('lists the types and formats for is', async () => {
    const { line, card } = await help();
    line('is').focus();
    for (const word of ['string', 'integer', 'date-time', 'ipv4', 'unique']) {
      expect(card().textContent).toContain(word);
    }
  });

  it('a click adds the usage', async () => {
    const { line, draft, card } = await help();
    click(line('!='));
    expect(draft.add).toHaveBeenCalledWith('status != 200');
    expect(card().hidden).toBe(true);
  });

  it('Enter adds it too', async () => {
    const { line, draft } = await help();
    line('!=').focus();
    pointer('click', line('!='), '');
    expect(draft.add).toHaveBeenCalledWith('status != 200');
  });

  it('a tap shows the card, which has the button', async () => {
    const { line, draft, card } = await help();
    click(line('!='), 'touch');
    expect(card().hidden).toBe(false);
    expect(draft.add).not.toHaveBeenCalled();
    expect(card().classList.contains('tapped')).toBe(true);
    const button = card().querySelector('button') as HTMLButtonElement;
    expect(button.textContent).toBe(popupTexts.addToFilter);
    click(button, 'touch');
    expect(draft.add).toHaveBeenCalledWith('status != 200');
    expect(card().hidden).toBe(true);
  });

  it('a tap that gives the focus first keeps the card open', async () => {
    const { line, card } = await help();
    pointer('pointerdown', line('!='), 'touch');
    line('!=').focus();
    pointer('click', line('!='), 'touch');
    expect(card().hidden).toBe(false);
  });

  it('a press outside hides it', async () => {
    const { line, card } = await help();
    click(line('!='), 'touch');
    pointer('pointerdown', document.body);
    expect(card().hidden).toBe(true);
  });

  it('Esc hides it first', async () => {
    const { line, card } = await help();
    line('==').focus();
    const popup = vi.fn();
    document.addEventListener('keydown', popup, true);
    const event = key('Escape', line('=='));
    expect(card().hidden).toBe(true);
    expect(event.defaultPrevented).toBe(true);
    expect(popup).not.toHaveBeenCalled();
    key('Escape', line('=='));
    expect(popup).toHaveBeenCalledTimes(1);
    document.removeEventListener('keydown', popup, true);
  });

  it('closing the part hides it and leaves no listener', async () => {
    const { line, card, part } = await help();
    line('==').focus();
    part.close();
    expect(card().hidden).toBe(true);
    const popup = vi.fn();
    document.addEventListener('keydown', popup, true);
    key('Escape', document.body);
    expect(popup).toHaveBeenCalled();
    document.removeEventListener('keydown', popup, true);
  });
});

describe('an error stops adding', () => {
  it('says so in the help, which can be read', async () => {
    const { line, draft, card, part, q, lines } = await help();
    draft.state = { is: 'wrong' };
    part.changed();
    expect(lines().every((l) => l.getAttribute('aria-disabled') === 'true')).toBe(true);
    expect(q('.lists-note')?.textContent).toBe(popupTexts.mendFirst);
    click(line('!='));
    expect(draft.add).not.toHaveBeenCalled();
    line('==').focus();
    expect(card().textContent).toContain(popupTexts.mendFirst);
    expect(card().textContent).not.toContain(popupTexts.clickToAdd);
    expect((card().querySelector('button') as HTMLButtonElement).disabled).toBe(true);
    await until(() => true, 'done');
  });
});
