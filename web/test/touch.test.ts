// @vitest-environment happy-dom
// A finger on the records, on the demo server. The view has 20 lines. The clock is one of the
// test: a frame takes 16 milliseconds, and a move as many as the test says.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DemoOptions } from '../src/demo/server.ts';
import { failure, until } from './backend.ts';
import { settle } from './connect.ts';
import { drawn, fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

const FRAME = 16;
const records = (count: number) => fileOf(Array.from({ length: count }, (_, i) => `{"n":${i + 1}}`));
const small = records(1_000);

let open: Shown[] = [];
let clock = 0;
/** What the next frame runs. */
let frame: ((now: number) => void)[] = [];
beforeEach(() => {
  giveSizes();
  clock = 10_000;
  frame = [];
  vi.spyOn(performance, 'now').mockImplementation(() => clock);
  vi.stubGlobal('requestAnimationFrame', (run: (now: number) => void) => {
    if (frame.push(run) > 1) return;
    setTimeout(() => {
      const runs = frame;
      frame = [];
      clock += FRAME;
      for (const each of runs) each(clock);
    });
  });
});
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

async function show(options: DemoOptions = { samples: [small] }): Promise<Shown> {
  const shown = await showView(options);
  open.push(shown);
  await drawn(shown);
  await still();
  return shown;
}

/**
 * The rows go on without a finger: `step` of `touch.ts` waits for the next frame. Any other frame is
 * no movement: the scroller draws once more when what it looked for has taken a moment.
 */
const glides = (): boolean => frame.some(({ name }) => name === 'step');

/** Nothing moves any more. */
async function still(): Promise<void> {
  await settle();
  await until(() => frame.length === 0, 'the last frame');
  await settle();
}

/** How far the view is from its start. Each record has one line. */
const depth = (shown: Shown): number =>
  (Number(shown.numbers()[0]?.replaceAll(',', '')) - 1) * LINE + shown.anchor().px;

interface Press extends PointerEventInit {
  on?: Element;
}

/** A pointer on the records. `move` and `lift` say how many milliseconds went by before. */
function finger(shown: Shown, press: Press = {}) {
  const { on = shown.rows()[5] ?? shown.host, ...init } = press;
  const captured = vi.fn();
  shown.host.setPointerCapture = captured;
  const send = (type: string, clientY: number, more: PointerEventInit = {}) => {
    const facts = { pointerType: 'touch', pointerId: 7, isPrimary: true, clientX: 100, clientY };
    const event = new PointerEvent(type, { bubbles: true, cancelable: true, ...facts, ...init, ...more });
    Object.defineProperty(event, 'timeStamp', { value: clock });
    // A row that has left the screen passes nothing on: then the pointer is the view's.
    (on.isConnected ? on : shown.host).dispatchEvent(event);
  };
  let at = 0;
  return {
    captured,
    send,
    down: (y: number) => {
      at = y;
      send('pointerdown', y);
    },
    move: (y: number, after = FRAME, x = 100) => {
      clock += after;
      at = y;
      send('pointermove', y, { clientX: x });
    },
    lift: (after = 0) => {
      clock += after;
      send('pointerup', at);
    },
    cancel: () => send('pointercancel', 0),
  };
}

/** What the browser sends after a tap. Says whether the page got it. */
function click(shown: Shown, element: Element | undefined, init: MouseEventInit = {}): boolean {
  const got = vi.fn();
  document.addEventListener('click', got);
  const event = new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1, ...init });
  Object.defineProperty(event, 'timeStamp', { value: clock });
  (element ?? shown.host).dispatchEvent(event);
  document.removeEventListener('click', got);
  return got.mock.calls.length > 0;
}

/** Up over the rows so fast that they go on. */
function fling(shown: Shown, by = -40): ReturnType<typeof finger> {
  const touch = finger(shown);
  touch.down(300);
  for (let step = 1; step <= 5; step++) touch.move(300 + step * by);
  touch.lift();
  return touch;
}

