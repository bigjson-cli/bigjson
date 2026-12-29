// @vitest-environment happy-dom
// The filter input: colours, errors, the summary, the keys, the history and the
// cheat sheet.
import { afterEach, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { RequestMessage } from '../src/protocol/index.ts';
import * as filesTexts from '../src/texts/files.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import { until } from './backend.ts';
import { noteChains, putOnStage } from './chains.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage, press, text } from './panels-page.ts';
import { fileOf } from './view.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(closePages);

/** What stands between a count of matches and its share. */
const MATCH = filterBar.matches(0, 0).replace(/^0/, '').replace(/0%$/, '');
const input = () => $('query') as HTMLInputElement;
const mirror = () => $('query-mirror');
const pieces = () => [...mirror().children].map((span) => [span.textContent, span.className]);
const message = () => ($('filter-error').hidden ? '' : text('filter-error'));
const toasts = () => [...document.querySelectorAll('.toast')].map((toast) => toast.textContent);
const isRed = () => $('query-box').classList.contains('invalid');
const wrong = () => [...mirror().querySelectorAll('.wrong')].map((span) => span.textContent).join('');

/** Types a text as a user does: the whole input at once, the caret at its end. */
function type(value: string): void {
  const field = input();
  field.focus();
  field.value = value;
  field.setSelectionRange(value.length, value.length);
  field.dispatchEvent(new InputEvent('input', { bubbles: true }));
}

/** Until the colours of the text in the input have come. */
const coloured = () => until(() => mirror().querySelector('[class*="t-"]') !== null, 'the colours');

const page = (samples: SampleFile[] = [events], options = {}) => openPage({ samples, ...options });

it('colours come with the answer', async () => {
  const { backend } = await page();
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  type('a == 1');
  expect(pieces()).toEqual([['a == 1', '']]);
  await until(() => backend.count('analyze') === 1, 'the request');
  expect(pieces()).toEqual([['a == 1', '']]);
  backend.release();
  await coloured();
  expect(pieces()).toEqual([
    ['a', 't-field'],
    [' ', ''],
    ['==', 't-op'],
    [' ', ''],
    ['1', 't-number'],
  ]);
  expect(mirror().textContent).toBe(input().value);
});

it('an answer to older text is dropped', async () => {
  const { backend } = await page();
  const answers: (() => void)[] = [];
  backend.reply = (request: RequestMessage) => {
    if (request.op !== 'analyze') return undefined;
    const length = request.text.length;
    answers.push(() =>
      backend.push({
        re: request.id,
        tokens: [{ start: 0, end: length, type: request.text === 'old' ? 'string' : 'number' }],
        error: null,
        completions: [],
      }),
    );
    return 'hold';
  };
  type('old');
  await until(() => answers.length === 1, 'the first request');
  type('newer');
  await until(() => answers.length === 2, 'the second request');
  answers[1]?.();
  await coloured();
  answers[0]?.();
  await settle();
  expect(pieces()).toEqual([['newer', 't-number']]);
});

/** Few records, so that a count ends soon. */
const few = () =>
  fileOf(Array.from({ length: 100 }, (_, n) => JSON.stringify({ level: n % 2 ? 'error' : 'info' })));

it('enter applies', async () => {
  const { session } = await page([few()]);
  const setFilter = vi.spyOn(session, 'setFilter');
  type('level == "error"');
  await until(() => text('filter-summary') === filterBar.enterToApply, 'the draft');
  press('Enter', input());
  expect(setFilter).toHaveBeenCalledExactlyOnceWith('level == "error"');
  await until(() => text('filter-summary').includes(MATCH), 'the count');
  expect(session.place?.filter?.text).toBe('level == "error"');
});

it('Ctrl Enter can be caught before the bar', async () => {
  const { session } = await page();
  const enter = vi.spyOn(session, 'enterFilter').mockResolvedValue(true);
  // The bar of the stages takes the key too, and would apply the text on its way to a stage.
  vi.spyOn(session.stages, 'next').mockResolvedValue(true);
  const caught = vi.fn((event: Event) => {
    if (!(event as KeyboardEvent).ctrlKey) return;
    event.preventDefault();
    event.stopPropagation();
  });
  // As the bar of the stages does it, in the capturing phase.
  $('query-box').addEventListener('keydown', caught, { capture: true });
  type('level == "error"');
  const init = { key: 'Enter', bubbles: true, cancelable: true };
  input().dispatchEvent(new KeyboardEvent('keydown', { ...init, ctrlKey: true }));
  expect(caught).toHaveBeenCalledOnce();
  expect(enter).not.toHaveBeenCalled();
  input().dispatchEvent(new KeyboardEvent('keydown', init));
  expect(enter).toHaveBeenCalledExactlyOnceWith('level == "error"');
});

it('an error in the middle is told at once', async () => {
  await page();
  type('a === 1');
  await until(() => message() !== '', 'the message');
  const column = [...message()].findIndex((_, at) => message().endsWith(filterBar.atColumn(at, '')));
  // The third `=` is the wrong one.
  expect(column).toBe('a === 1'.indexOf('=') + 3);
  expect(isRed()).toBe(true);
  expect(wrong()).toBe('=');
});

it('an unfinished text has patience', async () => {
  const { backend } = await page();
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  const turns = async () => {
    for (let turn = 0; turn < 40; turn++) await vi.advanceTimersByTimeAsync(0);
  };
  type('level ==');
  // Turns of the event loop only: the clock stands, so the wait begins at 0.
  for (let turn = 0; turn < 200 && wrong() !== '=='; turn++) await vi.advanceTimersByTimeAsync(0);
  // The underline is there at once, the message waits.
  expect(wrong()).toBe('==');
  expect(message()).toBe('');
  expect(isRed()).toBe(false);
  expect(input().getAttribute('aria-expanded')).toBe('true');
  press('Escape', input());
  await vi.advanceTimersByTimeAsync(799);
  expect(message()).toBe('');
  await vi.advanceTimersByTimeAsync(1);
  expect(message().endsWith(filterBar.atColumn(9, ''))).toBe(true);
  expect(isRed()).toBe(true);

  // While the completion list is open, the wait begins again.
  type('status ==');
  for (let turn = 0; turn < 200 && mirror().textContent !== 'status =='; turn++) {
    await vi.advanceTimersByTimeAsync(0);
  }
  await turns();
  expect(input().getAttribute('aria-expanded')).toBe('true');
  await vi.advanceTimersByTimeAsync(2_000);
  expect(message().endsWith(filterBar.atColumn(9, ''))).toBe(true); // the earlier one stays
  press('Escape', input());
  await vi.advanceTimersByTimeAsync(800);
  expect(message().endsWith(filterBar.atColumn(10, ''))).toBe(true);
  expect(backend.count('analyze')).toBeGreaterThan(0);
});

it('leaving or enter ends the patience', async () => {
  await page();
  type('level ==');
  await until(() => wrong() === '==', 'the underline');
  expect(message()).toBe('');
  input().blur();
  expect(message().endsWith(filterBar.atColumn(9, ''))).toBe(true);

  type('status ==');
  await until(() => wrong() === '==' && mirror().textContent === 'status ==', 'the underline');
  press('Escape', input());
  press('Enter', input());
  await until(() => message().endsWith(filterBar.atColumn(10, '')), 'the message');
});

it('escape goes back in three steps', async () => {
  const { session } = await page();
  type('level == "warn"');
  press('Enter', input());
  await until(() => session.place?.filter !== null, 'the filter');
  type('level == "warn" and ');
  await until(() => input().getAttribute('aria-expanded') === 'true', 'the list');
  press('Escape', input());
  expect(input().getAttribute('aria-expanded')).toBe('false');
  expect(input().value).toBe('level == "warn" and ');
  press('Escape', input());
  expect(input().value).toBe('level == "warn"');
  expect(input().getAttribute('aria-expanded')).toBe('false');
  expect(session.place?.draft).toBe('level == "warn"');
  press('Escape', input());
  expect(document.activeElement).toBe($('viewport'));
});

it('clear empties and removes', async () => {
  const { session } = await page();
  const clear = $('filter-clear');
  expect(clear.hidden).toBe(true);
  type('level == "warn"');
  expect(clear.hidden).toBe(false);
  press('Enter', input());
  await until(() => session.place?.filter !== null, 'the filter');
  type('');
  // No text, but a filter: there is something to clear.
  expect(clear.hidden).toBe(false);
  type('level');
  clear.click();
  expect(input().value).toBe('');
  await until(() => session.place?.filter === null, 'the records');
  expect(clear.hidden).toBe(true);
  expect(text('filter-summary')).toBe('');
});

it('nothing is cleared where nothing stands', async () => {
  const { session, backend } = await page([few()]);
  noteChains(backend);
  await putOnStage(session, [{ id: 1, text: 'level == "error"' }], 1);
  const clear = $('filter-clear');
  expect(session.place?.filter?.text).toBe('');
  expect(clear.hidden).toBe(true);
  type('level');
  expect(clear.hidden).toBe(false);
  type('');
  expect(clear.hidden).toBe(true);
  await session.setFilter('level != "info"');
  type('');
  // The filter that is applied is still there to be taken away.
  expect(clear.hidden).toBe(false);
});

it('the summary', async () => {
  const stepper = new Stepper();
  const sample = fileOf(Array.from({ length: 4_000 }, (_, n) => JSON.stringify({ n, odd: n % 2 === 1 })));
  const { session } = await page([sample], { filtering: { records: 1_000, step: stepper } });
  type('odd == true');
  press('Enter', input());
  await until(() => text('filter-summary') === filterBar.soFar(0), 'the first count');
  stepper.next();
  await until(() => text('filter-summary') === filterBar.soFar(500), 'the second count');
  session.stopCount();
  await until(() => text('filter-summary') === '', 'the stopped count');
  session.tryAgain();
  await until(() => {
    stepper.next();
    return text('filter-summary') === filterBar.matches(2000, 0.5);
  }, 'the last count');
});

it('a slash focuses the filter', async () => {
  await page();
  input().value = 'level';
  const key = (target: EventTarget) => {
    const event = new KeyboardEvent('keydown', { key: '/', bubbles: true, cancelable: true });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  expect(document.activeElement).not.toBe(input());
  expect(key(document.body)).toBe(true);
  expect(document.activeElement).toBe(input());
  expect([input().selectionStart, input().selectionEnd]).toEqual([0, 5]);
  // In the input it is a character like any other.
  expect(key(input())).toBe(false);
});

it('the bar works in an object container', async () => {
  await page([events]);
  const placeholder = input().placeholder;
  expect(placeholder).toBe(filterBar.placeholder);
  closePages();
  const { session } = await page([orders]);
  expect(session.place?.windows?.view.kind).toBe('object');
  expect(input().placeholder).toBe(placeholder);
  for (const id of ['query', 'filter-history', 'filter-help']) {
    expect(($(id) as HTMLInputElement).disabled).toBe(false);
  }
});

it('the text of a filter is text', async () => {
  await page();
  const dangerous = '"<img src=x onerror=alert(1)>"';
  type(dangerous);
  await coloured();
  expect(mirror().textContent).toBe(dangerous);
  expect(document.querySelector('img')).toBeNull();
  press('Enter', input());
  await settle();
  expect(document.querySelector('img')).toBeNull();
});

it('a refusal of another kind is shown', async () => {
  const { backend, session } = await page();
  const refusal = 'This version of bigjson cannot do this yet.';
  backend.reply = ({ op }) =>
    op === 'view.open' ? { ev: 'error', code: 'internal', message: refusal } : undefined;
  type('level == "warn"');
  press('Enter', input());
  await until(() => message() === refusal, 'the refusal');
  // Under the input only: no toast says it again.
  await settle();
  expect(toasts()).toEqual([]);
  expect(isRed()).toBe(true);
  expect(input().value).toBe('level == "warn"');
  expect(text('filter-summary')).toBe(filterBar.enterToApply);
  expect($('viewport').classList.contains('stale')).toBe(true);
  expect(session.place?.filter).toBeNull();
  type('level == "warn" ');
  expect(message()).toBe('');
  expect(isRed()).toBe(false);
  expect($('viewport').classList.contains('stale')).toBe(false);
});

it('a text that was not applied stays', async () => {
  const { backend, session } = await page();
  type('level == "warn"');
  backend.lose();
  press('Enter', input());
  await settle();
  expect(input().value).toBe('level == "warn"');
  expect(text('filter-summary')).toBe(filterBar.enterToApply);
  expect(session.place?.filter).toBeNull();
});

it('a very long text is not coloured', async () => {
  const { backend, session } = await page();
  const long = `message == "${'x'.repeat(1_000_000)}"`;
  type(long);
  await settle();
  expect(backend.count('analyze')).toBe(0);
  expect(mirror().textContent).toBe('');
  expect(input().classList.contains('plain')).toBe(true);
  press('Enter', input());
  await until(() => session.place?.filter?.text === long, 'the filter');
  type('a');
  expect(input().classList.contains('plain')).toBe(false);
});

it('enter belongs to the input method', async () => {
  const { session } = await page();
  const setFilter = vi.spyOn(session, 'setFilter');
  type('level');
  input().dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true }),
  );
  expect(setFilter).not.toHaveBeenCalled();
});

