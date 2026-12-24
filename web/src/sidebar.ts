// The sidebar: the open files, the fields of the container on screen, and the
// card with the details of a field.
import { cut } from './completion.ts';
import { $, h, icon } from './dom.ts';
import type { FileTab, Place } from './files.ts';
import { applyFilter, insertPath } from './filterbar.ts';
import { formatBytes, formatCount, formatNumber, formatPercent, formatShare, plural } from './format.ts';
import { arrowKeys, type MenuItem, openDialog, openMenu } from './layers.ts';
import type { Field, Member, Suggestion, ValueType } from './protocol/index.ts';
import type { Session } from './session.ts';
import { shareWriter, totalOf } from './suggestbar.ts';

const CARD_DELAY = 350; // ms of rest on a field before its card opens
const CARD_DELAY_AGAIN = 80; // the same, when a card is open already
const CARD_LEAVE = 200; // ms to get from the field to its card
const CARD_VALUES = 6;
const CARD_CONDITIONS = 4;
/** So much of a condition is shown. */
const SHOWN = 200;

/** With more open files than this, they can be found by name. */
const FILES_WITHOUT_SEARCH = 20;

const BADGES: Record<ValueType, string> = {
  string: 'str',
  number: 'num',
  integer: 'int',
  boolean: 'bool',
  array: 'arr',
  object: 'obj',
  null: 'null',
};

/** Billions are written short: the full number does not fit the sidebar. */
const shortCount = (count: number): string =>
  count >= 1e9 ? `${+(count / 1e9).toFixed(1)} billion` : formatCount(count);

export type SidebarActions = { openIndexes(): void };

export function mountSidebar(session: Session, _to: SidebarActions): void {
  mountFiles(session);
  mountFields(session);
}

// ------------------------------------------------------------------- files

interface FileRow {
  item: HTMLLIElement;
  open: HTMLButtonElement;
  name: HTMLElement;
  info: HTMLElement;
  bar: HTMLElement;
  close: HTMLButtonElement;
}

/** What was piped in is lost when its file is closed, so that is asked first. Others are only closed. */
function closeFiles(session: Session, files: readonly FileTab[]): void {
  const input = files.find(({ info }) => info.input !== undefined);
  if (!input) {
    void session.closeAll(files);
    return;
  }
  const { name } = input.info;
  const others = files.length - 1;
  const stops = input.info.input === 'arriving' ? 'bigjson stops reading standard input. ' : '';
  const stay =
    others === 1
      ? 'The other file stays on the disk as it is.'
      : 'The other files stay on the disk as they are.';
  openDialog({
    title: others === 0 ? `Close ${name}?` : `Close ${name} and ${plural(others, 'other file')}?`,
    body: h(
      'div',
      {},
      h('p', {}, `${stops}The copy of ${name} is deleted. What was piped in cannot be opened again.`),
      others === 0 ? null : h('p', {}, stay),
    ),
    actions: [
      { label: 'Cancel' },
      { label: 'Close and delete', primary: true, run: () => void session.closeAll(files) },
    ],
  });
}

