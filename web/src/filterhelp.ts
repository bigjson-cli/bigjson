// The help of the filter popup, under `Syntax`: every operator with a usage, a record that
// matches it and one that does not.
import { cut } from './completion.ts';
import { icon } from './dom.ts';
import { h, say } from './doors.ts';
import type { TabPlace } from './files.ts';
import type { FilterDraft } from './filterdraft.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as popupTexts from './texts/filter_popup.ts';
import * as texts from './texts/filter_syntax.ts';
import { clearSearch } from './texts/view_bar.ts';

export interface HelpLine {
  readonly op: string;
  /** The short explanation. */
  readonly word: Text;
  readonly note?: Text;
  /** The card lists every type and format. */
  readonly isKinds?: boolean;
  readonly usage: string;
  readonly yes: readonly string[];
  readonly no: readonly string[];
  /** More words by which the search finds the line. */
  readonly other: string;
}

export interface HelpGroup {
  readonly title: Text;
  readonly lines: readonly HelpLine[];
}

/** A line as it is written below. The note is `true` where the card lists the types and formats. */
type Line = [
  op: string,
  word: Text,
  note: Text | true | null,
  usage: string,
  yes: string[],
  no: string[],
  other: string,
];
type Group = [title: Text, lines: Line[]];

// not a text: the syntax of the filter language, records, and words of the search
const LINES: readonly Group[] = [
  [
    texts.groupCompare,
    [
      [
        '==',
        texts.wordEqual,
        texts.wordEqualNote,
        'level == "error"',
        ['{"level": "error"}'],
        ['{"level": "Error"}'],
        'equal same = is',
      ],
      [
        '!=',
        texts.wordNotEqual,
        null,
        'status != 200',
        ['{"status": 404}', '{"level": "info"}'],
        ['{"status": 200}'],
        'unequal different not',
      ],
      [
        '>',
        texts.wordGreater,
        texts.wordGreaterNote,
        'latency_ms > 500',
        ['{"latency_ms": 812}'],
        ['{"latency_ms": 500}', '{"latency_ms": "812"}'],
        'greater more above',
      ],
      [
        '>=',
        texts.wordGreaterOrEqual,
        null,
        'status >= 500',
        ['{"status": 500}'],
        ['{"status": 499}'],
        'greater more least',
      ],
      [
        '<',
        texts.wordLess,
        null,
        'latency_ms < 100',
        ['{"latency_ms": 12}'],
        ['{"latency_ms": 100}'],
        'less below under',
      ],
      ['<=', texts.wordLessOrEqual, null, 'qty <= 3', ['{"qty": 3}'], ['{"qty": 4}'], 'less most'],
      [
        'in',
        texts.wordOneOf,
        null,
        'status in [500, 502, 503]',
        ['{"status": 502}'],
        ['{"status": 404}'],
        'list set any of',
      ],
      [
        'not in',
        texts.wordNoneOf,
        null,
        'service not in ["auth", "search"]',
        ['{"service": "billing"}', '{"level": "info"}'],
        ['{"service": "auth"}'],
        'list set exclude',
      ],
    ],
  ],
  [
    texts.groupText,
    [
      [
        'contains',
        texts.wordContains,
        texts.wordContainsNote,
        'msg contains "timed out"',
        ['{"msg": "request timed out"}'],
        ['{"msg": "request Timed Out"}'],
        'includes substring search part',
      ],
      [
        'icontains',
        texts.wordIcontains,
        null,
        'msg icontains "timed out"',
        ['{"msg": "request Timed Out"}'],
        ['{"msg": "request completed"}'],
        'ignore case insensitive contains',
      ],
      [
        'startswith',
        texts.wordStartswith,
        null,
        'path startswith "/v1/orders"',
        ['{"path": "/v1/orders/10592"}'],
        ['{"path": "/v2/orders"}'],
        'prefix start',
      ],
      [
        'endswith',
        texts.wordEndswith,
        null,
        'file endswith ".json"',
        ['{"file": "orders.json"}'],
        ['{"file": "orders.csv"}'],
        'suffix end',
      ],
      [
        'matches',
        texts.wordMatches,
        texts.wordMatchesNote,
        'msg matches /time(d)? ?out/i',
        ['{"msg": "Timeout after 30 s"}'],
        ['{"msg": "out of time"}'],
        'regex regular expression',
      ],
      [
        '"…"',
        texts.wordAnywhere,
        null,
        '"connection reset"',
        ['{"error": {"message": "connection reset"}}'],
        ['{"error": {"message": "refused"}}'],
        'full text search everywhere quotes',
      ],
      [
        'lower()',
        texts.wordLower,
        null,
        'lower(name) == "ann"',
        ['{"name": "Ann"}', '{"name": "ANN"}'],
        ['{"name": "Anna"}'],
        'case',
      ],
      [
        'upper()',
        texts.wordUpper,
        null,
        'upper(code) == "EU"',
        ['{"code": "eu"}'],
        ['{"code": "us"}'],
        'case',
      ],
    ],
  ],
  [
    texts.groupDates,
    [
      [
        '2026-12-15',
        texts.wordADay,
        texts.wordADayNote,
        'ts >= 2026-12-15 and ts < 2026-12-16',
        ['{"ts": "2026-12-15T21:10:00Z"}'],
        ['{"ts": "2026-12-16T00:00:00Z"}'],
        'date time today between range since after before',
      ],
      [
        '2026-12-15T09:00Z',
        texts.wordATime,
        texts.wordATimeNote,
        'ts < 2026-12-15T09:00Z',
        ['{"ts": "2026-12-15T08:59:59Z"}'],
        ['{"ts": "2026-12-15T09:00:00Z"}'],
        'date hour minute until before after zone',
      ],
    ],
  ],
  [
    texts.groupMissingAndTypes,
    [
      [
        'missing()',
        texts.wordMissing,
        null,
        'missing(trace_id)',
        ['{"level": "info"}'],
        ['{"trace_id": "a229"}', '{"trace_id": null}'],
        'absent undefined without empty',
      ],
      [
        'exists()',
        texts.wordExists,
        null,
        'exists(trace_id)',
        ['{"trace_id": "a229"}', '{"trace_id": null}'],
        ['{"level": "info"}'],
        'present has',
      ],
      [
        'null',
        texts.wordIsNull,
        null,
        'user.plan == null',
        ['{"user": {"plan": null}}'],
        ['{"user": {}}'],
        'empty nothing none',
      ],
      [
        'is',
        texts.wordHasType,
        true,
        'user.email is email',
        ['{"user": {"email": "mai@example.com"}}'],
        ['{"user": {"email": "mai"}}'],
        'type kind format valid string number uuid url',
      ],
      [
        'is not',
        texts.wordHasOtherType,
        true,
        'latency_ms is not number',
        ['{"latency_ms": "812"}', '{"level": "info"}'],
        ['{"latency_ms": 812}'],
        'type kind format invalid wrong',
      ],
      [
        'type()',
        texts.wordTypeOf,
        null,
        'type(tags) == "array"',
        ['{"tags": ["eu"]}'],
        ['{"tags": "eu"}'],
        'kind',
      ],
    ],
  ],
  [
    texts.groupLists,
    [
      [
        'contains',
        texts.wordContainsItem,
        null,
        'tags contains "beta"',
        ['{"tags": ["beta", "eu"]}'],
        ['{"tags": ["eu"]}'],
        'array includes item element',
      ],
      [
        '[*]',
        texts.wordEachItem,
        null,
        'items[*].price > 100',
        ['{"items": [{"price": 20}, {"price": 349}]}'],
        ['{"items": [{"price": 20}]}'],
        'array any some every element each',
      ],
      [
        '[0]',
        texts.wordItemAt,
        texts.wordItemAtNote,
        'tags[0] == "beta"',
        ['{"tags": ["beta", "eu"]}'],
        ['{"tags": ["eu", "beta"]}'],
        'array first last index position element',
      ],
      [
        'any()',
        texts.wordAny,
        null,
        'any(items, price > 100 and qty >= 2)',
        ['{"items": [{"price": 349, "qty": 2}]}'],
        ['{"items": [{"price": 349, "qty": 1}, {"price": 5, "qty": 2}]}'],
        'array some element both',
      ],
      [
        'all()',
        texts.wordAll,
        texts.wordAllNote,
        'all(items, price > 0)',
        ['{"items": [{"price": 5}, {"price": 9}]}'],
        ['{"items": [{"price": 5}, {"price": 0}]}'],
        'array each element',
      ],
      [
        'count()',
        texts.wordCount,
        null,
        'count(items, qty > 1) >= 2',
        ['{"items": [{"qty": 2}, {"qty": 3}]}'],
        ['{"items": [{"qty": 2}, {"qty": 1}]}'],
        'array number element',
      ],
      [
        'len()',
        texts.wordLen,
        texts.wordLenNote,
        'len(tags) == 0',
        ['{"tags": []}'],
        ['{"tags": ["eu"]}'],
        'array length size empty characters',
      ],
    ],
  ],
  [
    texts.groupCombine,
    [
      [
        'and',
        texts.wordBoth,
        null,
        'level == "error" and status >= 500',
        ['{"level": "error", "status": 502}'],
        ['{"level": "error", "status": 404}'],
        '&&',
      ],
      [
        'or',
        texts.wordEither,
        texts.wordEitherNote,
        'level == "warn" or level == "error"',
        ['{"level": "warn"}'],
        ['{"level": "info"}'],
        '|| either',
      ],
      [
        'not',
        texts.wordOpposite,
        null,
        'not (level == "info")',
        ['{"level": "warn"}'],
        ['{"level": "info"}'],
        '! negate',
      ],
      [
        '( )',
        texts.wordGrouped,
        null,
        '(status >= 500 or latency_ms > 5000) and service == "api"',
        ['{"status": 200, "latency_ms": 6120, "service": "api"}'],
        ['{"status": 502, "service": "auth"}'],
        'parentheses brackets group',
      ],
    ],
  ],
  [
    texts.groupCalculate,
    [
      [
        '+ - * / %',
        texts.wordCalculate,
        texts.wordCalculateNote,
        'end_ms - start_ms > 1000',
        ['{"start_ms": 100, "end_ms": 1900}'],
        ['{"start_ms": 100, "end_ms": 400}'],
        'math plus minus times divide modulo difference',
      ],
      [
        'sum()',
        texts.wordSum,
        null,
        'sum(items, price * qty) > 200',
        ['{"items": [{"price": 89, "qty": 3}]}'],
        ['{"items": [{"price": 89, "qty": 1}]}'],
        'total array',
      ],
      [
        'number()',
        texts.wordNumber,
        null,
        'number(amount) > 100',
        ['{"amount": "250"}'],
        ['{"amount": "12"}'],
        'convert parse',
      ],
      [
        'text()',
        texts.wordText,
        null,
        'text(id) startswith "10"',
        ['{"id": 1059}'],
        ['{"id": 2059}'],
        'convert string',
      ],
      [
        'json()',
        texts.wordJson,
        null,
        'json(payload).status == 500',
        ['{"payload": "{\\"status\\": 500}"}'],
        ['{"payload": "{\\"status\\": 200}"}'],
        'parse nested escaped',
      ],
    ],
  ],
  [
    texts.groupTheRecord,
    [
      ['$line', texts.wordLine, texts.wordLineNote, '$line > 1000', [], [], 'position row index'],
      ['$bytes', texts.wordBytes, texts.wordBytesNote, '$bytes > 900', [], [], 'large big length'],
      [
        '$valid',
        texts.wordValid,
        null,
        '$valid == false',
        ['{"level": "info", '],
        ['{"level": "info"}'],
        'broken invalid error syntax',
      ],
      [
        '$raw',
        texts.wordRaw,
        null,
        '$raw contains "retry"',
        ['{"msg": "retry 2"}'],
        ['{"msg": "done"}'],
        'source',
      ],
      [
        '$record',
        texts.wordRecord,
        null,
        'any(items, owner == $record.user)',
        ['{"user": "ann", "items": [{"owner": "ann"}]}'],
        ['{"user": "ann", "items": [{"owner": "ben"}]}'],
        'outer parent root',
      ],
    ],
  ],
];

