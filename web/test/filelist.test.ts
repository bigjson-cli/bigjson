// @vitest-environment happy-dom
// The list of the open files, on a host of this file.
import { readFile } from 'node:fs/promises';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { type Chosen, NONE } from '../src/chosen.ts';
import { type FileListHost, type ListedFile, type MissingOne, mountFileList } from '../src/filelist.ts';
import { resetLayers } from '../src/layers.ts';
import type { FileId } from '../src/protocol/index.ts';
import type { Says } from '../src/tallies.ts';
import { data, type Text } from '../src/text.ts';
import * as common from '../src/texts/common.ts';
import * as view from '../src/texts/files_in_view.ts';
import * as layout from '../src/texts/layout.ts';
import * as pending from '../src/texts/pending.ts';
import * as texts from '../src/texts/sidebar.ts';

const file = (id: FileId, more: Partial<ListedFile> = {}): ListedFile => ({
  ...{ id, name: `file-${id}.json`, path: `/data/file-${id}.json`, isList: true, isObject: false },
  ...{ records: 1000 * id, size: 5000 * id, state: null, share: 0, hasChanges: false },
  ...more,
});
const known = (matched: number, bytes = matched * 10): Says => ({ is: 'known', matched, bytes });

class Host implements FileListHost {
  files: ListedFile[] = [file(1), file(2), file(3)];
  missing: MissingOne[] = [];
  chosen: Chosen = { files: [1], before: null, last: 1 };
  readonly counts = new Map<FileId, Says>();
  all: Says | null = null;
  readonly told: Text[] = [];
  readonly closed: FileId[][] = [];
  readonly picked: string[] = [];
  emptied = 0;
  show: () => void = () => {};

  says = (id: FileId): Says | null => this.counts.get(id) ?? null;
  choose(next: Chosen): void {
    this.chosen = next;
    this.show();
  }
  tell(text: Text): void {
    this.told.push(text);
  }
  close(files: readonly FileId[]): void {
    this.closed.push([...files]);
  }
  menuOf(id: FileId) {
    return [{ label: data(`menu of ${id}`), run: () => this.picked.push(`file ${id}`) }];
  }
  menuOfMissing(path: string) {
    return [{ label: data(`menu of ${path}`), run: () => this.picked.push(path) }];
  }
  openFiles(): void {
    this.picked.push('open');
  }
  emptyList(): void {
    this.emptied += 1;
  }
}

let host: Host;
let root: HTMLElement;

beforeEach(() => {
  host = new Host();
  root = document.createElement('div');
  document.body.replaceChildren(root);
});
afterEach(resetLayers);

const mount = (change: Partial<Host> = {}) => {
  Object.assign(host, change);
  host.show = mountFileList(root, host);
  host.show();
};
const labelOf = (element: HTMLElement) => element.getAttribute('aria-label');
const all = <T extends HTMLElement>(selector: string) => [...root.querySelectorAll<T>(selector)];
const shown = <T extends HTMLElement>(selector: string) =>
  all<T>(selector).filter((element) => !element.closest('[hidden]'));
/** With `All files` as 0; the files behind it from 1 on. */
const boxes = () => shown('[role=checkbox]');
const names = () => shown('.pick');
const box = (at: number) => boxes()[at] as HTMLElement;
const name = (at: number) => names()[at] as HTMLElement;
const lines = (at: number) => [...name(at).querySelectorAll('small')].map(({ textContent }) => textContent);
const click = (element: HTMLElement | undefined, init: MouseEventInit = {}) =>
  element?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1, ...init }));
const press = (element: HTMLElement, key: string, init: KeyboardEventInit = {}) => {
  element.focus();
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init });
  element.dispatchEvent(event);
  return event.defaultPrevented;
};
const type = (text: string) => {
  const search = root.querySelector('input') as HTMLInputElement;
  search.value = text;
  search.dispatchEvent(new Event('input'));
};