describe('a finger moves the rows', () => {
  it('one pixel for one pixel, up and down', async () => {
    const shown = await show();
    const touch = finger(shown);
    touch.down(300);
    for (const y of [290, 200, 177, 176.5, 30, 250, 280]) {
      touch.move(y);
      await settle();
      expect(depth(shown)).toBeCloseTo(300 - y, 5);
    }
    touch.lift(500); // it has rested
    await still();
    expect(depth(shown)).toBeCloseTo(20, 5);
  });

  it('and keeps them when its row has left the screen', async () => {
    const shown = await show();
    const touch = finger(shown);
    touch.down(400);
    touch.move(393);
    expect(touch.captured).not.toHaveBeenCalled(); // or a tap would click on the view, and not on the row
    touch.move(380);
    expect(touch.captured.mock.calls).toEqual([[7]]);
  });

  it('at the start and at the end of the list', async () => {
    const shown = await show();
    const touch = finger(shown);
    touch.down(100);
    touch.move(400);
    await settle();
    expect(depth(shown)).toBe(0);
    touch.move(390); // it does not have to come back all the way first
    await settle();
    expect(depth(shown)).toBe(10);
    touch.lift(500);

    shown.session.goTo('last');
    await still();
    const end = depth(shown);
    expect(end).toBe(980 * LINE);
    fling(shown);
    await still();
    expect(depth(shown)).toBe(end);
    fling(shown, 2);
    await still();
    expect(depth(shown)).toBeLessThan(end - 9);
  });

  it('through records that are not read yet', async () => {
    const shown = await show({ samples: [records(100_000)] });
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    const touch = finger(shown);
    touch.down(10_000);
    touch.move(0);
    await settle();
    expect(depth(shown)).toBeLessThan(10_000);
    shown.backend.release();
    await until(() => depth(shown) === 10_000, 'the rest of the way');
  });
});

describe('when it leaves', () => {
  it('fast, the rows go on and slow down', async () => {
    const shown = await show();
    const touch = finger(shown);
    touch.down(300);
    for (let step = 1; step <= 5; step++) touch.move(300 - step * 40);
    const steps: number[] = [];
    let before = 200;
    shown.session.on('frame', () => {
      steps.push(depth(shown) - before);
      before = depth(shown);
    });
    touch.lift();
    await still();
    const moved = steps.filter((step) => step > 0.01).slice(1); // the first frame has the finger's own
    expect(depth(shown)).toBeGreaterThan(600);
    expect(depth(shown)).toBeLessThan(3_000);
    expect(moved.length).toBeGreaterThan(20);
    for (const [i, step] of moved.entries()) if (i > 0) expect(step).toBeLessThan(moved[i - 1] as number);
    expect(moved[0]).toBeLessThan(41); // not faster than the finger was
  });

  it('and take no leap after the page has slept', async () => {
    const shown = await show();
    fling(shown);
    await until(() => depth(shown) > 260, 'they go on');
    const before = depth(shown);
    clock += 5_000;
    const seen: number[] = [];
    shown.session.on('frame', () => seen.push(depth(shown)));
    await still();
    expect(seen.length).toBeGreaterThan(10);
    expect((seen[1] as number) - before).toBeLessThan(2.5 * 50 + 3 * 40);
    expect(depth(shown)).toBeGreaterThan(before + 300);
  });

  it('upwards as well', async () => {
    const shown = await show();
    shown.session.goTo({ number: 500 });
    await still();
    const start = depth(shown);
    fling(shown, 40);
    await still();
    expect(depth(shown)).toBeLessThan(start - 600);
  });

  it.each([
    ['slowly', 4, 80, 0],
    ['after a rest', 10, 16, 200],
  ])('%s, they stay', async (_, by, between, rest) => {
    const shown = await show();
    const touch = finger(shown);
    touch.down(300);
    for (let step = 1; step <= 5; step++) touch.move(300 - step * by, between);
    touch.lift(rest);
    await still();
    expect(depth(shown)).toBe(5 * by);
  });

  it('they stay when less movement is wanted', async () => {
    const shown = await show();
    vi.spyOn(window, 'matchMedia').mockImplementation(
      (query) => ({ matches: query === '(prefers-reduced-motion: reduce)' }) as MediaQueryList,
    );
    fling(shown);
    await still();
    expect(depth(shown)).toBe(200);
  });

  it('they stay when the browser takes the finger', async () => {
    const shown = await show();
    const touch = finger(shown);
    touch.down(300);
    for (let step = 1; step <= 5; step++) touch.move(300 - step * 40);
    touch.cancel();
    touch.move(0);
    touch.lift();
    await still();
    expect(depth(shown)).toBe(200);
  });
});