export const SYNTAX: readonly HelpGroup[] = LINES.map(([title, lines]) => ({
  title,
  lines: lines.map(([op, word, note, usage, yes, no, other]) => ({
    op,
    word,
    ...(note === true ? { isKinds: true } : note && { note }),
    usage,
    yes,
    no,
    other,
  })),
}));

/** The room around the card, and between it and what it is beside. */
const MARGIN = 8;
const GAP = 4;
/** Below this width the card does not stand left of the list, but at the line. */
const NARROW = 720;

interface Box {
  readonly left: number;
  readonly right: number;
  readonly top: number;
  readonly bottom: number;
  readonly width: number;
}

/**
 * Where the card of a line stands: left of the list, else at the right end of the line when it
 * is wide, else below it or above it. It does not leave the window.
 */
export function cardPlace(
  line: Box,
  list: Box,
  size: { width: number; height: number },
  window: { width: number; height: number },
): { left: number; top: number } {
  const { width, height } = size;
  const isLeft = list.left - width - MARGIN >= MARGIN && window.width > NARROW;
  const isRight = !isLeft && list.width >= width + 260;
  let left = line.left;
  if (isLeft) left = list.left - width - MARGIN;
  else if (isRight) left = list.right - width - 24;
  const below = line.bottom + GAP;
  let top = line.top - MARGIN;
  if (!isLeft && !isRight) top = below + height <= window.height - MARGIN ? below : line.top - height - GAP;
  const clamp = (value: number, room: number) => Math.max(MARGIN, Math.min(value, room - MARGIN));
  return { left: clamp(left, window.width - width), top: clamp(top, window.height - height) };
}

