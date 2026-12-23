// @vitest-environment happy-dom
// The files, the fields and the card of a field.
import { readFile } from 'node:fs/promises';
import { afterEach, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import type { Field, ProfileGetAnswer } from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { button, closePages, openPage, press, setWidth } from './panels-page.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(closePages);

const field = (path: string, more: Partial<Field> = {}): Field => ({
  path,
  inArray: false,
  presence: 1,
  types: [{ type: 'string', share: 1 }],
  top: [],
  ...more,
});
const profile = (fields: Field[], whole = false): ProfileGetAnswer => ({
  fields,
  suggestions: [],
  sampled: 100,
  whole,
});
const withProfile = (answer: ProfileGetAnswer) =>
  openPage({ samples: [events] }, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? answer : undefined);
  });
const rows = () => [...$('fields').querySelectorAll('button.field')] as HTMLButtonElement[];
const texts = () => rows().map((row) => [...row.children].map((part) => part.textContent));
const card = () => document.querySelector('.field-card');

it('a file row while indexing', async () => {
  const { backend, session } = await openPage({
    samples: [events],
    indexing: { steps: 2, every: 1_000_000 },
  });
  const info = () => $('files').querySelector('.info')?.textContent;
  const bar = () => ($('files').querySelector('.progress') as HTMLElement).style.width;
  const size = session.active?.info.size ?? 0;
  const progress = (bytes: number, records: number, done: boolean) =>
    backend.push({ ev: 'index.progress', file: 1, container: [], bytes, records, done });
  progress(size * 0.42, 420_000, false);
  expect(info()).toBe('JSONL · indexing 42%');
  expect(bar()).toBe('42%');
  progress(size, 1_000_000, true);
  expect(info()).toBe('JSONL · 1,000,000 records · 560 MB');
  expect(bar()).toBe('0px');
});

it('closing by keyboard', async () => {
  const { session } = await openPage({ samples: [events, orders] });
  const close = vi.spyOn(session, 'close');
  const x = button('Close events-2026-12.jsonl', $('files'));
  // A button that the Tab key reaches: the browser turns Enter on it into a click.
  expect(x.tabIndex).toBe(0);
  expect(x.disabled).toBe(false);
  // vitest runs in `web/`, and it hands no text of a style sheet to an import.
  const css = await readFile('src/styles/panels.css', 'utf8');
  expect(css).toMatch(/\.file \.close/);
  expect(css).not.toMatch(/\.(close|row-button)[^{]*\{[^}]*(display: none|visibility: hidden)/);
  x.focus();
  expect(document.activeElement).toBe(x);
  x.click();
  expect(close).toHaveBeenCalledExactlyOnceWith(session.files[0]);
  await until(() => session.files.length === 1);
  expect($('files').querySelectorAll('li')).toHaveLength(1);
  // The focus does not fall back to the start of the page.
  expect(document.activeElement).toBe($('files').querySelector('.open'));
});

it("reopen from the file's menu", async () => {
  const { session } = await openPage({ samples: [events, orders] });
  const reload = vi.spyOn(session, 'reload').mockResolvedValue();
  const menu = (row: number) => {
    button('More', $('files').querySelectorAll('li')[row]).click();
    return [...document.querySelectorAll('[role="menuitem"]')] as HTMLButtonElement[];
  };
  const [asJson] = menu(0);
  expect(asJson?.textContent).toBe('Reopen as JSON');
  asJson?.click();
  expect(reload).toHaveBeenLastCalledWith(session.files[0], 'json');
  const [asLines] = menu(1);
  expect(asLines?.textContent).toBe('Reopen as JSONL');
  asLines?.click();
  expect(reload).toHaveBeenLastCalledWith(session.files[1], 'jsonl');
});

it('the field list', async () => {
  const fields = [
    field('rare', { presence: 0.031 }),
    field('two', {
      types: [
        { type: 'integer', share: 0.9 },
        { type: 'string', share: 0.05 },
        { type: 'null', share: 0.05 },
      ],
    }),
    field('all', {
      types: [
        { type: 'boolean', share: 0.99 },
        { type: 'null', share: 0.01 },
      ],
    }),
  ];
  await withProfile(profile(fields));
  await until(() => rows().length === 3, 'the fields');
  expect(texts()).toEqual([
    ['rare', 'str', '≈3.1%'],
    ['two', 'mix', ''],
    ['all', 'bool', ''],
  ]);
  expect($('field-count').textContent).toBe('3');
  closePages();
  await withProfile(profile(fields, true));
  await until(() => rows().length === 3, 'the fields');
  expect(texts()[0]).toEqual(['rare', 'str', '3.1%']);
});

it('finding a field', async () => {
  await withProfile(profile([field('user.email'), field('level')]));
  await until(() => rows().length === 2, 'the fields');
  const search = $('field-search') as HTMLInputElement;
  const find = (value: string) => {
    search.value = value;
    search.dispatchEvent(new Event('input'));
  };
  find('EMA');
  expect(texts().map(([path]) => path)).toEqual(['user.email']);
  expect($('field-count').textContent).toBe('2');
  find('zzz');
  expect($('fields').textContent).toBe('No matching field');
});

it('before the sample is read', async () => {
  await openPage({ samples: [events] }, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? 'hold' : undefined);
  });
  expect($('fields').textContent).toBe('Reading a sample…');
});

