// @vitest-environment happy-dom
// The real lists in the real popup: what a click in them does to the draft, to undo and to the focus.
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { $, h } from '../src/dom.ts';
import type { TabPlace } from '../src/files.ts';
import { mountFilterPopup } from '../src/filterpopup.ts';
import { data } from '../src/text.ts';
import * as popupTexts from '../src/texts/filter_popup.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages, openPage } from './panels-page.ts';
import { fileOf } from './view.ts';

// The bar of today asks about its own draft, and each question ends the one before. v8 takes it away.
vi.mock('../src/filterbar.ts', async (original) => ({
  ...(await original<object>()),
  mountFilterBar: () => {},
}));

afterEach(closePages);

const few = (): SampleFile => ({
  ...fileOf(Array.from({ length: 100 }, (_, n) => JSON.stringify({ level: n % 2 ? 'error' : 'info', n }))),
  name: 'few.jsonl',
});

async function popup(applied: string[] = []) {
  const { backend, session } = await openPage({ samples: [few()] });
  $('content').prepend(h('button', { type: 'button', id: 'filter-button' }, data('Filter')));
  for (const text of applied) await session.setFilter(text);
  // A change that waits for a save: an undo that leaves the popup would take it back.
  const { view } = await session.client.request('view.open', { file: 1, container: [], spec: null });
  const { records } = await session.client.request('view.window', {
    ...{ view: view.id, from: { fraction: 0 }, dir: 1, count: 1, inclusive: true },
  });
  const id = records[0]?.id ?? '';
  await session.client.request('change.add', { file: 1, change: { kind: 'delete', container: [], id } });
  await settle();
  const undo = vi.spyOn(session.changes, 'undo');
  const pending = () => backend.server.pending.count(backend.server.file(1));
  session.setFilterView('code');
  const opened = mountFilterPopup(session);
  opened.open();
  const frame = () => document.querySelector<HTMLElement>('.filter-popup') as HTMLElement;
  const area = () => frame().querySelector<HTMLTextAreaElement>('textarea') as HTMLTextAreaElement;
  const draft = () => session.draftOf(session.place as NonNullable<typeof session.place>);
  const all = <E extends HTMLElement = HTMLButtonElement>(selector: string) => [
    ...frame().querySelectorAll<E>(selector),
  ];
  const named = (name: string) => all('button').find((b) => b.textContent === name) as HTMLButtonElement;
  const press = (element: HTMLElement, more: MouseEventInit = {}) => {
    element.focus();
    element.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ...more }));
  };
  const key = (name: string, more: KeyboardEventInit = {}) =>
    (document.activeElement ?? document.body).dispatchEvent(
      new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...more }),
    );
  const undoKey = () => key('z', { ctrlKey: true });
  const type = (value: string) => {
    const field = area();
    field.focus();
    field.value = value;
    field.setSelectionRange(value.length, value.length);
    field.dispatchEvent(new InputEvent('input', { bubbles: true }));
  };
  const inLists = () => Boolean(document.activeElement?.closest('.lists'));
  const uses = () => all('.list button.use');
  const recent = async (count: number) => {
    press(named(popupTexts.recent));
    await until(() => uses().length === count, 'the history');
  };
  await until(() => Boolean(session.place?.profile), 'the profile');
  await settle();
  return {
    ...{ backend, session, frame, area, draft, all, named, press, key, undoKey, type },
    ...{ inLists, uses, recent, undo, pending },
  };
}

const one = (all: HTMLButtonElement[], text: string) => {
  const found = all.find((b) => b.textContent === text);
  if (!found) throw new Error(`No ${text}`);
  return found;
};

describe('a filter from Recent is a step of its own', () => {
  it('undo gives the typed text back', async () => {
    const p = await popup(['n == 1', 'n == 2']);
    p.type('n == 77');
    await p.recent(2);
    p.press(one(p.uses(), 'n == 1'));
    await settle();
    expect(p.draft().text).toBe('n == 1');
    p.undoKey();
    await settle();
    expect(p.draft().text).toBe('n == 77');
  });

  it('of two clicks undo takes back the second', async () => {
    const p = await popup(['n == 1', 'n == 2', 'n == 3']);
    await p.recent(3);
    p.press(one(p.uses(), 'n == 1'));
    await settle();
    p.press(one(p.uses(), 'n == 2'));
    await settle();
    p.undoKey();
    await settle();
    expect(p.draft().text).toBe('n == 1');
  });

  it('typing after a click is another step', async () => {
    const p = await popup(['n == 1', 'n == 2']);
    await p.recent(2);
    p.press(one(p.uses(), 'n == 1'));
    await settle();
    p.type('n == 15');
    await settle();
    p.undoKey();
    await settle();
    expect(p.draft().text).toBe('n == 1');
  });

  it.each(['Suggested', 'Syntax'])('so is one from %s', async (list) => {
    const p = await popup();
    p.type('n == 77');
    await settle();
    if (list === 'Suggested') p.press(p.uses()[0] as HTMLButtonElement);
    else {
      p.press(p.named(popupTexts.syntax));
      p.press(p.all('.oper')[1] as HTMLButtonElement);
    }
    await until(() => p.draft().text !== 'n == 77', 'the added filter');
    await settle();
    p.undoKey();
    await settle();
    expect(p.draft().text).toBe('n == 77');
  });
});

