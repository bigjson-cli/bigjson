// @vitest-environment happy-dom
// One search, one filter and one choice for all files in view: the page on the demo server, with
// the real data view.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { DemoOptions } from '../src/demo/server.ts';
import type { FileTab } from '../src/files.ts';
import type { TestBackend } from './backend.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { fileOf, giveSizes, type Shown, showView } from './view.ts';

const shownViews: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of shownViews.splice(0)) client.close();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** `count` lines with the numbers from 0 in `n`. */
const lines = (name: string, count: number): SampleFile => ({
  ...fileOf(Array.from({ length: count }, (_, n) => JSON.stringify({ n, name, list: [n, n + 1] }))),
  name,
});
const SAMPLES = [lines('a.jsonl', 30), lines('b.jsonl', 20), lines('c.jsonl', 10)];

async function show(options: DemoOptions = {}, prepare?: (backend: TestBackend) => void) {
  const shown = await showView({ samples: SAMPLES, ...options }, {}, prepare);
  shownViews.push(shown);
  const { session, backend } = shown;
  await settle();
  backend.sent.length = 0;
  const file = (index: number) => session.files[index] as FileTab;
  return {
    ...shown,
    file,
    /** Shows a file and waits for its records. */
    go: async (index: number) => {
      session.activate(file(index));
      await settle();
    },
    /** What the views were asked for: the file, and what narrows it. */
    asked: () =>
      backend.requests('view.open').map(({ file: id, spec }) => {
        const { text = '', within = [] } = (spec ?? {}) as { text?: string; within?: { text: string }[] };
        return [id, text, ...within.map((one) => one.text)];
      }),
    history: async () => (await session.history()).map(({ text }) => text),
    counted: () => until(() => session.place?.count?.done === true, 'the end of the count'),
  };
}