it('the field card', async () => {
  await withProfile(
    profile([
      field('user.plan', {
        types: [
          { type: 'string', share: 0.92 },
          { type: 'null', share: 0.08 },
        ],
        top: [{ value: '"free"', share: 0.55 }],
      }),
      field('n', {
        types: [{ type: 'integer', share: 1 }],
        numbers: { min: '1', median: '2', p95: '3', max: '4' },
      }),
    ]),
  );
  await until(() => rows().length === 2, 'the fields');
  vi.useFakeTimers();
  const [plan] = rows();
  plan?.dispatchEvent(new Event('pointerenter'));
  vi.advanceTimersByTime(349);
  expect(card()).toBeNull();
  vi.advanceTimersByTime(1);
  const shown = card()?.textContent ?? '';
  expect(shown).toContain('user.plan');
  expect(shown).toContain('Types seen');
  expect(shown).toContain('≈92%');
  expect(shown).toContain('Top values');
  expect(shown).toContain('user.plan == "free"');
  expect(shown).not.toContain('Conditions');
  plan?.dispatchEvent(new Event('pointerleave'));
  vi.advanceTimersByTime(199);
  expect(card()).not.toBeNull();
  vi.advanceTimersByTime(1);
  expect(card()).toBeNull();
});

it('the field card by keyboard', async () => {
  await withProfile(profile([field('a'), field('b')]));
  await until(() => rows().length === 2, 'the fields');
  const [a, b] = rows() as [HTMLButtonElement, HTMLButtonElement];
  // A click shows it at once, and writes nothing anywhere.
  a.click();
  expect(card()?.querySelector('h2')?.textContent).toBe('a');
  press('Escape', a);
  expect(card()).toBeNull();
  vi.useFakeTimers();
  b.focus();
  vi.advanceTimersByTime(350);
  press('ArrowRight', b);
  expect(document.activeElement).toBe(card());
  press('ArrowLeft');
  expect(card()).toBeNull();
  expect(document.activeElement).toBe(b);
});

it('large numbers keep their digits', async () => {
  const numbers = { min: '1', median: '1.50', p95: '2e400', max: '9007199254740993' };
  await withProfile(profile([field('id', { types: [{ type: 'integer', share: 1 }], numbers })]));
  await until(() => rows().length === 1, 'the fields');
  rows()[0]?.click();
  const facts = [...(card()?.querySelectorAll('.fact') ?? [])].map((f) => f.textContent);
  expect(facts).toEqual(expect.arrayContaining(['maximum9,007,199,254,740,993', 'median1.50', 'p952e400']));
});

it('a member jumps', async () => {
  const { session } = await openPage({ samples: [orders] });
  await until(() => rows().length === 3, 'the members');
  expect(texts().map(([name, type]) => [name, type])).toEqual([
    ['generated_at', 'str'],
    ['meta', 'obj'],
    ['orders', 'arr'],
  ]);
  const goTo = vi.spyOn(session, 'goTo');
  rows()[2]?.click();
  expect(goTo).toHaveBeenCalledExactlyOnceWith({ number: 3 });
  expect(card()).toBeNull();
});

it('closing the last file leaves the focus on the empty screen', async () => {
  const { session } = await openPage({ samples: [events] });
  const x = button('Close events-2026-12.jsonl', $('files'));
  x.focus();
  x.click();
  await until(() => session.files.length === 0, 'the file to close');
  expect(document.activeElement).toBe($('empty-open'));
});

it('an object that reports no members shows its fields', async () => {
  await openPage({ samples: [orders] }, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? profile([field('n')]) : undefined);
  });
  await until(() => rows().length === 1, 'the fields');
  expect(texts()).toEqual([['n', 'str', '']]);
  rows()[0]?.click();
  expect(card()?.querySelector('h2')?.textContent).toBe('n');
});

it('the card stays inside a narrow window', async () => {
  setWidth(420);
  await withProfile(profile([field('a')]));
  await until(() => rows().length === 1, 'the fields');
  const [row] = rows() as [HTMLButtonElement];
  vi.spyOn(row, 'getBoundingClientRect').mockReturnValue({ right: 252, top: 100 } as DOMRect);
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(300);
  row.click();
  expect((card() as HTMLElement).style.left).toBe('112px');
  setWidth(1024);
  row.click();
  expect((card() as HTMLElement).style.left).toBe('258px');
});
