// @vitest-environment happy-dom
// The vertical lines under the pointer. happy-dom does not lay out the page, so a letter is 8 pixels
// wide here, and a row 22 high. The real sizes are in `e2e/collapse-line.spec.ts`.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { FoldState } from '../src/folds.ts';
import { collapseText, type Guides, mountGuides } from '../src/guides.ts';
import { ROOT } from '../src/jsontext.ts';
import { buildLines, Line } from '../src/lines.ts';
import type { ViewRecord } from '../src/protocol/index.ts';
import { renderLine } from '../src/render.ts';

const LETTER = 8;
const HIGH = 22;

const recordOf = (facts: Partial<ViewRecord> = {}): ViewRecord => ({
  ...{ id: '7', at: 7, number: 1_205, bytes: 9, valid: true, text: '{"a":{"b":1,"c":2}}' },
  ...facts,
});

let host: HTMLElement;
let guides: Guides;
let isOff: boolean;
/** The element under the pointer, as the browser would find it. */
let under: Element | null;

const row = (index: number) => host.querySelectorAll<HTMLElement>('.row')[index] as HTMLElement;
const arrow = () => host.querySelector<HTMLElement>('.collapse');
const strong = () => [...host.querySelectorAll('.row')].map((one) => one.querySelectorAll('.strong').length);

/** The pointer comes to a place of a row, in letters from the left edge of its code. */
function point(index: number, letters: number, more: PointerEventInit = {}): void {
  const init = { clientX: letters * LETTER, clientY: index * HIGH + 5, pointerType: 'mouse', bubbles: true };
  under = row(index);
  row(index).dispatchEvent(new PointerEvent('pointermove', { ...init, ...more }));
}

/** The rows of these records, with every level open. */
function mount(...shown: ViewRecord[]): void {
  const folds = new FoldState();
  folds.setAll(true, 9);
  const facts = { folds, isMember: false, children: null, openWhole: 99 };
  const all = shown.map((record) => {
    const opened = () => ({ state: 'text' as const, text: record.text, bytes: 9, cut: false });
    return { record, lines: buildLines({ record, opened, ...facts }) };
  });
  const lines = all.flatMap((one) => one.lines);
  const of = (line: Line) => all.find(({ record }) => record.id === line.id);
  host = document.createElement('div');
  const flow = document.createElement('div');
  flow.className = 'flow';
  flow.append(...lines.map((line) => renderLine(line, of(line)?.record ?? null, false)));
  host.append(flow);
  document.body.replaceChildren(host);
  guides = mountGuides(host, {
    lineAt: (element) => lines[[...flow.children].indexOf(element)] ?? null,
    linesOf: (line) => of(line)?.lines ?? [],
    recordOf: (line) => of(line)?.record ?? null,
    isOff: () => isOff,
  });
}

beforeEach(() => {
  isOff = false;
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    const at = [...document.querySelectorAll('.row')].indexOf(this.closest('.row') as HTMLElement);
    const left = this.classList.contains('guide') ? (Number.parseFloat(this.style.left) + 0.5) * LETTER : 0;
    return { left, top: Math.max(0, at) * HIGH, height: HIGH } as DOMRect;
  });
  vi.spyOn(document, 'elementFromPoint').mockImplementation(() => under);
  // {, "a": {, "b", "c", }, }
  mount(recordOf());
});
afterEach(() => vi.restoreAllMocks());

it('one arrow for all rows, on the line of the parent', () => {
  point(2, 2.5);
  expect(arrow()?.closest('.row')).toBe(row(2));
  expect(arrow()?.title).toBe('Collapse a');
  expect(strong()).toEqual([0, 0, 1, 1, 0, 0]);
  expect(guides.hit(arrow()?.querySelector('svg') as Element)?.parent.key).toBe('["a"]');
  expect(guides.hit(row(2))).toBeNull();
  point(3, 0.5);
  expect(arrow()?.closest('.row')).toBe(row(3));
  expect(arrow()?.title).toBe('Collapse record 1,205');
  expect(strong()).toEqual([0, 1, 1, 1, 1, 0]);
  point(3, 5);
  expect([arrow(), strong()]).toEqual([null, [0, 0, 0, 0, 0, 0]]);
});