// ---------------------------------------------------------- history and syntax

const popover = () => document.querySelector<HTMLElement>('.popover[role="dialog"]');
const entries = () => [...(popover()?.querySelectorAll('.item-row .text') ?? [])].map((el) => el.textContent);
const star = (at: number) =>
  popover()?.querySelectorAll<HTMLButtonElement>('button.star')[at] as HTMLButtonElement;
const applied = (session: Awaited<ReturnType<typeof page>>['session'], filter: string) =>
  until(() => session.place?.filter?.text === filter, filter);

async function openHistory(): Promise<HTMLElement> {
  $('filter-history').click();
  await until(() => popover()?.getAttribute('aria-label') === filterBar.recentFilters, 'the history');
  return popover() as HTMLElement;
}

const click = (element: Element | null | undefined, shiftKey = false) =>
  element?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, shiftKey }));

/** A page on which three filters were used, the oldest first. */
async function withHistory() {
  const shown = await page([few()]);
  for (const filter of ['level == "a"', 'level == "b"', 'level == "c"']) {
    await shown.session.setFilter(filter);
  }
  return shown;
}

it('the history has stars first', async () => {
  const { session } = await withHistory();
  await session.star('level == "a"', true);
  await openHistory();
  expect(entries()).toEqual(['level == "a"', 'level == "c"', 'level == "b"']);
  expect(star(0).getAttribute('aria-pressed')).toBe('true');
  expect(star(0).getAttribute('aria-label')).toBe(filterBar.removeStar);
  expect(star(1).getAttribute('aria-label')).toBe(filterBar.star);
});