describe('a click', () => {
  it('on a name, and back', () => {
    mount({ chosen: { files: [1, 2], before: null, last: 2 } });
    click(name(3));
    expect(host.chosen.files).toEqual([3]);
    click(name(3));
    expect(host.chosen.files).toEqual([1, 2]);
  });

  it('on a name, twice in a row, is one', () => {
    mount({ chosen: { files: [1, 2], before: null, last: 2 } });
    click(name(3));
    click(name(3), { detail: 2 });
    expect(host.chosen.files).toEqual([3]);
  });

  it('on All files, twice in a row, is one', () => {
    mount();
    click(name(0));
    click(name(0), { detail: 2 });
    expect(host.chosen.files).toEqual([1, 2, 3]);
  });

  it('that changes nothing is not told', () => {
    let told = 0;
    mount({ choose: () => (told += 1) });
    click(name(1));
    expect(told).toBe(0);
  });

  it('with Shift selects no words, but the search is left alone', () => {
    mount();
    const down = (element: Element | null, shiftKey: boolean) => {
      const event = new MouseEvent('mousedown', { bubbles: true, cancelable: true, shiftKey });
      element?.dispatchEvent(event);
      return event.defaultPrevented;
    };
    expect([down(name(1), true), down(name(1), false)]).toEqual([true, false]);
    expect(down(root.querySelector('input'), true)).toBe(false);
  });

  it('on a box, also twice in a row', () => {
    mount();
    click(box(3));
    expect(host.chosen.files).toEqual([1, 3]);
    click(box(3), { detail: 2 });
    expect(host.chosen.files).toEqual([1]);
  });

  it.each([{ ctrlKey: true }, { metaKey: true }])('with %o on a name is one on its box', (keys) => {
    mount();
    click(name(2), keys);
    expect(host.chosen.files).toEqual([1, 2]);
  });

  it('with Shift, on a name and on a box', () => {
    mount({ files: [1, 2, 3, 4, 5].map((id) => file(id)) });
    click(name(3), { shiftKey: true });
    expect(host.chosen.files).toEqual([1, 2, 3]);
    click(box(5), { shiftKey: true });
    expect(host.chosen.files).toEqual([1, 2, 3, 4, 5]);
  });

  it('on All files, its name and its box, and back', () => {
    mount();
    click(name(0));
    expect(host.chosen.files).toEqual([1, 2, 3]);
    click(box(0));
    expect(host.chosen.files).toEqual([1]);
  });

  it('on the last box: one file always stays', () => {
    mount({ chosen: { files: [2], before: null, last: 1 } });
    click(box(2));
    expect(host.chosen).toEqual({ files: [2], before: null, last: 2 });
    expect(host.told).toEqual([view.oneStays]);
  });
});

