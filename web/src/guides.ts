// The vertical lines beside the rows. Each belongs to an open record, list or object, whose first
// line can be far above the screen. When the pointer is on or beside one, it gets stronger as far
// as it is seen, and an arrow stands on it under the pointer: a click there collapses the parent.
//
// There is one arrow for all rows. It stands in the gutter, in front of the text, so that a
// selection that begins on it takes the whole row, and that it is cut at no edge.
import { h, icon, sayAs } from './dom.ts';
import { shownText } from './format.ts';
import { isNewRecord, type Line, levelAt, MOST_GUIDES, parentAt, placeAt } from './lines.ts';
import { pathText } from './paths.ts';
import type { ViewRecord } from './protocol/index.ts';
import { data, type Text } from './text.ts';
import * as records from './texts/records.ts';

/** So many characters of a key are shown, as many as a screen reader hears of it. */
const NAME_SHOWN = 100;

/** What the arrow says: the parent by the name that a screen reader hears of it. */
export function collapseText({ at: { step } }: Line, record: ViewRecord | null): Text {
  if (typeof step === 'number') return records.collapse(data(pathText([step])));
  const key = step ?? record?.key;
  if (key !== undefined) return records.collapse(data(shownText(key || '""', NAME_SHOWN)));
  if (!record) return records.collapseRecordWithoutNumber;
  if (isNewRecord(record)) return records.collapseNewRecord;
  const { number } = record;
  return number === null ? records.collapseRecordWithoutNumber : records.collapseRecord(number);
}

export interface GuideRows {
  /** The line that a row on the screen shows. */
  lineAt(row: Element): Line | null;
  /** All lines of the record of a line. */
  linesOf(line: Line): readonly Line[];
  recordOf(line: Line): ViewRecord | null;
  /** The rows are out of date, or something stands over them. */
  isOff(): boolean;
}

export interface Guides {
  /** To be called when rows were drawn or have moved: the pointer can stand still. */
  refresh(): void;
  /** What a click on this element collapses, and how far below the top of the view the arrow stands. */
  hit(target: Element): { parent: Line; y: number } | null;
}

export function mountGuides(host: HTMLElement, rows: GuideRows): Guides {
  // It is for the pointer alone: `←` does the same.
  const arrow = h(
    'i.collapse',
    { 'data-act': 'collapse', 'aria-hidden': 'true' },
    h('i', {}, icon('chevron')),
  );
  /** Where the pointer is. `null`: not over the records. */
  let pointer: { x: number; y: number } | null = null;
  /** A button of the mouse is down: a text is being selected, or the arrow is being pressed. */
  let isDown = false;
  let parent: Line | null = null;
  let strong: Element[] = [];

  function clear(): void {
    parent = null;
    arrow.remove();
    strengthen([]);
  }

  /** A selection that began on the arrow goes on only while its element is there, and visible. */
  function hide(): void {
    parent = null;
    arrow.style.opacity = '0';
    strengthen([]);
  }

  function strengthen(next: Element[]): void {
    for (const guide of strong) if (!next.includes(guide)) guide.classList.remove('strong');
    for (const guide of next) guide.classList.add('strong');
    strong = next;
  }

  function look(target: Element | null): void {
    // not a text: a selector of elements
    const row = target?.closest<HTMLElement>('.flow .row');
    const line = row && host.contains(row) && !rows.isOff() ? rows.lineAt(row) : null;
    if (!row || !line || !pointer || line.depth === 0) {
      clear();
      return;
    }
    const code = row.querySelector('.code') as HTMLElement;
    const count = Math.min(line.depth, MOST_GUIDES);
    const { left } = code.getBoundingClientRect();
    // The last line tells best how wide a letter is.
    const last = code.children[count - 1]?.getBoundingClientRect().left ?? left;
    const letter = (last - left) / (2 * (count - 1) + 0.5);
    const level = levelAt(line, (pointer.x - left) / letter);
    // The first line of a long record is looked for once, and not with each frame.
    // Not that of a record: all of them have the same place.
    const isSame = level !== null && level > 0 && parent?.at === placeAt(line, level);
    const found = isSame ? parent : level === null ? null : parentAt(rows.linesOf(line), line, level);
    if (level === null || !found) {
      clear();
      return;
    }
    parent = found;
    stand(row, level, pointer.y);
    strengthen(guidesOf(found, level));
  }

  /** A row with `Wrap` can be high: the arrow stands beside the line of text at the pointer. */
  function stand(row: HTMLElement, level: number, y: number): void {
    const gutter = row.firstElementChild as HTMLElement;
    if (arrow.parentElement !== gutter) gutter.append(arrow);
    const { top, height } = row.getBoundingClientRect();
    const size = arrow.offsetHeight || height;
    const most = Math.max(0, Math.round(height / size) - 1);
    const at = Math.min(most, Math.max(0, Math.floor((y - top) / size)));
    arrow.style.opacity = '';
    arrow.style.setProperty('--level', String(level));
    arrow.style.top = `${at * size}px`;
    if (!parent) return;
    const text = collapseText(parent, rows.recordOf(parent));
    if (arrow.title !== text) sayAs(arrow, 'title', text);
  }

  /** The vertical line of a parent, on each row that is drawn. */
  function guidesOf({ id, at }: Line, level: number): Element[] {
    const found: Element[] = [];
    // not a text: a selector of elements
    for (const row of host.querySelectorAll('.flow .row')) {
      const line = rows.lineAt(row);
      if (line?.id !== id || line.depth <= level || placeAt(line, level) !== at) continue;
      const guide = row.querySelector('.code')?.children[level];
      if (guide) found.push(guide);
    }
    return found;
  }

  host.addEventListener('pointermove', (event) => {
    const { pointerType, clientX: x, clientY: y, buttons } = event;
    if (pointerType === 'touch') return;
    pointer = { x, y };
    isDown = buttons !== 0;
    const target = event.target as Element;
    if (!isDown) look(target);
    else if (!arrow.contains(target)) hide();
  });
  host.addEventListener('pointerdown', ({ pointerType }) => {
    isDown = pointerType !== 'touch';
  });
  host.addEventListener('pointerup', () => {
    isDown = false;
  });
  host.addEventListener('pointerleave', () => {
    pointer = null;
    isDown = false;
    clear();
  });

  return {
    refresh() {
      if (pointer && !isDown) look(document.elementFromPoint(pointer.x, pointer.y));
    },
    hit(target) {
      if (!parent || !arrow.contains(target)) return null;
      return { parent, y: arrow.getBoundingClientRect().top - host.getBoundingClientRect().top };
    },
  };
}