it('the history is asked for each time', async () => {
  const { backend, session } = await withHistory();
  const asked = () => backend.count('prefs.get');
  const before = asked();
  await openHistory();
  expect(asked()).toBe(before + 1);
  // The button closes it again.
  $('filter-history').click();
  expect(popover()).toBeNull();
  await session.setFilter('level == "d"');
  await openHistory();
  expect(asked()).toBe(before + 2);
  expect(entries()[0]).toBe('level == "d"');
});

it('a click uses, shift adds', async () => {
  const { session } = await withHistory();
  const use = vi.spyOn(session, 'useCondition');
  const set = vi.spyOn(session, 'setFilter');
  await openHistory();
  click(popover()?.querySelectorAll('.item-row button.item')[1]);
  expect(popover()).toBeNull();
  expect(set).toHaveBeenLastCalledWith('level == "b"');
  await applied(session, 'level == "b"');
  await openHistory();
  click(popover()?.querySelectorAll('.item-row button.item')[0], true);
  expect(use).toHaveBeenLastCalledWith('level == "b"', true);

  await applied(session, 'level == "b" and level == "b"');
  const example = () =>
    [...(popover()?.querySelectorAll('button.example') ?? [])].find(
      (el) => el.querySelector('code')?.textContent === 'status != 200',
    );
  $('filter-help').click();
  click(example());
  expect(popover()).toBeNull();
  await applied(session, 'status != 200');
  $('filter-help').click();
  click(example(), true);
  expect(use).toHaveBeenLastCalledWith('status != 200', true);
  await applied(session, 'status != 200 and status != 200');
});

