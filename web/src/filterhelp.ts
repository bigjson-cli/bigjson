// The help of the filter popup, under `Syntax`: every operator with a usage, a record that
// matches it and one that does not.
import { cut } from './completion.ts';
import { icon } from './dom.ts';
import { h, say } from './doors.ts';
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

// not a text: the syntax of the filter language, records, and words of the search
export const SYNTAX: readonly HelpGroup[] = [
  {
    title: texts.groupCompare,
    lines: [
      {
        op: '==',
        word: texts.wordEqual,
        note: texts.wordEqualNote,
        usage: 'level == "error"',
        yes: ['{"level": "error"}'],
        no: ['{"level": "Error"}'],
        other: 'equal same = is',
      },
      {
        op: '!=',
        word: texts.wordNotEqual,
        usage: 'status != 200',
        yes: ['{"status": 404}', '{"level": "info"}'],
        no: ['{"status": 200}'],
        other: 'unequal different not',
      },
      {
        op: '>',
        word: texts.wordGreater,
        note: texts.wordGreaterNote,
        usage: 'latency_ms > 500',
        yes: ['{"latency_ms": 812}'],
        no: ['{"latency_ms": 500}', '{"latency_ms": "812"}'],
        other: 'greater more above',
      },
      {
        op: '>=',
        word: texts.wordGreaterOrEqual,
        usage: 'status >= 500',
        yes: ['{"status": 500}'],
        no: ['{"status": 499}'],
        other: 'greater more least',
      },
      {
        op: '<',
        word: texts.wordLess,
        usage: 'latency_ms < 100',
        yes: ['{"latency_ms": 12}'],
        no: ['{"latency_ms": 100}'],
        other: 'less below under',
      },
      {
        op: '<=',
        word: texts.wordLessOrEqual,
        usage: 'qty <= 3',
        yes: ['{"qty": 3}'],
        no: ['{"qty": 4}'],
        other: 'less most',
      },
      {
        op: 'in',
        word: texts.wordOneOf,
        usage: 'status in [500, 502, 503]',
        yes: ['{"status": 502}'],
        no: ['{"status": 404}'],
        other: 'list set any of',
      },
      {
        op: 'not in',
        word: texts.wordNoneOf,
        usage: 'service not in ["auth", "search"]',
        yes: ['{"service": "billing"}', '{"level": "info"}'],
        no: ['{"service": "auth"}'],
        other: 'list set exclude',
      },
    ],
  },
  {
    title: texts.groupText,
    lines: [
      {
        op: 'contains',
        word: texts.wordContains,
        note: texts.wordContainsNote,
        usage: 'msg contains "timed out"',
        yes: ['{"msg": "request timed out"}'],
        no: ['{"msg": "request Timed Out"}'],
        other: 'includes substring search part',
      },
      {
        op: 'icontains',
        word: texts.wordIcontains,
        usage: 'msg icontains "timed out"',
        yes: ['{"msg": "request Timed Out"}'],
        no: ['{"msg": "request completed"}'],
        other: 'ignore case insensitive contains',
      },
      {
        op: 'startswith',
        word: texts.wordStartswith,
        usage: 'path startswith "/v1/orders"',
        yes: ['{"path": "/v1/orders/10592"}'],
        no: ['{"path": "/v2/orders"}'],
        other: 'prefix start',
      },
      {
        op: 'endswith',
        word: texts.wordEndswith,
        usage: 'file endswith ".json"',
        yes: ['{"file": "orders.json"}'],
        no: ['{"file": "orders.csv"}'],
        other: 'suffix end',
      },
      {
        op: 'matches',
        word: texts.wordMatches,
        note: texts.wordMatchesNote,
        usage: 'msg matches /time(d)? ?out/i',
        yes: ['{"msg": "Timeout after 30 s"}'],
        no: ['{"msg": "out of time"}'],
        other: 'regex regular expression',
      },
      {
        op: '"…"',
        word: texts.wordAnywhere,
        usage: '"connection reset"',
        yes: ['{"error": {"message": "connection reset"}}'],
        no: ['{"error": {"message": "refused"}}'],
        other: 'full text search everywhere quotes',
      },
      {
        op: 'lower()',
        word: texts.wordLower,
        usage: 'lower(name) == "ann"',
        yes: ['{"name": "Ann"}', '{"name": "ANN"}'],
        no: ['{"name": "Anna"}'],
        other: 'case',
      },
      {
        op: 'upper()',
        word: texts.wordUpper,
        usage: 'upper(code) == "EU"',
        yes: ['{"code": "eu"}'],
        no: ['{"code": "us"}'],
        other: 'case',
      },
    ],
  },
  {
    title: texts.groupDates,
    lines: [
      {
        op: '2026-12-15',
        word: texts.wordADay,
        note: texts.wordADayNote,
        usage: 'ts >= 2026-12-15 and ts < 2026-12-16',
        yes: ['{"ts": "2026-12-15T21:10:00Z"}'],
        no: ['{"ts": "2026-12-16T00:00:00Z"}'],
        other: 'date time today between range since after before',
      },
      {
        op: '2026-12-15T09:00Z',
        word: texts.wordATime,
        note: texts.wordATimeNote,
        usage: 'ts < 2026-12-15T09:00Z',
        yes: ['{"ts": "2026-12-15T08:59:59Z"}'],
        no: ['{"ts": "2026-12-15T09:00:00Z"}'],
        other: 'date hour minute until before after zone',
      },
    ],
  },
  {
    title: texts.groupMissingAndTypes,
    lines: [
      {
        op: 'missing()',
        word: texts.wordMissing,
        usage: 'missing(trace_id)',
        yes: ['{"level": "info"}'],
        no: ['{"trace_id": "a229"}', '{"trace_id": null}'],
        other: 'absent undefined without empty',
      },
      {
        op: 'exists()',
        word: texts.wordExists,
        usage: 'exists(trace_id)',
        yes: ['{"trace_id": "a229"}', '{"trace_id": null}'],
        no: ['{"level": "info"}'],
        other: 'present has',
      },
      {
        op: 'null',
        word: texts.wordIsNull,
        usage: 'user.plan == null',
        yes: ['{"user": {"plan": null}}'],
        no: ['{"user": {}}'],
        other: 'empty nothing none',
      },
      {
        op: 'is',
        word: texts.wordHasType,
        isKinds: true,
        usage: 'user.email is email',
        yes: ['{"user": {"email": "mai@example.com"}}'],
        no: ['{"user": {"email": "mai"}}'],
        other: 'type kind format valid string number uuid url',
      },
      {
        op: 'is not',
        word: texts.wordHasOtherType,
        isKinds: true,
        usage: 'latency_ms is not number',
        yes: ['{"latency_ms": "812"}', '{"level": "info"}'],
        no: ['{"latency_ms": 812}'],
        other: 'type kind format invalid wrong',
      },
      {
        op: 'type()',
        word: texts.wordTypeOf,
        usage: 'type(tags) == "array"',
        yes: ['{"tags": ["eu"]}'],
        no: ['{"tags": "eu"}'],
        other: 'kind',
      },
    ],
  },
  {
    title: texts.groupLists,
    lines: [
      {
        op: 'contains',
        word: texts.wordContainsItem,
        usage: 'tags contains "beta"',
        yes: ['{"tags": ["beta", "eu"]}'],
        no: ['{"tags": ["eu"]}'],
        other: 'array includes item element',
      },
      {
        op: '[*]',
        word: texts.wordEachItem,
        usage: 'items[*].price > 100',
        yes: ['{"items": [{"price": 20}, {"price": 349}]}'],
        no: ['{"items": [{"price": 20}]}'],
        other: 'array any some every element each',
      },
      {
        op: '[0]',
        word: texts.wordItemAt,
        note: texts.wordItemAtNote,
        usage: 'tags[0] == "beta"',
        yes: ['{"tags": ["beta", "eu"]}'],
        no: ['{"tags": ["eu", "beta"]}'],
        other: 'array first last index position element',
      },
      {
        op: 'any()',
        word: texts.wordAny,
        usage: 'any(items, price > 100 and qty >= 2)',
        yes: ['{"items": [{"price": 349, "qty": 2}]}'],
        no: ['{"items": [{"price": 349, "qty": 1}, {"price": 5, "qty": 2}]}'],
        other: 'array some element both',
      },
      {
        op: 'all()',
        word: texts.wordAll,
        note: texts.wordAllNote,
        usage: 'all(items, price > 0)',
        yes: ['{"items": [{"price": 5}, {"price": 9}]}'],
        no: ['{"items": [{"price": 5}, {"price": 0}]}'],
        other: 'array each element',
      },
      {
        op: 'count()',
        word: texts.wordCount,
        usage: 'count(items, qty > 1) >= 2',
        yes: ['{"items": [{"qty": 2}, {"qty": 3}]}'],
        no: ['{"items": [{"qty": 2}, {"qty": 1}]}'],
        other: 'array number element',
      },
      {
        op: 'len()',
        word: texts.wordLen,
        note: texts.wordLenNote,
        usage: 'len(tags) == 0',
        yes: ['{"tags": []}'],
        no: ['{"tags": ["eu"]}'],
        other: 'array length size empty characters',
      },
    ],
  },
  {
    title: texts.groupCombine,
    lines: [
      {
        op: 'and',
        word: texts.wordBoth,
        usage: 'level == "error" and status >= 500',
        yes: ['{"level": "error", "status": 502}'],
        no: ['{"level": "error", "status": 404}'],
        other: '&&',
      },
      {
        op: 'or',
        word: texts.wordEither,
        note: texts.wordEitherNote,
        usage: 'level == "warn" or level == "error"',
        yes: ['{"level": "warn"}'],
        no: ['{"level": "info"}'],
        other: '|| either',
      },
      {
        op: 'not',
        word: texts.wordOpposite,
        usage: 'not (level == "info")',
        yes: ['{"level": "warn"}'],
        no: ['{"level": "info"}'],
        other: '! negate',
      },
      {
        op: '( )',
        word: texts.wordGrouped,
        usage: '(status >= 500 or latency_ms > 5000) and service == "api"',
        yes: ['{"status": 200, "latency_ms": 6120, "service": "api"}'],
        no: ['{"status": 502, "service": "auth"}'],
        other: 'parentheses brackets group',
      },
    ],
  },
  {
    title: texts.groupCalculate,
    lines: [
      {
        op: '+ - * / %',
        word: texts.wordCalculate,
        note: texts.wordCalculateNote,
        usage: 'end_ms - start_ms > 1000',
        yes: ['{"start_ms": 100, "end_ms": 1900}'],
        no: ['{"start_ms": 100, "end_ms": 400}'],
        other: 'math plus minus times divide modulo difference',
      },
      {
        op: 'sum()',
        word: texts.wordSum,
        usage: 'sum(items, price * qty) > 200',
        yes: ['{"items": [{"price": 89, "qty": 3}]}'],
        no: ['{"items": [{"price": 89, "qty": 1}]}'],
        other: 'total array',
      },
      {
        op: 'number()',
        word: texts.wordNumber,
        usage: 'number(amount) > 100',
        yes: ['{"amount": "250"}'],
        no: ['{"amount": "12"}'],
        other: 'convert parse',
      },
      {
        op: 'text()',
        word: texts.wordText,
        usage: 'text(id) startswith "10"',
        yes: ['{"id": 1059}'],
        no: ['{"id": 2059}'],
        other: 'convert string',
      },
      {
        op: 'json()',
        word: texts.wordJson,
        usage: 'json(payload).status == 500',
        yes: ['{"payload": "{\\"status\\": 500}"}'],
        no: ['{"payload": "{\\"status\\": 200}"}'],
        other: 'parse nested escaped',
      },
    ],
  },
  {
    title: texts.groupTheRecord,
    lines: [
      {
        op: '$line',
        word: texts.wordLine,
        note: texts.wordLineNote,
        usage: '$line > 1000',
        yes: [],
        no: [],
        other: 'position row index',
      },
      {
        op: '$bytes',
        word: texts.wordBytes,
        note: texts.wordBytesNote,
        usage: '$bytes > 900',
        yes: [],
        no: [],
        other: 'large big length',
      },
      {
        op: '$valid',
        word: texts.wordValid,
        usage: '$valid == false',
        yes: ['{"level": "info", '],
        no: ['{"level": "info"}'],
        other: 'broken invalid error syntax',
      },
      {
        op: '$raw',
        word: texts.wordRaw,
        usage: '$raw contains "retry"',
        yes: ['{"msg": "retry 2"}'],
        no: ['{"msg": "done"}'],
        other: 'source',
      },
      {
        op: '$record',
        word: texts.wordRecord,
        usage: 'any(items, owner == $record.user)',
        yes: ['{"user": "ann", "items": [{"owner": "ann"}]}'],
        no: ['{"user": "ann", "items": [{"owner": "ben"}]}'],
        other: 'outer parent root',
      },
    ],
  },
];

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
  readonly draft: {
    readonly text: string;
    readonly state: { readonly is: string };
    add(text: string): Promise<void>;
    setText(text: string): Promise<void>;
  };
}