function mountFiles(session: Session): void {
  const list = $('files');
  const search = $('file-search') as HTMLInputElement;
  const closeListed = $('close-listed') as HTMLButtonElement;
  const noMatch = h('li.side-note', {}, 'No matching file');
  let shown: FileTab | null = null;
  const count = $('file-count');
  const rows = new Map<FileTab, FileRow>();

  function makeRow(file: FileTab): FileRow {
    const name = h('span');
    const info = h('span.info');
    const open = h(
      'button.open',
      { type: 'button', onclick: () => session.activate(file) },
      h('span.name', {}, name),
      info,
    );
    const bar = h('i.progress');
    const more = h(
      'button.icon-btn.row-button.more',
      { type: 'button', 'aria-label': 'More', title: 'More', 'aria-haspopup': 'menu' },
      icon('more'),
    );
    more.onclick = () => {
      const isLines = file.info.kind === 'jsonl';
      const items: (MenuItem | '-')[] = [
        {
          label: isLines ? 'Reopen as JSON' : 'Reopen as JSONL',
          run: () => session.reload(file, isLines ? 'json' : 'jsonl'),
        },
      ];
      const others = session.files.filter((other) => other !== file);
      if (others.length > 0) {
        items.push('-', { label: 'Close the others', run: () => closeFiles(session, others) });
      }
      openMenu(more, items, { align: 'right', label: 'More' });
    };
    const close = h(
      'button.icon-btn.row-button.close',
      { type: 'button', title: 'Close', onclick: () => closeFiles(session, [file]) },
      icon('close'),
    );
    return { item: h('li.file', {}, open, bar, more, close), open, name, info, bar, close };
  }

  function showFiles(): void {
    const { files } = session;
    count.textContent = String(files.length);
    const before = listedItems();
    /** The place in the list of the row that had the focus and is gone. */
    let focused = -1;
    for (const [file, row] of rows) {
      if (files.includes(file)) continue;
      if (row.item.contains(document.activeElement)) focused = before.indexOf(row.item);
      row.item.remove();
      rows.delete(file);
    }
    // A row is changed, never made again, so that the focus and a double click survive.
    files.forEach((file, index) => {
      const row = rows.get(file) ?? makeRow(file);
      rows.set(file, row);
      if (list.children[index] !== row.item) list.insertBefore(row.item, list.children[index] ?? null);
    });
    showStates();
    showListed();
    const { active } = session;
    if (active !== shown) {
      shown = active;
      if (active) rows.get(active)?.item.scrollIntoView?.({ block: 'nearest' });
    }
    if (focused < 0) return;
    // The empty screen is shown already: the top bar listens first.
    if (!active) {
      $('empty-open').focus();
      return;
    }
    // A search can hide the active file. Then the next one that it has found, or
    // the last one.
    const listed = listedItems();
    const own = rows.get(active)?.item;
    const next = own && listed.includes(own) ? own : (listed[focused] ?? listed.at(-1));
    (next?.querySelector<HTMLElement>('.open') ?? search).focus();
  }

  const listedItems = () =>
    [...list.querySelectorAll<HTMLElement>('li.file')].filter(({ hidden }) => !hidden);

  const matching = (): readonly FileTab[] => {
    const wanted = search.value.trim().toLowerCase();
    return session.files.filter(({ info }) => info.name.toLowerCase().includes(wanted));
  };

  function showListed(): void {
    const { files } = session;
    search.hidden = files.length <= FILES_WITHOUT_SEARCH;
    if (search.hidden) search.value = '';
    const listed = new Set(matching());
    for (const [file, { item }] of rows) item.hidden = !listed.has(file);
    if (listed.size > 0 || files.length === 0) noMatch.remove();
    else list.append(noMatch);
    const hadFocus = document.activeElement === closeListed;
    closeListed.hidden = search.value.trim() === '' || listed.size === 0;
    closeListed.textContent = `Close ${plural(listed.size, 'file')}`;
    if (!hadFocus || !closeListed.hidden) return;
    if (search.hidden) rows.get(session.active ?? (files[0] as FileTab))?.open.focus();
    else search.focus();
  }

  function showStates(): void {
    for (const file of session.files) {
      const row = rows.get(file);
      if (!row) continue;
      const { info, indexed, found } = file;
      const isActive = file === session.active;
      row.item.classList.toggle('active', isActive);
      row.open.setAttribute('aria-current', String(isActive));
      row.open.title = info.path;
      row.name.textContent = info.name;
      row.close.setAttribute('aria-label', `Close ${info.name}`);
      row.bar.style.width = indexed < 1 ? `${Math.floor(indexed * 100)}%` : '0';
      const state =
        indexed < 1
          ? `indexing ${Math.floor(indexed * 100)}%`
          : `${shortCount(found)} records · ${formatBytes(info.size)}`;
      row.info.textContent = `${info.kind.toUpperCase()} · ${state}`;
    }
  }

  search.oninput = showListed;
  closeListed.onclick = () => closeFiles(session, matching());
  session.on('files', showFiles);
  session.on('index', showStates);
}