it('a star keeps the focus', async () => {
  await withHistory();
  await openHistory();
  const pressed = star(2);
  pressed.focus();
  pressed.click(); // Enter on a button
  await until(() => entries()[0] === 'level == "a"', 'the new order');
  await settle();
  expect(document.activeElement).toBe(star(0));
  expect(document.activeElement).toBe(pressed);
  expect(pressed.getAttribute('aria-pressed')).toBe('true');
  pressed.click();
  await until(() => entries()[2] === 'level == "a"', 'the order of before');
  await settle();
  expect(document.activeElement).toBe(pressed);
});

it('clear history keeps the stars', async () => {
  const { session } = await withHistory();
  await session.star('level == "b"', true);
  const shown = await openHistory();
  button(filterBar.clearHistory, shown).click();
  await until(() => entries().length === 1, 'the cleared history');
  expect(entries()).toEqual(['level == "b"']);
  // Nothing is left that could be cleared.
  expect(shown.textContent).not.toContain(filterBar.clearHistory);
});

it('an empty history says so', async () => {
  await page([few()]);
  const shown = await openHistory();
  expect(shown.textContent).toBe(filterBar.historyEmpty);
});

it('a long entry is cut in the list and used whole', async () => {
  const { session } = await page([few()]);
  const long = `level == "${'x'.repeat(1_000_000)}"`;
  await session.setFilter(long);
  await session.setFilter('');
  const shown = await openHistory();
  expect((shown.textContent ?? '').length).toBeLessThan(2_000);
  click(shown.querySelector('.item-row button.item'));
  await applied(session, long);
});