describe('what stops the rows', () => {
  async function flung(): Promise<Shown> {
    const shown = await show();
    fling(shown);
    await until(() => depth(shown) > 260, 'they go on');
    return shown;
  }

  it('a new touch, which clicks on nothing', async () => {
    const shown = await flung();
    const touch = finger(shown);
    touch.down(100);
    await settle();
    const at = depth(shown);
    await still();
    expect(depth(shown)).toBe(at);
    touch.lift(50);
    expect(click(shown, shown.rows()[3])).toBe(false);
    // The next one is a tap again.
    touch.down(100);
    touch.lift(50);
    expect(click(shown, shown.rows()[3])).toBe(true);
  });

  it('a mouse, which still clicks', async () => {
    const shown = await flung();
    finger(shown, { pointerType: 'mouse' }).down(100);
    await settle();
    const at = depth(shown);
    expect(click(shown, shown.rows()[3])).toBe(true);
    await still();
    expect(depth(shown)).toBe(at);
  });

  it('a new touch, also of what waits for records', async () => {
    const shown = await show({ samples: [records(100_000)] });
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    const touch = fling(shown, -4_000);
    await settle();
    touch.down(100);
    await settle();
    const at = depth(shown);
    shown.backend.release();
    touch.lift(50);
    await still();
    expect(depth(shown)).toBe(at);
  });

  it.each(['keydown', 'pointerdown', 'wheel'])('%s anywhere on the page', async (type) => {
    const shown = await flung();
    document.body.dispatchEvent(new Event(type, { bubbles: true }));
    await settle();
    const at = depth(shown);
    await still();
    expect(depth(shown)).toBe(at);
  });

  it('other records', async () => {
    const shown = await flung();
    await shown.session.setFilter('n >= 100');
    await until(() => shown.numbers()[0] === '100', 'the matches');
    await still();
    expect(shown.numbers()[0]).toBe('100');
    expect(shown.anchor().px).toBe(0);
  });
});