// ------------------------------------------------------------------ fields

function mountFields(session: Session): void {
  const list = $('fields');
  const count = $('field-count');
  const search = $('field-search') as HTMLInputElement;
  const card = fieldCard(session);

  function showFields(): void {
    card.close();
    const { place } = session;
    const profile = place?.profile ?? null;
    // Only an object with few members reports them. A larger one is profiled like a list.
    const isObject = Boolean(profile?.members);
    const wanted = search.value.trim().toLowerCase();
    const matches = (path: string) => path.toLowerCase().includes(wanted);

    const entries = isObject ? (profile?.members ?? []) : (profile?.fields ?? []);
    const items = isObject
      ? (profile?.members ?? []).flatMap((member, index) =>
          matches(member.key) ? [memberRow(member, index)] : [],
        )
      : (profile?.fields ?? []).filter((field) => matches(field.path)).map((field) => fieldRow(field));
    count.textContent = profile ? String(entries.length) : '';
    list.replaceChildren(...items);
    if (!place) return;
    if (items.length === 0) {
      list.append(h('li.side-note', {}, profile ? 'No matching field' : 'Reading a sample…'));
    }
    if (profile?.partly) list.append(h('li.side-note', {}, 'Only a part of the fields is listed.'));
  }

  function row(name: string, badge: string, share: string, onclick: () => void): HTMLButtonElement {
    return h(
      'button.field',
      { type: 'button', onclick },
      h('span.path', {}, name),
      h(`span.type${badge === 'mix' ? '.mix' : ''}`, {}, badge),
      h('span.share', {}, share),
    );
  }

  function memberRow(member: Member, index: number): HTMLLIElement {
    const jump = () => session.goTo({ number: index + 1 });
    return h('li', {}, row(member.key, BADGES[member.type], '', jump));
  }

  function fieldRow(field: Field): HTMLLIElement {
    const types = field.types.filter(({ type }) => type !== 'null');
    const badge = types.length > 1 ? 'mix' : BADGES[types[0]?.type ?? 'null'];
    const exact = session.place?.profile?.whole ?? false;
    let share = '';
    if (field.presence < 1) share = exact ? formatPercent(field.presence) : formatShare(field.presence);
    const button = row(field.path, badge, share, () => insertPath(field.path));
    card.follow(button, field);
    return h('li', {}, button);
  }

  search.oninput = showFields;
  list.addEventListener('scroll', () => card.close());
  session.on('place profile files', showFields);
}

/** The card beside a field. It opens after a rest, and closes after a moment away. */
function fieldCard(session: Session) {
  let shown: HTMLElement | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const close = () => {
    clearTimeout(timer);
    shown?.remove();
    shown = null;
  };
  const leave = () => {
    clearTimeout(timer);
    timer = setTimeout(close, CARD_LEAVE);
  };

  function openNow(button: HTMLElement, field: Field): void {
    close();
    if (!button.isConnected) return;
    const el = h(
      'div.popover.field-card',
      { role: 'dialog', 'aria-label': `About ${field.path}`, tabIndex: -1 },
      ...content(session, field, close),
    );
    el.addEventListener('pointerenter', () => clearTimeout(timer));
    el.addEventListener('pointerleave', leave);
    el.addEventListener('focusout', (event) => {
      const next = event.relatedTarget as Node | null;
      if (next !== button && !el.contains(next)) leave();
    });
    el.addEventListener('keydown', (event) => {
      if (event.key !== 'Escape' && event.key !== 'ArrowLeft') return;
      event.preventDefault();
      event.stopPropagation();
      button.focus();
      close();
    });
    arrowKeys(el);
    shown = el;
    document.body.append(el);
    const at = button.getBoundingClientRect();
    // In a narrow window there is no room beside the sidebar: the card lies over the field.
    el.style.left = `${Math.max(8, Math.min(at.right + 6, window.innerWidth - el.offsetWidth - 8))}px`;
    el.style.top = `${Math.max(8, Math.min(at.top - 6, window.innerHeight - el.offsetHeight - 8))}px`;
  }

  function follow(button: HTMLButtonElement, field: Field): void {
    const enter = () => {
      clearTimeout(timer);
      timer = setTimeout(() => openNow(button, field), shown ? CARD_DELAY_AGAIN : CARD_DELAY);
    };
    button.addEventListener('pointerenter', enter);
    button.addEventListener('pointerleave', leave);
    button.addEventListener('focus', enter);
    button.addEventListener('blur', (event) => {
      // A click puts the path into the input and takes the focus there; a pointer
      // that rests on the field still gets its card.
      if (button.matches(':hover')) return;
      if (!shown?.contains(event.relatedTarget as Node | null)) leave();
    });
    button.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') close();
      if (event.key !== 'ArrowRight' || !shown) return;
      event.preventDefault();
      clearTimeout(timer);
      shown.focus();
    });
  }

  return { close, follow };
}