/** `PopupPart` of `filterpopup.ts`. */
export interface Part {
  readonly host: HTMLElement;
  changed(): void;
  focus(): void;
  close(): void;
}

/** While the draft has an error, nothing can be added to it. */
export const isWrong = (popup: Host): boolean => popup.draft.state.is === 'wrong';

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
  const note = h('p.lists-note', { hidden: true }, popupTexts.mendFirst);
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
    timer = setTimeout(hide, HIDE_AFTER);
  };

  function fill(): void {
    if (!shown) return;
    const { line } = shown;
    const records = (title: Text, list: readonly string[]) =>
      list.length === 0
        ? []
        : [h('dt', {}, title), ...list.map((raw) => h('dd', {}, h('code', {}, data(raw))))];
    const wrong = isWrong(popup);
    card.replaceChildren(
      h('code.use', {}, data(line.usage)),
      ...(line.note ? [h('p', {}, line.note)] : []),
      ...(line.isKinds ? KINDS.map((kinds) => h('p.kinds', {}, h('code', {}, data(kinds)))) : []),
      ...(line.yes.length + line.no.length > 0
        ? [h('dl', {}, ...records(texts.thisMatches, line.yes), ...records(texts.thisDoesNot, line.no))]
        : []),
      h('p.tip', {}, wrong ? popupTexts.mendFirst : popupTexts.clickToAdd),
      h('button.btn', { type: 'button', disabled: wrong, onclick: () => add(line) }, popupTexts.addToFilter),
    );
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
    if (isWrong(popup)) return;
    hide();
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
      const heading = h('h3', {}, title);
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
    if (count === 0) parts.push(h('p.empty-note', {}, texts.nothing(cut(typed, 200))));
    items.replaceChildren(...parts);
    showState();
    mark();
  }

  function showState(): void {
    const wrong = isWrong(popup);
    note.hidden = !wrong;
    for (const { button } of listed) {
      if (wrong) button.setAttribute('aria-disabled', 'true');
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
    if (found && !pressed) show(found);
  });
  items.addEventListener('focusout', (event) => {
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