describe('when the rows cannot go on', () => {
  /** So many frames are drawn. */
  async function draw(count: number): Promise<void> {
    const end = clock + count * FRAME;
    while (clock < end) {
      if (frame.length === 0) clock += FRAME;
      await new Promise((resolve) => setTimeout(resolve));
    }
  }
  /** A finger comes and leaves without a move. */
  function tap(shown: Shown): boolean {
    const touch = finger(shown);
    touch.down(100);
    touch.lift(50);
    return click(shown, shown.rows()[3]);
  }

  it.each([
    ['start', 100],
    ['end', -100],
  ])('at the %s of the list, a tap is a tap, and the movement ends', async (where, by) => {
    const shown = await show();
    if (where === 'end') shown.session.goTo('last');
    await still();
    const at = depth(shown);
    fling(shown, by);
    await draw(4);
    expect(tap(shown)).toBe(true);
    shown.session.foldAll(false); // the tap has expanded a record
    await still();
    expect(depth(shown)).toBe(at);
    fling(shown, by);
    expect(glides()).toBe(true);
    await draw(20);
    expect(glides()).toBe(false); // nothing runs on unseen
    await still();
    expect(depth(shown)).toBe(at);
  });

  it('after a flick has brought them there', async () => {
    const shown = await show();
    shown.session.goTo({ number: 20 });
    await still();
    fling(shown, 100);
    await until(() => depth(shown) === 0, 'the start');
    await draw(4);
    expect(tap(shown)).toBe(true);
  });

  it('after they have come to rest', async () => {
    const shown = await show();
    fling(shown);
    await still();
    clock += 600;
    expect(tap(shown)).toBe(true);
  });

  it('and while they creep so slowly that nobody sees it', async () => {
    const shown = await show();
    fling(shown);
    let [before, by] = [depth(shown), Number.POSITIVE_INFINITY];
    while (by > 0.4) {
      await draw(1);
      by = Math.abs(depth(shown) - before) || by;
      before = depth(shown);
    }
    expect(frame).not.toEqual([]);
    expect(tap(shown)).toBe(true);
  });

  it('a tap gives up what waits for records, also when nothing goes on', async () => {
    const shown = await show({ samples: [records(100_000)] });
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    const touch = finger(shown);
    touch.down(10_000);
    touch.move(0);
    touch.lift(500);
    await still();
    const at = depth(shown);
    expect(tap(shown)).toBe(true);
    shown.backend.release();
    await still();
    expect(depth(shown)).toBe(at);
  });

  it('because a window fails', async () => {
    const shown = await show({ samples: [records(100_000)] });
    shown.backend.reply = ({ op }) => (op === 'view.window' ? failure('read_failed') : undefined);
    fling(shown, -4_000);
    await draw(20);
    const at = depth(shown);
    expect(glides()).toBe(false);
    // Nothing is left over of the way: they go back at once.
    shown.wheel(-10);
    await still();
    expect(depth(shown)).toBeCloseTo(at - 10, 5);
    fling(shown, -4_000);
    await draw(4);
    expect(tap(shown)).toBe(true);
  });

  it('in a single record of many lines', async () => {
    const fields = Object.fromEntries(Array.from({ length: 80 }, (_, i) => [`f${i}`, i]));
    const shown = await show({ samples: [fileOf([JSON.stringify(fields)])] });
    shown.session.toggleFold(shown.line(0));
    await still();
    shown.session.goTo('last');
    await still();
    fling(shown, -60);
    await draw(25);
    expect(glides()).toBe(false);
    expect(tap(shown)).toBe(true);
  });

  it('because there are none', async () => {
    const shown = await show();
    await shown.session.setFilter('n >= 100000');
    await until(() => shown.rows().length === 0, 'the empty list');
    await still();
    fling(shown, -60);
    await draw(25);
    expect(glides()).toBe(false);
    expect(tap(shown)).toBe(true);
  });

  it('for a moment only, they go on', async () => {
    const shown = await show({ samples: [records(100_000)] });
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    fling(shown, -1_000);
    await draw(5);
    const at = depth(shown);
    shown.backend.release();
    await still();
    expect(depth(shown)).toBeGreaterThan(at + 10_000);
  });
});

describe('a tap', () => {
  it('may move a little, and clicks', async () => {
    const shown = await show();
    const touch = finger(shown);
    touch.down(300);
    touch.move(293);
    touch.lift();
    expect(click(shown, shown.rows()[5])).toBe(true);
    await still();
    expect(depth(shown)).toBe(0);
    expect(shown.place().current).toEqual(shown.line(5));
  });

  it.each([
    ['up', 100, 292],
    ['sideways', 108, 300],
  ])('a swipe %s never clicks', async (_, x, y) => {
    const shown = await show();
    const touch = finger(shown);
    touch.down(300);
    touch.move(y, FRAME, x);
    touch.move(300); // back to where it was
    touch.lift(200);
    expect(click(shown, shown.rows()[5])).toBe(false);
    await still();
    expect(depth(shown)).toBe(0);
    expect(shown.place().current ?? null).toBeNull();
  });

  it('a swipe that begins on a button does not press it', async () => {
    const shown = await show();
    const pressed = vi.fn();
    const button = document.createElement('button');
    button.addEventListener('click', pressed);
    shown.host.append(button);
    const touch = finger(shown, { on: button });
    touch.down(300);
    touch.move(291);
    touch.lift(200);
    click(shown, button);
    expect(pressed).not.toHaveBeenCalled();
    touch.down(300);
    touch.lift();
    click(shown, button);
    expect(pressed).toHaveBeenCalledOnce();
  });

  it('what is no tap clicks after a swipe: a key, a screen reader', async () => {
    const shown = await show();
    fling(shown);
    expect(click(shown, shown.rows()[5], { detail: 0 })).toBe(true);
    await still(); // much later
    expect(click(shown, shown.rows()[5])).toBe(true);
  });
});

