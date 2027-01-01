// The sidebar: the open files, the fields of the container on screen, and the
// card with the details of a field.
import { isHeld, mendOnce } from './banner.ts';
import { listChanged } from './chosen.ts';
import { messageOf, RequestError } from './client.ts';
import { cut } from './completion.ts';
import { $, h, say } from './dom.ts';
import { type ListedFile, mountFileList } from './filelist.ts';
import type { FileTab, Place } from './files.ts';
import { shareWriter, totalOf } from './filterlists.ts';
import { formatNumber, formatPercent, formatShare } from './format.ts';
import { buildingOf, indexEntry } from './indexpanel.ts';
import { arrowKeys, type Dialog, type MenuItem, openDialog } from './layers.ts';
import { pickFile } from './openfiles.ts';
import type {
  Field,
  FileId,
  Member,
  MendHow,
  MissingFile,
  ShowsFile,
  Suggestion,
  ValueType,
} from './protocol/index.ts';
import { askToDrop, dropChanges, reloadFile } from './saveas.ts';
import type { FieldsInView, Session } from './session.ts';
import { isCopy } from './sessionspanel.ts';
import { data, type Text, told } from './text.ts';
import * as common from './texts/common.ts';
import * as fileTexts from './texts/files.ts';
import * as inViewTexts from './texts/files_in_view.ts';
import * as filters from './texts/filters.ts';
import * as layout from './texts/layout.ts';
import * as texts from './texts/sidebar.ts';
import * as statusBar from './texts/status_bar.ts';
import * as suggested from './texts/suggestions.ts';

const CARD_DELAY = 350; // ms of rest on a field before its card opens
const CARD_DELAY_AGAIN = 80; // the same, when a card is open already
const CARD_LEAVE = 200; // ms to get from the field to its card
const CARD_VALUES = 6;
const CARD_CONDITIONS = 4;
/** So much of a condition is shown. */
const SHOWN = 200;

const BADGES: Record<ValueType, Text> = {
  string: filters.typeStr,
  number: filters.typeNum,
  integer: filters.typeInt,
  boolean: filters.typeBool,
  array: filters.typeArr,
  object: filters.typeObj,
  null: filters.typeNull,
};

export type SidebarActions = { openIndexes(): void; openFilter(field: string): void };

export function mountSidebar(session: Session, to: SidebarActions): void {
  mountFiles(session, to);
  mountFields(session, to);
}

// ------------------------------------------------------------------- files

/**
 * What the question says about the indexes on fields that go with the files. Only
 * files that are in a session have any.
 */
function indexSentence(files: readonly FileTab[], indexed: readonly FileTab[]): Text {
  const size = indexed.reduce((sum, { info }) => sum + (info.indexes ?? 0), 0);
  if (files.length === 1) return texts.indexesOfFile(size);
  return texts.indexesOfSome(indexed.length, size);
}

/** What is lost with the files besides pending changes, and how that is asked. */
interface Question {
  title: Text;
  texts: HTMLElement[];
  label: Text;
  /** Once the dialog is there. */
  opened?(dialog: Dialog): void;
}

/**
 * One question before files are closed that lose something: pending changes, what was piped in
 * and cannot be opened again, and indexes on fields. Others are only closed.
 */
function closeFiles(session: Session, files: readonly FileTab[]): void {
  void dropChanges(session, files, {
    loss: 'close',
    ask(lost, open, yes) {
      const question = questionOf(session, open);
      if (!question) return askToDrop(lost, yes);
      const { title, texts: lines, label, opened } = question;
      const dialog = openDialog({
        title,
        body: h('div.form', {}, ...(lost?.texts ?? []), ...lines),
        actions: [{ label: common.cancel }, { label, primary: true, run: yes }],
      });
      opened?.(dialog);
      return dialog;
    },
    run(open, asked) {
      const { active: before, chosen } = session;
      // For several files the session shows another one before it knows whether they can go.
      const next = [...session.inView, ...session.files].find((file) => !open.includes(file));
      /** Those that could not be closed are in view again, unless the user has gone on. */
      const back = () => {
        const expected = listChanged(made, session.listed, null).files;
        const hasMoved =
          (session.active !== before && session.active !== next) ||
          (expected.length > 0 && String(expected) !== String(session.chosen.files));
        const left = listChanged(chosen, session.listed, null);
        const isSame = String(left.files) === String(session.chosen.files);
        if (!hasMoved && !isSame && left.files.length > 0) session.choose(left);
      };
      const busy = (refused: readonly FileTab[]) => {
        back();
        asked.busy?.(refused);
      };
      const closed = session.closeAll(open, { ...asked, ...(asked.busy && { busy }) });
      const made = session.chosen;
      void closed.then(back);
    },
  });
}