/** Up to four suggestions of the field, and whether it is there when there are fewer than two. */
function conditionsOf({ path, inArray }: Field, suggestions: readonly Suggestion[]) {
  const found: (Suggestion | string)[] = suggestions
    .filter((each) => each.field === path && each.group !== 'values')
    .slice(0, CARD_CONDITIONS);
  if (found.length < 2) found.push(inArray ? `${path} is not null` : `exists(${path})`, `missing(${path})`);
  return found;
}

/** What the card says. */
function content(session: Session, field: Field, close: () => void): HTMLElement[] {
  const place = session.place as Place;
  const { profile } = place;
  const exact = profile?.whole ?? false;
  const share = (value: number) => (exact ? formatPercent(value) : formatShare(value));
  const fact = (label: string, value: string) =>
    h('div.fact', {}, h('span', {}, label), h('span.mono', {}, value));
  const section = (title: string, parts: HTMLElement[]) =>
    parts.length > 0 ? [h('section', {}, h('h3', {}, title), ...parts)] : [];
  const example = (text: string, of: string) =>
    h(
      'button.example',
      {
        type: 'button',
        onclick: (event: MouseEvent) => {
          // The card goes, and the button with it: the focus goes to the filter.
          $('query').focus();
          close();
          void applyFilter(session, text, event.shiftKey);
        },
      },
      h('code', {}, cut(text, SHOWN)),
      h('span', {}, of),
    );

  const { numbers, format } = field;
  const about = numbers?.estimated ? '≈' : '';
  const facts: HTMLElement[] = numbers
    ? (
        [
          ['minimum', '', numbers.min],
          ['median', about, numbers.median],
          ['p95', about, numbers.p95],
          ['maximum', '', numbers.max],
        ] as const
      ).map(([label, sign, value]) => fact(label, sign + formatNumber(value)))
    : [];
  if (format) {
    const strings = field.types.find(({ type }) => type === 'string')?.share ?? 0;
    const of = strings < 1 ? 'of the strings ' : '';
    const sign = exact ? '' : '≈';
    facts.push(h('p.form-note', {}, `${sign}${formatPercent(format.share)} ${of}look like ${format.name}`));
  }
  const values = field.top
    .slice(0, CARD_VALUES)
    .map(({ value, share: of }) => example(`${field.path} == ${value}`, share(of)));
  const write = profile ? shareWriter(profile, totalOf(place)) : null;
  const conditions = conditionsOf(field, profile?.suggestions ?? []).map((each) =>
    typeof each === 'string' ? example(each, '') : example(each.text, write?.(each) ?? ''),
  );
  return [
    h('h2.mono', {}, field.path),
    ...section(
      'Types seen',
      field.types.map(({ type, share: of }) => fact(type, share(of))),
    ),
    ...section('In numbers', facts),
    ...section('Top values', values),
    ...section('Conditions', conditions),
  ];
}