describe('a long press', () => {
  it('that opens the menu of the browser moves nothing', async () => {
    const shown = await show();
    const touch = finger(shown);
    touch.down(300);
    clock += 600;
    shown.rows()[5]?.dispatchEvent(new Event('contextmenu', { bubbles: true, cancelable: true }));
    touch.move(200);
    touch.lift();
    await still();
    expect(depth(shown)).toBe(0);
  });

  it('that selects text moves nothing, nor do the handles of the selection', async () => {
    const shown = await show();
    const selection = {
      isCollapsed: true,
      anchorNode: null,
      anchorOffset: 0,
      focusNode: null,
      focusOffset: 0,
    };
    vi.stubGlobal('getSelection', () => selection);
    const touch = finger(shown);
    for (const focusOffset of [4, 9]) {
      touch.down(300);
      clock += 600;
      Object.assign(selection, { isCollapsed: false, focusOffset });
      touch.move(200);
      touch.lift();
      await still();
      expect(depth(shown)).toBe(0);
    }
    // A finger elsewhere scrolls, and the selection stays.
    touch.down(300);
    touch.move(200);
    selection.focusOffset = 2; // its row has left the screen, with a part of it
    touch.move(180);
    touch.lift(500);
    await still();
    expect(depth(shown)).toBe(120);
    // So does one whose press has taken the selection away.
    touch.down(300);
    Object.assign(selection, { isCollapsed: true, focusOffset: 0 });
    touch.move(200);
    touch.lift(500);
    await still();
    expect(depth(shown)).toBe(220);
  });
});

describe('what the browser is told of a swipe', () => {
  /** Whether the browser may still take the movement for its own. */
  function isLeft(
    shown: Shown,
    to: [x: number, y: number],
    more?: (touch: ReturnType<typeof finger>) => void,
  ) {
    const touch = finger(shown);
    touch.down(300);
    touch.move(to[1], FRAME, to[0]);
    more?.(touch);
    const event = new Event('touchmove', { bubbles: true, cancelable: true });
    shown.rows()[5]?.dispatchEvent(event);
    return !event.defaultPrevented;
  }

  it('up or down it is ours: a browser that waits for it to end gives no click', async () => {
    const shown = await show();
    expect(isLeft(shown, [104, 290])).toBe(false);
  });

  it('sideways, with two fingers and in a tap it is the browser’s', async () => {
    const shown = await show();
    expect(isLeft(shown, [120, 304])).toBe(true);
    expect(isLeft(shown, [100, 295])).toBe(true);
    const second = { pointerId: 8, isPrimary: false };
    expect(isLeft(shown, [100, 250], ({ send }) => send('pointerdown', 100, second))).toBe(true);
  });
});

it('two fingers move nothing, until both have left', async () => {
  const shown = await show();
  const touch = finger(shown);
  touch.down(300);
  touch.move(250);
  touch.send('pointerdown', 100, { pointerId: 8, isPrimary: false });
  touch.move(200);
  touch.send('pointermove', 50, { pointerId: 8, isPrimary: false });
  touch.send('pointerup', 50, { pointerId: 8, isPrimary: false });
  touch.move(100);
  touch.lift();
  await still();
  expect(depth(shown)).toBe(50);
  expect(click(shown, shown.rows()[5])).toBe(false);
  touch.down(300);
  touch.move(250);
  touch.lift(500);
  await still();
  expect(depth(shown)).toBe(100);
});

it.each(['mouse', 'pen'])('a %s moves nothing, and clicks', async (pointerType) => {
  const shown = await show();
  const pointer = finger(shown, { pointerType });
  pointer.down(300);
  pointer.move(200);
  pointer.move(100);
  pointer.lift();
  expect(click(shown, shown.rows()[5])).toBe(true);
  expect(pointer.captured).not.toHaveBeenCalled();
  await still();
  expect(depth(shown)).toBe(0);
});

it.each([
  ['textarea', 0],
  ['div.popover', 0],
  ['div.track', 19 * LINE], // below the thumb: one page, and the finger moves nothing more
])('%s has its own scrolling', async (what, expected) => {
  const shown = await show();
  const [tag = '', cls = ''] = what.split('.');
  const on = shown.host.querySelector(what) ?? shown.host.appendChild(document.createElement(tag));
  if (cls) on.classList.add(cls);
  const touch = finger(shown, { on });
  touch.down(300);
  touch.move(200);
  touch.lift();
  await still();
  expect(depth(shown)).toBe(expected);
});