/** `null`: nothing is lost with these files but their pending changes. */
function questionOf(session: Session, files: readonly FileTab[]): Question | null {
  const piped = files.filter(({ info }) => info.input !== undefined);
  const indexed = session.saved ? files.filter(({ info }) => info.indexes !== undefined) : [];
  if (piped.length === 0 && indexed.length === 0) return null;
  const ask = (title: Text, lines: HTMLElement[], label: Text): Question => ({ title, texts: lines, label });
  const paragraph = (text: Text) => h('p', {}, text);
  const only = files.length === 1 ? files[0] : undefined;

  if (piped.length === 0) {
    const first = h('p');
    const after = only && isCopy(only.info) ? texts.copyDeletedToo : texts.fileStays;
    // Read each time it is written: the size can grow before the server has told the number.
    const size = () => only?.info.indexes ?? 0;
    if (!only) {
      return ask(
        texts.takeOutFiles(files.length),
        [paragraph(texts.filesStay(indexSentence(files, indexed)))],
        texts.takeOut,
      );
    }
    say(first, texts.indexesAndAfter(after, size()));
    const opened = (dialog: Dialog) => {
      // The list of files has their size only. Of a list of lines, the server tells the number.
      if (only.info.kind !== 'jsonl') return;
      session.client.request('index.list', { file: only.info.id, container: [] }).then(
        ({ fields }) => {
          if (!dialog.el.isConnected || fields.length === 0) return;
          const one = fields.length === 1;
          say(
            first,
            one
              ? texts.indexAndAfter(after, size())
              : texts.countIndexesAndAfter(after, fields.length, size()),
          );
        },
        () => {},
      );
    };
    return { ...ask(texts.takeOutFile(only.info.name), [first], texts.takeOut), opened };
  }

  const stops = piped.some(({ info }) => info.input === 'arriving');
  const others = files.length - piped.length;
  const sentences = indexed.length > 0 ? [paragraph(indexSentence(files, indexed))] : [];
  const stay = others === 1 ? texts.otherStays : texts.othersStay;
  if (piped.length === 1) {
    const { name } = (piped[0] as FileTab).info;
    return ask(
      others === 0 ? texts.closeFile(name) : texts.closeFileAndOthers(others, name),
      [
        paragraph(stops ? texts.stopsAndCopyGone(name) : texts.copyGone(name)),
        ...(others === 0 ? [] : [paragraph(stay)]),
        ...sentences,
      ],
      texts.closeAndDelete,
    );
  }
  const count = piped.length;
  return ask(
    others === 0 ? texts.closePiped(count) : texts.closePipedAndOthers(count, others),
    [...(stops ? [paragraph(texts.stopsReading)] : []), paragraph(texts.copiesGone), ...sentences],
    texts.closeAndDelete,
  );
}

/** Why a file of the session is not open, as the second line of its row says it. */
function reasonOf({ why, message }: MissingFile): Text {
  if (why === 'held') return texts.notOpened;
  if (why === 'link') return fileTexts.linkLeadsOut;
  if (why === 'not_found') return texts.notFound;
  if (why === 'no_permission') return texts.noPermission;
  return told(message);
}