// ------------------------------------------------------------------ the part

/** What the parts of the popup read of it: `PopupHost` of `filterpopup.ts`. */
export interface Host {
  readonly session: Session;
  readonly draft: Pick<FilterDraft, 'text' | 'state' | 'wrong' | 'tree' | 'add' | 'replace'>;
}

/** `PopupPart` of `filterpopup.ts`. */
export interface Part {
  readonly host: HTMLElement;
  changed(): void;
  focus(): void;
  close(): void;
}

/**
 * Why nothing can be added to the draft: it has an error, or it is too long for a tree, which is
 * what a filter is added to. `null`: something can.
 */
export function blocked({ session, draft }: Host): Text | null {
  // A row that is not finished hides in `state` that another one is wrong.
  if (draft.state.is === 'wrong' || draft.wrong) return popupTexts.mendFirst;
  // The server has not read it at all, and the foot says why. Without its tree nothing can be added.
  const { unread } = (session.place as TabPlace | null) ?? {};
  if (draft.tree === null && unread && unread.text === draft.text) return popupTexts.mendFirst;
  return draft.state.is === 'right' && draft.tree === null ? popupTexts.tooLong : null;
}

/** Signs that are none on the page, or that turn the direction of the text around them. Not white space. */
const UNSEEN = /(?![\t\n\r])[\p{Cc}\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/gu;

/** A filter or a name of the file as a list shows it: cut, and without what would make it read as another. */
export const seen = (text: string, length: number): Text => data(cut(text, length).replace(UNSEEN, '\ufffd'));

/** So long the pointer is on a line until the card shows: the first time, and from line to line. */
const SHOW_FIRST = 120;
const SHOW_NEXT = 40;
/** So long the card stays after the pointer has left. */
const HIDE_AFTER = 180;

// not a text: the names of the types and formats of the filter language
const KINDS = [
  'string number integer boolean null array object',
  'email uuid date-time date ipv4 url json int numeric',
  'empty unique',
];

/** Cards of one page each have an id of their own. */
let cards = 0;

export function filterHelp(popup: Host): Part {
  const input = h('input', {
    type: 'search',
    autocomplete: 'off',
    spellcheck: false,
    placeholder: texts.search,
    'aria-label': texts.searchName,
  });
  const unfind = h(
    'button.icon-btn.unfind',
    { type: 'button', hidden: true, title: clearSearch, 'aria-label': clearSearch },
    icon('close'),
  );
  const jump = h('div.jump', { role: 'group', 'aria-label': texts.goTo });
  const items = h('div.items');
  const found = h('span.sr', { role: 'status' });
  const note = h('p.lists-note', { hidden: true });
  cards += 1;
  const card = h('div.usage', { id: `filter-usage-${cards}`, role: 'tooltip', hidden: true });
  const host = h('div.help', {}, h('div.find', {}, input, unfind), note, jump, items, found, card);

  /** The line whose card is shown. */
  let shown: { button: HTMLElement; line: HelpLine; isTapped: boolean } | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** How the last press was made: a `click` of an old browser does not say it. */
  let pressed = '';
  /** The group that a button scrolled to: it stays marked while the list stays there. */
  let jumped: { at: number; group: number } | null = null;
  /** The line that a key has given the focus: its card comes back when the pointer is gone. */
  let keyed: { button: HTMLElement; line: HelpLine } | null = null;
  /** The lines that are listed, in order. */
  let listed: { button: HTMLButtonElement; line: HelpLine }[] = [];
  let groups: { heading: HTMLElement; button: HTMLButtonElement }[] = [];

  const lineAt = (target: EventTarget | null) =>
    listed.find(({ button }) => target instanceof Node && button.contains(target));

  // -------------------------------------------------------------- the card

  function show(found: { button: HTMLElement; line: HelpLine }, isTapped = false): void {
    clearTimeout(timer);
    if (shown?.button === found.button) return;
    hide();
    shown = { ...found, isTapped };
    found.button.classList.add('on');
    found.button.setAttribute('aria-describedby', card.id);
    card.classList.toggle('tapped', isTapped);
    fill();
    card.hidden = false;
    place();
    window.addEventListener('keydown', onEscape, true);
    window.addEventListener('pointerdown', outside, true);
  }

  function hide(): void {
    clearTimeout(timer);
    shown?.button.classList.remove('on');
    shown?.button.removeAttribute('aria-describedby');
    shown = null;
    card.hidden = true;
    window.removeEventListener('keydown', onEscape, true);
    window.removeEventListener('pointerdown', outside, true);
  }

  const onEscape = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopImmediatePropagation();
    hide();
  };
  const outside = (event: Event): void => {
    if (!card.contains(event.target as Node) && !lineAt(event.target)) hide();
  };
  const later = (): void => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      hide();
      if (keyed && keyed.button === document.activeElement) show(keyed);
    }, HIDE_AFTER);
  };

  function fill(): void {
    if (!shown) return;
    const { line } = shown;
    const records = (title: Text, list: readonly string[]) =>
      list.length === 0
        ? []
        : [h('dt', {}, title), ...list.map((raw) => h('dd', {}, h('code', {}, data(raw))))];
    const reason = blocked(popup);
    const hadFocus = card.contains(document.activeElement);
    card.replaceChildren(
      h('code.use', {}, data(line.usage)),
      ...(line.note ? [h('p', {}, line.note)] : []),
      ...(line.isKinds ? KINDS.map((kinds) => h('p.kinds', {}, h('code', {}, data(kinds)))) : []),
      ...(line.yes.length + line.no.length > 0
        ? [h('dl', {}, ...records(texts.thisMatches, line.yes), ...records(texts.thisDoesNot, line.no))]
        : []),
      h('p.tip', {}, reason ?? popupTexts.clickToAdd),
      h(
        'button.btn',
        { type: 'button', 'aria-disabled': String(reason !== null), onclick: () => add(line) },
        popupTexts.addToFilter,
      ),
    );
    if (hadFocus) card.querySelector('button')?.focus();
  }

  function place(): void {
    if (!shown) return;
    const size = card.getBoundingClientRect();
    const { left, top } = cardPlace(
      shown.button.getBoundingClientRect(),
      items.getBoundingClientRect(),
      size,
      { width: window.innerWidth, height: window.innerHeight },
    );
    card.style.left = `${left}px`;
    card.style.top = `${top}px`;
  }

  function add(line: HelpLine): void {
    if (blocked(popup)) return;
    const from = card.contains(document.activeElement) ? shown?.button : undefined;
    hide();
    // The focus goes back from the card to its line: on nothing, the keys would be those of the page.
    pressed = 'back';
    from?.focus();
    pressed = '';
    void popup.draft.add(line.usage);
  }

  card.addEventListener('pointerenter', () => clearTimeout(timer));
  card.addEventListener('pointerleave', (event) => {
    if (event.pointerType !== 'touch') later();
  });

  // -------------------------------------------------------------- the list

  function render(): void {
    hide();
    jumped = null;
    keyed = null;
    const typed = input.value.trim();
    const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
    const hits = SYNTAX.map(({ title, lines }) => ({
      title,
      lines: lines.filter(({ op, word, usage, other }) => {
        const all = `${title} ${op} ${word} ${usage} ${other}`.toLowerCase();
        return words.every((word) => all.includes(word));
      }),
    }));
    const count = hits.reduce((sum, { lines }) => sum + lines.length, 0);
    unfind.hidden = !typed;
    say(found, typed ? texts.found(count) : '');
    listed = [];
    groups = [];
    const parts: HTMLElement[] = [];
    const buttons = hits.map(({ title, lines }, group) => {
      const button = h('button', { type: 'button', disabled: lines.length === 0 }, title);
      button.onclick = () => go(group);
      const heading = h('h2', {}, title);
      groups.push({ heading, button });
      if (lines.length === 0) return button;
      parts.push(heading);
      for (const line of lines) {
        const row = h(
          `button.oper${line.op.length > 12 ? '.wide' : ''}`,
          { type: 'button' },
          h('code', {}, data(line.op)),
          h('span', {}, line.word),
        );
        listed.push({ button: row, line });
        parts.push(row);
      }
      return button;
    });
    jump.replaceChildren(...buttons);
    if (count === 0) parts.push(h('p.empty-note', {}, texts.nothing(seen(typed, 200))));
    items.replaceChildren(...parts);
    showState();
    mark();
  }

  function showState(): void {
    const reason = blocked(popup);
    note.hidden = reason === null;
    say(note, reason ?? '');
    for (const { button } of listed) {
      if (reason) button.setAttribute('aria-disabled', 'true');
      else button.removeAttribute('aria-disabled');
    }
  }

  /** The first line under the heading of a group, which is where the group begins. */
  const firstOf = (heading: HTMLElement): HTMLElement => heading.nextElementSibling as HTMLElement;

  function mark(): void {
    let current = groups.findIndex(({ heading }) => heading.isConnected);
    groups.forEach(({ heading }, group) => {
      if (heading.isConnected && firstOf(heading).offsetTop - heading.offsetHeight <= items.scrollTop + 4) {
        current = group;
      }
    });
    if (jumped?.at === items.scrollTop) current = jumped.group;
    groups.forEach(({ button }, group) => {
      if (group === current) button.setAttribute('aria-current', 'true');
      else button.removeAttribute('aria-current');
    });
  }

  function go(group: number): void {
    const heading = groups[group]?.heading;
    if (!heading?.isConnected) return;
    items.scrollTop = firstOf(heading).offsetTop - heading.offsetHeight;
    // A list that cannot go further keeps the group that was asked for.
    jumped = { at: items.scrollTop, group };
    mark();
  }

  items.addEventListener('scroll', () => {
    mark();
    if (!shown) return;
    if (shown.button === document.activeElement) place();
    else hide();
  });
  items.addEventListener('pointerover', (event) => {
    if (event.pointerType === 'touch') return;
    const found = lineAt(event.target);
    if (!found) return;
    clearTimeout(timer);
    timer = setTimeout(() => show(found), shown ? SHOW_NEXT : SHOW_FIRST);
  });
  items.addEventListener('pointerleave', (event) => {
    if (event.pointerType !== 'touch') later();
  });
  items.addEventListener('pointerdown', (event) => {
    pressed = event.pointerType;
  });
  items.addEventListener('focusin', (event) => {
    // The focus of a press is told by the press itself.
    const found = lineAt(event.target);
    if (!found || pressed) return;
    keyed = found;
    show(found);
  });
  items.addEventListener('focusout', (event) => {
    keyed = null;
    if (!card.contains(event.relatedTarget as Node | null)) hide();
  });
  items.addEventListener('click', (event) => {
    const type = (event as PointerEvent).pointerType ?? pressed;
    pressed = '';
    const found = lineAt(event.target);
    if (!found) return;
    if (type !== 'touch') add(found.line);
    else if (shown?.button === found.button) hide();
    else show(found, true);
  });
  // A key that moves the focus here ends what a press has said, also one that had no click.
  host.addEventListener(
    'keydown',
    () => {
      pressed = '';
    },
    true,
  );
  items.addEventListener('keydown', (event) => {
    const at = listed.findIndex(({ button }) => button === document.activeElement);
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
    if (at < 0 || !step) return;
    event.preventDefault();
    (listed[at + step]?.button ?? (step < 0 ? input : null))?.focus();
  });

  // -------------------------------------------------------------- the search

  input.addEventListener('input', () => {
    render();
    items.scrollTop = 0;
    mark();
  });
  input.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && input.value) {
      event.preventDefault();
      event.stopPropagation();
      clear();
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      listed[0]?.button.focus();
    } else if (event.key === 'Enter' && !event.ctrlKey && !event.metaKey) {
      event.preventDefault();
      event.stopPropagation();
    }
  });
  function clear(): void {
    input.value = '';
    input.dispatchEvent(new Event('input'));
  }
  unfind.onclick = () => {
    clear();
    input.focus();
  };

  render();
  return {
    host,
    changed() {
      showState();
      fill();
      mark();
    },
    focus: () => input.focus(),
    close: hide,
  };
}