it('every example is a condition', async () => {
  const { session } = await page();
  $('filter-help').click();
  const groups = [...(popover()?.querySelectorAll('section') ?? [])].map((section) => ({
    title: section.querySelector('h3')?.textContent,
    examples: [...section.querySelectorAll('code')].map((code) => code.textContent ?? ''),
  }));
  expect(groups.map((group) => group.title)).toEqual([
    filterBar.compare,
    filterBar.textGroup,
    filterBar.sets,
    filterBar.existenceAndTypes,
    filterBar.formats,
    filterBar.arrays,
    filterBar.combine,
    filterBar.recordInfo,
    filterBar.calculateAndNames,
  ]);
  // The demo knows no arithmetic: that cannot be asked there.
  const product = groups.pop()?.examples;
  expect(product).toEqual([
    'end_ms - start_ms > 1000',
    'sum(items, price * qty) > 200',
    '$key startswith "user_"',
  ]);
  const examples = [...groups.flatMap((group) => group.examples), '$key startswith "user_"'];
  expect(examples.length).toBeGreaterThan(25);
  for (const example of examples) {
    const answer = await session.analyze(example, example.length);
    expect(answer, example).not.toBeNull();
    expect(answer?.error, example).toBeNull();
  }
});

it('a count that broke is not shown as running', async () => {
  const stepper = new Stepper();
  const sample = fileOf(Array.from({ length: 4_000 }, (_, n) => JSON.stringify({ n })));
  const { backend, session } = await page([sample], { filtering: { records: 1_000, step: stepper } });
  await session.setFilter('n > 5');
  await until(() => text('filter-summary') === filterBar.soFar(0), 'the first count');
  const view = session.place?.windows?.view.id;
  backend.push({ ev: 'error', code: 'internal', message: filesTexts.fault, view });
  await until(() => session.place?.isBroken === true, 'the fault');
  expect(text('filter-summary')).toBe('');
});