describe('what a row shows', () => {
  it('its box, its name and what a click does', () => {
    mount({ chosen: { files: [1, 3], before: null, last: 3 } });
    const checked = () => boxes().map((one) => one.getAttribute('aria-checked'));
    expect(checked()).toEqual(['mixed', 'true', 'false', 'true']);
    expect(boxes().map(labelOf)).toEqual([
      view.allInView,
      ...host.files.map((one) => view.inViewName(one.name)),
    ]);
    expect(boxes().map(({ title }) => title)).toEqual([
      ...[view.viewAll, view.removeFromView, view.addToView, view.removeFromView],
    ]);
    expect(names().map(({ title }) => title)).toEqual([
      view.viewAll,
      view.viewOnly,
      view.viewOnly,
      view.viewOnly,
    ]);
    expect(name(1).querySelector<HTMLElement>('.of-file')?.title).toBe('/data/file-1.json');

    click(name(2));
    expect(checked()).toEqual(['false', 'false', 'true', 'false']);
    expect([box(2).title, name(2).title]).toEqual([view.oneStays, view.backToFiles(2)]);
    expect(names().map((one) => one.getAttribute('aria-current'))).toEqual([null, null, 'true', null]);

    click(name(0));
    expect(checked()).toEqual(['true', 'true', 'true', 'true']);
    expect([box(0).title, name(0).title]).toEqual([view.back, view.back]);
  });

  it('that it is in view, when there is no way back', () => {
    mount();
    expect(name(1).title).toBe(view.isInView);
  });

  it('nothing narrows the list: its size alone', () => {
    mount();
    expect(lines(1)).toEqual([texts.recordsAndSize(1000, 5000)]);
    expect(lines(0)).toEqual([texts.recordsAndSize(6000, 30_000)]);
  });

  it('the matches and their size, above its own size', () => {
    mount({ all: known(84, 24_000) });
    host.counts.set(1, known(84, 24_000)).set(2, known(0)).set(3, { is: 'counting', matched: 5 });
    host.show();
    expect(lines(1)).toEqual([view.matchesWithSize(84, 24_000), texts.recordsAndSize(1000, 5000)]);
    expect(lines(2)[0]).toBe(view.matched(0));
    expect(lines(3)[0]).toBe('…');
    expect(lines(0)[0]).toBe(view.matchesWithSize(84, 24_000));
    const quiet = () => names().map((one) => one.closest('.listed')?.classList.contains('nil'));
    expect(quiet()).toEqual([false, false, true, false]);
    host.counts.set(2, { is: 'failed' });
    host.show();
    expect(lines(2)[0]).toBe(view.notCounted);
    expect(quiet()).toEqual([false, false, false, false]);
    // The filter is taken away again.
    host.counts.clear();
    host.show();
    expect(lines(2)).toEqual([texts.recordsAndSize(2000, 10_000)]);
  });

  it('an index that is being built, and changes that are not saved', () => {
    mount({ files: [file(1, { state: data('indexing 42 %'), share: 42 }), file(2, { hasChanges: true })] });
    expect(lines(1)).toEqual(['indexing 42 %']);
    expect(shown('li .progress').map(({ style }) => style.width)).toEqual(['42%', '0px']);
    expect(shown('.changed').map(labelOf)).toEqual([pending.hasChanges]);
  });

  it('a name as it is, and no markup', () => {
    mount({ files: [file(1, { name: '<b>x</b>' }), file(2)] });
    expect(name(1).querySelector('b')).toBeNull();
    expect(name(1).textContent).toContain('<b>x</b>');
  });
});

describe('a file that is one object', () => {
  const files = [file(1), file(2, { isList: false, isObject: true, records: 5 }), file(3)];

  it('its box is off with the reason, and stays in reach of the keys', () => {
    mount({ files });
    expect([box(2).title, box(2).getAttribute('aria-disabled')]).toEqual([view.oneObject, 'true']);
    expect(box(1).hasAttribute('aria-disabled')).toBe(false);
    expect((box(2) as HTMLButtonElement).disabled).toBe(false);
    click(box(2));
    click(name(2), { ctrlKey: true });
    expect([host.chosen.files, host.told]).toEqual([[1], []]);
  });

  it('is viewed alone, and is not one of all files', () => {
    mount({ files });
    click(name(2));
    expect(host.chosen.files).toEqual([2]);
    expect(box(2).getAttribute('aria-checked')).toBe('true');
    click(name(0));
    expect(host.chosen.files).toEqual([1, 3]);
    expect(lines(0)).toEqual([texts.recordsAndSize(4000, 20_000)]);
  });

  it('counts its keys, and one that is neither a list nor an object its records', () => {
    mount({ files: [...files, file(4, { isList: false, records: 1 })] });
    expect(lines(2)).toEqual([texts.membersAndSize(5, 10_000)]);
    expect(lines(2)[0]).toBe('5 keys · 10 KB');
    expect(lines(4)).toEqual([texts.recordsAndSize(1, 20_000)]);
  });
});