describe('search and filter stay', () => {
  it('in another file, also in one that was shown before', async () => {
    const { session, go, asked, file, counted } = await show();
    await go(1);
    await go(0);
    await session.setFilter('n >= 5');
    await session.setSearch('jsonl', { isNow: true });
    await go(1);
    await counted();
    expect(session.place).toMatchObject({
      ...{ search: 'jsonl', draft: 'n >= 5', isDraft: false, refused: null },
      filter: { text: 'n >= 5', search: 'jsonl' },
      count: { matched: 15 },
    });
    await go(2);
    expect(asked().slice(1)).toEqual([
      [1, 'n >= 5'],
      [1, 'n >= 5', 'jsonl'],
      [2, 'n >= 5', 'jsonl'],
      [3, 'n >= 5', 'jsonl'],
    ]);
    // Back to a file whose view is still right: nothing is asked for.
    await go(1);
    expect(asked()).toHaveLength(5);
    expect(file(0).place.filter?.text).toBe('n >= 5');
  });

  it('and leave every file when they are removed', async () => {
    const { session, go, asked } = await show();
    await session.setFilter('n >= 5');
    await go(1);
    await session.setFilter('');
    await go(0);
    expect(session.place).toMatchObject({ filter: null, draft: '', isDraft: false });
    expect(asked().at(-1)).toEqual([1, '']);
  });

  it('the view of another file goes when its filter is old', async () => {
    const { session, go, file, backend } = await show();
    await go(1);
    const old = file(0).place.windows?.view.id;
    await session.setFilter('n >= 5');
    expect(file(0).place.windows).toBeNull();
    expect(backend.requests('view.close').map(({ view }) => view)).toContain(old);
  });

  it('a filter on its way goes along to the next file', async () => {
    const { session, go, backend, history, counted } = await show();
    await go(1);
    await go(0);
    backend.sent.length = 0;
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const applied = session.setFilter('n >= 5');
    const notice = vi.fn();
    session.on('notice', notice);
    session.activate(session.files[1] as FileTab);
    backend.release();
    expect(await applied).toBe(true);
    await counted();
    expect(session.place).toMatchObject({ filter: { text: 'n >= 5' }, count: { matched: 15 } });
    expect(await history()).toEqual(['n >= 5']);
    expect(notice).not.toHaveBeenCalled();
  });

  it('a refused one says so in the next file', async () => {
    const { session, go, backend, history } = await show();
    await go(1);
    await go(0);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const applied = session.setFilter('n >=');
    session.activate(session.files[1] as FileTab);
    backend.release();
    expect(await applied).toBe(false);
    await settle();
    expect(session.place).toMatchObject({ draft: 'n >=', filter: null, isDraft: true });
    expect(session.place?.refused?.message).toMatch(/Expected a value/);
    expect(session.place?.windows).not.toBeNull();
    await go(0);
    expect(session.place?.refused?.message).toMatch(/Expected a value/);
    expect(await history()).toEqual([]);
  });

  it('a search that waits for a key goes along, too', async () => {
    const { session, go, asked, file } = await show();
    await go(1);
    await go(0);
    const applied = session.setSearch('jsonl');
    session.activate(file(1));
    expect(await applied).toBe(true);
    expect(session.place).toMatchObject({ search: 'jsonl', filter: { text: '', search: 'jsonl' } });
    await settle();
    // Nothing is left that waits.
    await new Promise((resolve) => setTimeout(resolve, 350));
    expect(asked().slice(1)).toEqual([[2, '', 'jsonl']]);
  });

  it('a newer filter in the next file is no loss of the one before', async () => {
    const { session, go, backend, history } = await show();
    await go(1);
    await go(0);
    const notice = vi.fn();
    session.on('notice', notice);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const first = session.setFilter('n >= 5');
    session.activate(session.files[1] as FileTab);
    const second = session.setFilter('n >= 7');
    backend.release();
    expect([await first, await second]).toEqual([false, true]);
    expect(session.place?.filter?.text).toBe('n >= 7');
    expect(await history()).toEqual(['n >= 7']);
    expect(notice).not.toHaveBeenCalled();
  });

  it('the draft of the popup is the same one, with its unfinished row', async () => {
    const { session, go } = await show();
    const draft = session.draftOf(session.place as never);
    await draft.setTree({
      ...{ not: false, join: 'and' },
      nodes: [{ not: false, field: 'n', op: '==', right: [], rightIs: 'value' }],
    } as never);
    expect(draft.state.is).toBe('unfinished');
    await go(1);
    expect(session.draftOf(session.place as never)).toBe(draft);
    expect(draft.state.is).toBe('unfinished');
    // It asks for the file on the screen now.
    await draft.setText('n == 3');
    expect(draft.state.is).toBe('right');
  });

  it('a file with an open editor keeps a view, so that a save can tell where its record is', async () => {
    const { session, go, file, asked } = await show();
    const { place } = file(0);
    place.editor = { id: '0', isNew: false, text: '{}' } as never;
    await go(1);
    await session.setFilter('n >= 5');
    await settle();
    expect(place.windows).not.toBeNull();
    expect(asked().at(-1)).toEqual([1, 'n >= 5']);
  });
});

describe('a list inside a file', () => {
  it('has its own search and filter, and the files are back with theirs', async () => {
    const { session, go, asked } = await show();
    await session.setFilter('n >= 5');
    const id = '0';
    session.zoomTo([id, 'list']);
    await settle();
    expect(session.place).toMatchObject({ search: '', filter: null, draft: '' });
    expect(await session.setFilter('. >= 6')).toBe(true);
    await session.setSearch('6', { isNow: true });
    session.zoomTo([]);
    await settle();
    expect(session.place).toMatchObject({ search: '', filter: { text: 'n >= 5' }, draft: 'n >= 5' });
    await go(1);
    expect(asked().at(-1)).toEqual([2, 'n >= 5']);
    await go(0);
    session.zoomTo([id, 'list']);
    expect(session.place).toMatchObject({ search: '6', filter: { text: '. >= 6', search: '6' } });
  });
});

describe('files that are closed', () => {
  it('leave search and filter to the next one', async () => {
    const { session, file } = await show();
    await session.setFilter('n >= 5');
    await session.close(file(0));
    await settle();
    expect(session.place).toMatchObject({ filter: { text: 'n >= 5' } });
    expect(session.active?.info.name).toBe('b.jsonl');
  });

  it('with the last one they end', async () => {
    const { session } = await show();
    await session.setFilter('n >= 5');
    session.draftFilter('n >= 5 and');
    await session.closeAll(session.files);
    await session.openFiles(['/c.jsonl']);
    await settle();
    expect(session.place).toMatchObject({ filter: null, draft: '', search: '', filterDraft: null });
  });
});