// ------------------------------------------------ messages that no answer ends

const refuseAnalyze = ({ op }: RequestMessage) =>
  op === 'analyze' ? { ev: 'error', code: 'internal', message: 'No.' } : undefined;

it('an old error goes when the new text gets no answer', async () => {
  const { backend, session } = await page([few()]);
  type('a === 1');
  await until(() => message() !== '', 'the message');
  backend.reply = refuseAnalyze;
  type('level == "x"');
  await until(() => message() === '', 'the old message to go');
  expect(isRed()).toBe(false);
  expect(wrong()).toBe('');
  press('Enter', input());
  await until(() => session.place?.filter !== null, 'the filter');
  await settle();
  expect([message(), isRed()]).toEqual(['', false]);
});

it('an applied text is coloured, and keeps no old message', async () => {
  const { backend, session } = await page([few()]);
  type('a === 1');
  await until(() => message() !== '', 'the message');
  backend.reply = refuseAnalyze;
  const asked = backend.count('analyze');
  type('level == "x"');
  await until(() => backend.count('analyze') > asked, 'the request');
  await settle();
  backend.reply = () => undefined;
  press('Enter', input());
  await until(() => session.place?.filter?.text === 'level == "x"', 'the filter');
  await coloured(); // asked again
  expect([message(), isRed()]).toEqual(['', false]);
});

it('an answer that was dropped is asked again', async () => {
  const other = { ...few(), name: 'other.jsonl' };
  const { backend, session } = await page([few(), other]);
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  type('level == 1');
  await until(() => backend.count('analyze') === 1, 'the request');
  const [first, second] = session.files;
  session.activate(second as NonNullable<typeof session.active>);
  backend.release();
  await settle();
  session.activate(first as NonNullable<typeof session.active>);
  await coloured();
});

it('a message that still waits goes with its text', async () => {
  const { backend } = await page([few()]);
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  type('level ==');
  for (let turn = 0; turn < 200 && wrong() !== '=='; turn++) await vi.advanceTimersByTimeAsync(0);
  press('Escape', input()); // the list
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  type('level == 1');
  await vi.advanceTimersByTimeAsync(2_000);
  expect([message(), isRed()]).toEqual(['', false]);
});

it('colours come back after a reconnect', async () => {
  const { backend, session } = await page([few()]);
  type('a === 1');
  await until(() => message() !== '', 'the message');
  backend.lose();
  type('level == "x"');
  press('Enter', input());
  // The session may say why this `Enter` did nothing; the error of the text before goes.
  await until(
    () => !message().includes(filterBar.atColumn(0, '').split('0')[0] as string),
    'the old message to go',
  );
  await coloured(); // by itself, once the connection is back
  press('Enter', input());
  await until(() => session.place?.filter?.text === 'level == "x"', 'the filter');
  expect([message(), isRed()]).toEqual(['', false]);
  expect(mirror().textContent).toBe('level == "x"');
});

it('a refusal goes when the same text is applied again', async () => {
  const { backend, session } = await page([few()]);
  backend.reply = (request) => {
    if (request.op === 'analyze') return 'hold';
    return request.op === 'view.open' ? { ev: 'error', code: 'internal', message: 'Not now.' } : undefined;
  };
  type('level == "x"');
  press('Enter', input());
  await until(() => message() === 'Not now.', 'the refusal');
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  press('Enter', input());
  await until(() => session.place?.filter !== null, 'the filter');
  expect([message(), isRed()]).toEqual(['', false]);
});

it('a notice that is not about the filter is not its refusal', async () => {
  const { backend, session } = await page([few()]);
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  type('level == "x"');
  press('Enter', input());
  session.tell(statusBar.copied);
  await new Promise((resolve) => setTimeout(resolve));
  backend.lose();
  await settle();
  expect(message()).not.toBe(statusBar.copied);
});