describe('the focus never falls out of the popup', () => {
  const stays = async (p: Awaited<ReturnType<typeof popup>>) => {
    await settle();
    expect(p.inLists()).toBe(true);
    for (let i = 0; i < 4; i++) {
      p.undoKey();
      await settle();
    }
    expect(p.undo).not.toHaveBeenCalled();
    expect(p.pending()).toBe(1);
  };

  it('a suggestion that is switched off keeps it', async () => {
    const p = await popup();
    p.type('n == ');
    await until(() => p.draft().state.is === 'wrong', 'the error');
    const suggestion = p.uses()[0] as HTMLButtonElement;
    suggestion.focus();
    await settle();
    expect(document.activeElement).toBe(suggestion);
    expect(suggestion.disabled).toBe(false);
    expect(suggestion.getAttribute('aria-disabled')).toBe('true');
    p.press(suggestion);
    await settle();
    expect(p.draft().text).toBe('n == ');
    await stays(p);
  });

  it('Clear history by keyboard leaves it on the tab', async () => {
    const p = await popup(['n == 1', '']);
    await p.recent(1);
    const clear = p.all('.list button.clear')[0] as HTMLButtonElement;
    p.press(clear);
    await until(() => p.all('.list button.clear').length === 0, 'the cleared history');
    expect(document.activeElement).toBe(p.named(popupTexts.recent));
    await stays(p);
  });

  it('the button of the card gives it back to the line', async () => {
    const p = await popup();
    p.press(p.named(popupTexts.syntax));
    const line = p.all('.oper')[0] as HTMLButtonElement;
    line.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerType: 'touch' }));
    line.focus();
    line.dispatchEvent(new PointerEvent('click', { bubbles: true, cancelable: true, pointerType: 'touch' }));
    const add = p.all('.usage .btn')[0] as HTMLButtonElement;
    p.press(add);
    await settle();
    expect(document.activeElement).toBe(line);
    expect(p.frame().querySelector<HTMLElement>('.usage')?.hidden).toBe(true);
    await stays(p);
  });
});

describe('the focus never moves onto Clear history by itself', () => {
  async function inRecent() {
    const p = await popup(['n == 1', 'n == 2']);
    p.type('n == 77');
    await p.recent(2);
    const list = p.all<HTMLElement>('.list')[0] as HTMLElement;
    const clear = () => p.all('.list button.clear')[0];
    const step = async () => {
      p.undoKey();
      await settle();
      p.key('Z', { ctrlKey: true, shiftKey: true });
      await settle();
    };
    return { p, list, clear, step };
  }

  it('stays on the list itself, which Tab reaches', async () => {
    const { p, list, clear, step } = await inRecent();
    list.focus();
    await step();
    expect(document.activeElement).toBe(list);
    p.key('Enter');
    expect(clear()).toBeDefined();
    expect((await p.session.history()).length).toBe(2);
  });

  it('goes to the nearest filter when the button that had it is gone', async () => {
    const { p, clear } = await inRecent();
    (clear() as HTMLButtonElement).focus();
    await p.session.star('n == 1', true);
    await p.session.star('n == 2', true);
    await until(() => clear() === undefined, 'the list without Clear history');
    expect(document.activeElement).toBe(p.uses().at(-1));
  });

  it('keeps it where it was also after a step of the draft', async () => {
    const { p, step } = await inRecent();
    const first = p.uses()[0] as HTMLButtonElement;
    first.focus();
    await step();
    expect((document.activeElement as HTMLElement).dataset.text).toBe(first.dataset.text);
    expect((document.activeElement as HTMLElement).className).toBe('use');
  });
});

it('a list of Suggested that has the focus itself keeps it', async () => {
  const p = await popup();
  const list = p.all<HTMLElement>('.list')[0] as HTMLElement;
  list.focus();
  const place = p.session.place as NonNullable<typeof p.session.place>;
  place.profile = { fields: [], sampled: 1, whole: true, suggestions: [] };
  p.session.emit('profile');
  await settle();
  expect(document.activeElement).toBe(list);
});

it('with one row wrong and another not finished, the lists say why nothing is added', async () => {
  const p = await popup();
  const row = (field: string, ...right: string[]) => ({
    ...{ not: false, field, op: '==', rightIs: 'value' as const },
    right: right.map((text) => ({ is: 'number' as const, text })),
  });
  await p.draft().setTree({ not: false, join: 'and', nodes: [row('a b', '1'), row('n')] });
  await settle();
  expect(p.draft().state.is).toBe('unfinished');
  expect(p.draft().wrong).not.toBeNull();
  expect(p.all<HTMLElement>('.lists-note')[0]?.textContent).toBe(popupTexts.mendFirst);
  expect(p.uses()[0]?.getAttribute('aria-disabled')).toBe('true');
});

it('while the server cannot read the filter, the lists say why nothing is added', async () => {
  const { backend, session, frame, draft, uses, press, type } = await popup();
  await until(() => uses().length > 0, 'the suggestions');
  backend.reply = ({ op, id }) =>
    op === 'analyze' ? { ev: 'error', re: id, code: 'filter', message: 'Much too long' } : undefined;
  type('n > 5');
  await until(() => (session.place as TabPlace | null)?.unread != null, 'the refusal');
  await settle();
  const add = vi.spyOn(draft(), 'add');
  const note = frame().querySelector<HTMLElement>('.lists-note');
  expect([note?.hidden, note?.textContent]).toEqual([false, popupTexts.mendFirst]);
  expect(uses().map((button) => button.getAttribute('aria-disabled'))).not.toContain('false');
  press(uses()[0] as HTMLButtonElement);
  expect(add).not.toHaveBeenCalled();
  // Another text can be read.
  backend.reply = () => undefined;
  type('n > 50');
  await until(() => note?.hidden === true, 'the end of it');
  expect(uses().map((button) => button.getAttribute('aria-disabled'))).not.toContain('true');
});