describe('the heading', () => {
  const heading = () => shown('h2').map(({ textContent }) => textContent);

  it('with one open file is `File`, without a box', () => {
    mount({ files: [file(1)] });
    expect(heading()).toEqual([view.fileHeading]);
    expect(boxes()).toEqual([]);
    expect(names()).toHaveLength(1);
    // There is nothing to choose, and nothing to take out.
    click(names()[0], { ctrlKey: true });
    press(names()[0] as HTMLElement, ' ');
    expect(host.told).toEqual([]);
  });

  it('with several files there is none above All files', () => {
    mount();
    expect(heading()).toEqual([]);
    expect(name(0).textContent).toContain(view.allFiles);
  });

  it.each([0, 1, 3])('with %i files has the button that opens files, as a control of its own', (count) => {
    mount({ files: [file(1), file(2), file(3)].slice(0, count) });
    const [add, ...others] = shown<HTMLButtonElement>('#add-file');
    expect(others).toEqual([]);
    expect([add?.title, add && labelOf(add)]).toEqual([layout.openFiles, layout.openFiles]);
    expect(add?.closest('.listed')).toBeNull();
    click(add);
    expect([host.picked, host.chosen.files]).toEqual([['open'], [1]]);
  });

  it('comes and goes with the files', () => {
    mount();
    host.files = [file(1)];
    host.show();
    expect(heading()).toEqual([view.fileHeading]);
    host.files = [file(1), file(2)];
    host.show();
    expect([heading(), boxes().length]).toEqual([[], 3]);
  });

  const object = (id: FileId) => file(id, { isList: false, isObject: true, records: 5 });

  it.each([
    ['one object', [object(1)], view.fileHeading],
    ['two objects', [object(1), object(2)], texts.files],
    ['one list and one object', [file(1), object(2)], texts.files],
  ])('with %s it stands there, without All files and without a box', (_, files, title) => {
    mount({ files });
    expect([heading(), boxes().length]).toEqual([[title], 0]);
    expect(names()).toHaveLength(files.length);
    expect(shown('.all-files')).toEqual([]);
    expect(root.classList.contains('one')).toBe(true);
  });

  it('with two lists and one object there is All files, and each row has a box', () => {
    mount({ files: [file(1), file(2), object(3)] });
    expect([heading(), boxes().length]).toEqual([[], 4]);
    expect(name(0).textContent).toContain(view.allFiles);
    expect(root.classList.contains('one')).toBe(false);
  });

  // Under the head of several files a line is drawn, as under All files.
  it.each([
    ['one file', [object(1)], false],
    ['one file and one that is missing', [file(1)], false],
    ['two objects', [object(1), object(2)], true],
  ])('with %s the list says whether it has several files', (_, files, isSo) => {
    mount({ files, missing: [{ path: '/data/gone.json', name: 'gone.json', reason: data('gone') }] });
    expect(root.classList.contains('several')).toBe(isSo);
  });

  /** What shows a file where there are boxes: here there are none. */
  const WAYS = [
    ['Ctrl click', (on: HTMLElement) => click(on, { ctrlKey: true })],
    ['Cmd click', (on: HTMLElement) => click(on, { metaKey: true })],
    ['Shift click', (on: HTMLElement) => click(on, { shiftKey: true })],
    ['Space', (on: HTMLElement) => press(on, ' ')],
  ] as const;

  it.each(WAYS)('%s on a name shows the file, a list or an object, and never leads back', (_, on) => {
    mount({ files: [file(1), object(2)], chosen: { files: [2], before: null, last: 2 } });
    /** The plain clicks, as who listens above the list gets them: a narrow window closes it then. */
    let plain = 0;
    root.addEventListener('click', (event) => {
      if (!event.shiftKey && !event.ctrlKey && !event.metaKey) plain += 1;
    });
    for (const [at, id] of [
      [0, 1],
      [1, 2],
    ] as const) {
      on(name(at));
      expect(host.chosen.files).toEqual([id]);
      on(name(at));
      expect(host.chosen.files).toEqual([id]);
    }
    expect([plain, host.told]).toEqual([2, []]);
  });

  it('the second click of two and a held Space show nothing', () => {
    mount({ files: [file(1), object(2)], chosen: { files: [2], before: null, last: 2 } });
    click(name(0), { ctrlKey: true, detail: 2 });
    click(name(0), { shiftKey: true, detail: 2 });
    press(name(0), ' ', { repeat: true });
    expect(host.chosen.files).toEqual([2]);
  });

  it.each([{ ctrlKey: true }, { metaKey: true }])('A with %o does nothing', (keys) => {
    mount({ files: [file(1), object(2)], chosen: { files: [2], before: null, last: 2 } });
    expect(press(name(0), 'a', keys)).toBe(true);
    expect(host.chosen.files).toEqual([2]);
  });

  it('comes when a list is closed until one is left, and the focus of All files goes on', () => {
    mount({ files: [file(1), file(2), object(3)] });
    name(0).focus();
    host.files = [file(1), object(3)];
    host.show();
    expect([heading(), boxes().length]).toEqual([[texts.files], 0]);
    expect(document.activeElement).toBe(name(0));
    expect(name(0).textContent).toContain('file-1.json');
    host.files = [file(1), file(2), object(3)];
    host.show();
    expect([heading(), boxes().length]).toEqual([[], 4]);
  });

  it('comes when a file is read again as an object, and the focus of its box goes to its name', () => {
    mount({ files: [file(1), file(2)] });
    box(2).focus();
    host.files = [file(1), object(2)];
    host.show();
    expect([heading(), boxes().length]).toEqual([[texts.files], 0]);
    expect(document.activeElement).toBe(name(1));
    host.files = [file(1), file(2)];
    host.show();
    expect([heading(), boxes().length]).toEqual([[], 3]);
  });
});