it('the coloured copy follows the scrolling of the input', async () => {
  await page();
  type('level == "error"');
  input().scrollLeft = 40;
  input().dispatchEvent(new Event('scroll'));
  expect(mirror().style.transform).toBe('translateX(-40px)');
});

it('a slow history does not take the focus from who goes on', async () => {
  const { backend } = await page([few()]);
  const holdPrefs = () => {
    backend.reply = ({ op }) => (op === 'prefs.get' ? 'hold' : undefined);
  };
  // Typing on.
  holdPrefs();
  input().focus();
  $('filter-history').click();
  type('level');
  backend.release();
  await settle();
  expect(popover()).toBeNull();
  expect(document.activeElement).toBe(input());
  // Going elsewhere.
  holdPrefs();
  $('filter-history').focus();
  $('filter-history').click();
  $('viewport').focus();
  backend.release();
  await settle();
  expect(popover()).toBeNull();
  // Waiting.
  holdPrefs();
  $('filter-history').focus();
  $('filter-history').click();
  backend.release();
  await until(() => popover() !== null, 'the history');
});

// ------------------------------------------------------ the line or the toast

const holdViews = ({ op }: RequestMessage) => (op === 'view.open' ? 'hold' : undefined);
const LOST = filterBar.notAppliedLost;

it('a lost filter is told under the input alone', async () => {
  const { backend } = await page([few()]);
  backend.reply = holdViews;
  type('level == "x"');
  press('Enter', input());
  backend.lose();
  await until(() => message() === LOST, 'the reason');
  await settle();
  expect(toasts()).toEqual([]);
});

it('a reason about a text that is gone is a toast', async () => {
  const { backend } = await page([few()]);
  backend.reply = holdViews;
  type('level == "x"');
  press('Enter', input());
  type('level == "xy"');
  backend.lose();
  await until(() => toasts().includes(LOST), 'the toast');
  expect(message()).not.toBe(LOST);
});

it('a reason about a place that is not on screen is a toast', async () => {
  const other = { ...few(), name: 'other.jsonl' };
  const { backend, session } = await page([few(), other]);
  backend.reply = holdViews;
  type('level == "x"');
  press('Enter', input());
  const [first, second] = session.files;
  session.activate(second as NonNullable<typeof session.active>);
  backend.lose();
  await until(() => toasts().includes(LOST), 'the toast');
  expect(message()).toBe('');
  session.activate(first as NonNullable<typeof session.active>);
  expect(message()).toBe(LOST);
});

it('another notice is a toast while a filter is applied', async () => {
  const { backend, session } = await page([few()]);
  backend.reply = holdViews;
  type('level == "x"');
  press('Enter', input());
  session.tell(statusBar.copied);
  await until(() => toasts().includes(statusBar.copied), 'the toast');
});

it('an old message goes once the new text is applied, before its answer', async () => {
  const { backend, session } = await page([few()]);
  type('a === 1');
  await until(() => message() !== '', 'the message');
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  type('level == "x"');
  expect(message()).not.toBe(''); // the earlier one stays while the answer is on its way
  press('Enter', input());
  await until(() => session.place?.filter?.text === 'level == "x"', 'the filter');
  expect([message(), isRed()]).toEqual(['', false]);
});

it('a notice of an earlier turn is not the reason', async () => {
  const { backend, session } = await page([few()]);
  await session.setFilter('level == "error"');
  backend.reply = holdViews;
  type('level == "x"');
  press('Enter', input());
  session.tell(statusBar.copied);
  await new Promise((resolve) => setTimeout(resolve));
  // "Show in context" takes the place of the filter on its way, which then ends without a
  // word. Its answer is on the way before the other view is asked for, which stays held.
  backend.release();
  backend.reply = holdViews;
  void session.showInContext({ id: '0', key: '', path: [], kind: 'compact' });
  await until(() => backend.count('view.close') === 1, 'the end of the filter on its way');
  await settle();
  expect([message(), isRed()]).toEqual(['', false]);
});

