// @vitest-environment happy-dom
// The three lists at the right of the filter popup, on the demo server.
import { readFileSync } from 'node:fs';
import { afterEach, describe, expect, it } from 'vitest';
import { filterLists } from '../src/filterlists.ts';
import type { ProfileGetAnswer, Suggestion } from '../src/protocol/index.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as popupTexts from '../src/texts/filter_popup.ts';
import * as suggestedTexts from '../src/texts/suggestions.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages, type FakeDraft, openLists, WRONG } from './lists-page.ts';

afterEach(closePages);

const suggestion = (text: string, group: Suggestion['group'] = 'values'): Suggestion => ({
  group,
  text,
  share: 0.5,
  field: 'a',
});
const profile = (suggestions: Suggestion[]): ProfileGetAnswer => ({
  fields: [],
  suggestions,
  sampled: 100,
  whole: true,
});

async function lists(suggestions = [suggestion('a == 1'), suggestion('a == 2')]) {
  const page = await openLists({}, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? profile(suggestions) : undefined);
  });
  const part = filterLists({ session: page.session, draft: page.draft });
  document.body.append(part.host);
  part.changed();
  const q = <E extends Element = HTMLElement>(selector: string) => part.host.querySelector<E>(selector);
  const all = <E extends Element = HTMLElement>(selector: string) => [
    ...part.host.querySelectorAll<E>(selector),
  ];
  const tab = (name: string) => all<HTMLButtonElement>('[role="tab"]').find((t) => t.textContent === name);
  const items = () => all<HTMLButtonElement>('.list button.use');
  await until(() => items().length === suggestions.length || !suggestions.length, 'the suggestions');
  return { ...page, part, q, all, tab, items };
}

const click = (element: Element | null | undefined, shiftKey = false) =>
  element?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, shiftKey }));

const wrong = (draft: FakeDraft, part: { changed(): void }) => {
  draft.state = WRONG;
  part.changed();
};

describe('suggested adds with and', () => {
  it('a click and a shift click add it to the draft, and nothing is applied', async () => {
    const { items, draft, session, backend } = await lists();
    const opened = backend.sent.filter(({ op }) => op === 'view.open').length;
    click(items()[0]);
    click(items()[1], true);
    expect(draft.add.mock.calls).toEqual([['a == 1'], ['a == 2']]);
    expect(draft.replace).not.toHaveBeenCalled();
    expect(session.place?.filter).toBeNull();
    expect(backend.sent.filter(({ op }) => op === 'view.open')).toHaveLength(opened);
  });

  it('shows the groups with their shares', async () => {
    const { all } = await lists([suggestion('a == 1'), suggestion('missing(b)', 'missing')]);
    expect(all('.list h2').map((h) => h.textContent)).toEqual([
      suggestedTexts.values,
      suggestedTexts.missingFields,
    ]);
    expect(all('.list button.use')[0]?.textContent).toBe('a == 150%');
  });

  it('says that a sample is being read', async () => {
    const page = await openLists({}, (backend) => {
      backend.reply = ({ op }) => (op === 'profile.get' ? 'hold' : undefined);
    });
    const part = filterLists({ session: page.session, draft: page.draft });
    part.changed();
    expect(part.host.querySelector('.list')?.textContent).toBe(suggestedTexts.readingSample);
  });
});

describe('recent replaces', () => {
  async function recent() {
    const page = await lists();
    for (const text of ['n == 1', 'n == 2', 'n == 3']) await page.session.setFilter(text);
    await page.session.star('n == 1', true);
    click(page.tab(popupTexts.recent));
    await until(() => page.all('.list .entry').length === 3, 'the history');
    const texts = () => page.all('.list button.use').map((b) => b.textContent);
    return { ...page, texts };
  }

  it('the applied filter is first, then the starred, then the rest', async () => {
    const { texts } = await recent();
    expect(texts()).toEqual(['n == 3', 'n == 1', 'n == 2']);
  });

  it('a click replaces the draft and a shift click adds', async () => {
    const { items, draft } = await recent();
    click(items()[2]);
    expect(draft.replace).toHaveBeenCalledWith('n == 2');
    expect(draft.add).not.toHaveBeenCalled();
    click(items()[1], true);
    expect(draft.add).toHaveBeenCalledWith('n == 1');
    expect(draft.replace).toHaveBeenCalledTimes(1);
  });

  it('a star is set and taken away', async () => {
    const { all, session } = await recent();
    const star = () => all<HTMLButtonElement>('.list .entry .star')[2];
    expect(star()?.getAttribute('aria-pressed')).toBe('false');
    expect(star()?.getAttribute('aria-label')).toBe(filterBar.star);
    click(star());
    await until(() => all('.list .star[aria-pressed="true"]').length === 2, 'the star');
    expect((await session.history()).find(({ text }) => text === 'n == 2')?.starred).toBe(true);
  });

  it('the focus stays on a star that was pressed', async () => {
    const { all } = await recent();
    const star = () => all<HTMLButtonElement>('.list .entry .star')[2];
    star()?.focus();
    click(star());
    await until(() => all('.list .star[aria-pressed="true"]').length === 2, 'the star');
    expect((document.activeElement as HTMLElement).classList.contains('star')).toBe(true);
    expect((document.activeElement as HTMLElement).dataset.text).toBe('n == 2');
  });

  it('Clear history leaves the starred ones and the applied filter', async () => {
    const { all, texts } = await recent();
    click(all<HTMLButtonElement>('.list button.clear')[0]);
    await until(() => texts().length === 2, 'the history');
    expect(texts()).toEqual(['n == 3', 'n == 1']);
  });

  it('an older answer that comes late is dropped', async () => {
    const { tab, all, backend, session } = await lists();
    let isKept = false;
    backend.keepsBack = (message) => {
      if (isKept || !('history' in message)) return false;
      isKept = true;
      return true;
    };
    click(tab(popupTexts.recent));
    await until(() => isKept, 'the first answer');
    await session.setFilter('n == 1');
    await until(() => all('.list .entry').length === 1, 'the newer answer');
    await until(() => all('.list .star').length === 1, 'the star');
    backend.letIn();
    await settle();
    // Without the history the applied filter would still stand there, but without a star.
    expect(all('.list .star')).toHaveLength(1);
  });

  it('says that filters appear here', async () => {
    const { tab, q } = await lists();
    click(tab(popupTexts.recent));
    await until(() => q('.list')?.textContent === filterBar.historyEmpty, 'the note');
  });
});