describe('keys', () => {
  it('up and down go through the names, or through the boxes, and round', () => {
    mount();
    const at = () => document.activeElement;
    expect(press(name(0), 'ArrowDown')).toBe(true);
    expect(at()).toBe(name(1));
    press(name(0), 'ArrowUp');
    expect(at()).toBe(name(3));
    press(box(3), 'ArrowDown');
    expect(at()).toBe(box(0));
  });

  it('up and down pass over what a search hides', () => {
    mount({ files: Array.from({ length: 30 }, (_, at) => file(at + 1)) });
    type('file-2');
    press(name(0), 'ArrowUp');
    expect(document.activeElement).toBe(name(11));
    expect(name(11).textContent).toContain('file-29.json');
  });

  it('Space on a name is its box; on All files and on a box it is a click', () => {
    mount();
    expect(press(name(2), ' ')).toBe(true);
    expect(host.chosen.files).toEqual([1, 2]);
    press(name(2), ' ', { repeat: true });
    expect(host.chosen.files).toEqual([1, 2]);
    expect([press(name(0), ' '), press(box(2), ' '), press(name(2), 'Enter')]).toEqual([false, false, false]);
    // Firefox makes a click of the key that goes up.
    const up = new KeyboardEvent('keyup', { key: ' ', bubbles: true, cancelable: true });
    name(2).dispatchEvent(up);
    expect(up.defaultPrevented).toBe(true);
  });

  it.each([{ ctrlKey: true }, { metaKey: true }])(
    'A with %o views all files, and does not lead back',
    (keys) => {
      mount();
      expect(press(name(2), 'a', keys)).toBe(true);
      expect(host.chosen.files).toEqual([1, 2, 3]);
      expect(press(box(2), 'a', keys)).toBe(true);
      expect(host.chosen.files).toEqual([1, 2, 3]);
    },
  );

  it('A alone, and in the search, is left to the browser', () => {
    mount({ files: Array.from({ length: 30 }, (_, at) => file(at + 1)) });
    expect(press(name(2), 'a')).toBe(false);
    expect(press(root.querySelector('input') as HTMLElement, 'a', { ctrlKey: true })).toBe(false);
    expect(host.chosen.files).toEqual([1]);
  });
});