it('a notice outside an application is a toast at once', async () => {
  const { session } = await page([few()]);
  session.tell(statusBar.copied);
  expect(toasts()).toEqual([statusBar.copied]);
});

it('a refusal about no place names no column', async () => {
  const { backend, session } = await page();
  const refusal = 'This filter is too long';
  backend.reply = ({ op }) =>
    op === 'view.open' ? { ev: 'error', code: 'filter', message: refusal } : undefined;
  type('level == "warn"');
  press('Enter', input());
  await until(() => message() !== '', 'the refusal');
  expect(message()).toBe(refusal);
  expect(wrong()).toBe('');
  expect(isRed()).toBe(true);
  expect(session.place?.refused).toEqual({ message: refusal });
});

it('the summary says that a filter is being applied', async () => {
  const { backend } = await page();
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  type('level == "warn"');
  press('Enter', input());
  expect(text('filter-summary')).toBe(filterBar.applying);
  type('level == "warn" or $line == 1');
  expect(text('filter-summary')).toBe(filterBar.enterToApply);
  type('level == "warn"');
  expect(text('filter-summary')).toBe(filterBar.applying);
  backend.release();
  await until(
    () => [filterBar.soFar(0).slice(1), MATCH].some((part) => text('filter-summary').includes(part)),
    'the count',
  );
});

/** `Enter` on a text while the server does not answer, then `Esc`. */
async function escapeWhileApplied(before: string) {
  const shown = await page();
  const { backend, session } = shown;
  if (before) {
    type(before);
    press('Enter', input());
    await until(() => session.place?.filter !== null, 'the first filter');
    await settle();
  }
  const view = session.place?.windows?.view.id;
  const opened = backend.count('view.open');
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  type('level == "error"');
  input().blur(); // the list closes
  input().focus();
  press('Enter', input());
  await until(() => backend.count('view.open') > opened, 'the request');
  press('Escape', input());
  expect(input().value).toBe(before);
  expect(text('filter-summary')).not.toContain('apply');
  backend.release();
  await until(() => backend.count('view.close') > 0, 'the view that is not wanted');
  await settle();
  expect(input().value).toBe(before);
  expect(session.place?.filter?.text ?? '').toBe(before);
  expect(session.place?.windows?.view.id).toBe(view);
  expect(session.place?.isDraft).toBe(false);
  expect((await session.history()).map(({ text }) => text)).toEqual(before ? [before] : []);
  expect(toasts()).toEqual([]);
}

it('escape calls back a filter that is being applied', async () => {
  await escapeWhileApplied('');
});

it('escape keeps the earlier filter when it calls back a newer one', async () => {
  await escapeWhileApplied('level == "warn"');
});

it('escape calls back the removal of a filter, too', async () => {
  const { backend, session } = await page();
  type('level == "warn"');
  press('Enter', input());
  await until(() => session.place?.filter != null, 'the filter');
  await settle();
  const view = session.place?.windows?.view.id;
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  $('filter-clear').click();
  input().focus();
  press('Escape', input());
  expect(input().value).toBe('level == "warn"');
  backend.release();
  await until(() => backend.count('view.close') > 0, 'the view that is not wanted');
  await settle();
  expect(session.place?.filter?.text).toBe('level == "warn"');
  expect(session.place?.windows?.view.id).toBe(view);
});

it('escape on the applied text goes to the records, and not before', async () => {
  const { session } = await page();
  // No filter and no text: the applied text stands there already.
  input().focus();
  press('Escape', input());
  expect(document.activeElement).toBe($('viewport'));

  type('level == "warn"');
  press('Enter', input());
  await until(() => session.place?.filter != null, 'the filter');
  type('level');
  input().blur(); // the list closes
  input().focus();
  press('Escape', input());
  expect([input().value, document.activeElement]).toEqual(['level == "warn"', input()]);
  press('Escape', input());
  expect(document.activeElement).toBe($('viewport'));
});