function mountFiles(session: Session, to: SidebarActions): void {
  const tabOf = (id: FileId) => session.files.find(({ info }) => info.id === id) as FileTab;
  const tryMend = (path: string, how: MendHow) => {
    mendOnce(session, [path], how).catch((error) => session.tell(messageOf(error)));
  };

  /** `Find it…` has picked a file. The picker stays with the reason when nothing is sent. */
  async function move(from: string, to: string): Promise<void> {
    if (await mendOnce(session, [from], 'move', to)) return;
    throw new RequestError('busy', texts.stillOpening);
  }

  function menuOfMissing(path: string): (MenuItem | '-')[] {
    const missing = session.saved?.missing.find((file) => file.path === path);
    return [
      {
        label: missing && isHeld(missing) ? common.open : common.tryAgain,
        run: () => tryMend(path, 'open'),
      },
      { label: texts.findIt, run: () => pickFile(session, path, (found) => move(path, found)) },
      '-',
      { label: texts.takeOutOfSession, run: () => tryMend(path, 'remove') },
    ];
  }

  /** The words of the system on which bigjson runs. */
  const showWords: Record<ShowsFile, Text> = {
    finder: texts.showInFinder,
    explorer: texts.showInExplorer,
    folder: texts.openFolder,
  };

  function menuOf(id: FileId, button: HTMLElement): (MenuItem | '-')[] {
    const file = tabOf(id);
    const isLines = file.info.kind === 'jsonl';
    const others = session.files.filter((other) => other !== file);
    // A copy lies in a folder of bigjson, which is of no use to anybody.
    const shows = isCopy(file.info) ? null : session.showsFile;
    return [
      ...(shows ? [{ label: showWords[shows], run: () => session.showFile(file) }, '-' as const] : []),
      {
        label: isLines ? texts.reopenJson : texts.reopenJsonl,
        run: () => reloadFile(session, file, isLines ? 'json' : 'jsonl'),
      },
      ...(others.length > 0
        ? ['-' as const, { label: texts.closeOthers, run: () => closeFiles(session, others) }]
        : []),
      '-',
      {
        label: texts.indexes,
        run: () => {
          // Out of a list first: that brings back the files that were in view before it.
          const leaveList = () => {
            if (session.place && session.place.path.length > 0) session.zoomTo([]);
          };
          leaveList();
          session.activate(file);
          leaveList();
          // The panel closes when its key is pressed again, but never for a choice of a
          // menu: it knows one by the focus on the button of that menu.
          button.focus();
          to.openIndexes();
        },
      },
    ];
  }

  function listed(file: FileTab): ListedFile {
    const { info, indexed, found, pending } = file;
    // The index of the records comes first; then those of the fields.
    const building = buildingOf(file);
    const share = building?.percent ?? (indexed < 1 ? Math.floor(indexed * 100) : 0);
    return {
      ...{ id: info.id, name: info.name, path: info.path },
      isObject: info.holds === 'object',
      ...{ records: found, size: info.size, share },
      state: indexed < 1 ? statusBar.indexingPercent(share) : (building?.text ?? null),
      hasChanges: pending.count > 0,
    };
  }

  const show = mountFileList($('files'), {
    get files() {
      return session.files.map(listed);
    },
    get missing() {
      return (session.saved?.missing ?? []).map((file) => ({
        ...{ path: file.path, name: file.name, reason: reasonOf(file) },
      }));
    },
    get chosen() {
      return session.chosen;
    },
    says: (id) => session.tallies.of(id),
    get all() {
      return session.tallies.all;
    },
    choose: (next) => session.choose(next),
    tell: (text) => session.tell(text),
    openFiles: () => $('open-files').click(),
    close: (files) => closeFiles(session, files.map(tabOf)),
    menuOf,
    menuOfMissing,
    // The empty screen is shown already: the top bar listens first.
    emptyList: () => $('empty-open').focus(),
  });
  session.on('files session index indexes changes counts', show);
}

// ------------------------------------------------------------------ fields