describe('an error stops adding', () => {
  it('turns off Suggested with the sentence and Recent works', async () => {
    const { items, draft, part, q, session, tab, all } = await lists();
    wrong(draft, part);
    expect(items().every((item) => item.getAttribute('aria-disabled') === 'true')).toBe(true);
    expect(q('.lists-note')?.hidden).toBe(false);
    expect(q('.lists-note')?.textContent).toBe(popupTexts.mendFirst);
    await session.setFilter('n == 1');
    click(tab(popupTexts.recent));
    await until(() => all('.list .entry').length === 1, 'the history');
    expect(q('.lists-note')?.hidden).toBe(true);
    click(items()[0]);
    expect(draft.replace).toHaveBeenCalledWith('n == 1');
  });

  it('turns them on again', async () => {
    const { items, draft, part, q } = await lists();
    wrong(draft, part);
    draft.state = { is: 'right' };
    part.changed();
    expect(items().every((item) => item.getAttribute('aria-disabled') === 'false')).toBe(true);
    expect(q('.lists-note')?.hidden).toBe(true);
  });
});

describe('a thousand suggestions', () => {
  it('draws 1,000 and says the rest', async () => {
    const many = Array.from({ length: 1005 }, (_, i) => suggestion(`a == ${i}`));
    const page = await openLists({}, (backend) => {
      backend.reply = ({ op }) => (op === 'profile.get' ? profile(many) : undefined);
    });
    const part = filterLists({ session: page.session, draft: page.draft });
    part.changed();
    await until(() => part.host.querySelectorAll('.list button.use').length > 0, 'the list');
    expect(part.host.querySelectorAll('.list button.use')).toHaveLength(1000);
    expect(part.host.querySelector('.list .rest')?.textContent).toBe(suggestedTexts.notListed(5));
  });
});

describe('the tabs', () => {
  it('has Suggested at first, one of the three at a time, and keeps the choice', async () => {
    const { tab, q, part, session, draft } = await lists();
    expect(tab(popupTexts.suggested)?.getAttribute('aria-selected')).toBe('true');
    expect(q('.help')?.hidden).toBe(true);
    click(tab(popupTexts.syntax));
    expect(q('.help')?.hidden).toBe(false);
    expect(q('.list')?.hidden).toBe(true);
    part.close();
    const again = filterLists({ session, draft });
    expect(again.host.querySelector('[aria-selected="true"]')?.textContent).toBe(popupTexts.syntax);
  });

  it('the arrows walk the tabs', async () => {
    const { tab, part } = await lists();
    part.focus();
    tab(popupTexts.suggested)?.focus();
    tab(popupTexts.suggested)?.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }),
    );
    expect(document.activeElement).toBe(tab(popupTexts.recent));
    expect(tab(popupTexts.recent)?.getAttribute('aria-selected')).toBe('true');
  });

  it('listens once, however often the popup says that something changed', async () => {
    const { tab, part, backend, session, all } = await lists();
    part.changed();
    part.changed();
    click(tab(popupTexts.recent));
    await until(() => all('.list .empty-note').length === 1, 'the history');
    const asked = () => backend.sent.filter(({ op }) => op === 'prefs.get').length;
    const before = asked();
    session.emit('history');
    await settle();
    expect(asked()).toBe(before + 1);
  });

  it('closing hides the card of the help', async () => {
    const { tab, part, all } = await lists();
    click(tab(popupTexts.syntax));
    all<HTMLButtonElement>('.oper')[0]?.focus();
    expect(part.host.querySelector<HTMLElement>('.usage')?.hidden).toBe(false);
    part.close();
    expect(part.host.querySelector<HTMLElement>('.usage')?.hidden).toBe(true);
  });

  it('gives the focus to the first of the list', async () => {
    const { items, part } = await lists();
    part.focus();
    expect(document.activeElement).toBe(items()[0]);
  });
});

describe('the lists have one height', () => {
  it('all three stand in one body whose height does not come from them', async () => {
    const { part, q } = await lists();
    const body = q('.lists-body') as HTMLElement;
    expect([...body.children].map((child) => child.className)).toEqual(['lists-note', 'list', 'help']);
    expect(part.host.children).toHaveLength(2);
    const css = readFileSync('src/styles/lists.css', 'utf8');
    expect(css).toMatch(/\.lists-body \{[^}]*height: min\(440px, calc\(100vh - 262px\)\);/);
    for (const panel of ['list', 'help']) {
      expect(css).toMatch(new RegExp(`\\.lists \\.${panel}[^{]*\\{[^}]*flex: 1`));
    }
  });
});