describe('the menu of a file', () => {
  it('is at the end of each row, in view or not', () => {
    mount();
    const buttons = shown<HTMLButtonElement>('.more');
    expect(buttons).toHaveLength(3);
    for (const [at, button] of buttons.entries()) {
      expect([button.tabIndex, button.disabled, labelOf(button)]).toEqual([0, false, common.more]);
      button.click();
      const [item] = document.querySelectorAll<HTMLElement>('[role=menuitem]');
      expect(item?.textContent).toBe(`menu of ${at + 1}`);
      item?.click();
    }
    expect(host.picked).toEqual(['file 1', 'file 2', 'file 3']);
    expect(host.chosen.files).toEqual([1]);
  });

  it('its name for a reader has that of the file', () => {
    mount({ missing: [{ path: '/data/gone.json', name: 'gone.json', reason: texts.files }] });
    const named = shown('.more').map((button) =>
      (button.getAttribute('aria-labelledby') ?? '')
        .split(' ')
        .map((id) => document.getElementById(id))
        .map((one) => one && (labelOf(one) ?? one.textContent)),
    );
    const files = ['file-1.json', 'file-2.json', 'file-3.json', 'gone.json'];
    expect(named).toEqual(files.map((one) => [common.more, one]));
  });

  it('and the button that closes it', () => {
    mount();
    const closing = shown<HTMLButtonElement>('.close');
    expect(closing.map(labelOf)).toEqual(host.files.map((one) => texts.closeNamed(one.name)));
    closing[1]?.click();
    expect([host.closed, host.chosen.files]).toEqual([[[2]], [1]]);
  });

  it('is seen with the focus, not only with the pointer', async () => {
    const css = await readFile('src/styles/filelist.css', 'utf8');
    expect(css).toMatch(/\.listed:focus-within \.row-button/);
    expect(css).not.toMatch(/\.row-button[^{]*\{[^}]*(display: none|visibility: hidden)/);
  });
});

describe('Find a file', () => {
  const many = (count: number) => Array.from({ length: count }, (_, at) => file(at + 1));

  it('is there with more than 20 files', () => {
    mount({ files: many(20) });
    expect(shown('input')).toEqual([]);
    host.files = many(21);
    host.show();
    expect(shown('input')).toHaveLength(1);
  });

  it('hides rows, but not All files, and changes nothing in view', () => {
    mount({ files: many(30) });
    type(' FILE-1');
    expect(names()).toHaveLength(12); // 1, 10 to 19, and All files
    click(name(0));
    expect(host.chosen.files).toHaveLength(30);
    type('nothing');
    expect(names()).toHaveLength(1);
    expect(shown('.side-note').map(({ textContent }) => textContent)).toEqual([texts.noFile]);
    type('');
    expect(names()).toHaveLength(31);
    expect(shown('.side-note')).toEqual([]);
  });

  it('closes what it has found', () => {
    mount({ files: many(30) });
    expect(shown('.close-listed')).toEqual([]);
    type('file-3');
    const [button] = shown('.close-listed');
    expect(button?.textContent).toBe(texts.closeFiles(2));
    button?.click();
    expect(host.closed).toEqual([[3, 30]]);
  });

  it('gives the focus back when its button goes', () => {
    mount({ files: many(30) });
    type('file-30');
    shown('.close-listed')[0]?.focus();
    host.files = many(29);
    host.show();
    expect(document.activeElement).toBe(root.querySelector('input'));
    type('file-2');
    shown('.close-listed')[0]?.focus();
    host.files = many(1);
    host.show();
    expect(document.activeElement).toBe(names()[0]);
  });
});

describe('files of the session that are missing', () => {
  const missing = [{ path: '/old/gone.json', name: 'gone.json', reason: data('Not found') }];

  it('stand behind the others, with their reason and their menu, and without a box', () => {
    mount({ missing });
    expect(boxes()).toHaveLength(4);
    const [row] = shown('.missing');
    expect(row?.textContent).toBe('gone.jsonNot found');
    for (const button of row?.querySelectorAll<HTMLElement>('button') ?? []) {
      button.click();
      document.querySelector<HTMLElement>('[role=menuitem]')?.click();
    }
    expect(host.picked).toEqual(['/old/gone.json', '/old/gone.json']);
  });

  it('are found by their name, and do not count for the box', () => {
    mount({ files: [file(1)], missing });
    expect(boxes()).toEqual([]);
    host.files = Array.from({ length: 30 }, (_, at) => file(at + 1));
    host.show();
    type('gone');
    expect(shown('.missing')).toHaveLength(1);
    expect(shown('.side-note')).toEqual([]);
    expect(shown('.close-listed')).toEqual([]);
    type('file');
    expect(shown('.missing')).toEqual([]);
  });

  it('one that is opened keeps the focus', () => {
    mount({ missing });
    shown('.missing button')[0]?.focus();
    host.missing = [];
    host.files = [file(9, { path: '/old/gone.json' }), ...host.files];
    host.show();
    expect(document.activeElement).toBe(name(1));
  });
});

describe('files come and go', () => {
  it('a row stays the same element, in the order of the files', () => {
    mount();
    const before = names();
    host.files = [file(3), file(4), file(1)];
    host.show();
    const after = names();
    expect([after[1], after[3]]).toEqual([before[3], before[1]]);
    expect(after[1]?.textContent).toContain('file-3.json');
  });

  it('the focus of a row that goes is that of the file in view alone', () => {
    mount();
    shown('.close')[1]?.focus();
    host.files = [file(1), file(3)];
    host.show();
    expect(document.activeElement).toBe(name(1));
  });

  it('with several in view it is that of the next one, or of the last', () => {
    mount({ chosen: { files: [1, 3], before: null, last: 1 } });
    shown('.close')[1]?.focus();
    host.files = [file(1), file(3)];
    host.show();
    expect(document.activeElement).toBe(name(2));
    host.files = [file(1)];
    host.show();
    expect(document.activeElement).toBe(names()[0]);
  });

  it('the focus of All files goes to the one file that is left', () => {
    mount();
    name(0).focus();
    host.files = [file(1)];
    host.show();
    expect(document.activeElement).toBe(names()[0]);
  });

  it('the focus of a box that goes is that of the name beside it', () => {
    mount();
    box(1).focus();
    host.files = [file(1)];
    host.show();
    expect(document.activeElement).toBe(names()[0]);
  });

  it('with the last file the host decides where the focus goes', () => {
    mount({ files: [file(1)] });
    names()[0]?.focus();
    Object.assign(host, { files: [], chosen: NONE });
    host.show();
    expect(host.emptied).toBe(1);
    expect(shown('h2').map(({ textContent }) => textContent)).toEqual([texts.files]);
  });

  it('a focus elsewhere is left alone', () => {
    mount();
    document.body.append(document.createElement('input'));
    (document.body.lastElementChild as HTMLElement).focus();
    host.files = [file(1)];
    host.show();
    expect(document.activeElement).toBe(document.body.lastElementChild);
  });

  it('another file in view alone is scrolled to, once', () => {
    mount();
    const seen: number[] = [];
    names().forEach((one, at) => {
      (one.closest('.listed') as HTMLElement).scrollIntoView = () => seen.push(at);
    });
    host.choose({ files: [3], before: null, last: 3 });
    host.show();
    host.choose({ files: [1, 3], before: null, last: 3 });
    expect(seen).toEqual([3]);
  });
});

it('the list is asked for a few times, and not once for each row', () => {
  mount({ files: Array.from({ length: 500 }, (_, at) => file(at + 1)) });
  const { files } = host;
  let asked = 0;
  Object.defineProperty(host, 'files', {
    get: () => {
      asked += 1;
      return files;
    },
  });
  host.show();
  expect(asked).toBeLessThan(5);
});

it('five hundred files: a click writes its own rows alone', async () => {
  mount({ files: Array.from({ length: 500 }, (_, at) => file(at + 1)) });
  const written = new Set<Element | null>();
  const observer = new MutationObserver((records) => {
    for (const { target } of records) written.add((target as Element).closest('.listed'));
  });
  observer.observe(root, { subtree: true, childList: true, attributes: true, characterData: true });
  click(box(250));
  host.show();
  for (const { target } of observer.takeRecords()) written.add((target as Element).closest('.listed'));
  observer.disconnect();
  expect(host.chosen.files).toEqual([1, 250]);
  // All files, the file that was alone, and the new one.
  expect(written).toEqual(new Set([box(0), box(1), box(250)].map((one) => one.closest('.listed'))));
});