function mountFields(session: Session, to: SidebarActions): void {
  const list = $('fields');
  const count = $('field-count');
  const search = $('field-search') as HTMLInputElement;
  const card = fieldCard(session);
  const heading = document.querySelector('.fields-head h2') as HTMLElement; // not a text: a selector
  /** The fields that are listed, and the container that they are of. `null`: that of several files. */
  let shown: { place: Place | null; fields: FieldsInView } | null = null;
  /** With several files in view it does not matter which of them is on the screen. */
  const placeOf = ({ files }: FieldsInView): Place | null => (files > 1 ? null : session.place);

  /** The path of the field that has the focus, or whose card has it. */
  function focusedField(): string | null {
    const focused = document.activeElement;
    // not a text: a selector
    return (
      card.focused ?? (list.contains(focused) ? (focused?.querySelector('.path')?.textContent ?? null) : null)
    );
  }

  function showFields(): void {
    const { fields } = session;
    const place = placeOf(fields);
    const before = focusedField();
    if (shown && place !== shown.place) card.close();
    shown = { place, fields };
    say(heading, fields.files > 1 ? inViewTexts.fieldsOf(fields.files) : layout.fields);
    // A file that grows has a new profile again and again: the card stays as long as its field.
    card.renew(() => listFields(fields, before));
  }

  /** `before`: the path of the field that had the focus. */
  function listFields({ profile, refused }: FieldsInView, before: string | null): void {
    // Only an object with few members reports them. A larger one is profiled like a list.
    const isObject = Boolean(profile?.members);
    const wanted = search.value.trim().toLowerCase();
    const matches = (path: string) => path.toLowerCase().includes(wanted);

    const exact = profile?.whole ?? false;

    const entries = isObject ? (profile?.members ?? []) : (profile?.fields ?? []);
    const items = isObject
      ? (profile?.members ?? []).flatMap((member, index) =>
          matches(member.key) ? [memberRow(member, index)] : [],
        )
      : (profile?.fields ?? []).filter((field) => matches(field.path)).map((field) => fieldRow(field, exact));
    say(count, profile ? data(String(entries.length)) : '');
    list.replaceChildren(...items);
    if (!session.place) return;
    if (items.length === 0) {
      list.append(h('li.side-note', {}, profile ? texts.noField : (refused ?? suggested.readingSample)));
    }
    if (profile?.partly && !isObject) list.append(h('li.side-note', {}, texts.partly));
    if (before === null) return;
    // The rows are new ones. The field can be gone, too: then the next key is one of the page,
    // and no letter for a search. The list stays where the user has scrolled it to.
    const fields = [...list.querySelectorAll<HTMLElement>('.field')]; // not a text: a selector
    const same = fields.find((field) => field.querySelector('.path')?.textContent === before);
    // The focus in a card that stays is left there.
    if (!same || card.focused === null) (same ?? $('viewport')).focus({ preventScroll: true });
  }

  function row(name: Text, types: ValueType[], share: Text | null, onclick: () => void): HTMLButtonElement {
    const [type, ...others] = types;
    const isMixed = others.length > 0;
    return h(
      'button.field',
      { type: 'button', onclick },
      h('span.path', {}, name),
      h(`span.type${isMixed ? '.mix' : ''}`, {}, isMixed ? filters.typeMix : BADGES[type ?? 'null']),
      h('span.share', {}, share),
    );
  }

  function memberRow(member: Member, index: number): HTMLLIElement {
    const jump = () => session.goTo({ number: index + 1 });
    return h('li', {}, row(data(member.key), [member.type], null, jump));
  }

  function fieldRow(field: Field, exact: boolean): HTMLLIElement {
    const types = field.types.map(({ type }) => type).filter((type) => type !== 'null');
    let share = '';
    if (field.presence < 1) share = exact ? formatPercent(field.presence) : formatShare(field.presence);
    const button = row(data(field.path), types, share === '' ? null : data(share), () => {
      card.close(); // it would lie over the popup
      to.openFilter(field.path);
    });
    card.follow(button, field);
    return h('li', {}, button);
  }

  search.oninput = showFields;
  list.addEventListener('scroll', () => card.close());
  /** The fields that are listed are still those of what is in view. */
  function areSame(): boolean {
    const { fields } = session;
    return (
      placeOf(fields) === shown?.place &&
      fields.profile === shown.fields.profile &&
      fields.refused === shown.fields.refused &&
      fields.files === shown.fields.files
    );
  }
  session.on('place profile', () => {
    // With several files in view this is told for each one that gets to the top of the list.
    if (session.fields.files < 2 || !areSame()) showFields();
  });
  session.on('files', () => {
    // Told also for a file that grows, or whose indexes do. The fields are the same then.
    if (!areSame()) showFields();
  });
}