it('a finger gets none', () => {
  point(2, 2.5, { pointerType: 'touch' });
  expect(arrow()).toBeNull();
});

it('a tap does not hold the arrow of the mouse', () => {
  point(2, 2.5);
  host.dispatchEvent(new PointerEvent('pointerdown', { pointerType: 'touch' }));
  under = row(3);
  guides.refresh();
  expect(arrow()?.closest('.row')).toBe(row(3));
});

it('from one inner level to another', () => {
  mount(recordOf({ text: '{"a":{"b":{"c":1}}}' }));
  point(3, 2.5);
  expect(arrow()?.title).toBe('Collapse a');
  point(3, 4.5);
  expect(arrow()?.title).toBe('Collapse b');
  expect(guides.hit(arrow() as Element)?.parent.key).toBe('["a","b"]');
});

it('from one record to another', () => {
  mount(recordOf({ number: 1, text: '{"a":1}' }), recordOf({ id: '8', number: 2, text: '{"a":1}' }));
  point(1, 0.5);
  expect(arrow()?.title).toBe('Collapse record 1');
  point(4, 0.5);
  expect(arrow()?.title).toBe('Collapse record 2');
});

it('rows that are out of date have none', () => {
  point(2, 2.5);
  isOff = true;
  guides.refresh();
  expect(arrow()).toBeNull();
});

it('other rows come under a pointer that stands still', () => {
  point(2, 2.5);
  under = row(3);
  guides.refresh();
  expect(arrow()?.closest('.row')).toBe(row(3));
  under = document.body; // a menu, for example
  guides.refresh();
  expect(arrow()).toBeNull();
});

it('no arrow comes after the pointer has left', () => {
  point(2, 2.5);
  host.dispatchEvent(new PointerEvent('pointerleave'));
  expect(arrow()).toBeNull();
  guides.refresh();
  expect(arrow()).toBeNull();
});

it('while text is selected there is none, and nothing is taken from the selection', () => {
  point(2, 5, { buttons: 1 });
  point(2, 2.5, { buttons: 1 });
  guides.refresh();
  expect(arrow()).toBeNull();
  // It begins on the arrow, whose element has to stay.
  point(2, 2.5);
  arrow()?.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerType: 'mouse' }));
  point(3, 2.5, { buttons: 1 });
  expect(arrow()?.closest('.row')).toBe(row(2));
  expect(arrow()?.style.opacity).toBe('0');
  expect(guides.hit(arrow() as Element)).toBeNull();
  point(3, 2.5);
  expect(arrow()?.style.opacity).toBe('');
  expect(guides.hit(arrow() as Element)?.parent.key).toBe('["a"]');
});

it('the names of the parents', () => {
  const root = new Line('7', ROOT, 'open');
  const inside = (step: string | number) => new Line('7', { parent: ROOT, step, depth: 1 }, 'open');
  const said = (line: Line, facts?: Partial<ViewRecord>) => collapseText(line, recordOf(facts));
  expect(said(inside('tags'))).toBe('Collapse tags');
  expect(said(inside(3))).toBe('Collapse [3]');
  expect(said(inside(''))).toBe('Collapse ""');
  expect(said(inside('two\nlines'))).toBe('Collapse two lines');
  expect(said(inside('x'.repeat(500))).length).toBeLessThan(120);
  expect(said(root, { number: 5 })).toBe('Collapse record 5');
  expect(said(root, { number: null, estimate: 5 })).toBe('Collapse record');
  expect(said(root, { number: null, state: 'inserted' })).toBe('Collapse new record');
  expect(said(root, { key: 'orders' })).toBe('Collapse orders');
  expect(collapseText(root, null)).toBe('Collapse record');
});