/** A field that is listed. */
interface Row {
  button: HTMLButtonElement;
  field: Field;
}

/** The card beside a field. It opens after a rest, and closes after a moment away. */
function fieldCard(session: Session) {
  let shown: HTMLElement | null = null;
  /** The field of the card that is shown. */
  let of: string | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** The fields that are listed, by their paths. */
  const rows = new Map<string, Row>();
  /** The rows are drawn anew: what the browser tells of the focus then is nobody's doing. */
  let isHeld = false;

  const close = () => {
    clearTimeout(timer);
    shown?.remove();
    shown = null;
  };
  const leave = () => {
    if (isHeld) return;
    clearTimeout(timer);
    timer = setTimeout(close, CARD_LEAVE);
  };
  const enter = (path: string) => {
    if (isHeld) return;
    clearTimeout(timer);
    // Its row can be a new one, under a pointer that rests.
    if (shown?.isConnected && of === path) return;
    timer = setTimeout(() => openNow(path), shown ? CARD_DELAY_AGAIN : CARD_DELAY);
  };

  function openNow(path: string): void {
    close();
    const row = rows.get(path);
    if (!row?.button.isConnected) return;
    const { button, field } = row;
    const el = h(
      'div.popover.field-card',
      { role: 'dialog', 'aria-label': texts.about(field.path), tabIndex: -1 },
      ...content(session, field, close),
    );
    el.addEventListener('pointerenter', () => clearTimeout(timer));
    el.addEventListener('pointerleave', leave);
    el.addEventListener('focusout', (event) => {
      const next = event.relatedTarget as Node | null;
      if (next !== rows.get(path)?.button && !el.contains(next)) leave();
    });
    el.addEventListener('keydown', (event) => {
      if (event.key !== 'Escape' && event.key !== 'ArrowLeft') return;
      event.preventDefault();
      event.stopPropagation();
      rows.get(path)?.button.focus();
      close();
    });
    arrowKeys(el);
    shown = el;
    of = field.path;
    document.body.append(el);
    // In a narrow window there is no room beside the sidebar: the card lies over the field.
    const { right } = button.getBoundingClientRect();
    el.style.left = `${Math.max(8, Math.min(right + 6, window.innerWidth - el.offsetWidth - 8))}px`;
    setTop(el, button);
  }

  /** Beside its field, and as a whole in the window. */
  function setTop(card: HTMLElement, button: HTMLElement): void {
    const { top } = button.getBoundingClientRect();
    card.style.top = `${Math.max(8, Math.min(top - 6, window.innerHeight - card.offsetHeight - 8))}px`;
  }

  /** What the card says by the newest profile. The focus stays at its button, if it had one. */
  function drawAgain(card: HTMLElement, { button, field }: Row): void {
    const next = content(session, field, close);
    const textOf = (parts: Iterable<Element>) => [...parts].map((part) => part.outerHTML).join('');
    if (textOf(next) === textOf(card.children)) return;
    const buttons = () => [...card.querySelectorAll('button')];
    const at = buttons().indexOf(document.activeElement as HTMLButtonElement);
    card.replaceChildren(...next);
    setTop(card, button); // it can be higher now
    if (at >= 0) (buttons()[at] ?? card).focus({ preventScroll: true });
  }

  /** Runs `draw`, which lists the fields anew. The card is that of the new row then, if there is one. */
  function renew(draw: () => void): void {
    isHeld = true;
    rows.clear();
    draw();
    const row = of === null ? undefined : rows.get(of);
    if (shown && row) drawAgain(shown, row);
    else if (shown) close();
    isHeld = false;
  }

  function follow(button: HTMLButtonElement, field: Field): void {
    rows.set(field.path, { button, field });
    button.addEventListener('pointerenter', () => enter(field.path));
    button.addEventListener('pointerleave', leave);
    button.addEventListener('focus', () => enter(field.path));
    button.addEventListener('blur', (event) => {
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

  // The indexes can change while the card is open. Only their line is drawn again, and
  // only when it says something else: a button that has the focus keeps it.
  session.on('indexes session', () => {
    if (!shown || !of) return;
    const line = shown.querySelector<HTMLElement>('.card-index');
    const next = indexLine(session, of);
    if (line?.outerHTML === next?.outerHTML) return;
    const hadFocus = line?.contains(document.activeElement);
    if (!line) shown.append(next as HTMLElement);
    else if (next) line.replaceWith(next);
    else line.remove();
    if (!hadFocus) return;
    (next?.matches('button') ? next : shown).focus();
    // The browser has told that the focus left the card, which would close it.
    clearTimeout(timer);
  });

  return {
    close,
    follow,
    renew,
    /** The field of the card, when the focus is in it. */
    get focused(): string | null {
      return shown?.contains(document.activeElement) ? of : null;
    },
  };
}

/** Up to four suggestions of the field, and whether it is there when there are fewer than two. */
function conditionsOf({ path, inArray }: Field, suggestions: readonly Suggestion[]) {
  const found = suggestions
    .filter((each) => each.field === path && each.group !== 'values')
    .slice(0, CARD_CONDITIONS);
  if (found.length >= 2) return found;
  // not a text: these two are filters, in the syntax of the language
  const presence = [inArray ? `${path} is not null` : `exists(${path})`, `missing(${path})`];
  // One of them can be the suggestion that is there.
  return [...found, ...presence.filter((filter) => !found.some(({ text }) => text === filter))];
}

/**
 * What the card says about the index of its field. `null`: nothing, and no element. An index is one
 * of one file, so with several in view it says nothing.
 */
function indexLine(session: Session, path: string): HTMLElement | null {
  if (session.fields.files > 1) return null;
  const entry = indexEntry(session, path);
  entry?.classList.add('card-index');
  return entry;
}

/** What the card says. */
function content(session: Session, field: Field, close: () => void): HTMLElement[] {
  const { fields } = session;
  const { profile } = fields;
  const exact = profile?.whole ?? false;
  const share = (value: number) => data(exact ? formatPercent(value) : formatShare(value));
  const fact = (label: Text, value: Text) =>
    h('div.fact', {}, h('span', {}, label), h('span.mono', {}, value));
  const section = (title: Text, parts: HTMLElement[]) =>
    parts.length > 0 ? [h('section', {}, h('h3', {}, title), ...parts)] : [];
  const example = (text: string, of: Text | null) =>
    h(
      'button.example',
      {
        type: 'button',
        onclick: (event: MouseEvent) => {
          // The card goes, and the button with it.
          session.view.focus();
          close();
          void session.useCondition(text, event.shiftKey);
        },
      },
      h('code', {}, data(cut(text, SHOWN))),
      h('span', {}, of),
    );

  const { numbers, format } = field;
  const about = numbers?.estimated ? '≈' : '';
  const facts: HTMLElement[] = numbers
    ? (
        [
          [filters.minimum, '', numbers.min],
          [filters.median, about, numbers.median],
          [filters.p95, about, numbers.p95],
          [filters.maximum, '', numbers.max],
        ] as const
      ).map(([label, sign, value]) => fact(label, data(sign + formatNumber(value))))
    : [];
  if (format) {
    const strings = field.types.find(({ type }) => type === 'string')?.share ?? 0;
    const sign = exact ? '' : '≈';
    const like = strings < 1 ? texts.stringsLookLike : texts.lookLike;
    const part = data(`${sign}${formatPercent(format.share)}`); // not a text: a sign and a number
    facts.push(h('p.form-note', {}, like(format.name, part)));
  }
  const values = field.top
    .slice(0, CARD_VALUES)
    .map(({ value, share: of }) => example(`${field.path} == ${value}`, share(of)));
  const write = profile ? shareWriter(profile, totalOf(fields)) : null;
  const conditions = conditionsOf(field, profile?.suggestions ?? []).map((each) =>
    typeof each === 'string' ? example(each, null) : example(each.text, data(write?.(each) ?? '')),
  );
  return [
    h('h2.mono', {}, data(field.path)),
    ...section(
      texts.typesSeen,
      field.types.map(({ type, share: of }) => fact(data(type), share(of))),
    ),
    ...section(texts.inNumbers, facts),
    ...section(texts.topValues, values),
    ...section(texts.conditions, conditions),
    ...[indexLine(session, field.path)].filter((line) => line !== null),
  ];
}
