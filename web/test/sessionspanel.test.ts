// @vitest-environment happy-dom
// The session button with its menu, the dialogs of sessions and the dialog `Sessions`.
// Everything runs twice: with the messages of an answer in the turn of the request, as
// the demo sends them, and each in a turn of its own, as over a WebSocket.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, Stepper } from '../src/demo/server.ts';
import { DEMO_SESSIONS, type DemoSession } from '../src/demo/sessions.ts';
import { $ } from '../src/dom.ts';
import { resetLayers } from '../src/layers.ts';
import type { SessionInfo } from '../src/protocol/index.ts';
import { lastUsed, switchTo } from '../src/sessionspanel.ts';
import * as common from '../src/texts/common.ts';
import * as editing from '../src/texts/editing.ts';
import { failure, type TestBackend, until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { button, closePages, openPage, press } from './panels-page.ts';

const [events, orders, users] = SAMPLE_FILES as [SampleFile, SampleFile, SampleFile];
const EVENTS = events.dir + events.name;

afterEach(closePages);

const api: DemoSession = { ...(DEMO_SESSIONS[0] as DemoSession), state: 'open' };
const three = () => ({ sessions: [api, ...DEMO_SESSIONS.slice(1)] });
const many = (count: number): DemoSession[] =>
  Array.from({ length: count }, (_, n) => ({ name: `work ${n}`, files: [EVENTS], age: n * 60_000 }));

const sessionButton = () => $('session-button') as HTMLButtonElement;
const shownName = () => sessionButton().querySelector('.session-name')?.textContent;
const menu = () => document.querySelector('.popover [role="menu"]') as HTMLElement | null;
const items = () => [...(menu()?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])];
const labels = () => items().map((item) => item.querySelector('.text')?.textContent);
const item = (label: string) =>
  items().find((one) => one.querySelector('.text')?.textContent === label) as HTMLButtonElement;
const dialog = () => [...document.querySelectorAll('dialog')].at(-1) as HTMLDialogElement | undefined;
const title = () => dialog()?.querySelector('h2')?.textContent;
const input = () => dialog()?.querySelector('input.text-input') as HTMLInputElement;
const primary = () => dialog()?.querySelector('footer .primary') as HTMLButtonElement;
const complaint = () => {
  const error = dialog()?.querySelector('.dialog-error') as HTMLElement | null;
  return error && !error.hidden ? error.textContent : null;
};
const toasts = () => document.querySelector('.toast')?.textContent ?? '';
const overlay = () => document.querySelector('.opening-session:not([hidden])');
const options = () => [...(dialog()?.querySelectorAll<HTMLElement>('[role="option"]') ?? [])];
const rowText = (option: HTMLElement | undefined, part: string) =>
  option?.querySelector(`.${part}`)?.textContent ?? '';
const shownOptions = () => options().filter(({ hidden }) => !hidden);
/** The button `More` that stands at a session. */
const moreAt = (option: HTMLElement | undefined) =>
  [...(dialog()?.querySelectorAll<HTMLElement>('.session-list .more') ?? [])][
    options().indexOf(option as HTMLElement)
  ] as HTMLElement;
const names = () => shownOptions().map((option) => rowText(option, 'name'));
const chosen = () => names()[shownOptions().findIndex((o) => o.getAttribute('aria-selected') === 'true')];
const openButton = () => button('Open', dialog()?.querySelector('footer') as HTMLElement);
const type = (field: HTMLInputElement, value: string) => {
  field.value = value;
  field.dispatchEvent(new Event('input', { bubbles: true }));
};
const enter = () => {
  // As the browser does it: `Enter` in a text field presses the primary button.
  primary().click();
};

describe.each([
  ['the events in the turn of their answer', false],
  ['each message in a turn of its own', true],
])('%s', (_, inTurns) => {
  const open = async (more: DemoOptions = {}, prepare: (backend: TestBackend) => void = () => {}) => {
    const page = await openPage(more, (backend) => {
      backend.inTurns = inTurns;
      prepare(backend);
    });
    await until(() => !sessionButton().hidden, 'the session button');
    return page;
  };
  const openMenuOfButton = async () => {
    sessionButton().click();
    await until(() => menu() !== null, 'the menu');
  };
  const openList = async () => {
    await openMenuOfButton();
    item('All sessions…').click();
    await until(
      () => options().length > 0 || (dialog()?.textContent ?? '').includes('No sessions'),
      'the list',
    );
    await settle();
  };
  const pick = async (label: string) => {
    await openMenuOfButton();
    item(label).click();
  };

  it('the button names the session', async () => {
    await open();
    expect([shownName(), sessionButton().getAttribute('aria-label')]).toEqual(['No session', 'No session']);
    closePages();
    await open(three());
    expect([shownName(), sessionButton().title, sessionButton().getAttribute('aria-label')]).toEqual([
      'api errors',
      'api errors',
      'Session: api errors',
    ]);
    closePages();
    const long = 'n'.repeat(64);
    await open({ sessions: [{ name: long, files: [EVENTS], state: 'open' }] });
    expect([shownName(), sessionButton().title]).toEqual([long, long]);
  });

  it('the menu offers what fits', async () => {
    const { session } = await open(three());
    await openMenuOfButton();
    expect(sessionButton().getAttribute('aria-expanded')).toBe('true');
    expect(labels()).toEqual([
      'Rename…',
      'Duplicate…',
      'Leave the session',
      'march import',
      'old audit',
      'New session…',
      'All sessions…',
      'Storage…',
    ]);
    expect([item('old audit').disabled, item('old audit').textContent]).toEqual([
      true,
      'old auditopen elsewhere',
    ]);
    // Pressed again, it closes.
    sessionButton().click();
    expect([menu(), sessionButton().getAttribute('aria-expanded')]).toEqual([null, 'false']);
    await session.openSession(null);
    await openMenuOfButton();
    expect(labels()).toEqual([
      'api errors',
      'march import',
      'old audit',
      'New session…',
      'All sessions…',
      'Storage…',
    ]);
    sessionButton().click();
    await session.openFiles([EVENTS]);
    await openMenuOfButton();
    expect(labels()[0]).toBe('Save as session…');
  });

  it('a session is saved from what is open', async () => {
    const { session, backend } = await open();
    const create = vi.spyOn(session, 'createSession');
    await pick('Save as session…');
    expect(title()).toBe('Save as session');
    expect([input().value, input().selectionStart, input().selectionEnd]).toEqual(['events-2026-12', 0, 14]);
    expect(dialog()?.textContent).toContain('Remembers the open files, their filters and places.');
    enter();
    await until(() => dialog() === undefined, 'the dialog to close');
    expect(create).toHaveBeenCalledExactlyOnceWith('events-2026-12', 'current', false);
    await until(() => shownName() === 'events-2026-12', 'the name');
    expect(toasts()).toBe('Session events-2026-12 was saved');
    expect(backend.count('session.create')).toBe(1);
  });

  it('a new session starts as chosen', async () => {
    const { session } = await open();
    const create = vi.spyOn(session, 'createSession');
    await pick('New session…');
    const choices = () => [...(dialog()?.querySelectorAll<HTMLInputElement>('input[type="radio"]') ?? [])];
    expect(choices().map((one) => [one.value, one.checked])).toEqual([
      ['current', true],
      ['none', false],
    ]);
    expect(dialog()?.textContent).toContain('Keep the 4 open files');
    type(input(), 'kept');
    enter();
    await until(() => dialog() === undefined, 'the dialog to close');
    expect(create).toHaveBeenLastCalledWith('kept', 'current', false);
    await pick('New session…');
    (choices()[1] as HTMLInputElement).click();
    type(input(), 'empty');
    enter();
    await until(() => session.files.length === 0 && dialog() === undefined, 'an empty session');
    expect(create).toHaveBeenLastCalledWith('empty', 'none', false);
    // No open file: the choice is not shown.
    await pick('New session…');
    expect(dialog()?.querySelector('.choices')?.hasAttribute('hidden')).toBe(true);
    type(input(), 'other');
    enter();
    await until(() => dialog() === undefined, 'the dialog to close');
    expect(create).toHaveBeenLastCalledWith('other', 'none', false);
  });

  it('a wrong name is told at once', async () => {
    const { backend } = await open(three());
    const NAME_RULE = 'A name has 1 to 64 characters, without / and \\';
    await pick('New session…');
    for (const name of ['', 'a/b', 'a\\b', 'n'.repeat(65)]) {
      type(input(), name);
      enter();
      expect(complaint()).toBe(NAME_RULE);
    }
    expect(backend.count('session.create')).toBe(0);
    type(input(), 'March Import');
    enter();
    await until(() => complaint() === 'There is a session March Import already', 'exists');
    expect([title(), primary().disabled]).toEqual(['New session', false]);
    backend.reply = ({ op }) => (op === 'session.create' ? failure('bad_name') : undefined);
    type(input(), 'fine');
    enter();
    await until(() => complaint() === NAME_RULE, 'bad_name');
    expect(dialog()).not.toBeUndefined();
    // The other errors stand there too, and the button works again.
    backend.reply = ({ op }) => (op === 'session.create' ? failure('internal', 'No room.') : undefined);
    enter();
    await until(() => complaint() === 'No room.', 'the message');
    expect(primary().disabled).toBe(false);
    // The same for rename and duplicate.
    backend.reply = () => undefined;
    dialog()?.close();
    for (const [label, what] of [
      ['Rename…', 'Rename session'],
      ['Duplicate…', 'Duplicate session'],
    ] as const) {
      await pick(label);
      expect(title()).toBe(what);
      type(input(), 'old audit');
      enter();
      await until(() => complaint() === 'There is a session old audit already', 'exists');
      dialog()?.close();
    }
  });

  it('copies and a running pipe', async () => {
    let { session, backend } = await open();
    // A dropped file is stored under another name; standard input is a copy too.
    backend.push({
      ev: 'files.updated',
      files: session.files.map(({ info }, n) =>
        n === 0
          ? { ...info, path: '/cache/copies/9f2e', name: 'dropped.jsonl' }
          : n === 1
            ? { ...info, name: 'stdin', input: 'arriving' }
            : info,
      ),
    });
    backend.reply = ({ op }) => (op === 'session.create' ? 'hold' : undefined);
    await pick('Save as session…');
    type(input(), 'kept');
    enter();
    await until(() => (dialog()?.textContent ?? '').includes('Copying 2 files…'), 'the copying');
    expect(primary().disabled).toBe(true);
    backend.release();
    await until(() => dialog() === undefined, 'the dialog to close');
    // Data still comes through the pipe: the server answers `busy`.
    closePages();
    ({ session, backend } = await open());
    backend.push({
      ev: 'files.updated',
      files: session.files.map(({ info }, n) =>
        n === 0 ? { ...info, name: 'stdin', input: 'arriving' } : info,
      ),
    });
    const question = 'Data is still coming through the pipe. Save without it?';
    backend.reply = ({ op, force }: { op: string; force?: boolean }) =>
      op === 'session.create' && !force ? failure('busy') : undefined;
    await pick('Save as session…');
    type(input(), 'kept again');
    enter();
    await until(() => (dialog()?.textContent ?? '').includes(question), 'the question');
    expect([primary().textContent, primary().disabled]).toEqual(['Save without it', false]);
    expect(dialog()?.querySelector('[role="status"]:not([hidden])')?.textContent).toBe(question);
    enter();
    await until(() => dialog() === undefined, 'the dialog to close');
    expect(backend.requests('session.create').at(-1)).toMatchObject({ files: 'current', force: true });
  });

  it('a new session with the open files asks before data is left out, and keeps them', async () => {
    const question = 'Data is still coming through the pipe. Save without it?';
    const { backend, session } = await open();
    const files = session.files.length;
    backend.reply = ({ op, force }: { op: string; force?: boolean }) =>
      op === 'session.create' && !force ? failure('busy') : undefined;
    await pick('New session…');
    type(input(), 'kept');
    enter();
    await until(() => primary().textContent === 'Save without it', 'the question');
    expect([title(), primary().disabled]).toEqual(['New session', false]);
    expect(dialog()?.querySelector('[role="status"]:not([hidden])')?.textContent).toBe(question);
    // Who chooses another start is not asked to leave anything out.
    const choices = [...(dialog()?.querySelectorAll<HTMLInputElement>('input[type="radio"]') ?? [])];
    choices[1]?.click();
    expect([primary().textContent, dialog()?.querySelector('[role="status"]:not([hidden])')]).toEqual([
      'Create',
      null,
    ]);
    choices[0]?.click();
    enter();
    await until(() => dialog() === undefined, 'the dialog to close');
    expect(backend.requests('session.create').map(({ files: kind, force }) => [kind, force])).toEqual([
      ['current', undefined],
      ['current', true],
    ]);
    expect(session.files).toHaveLength(files);
  });

  it('an empty new session asks before the others are closed', async () => {
    const { backend } = await open({ ...three(), exporting: true });
    await pick('New session…');
    dialog()?.querySelectorAll<HTMLInputElement>('input[type="radio"]')[1]?.click();
    type(input(), 'fresh');
    enter();
    await until(() => title() === 'An export is running', 'the question');
    expect(document.querySelectorAll('dialog')).toHaveLength(1);
    enter();
    await until(() => shownName() === 'fresh', 'the session');
    expect(backend.requests('session.create').at(-1)).toMatchObject({ files: 'none', force: true });
  });

  it('a `busy` that comes after the dialog was closed asks nothing', async () => {
    const { backend } = await open({ ...three(), exporting: true });
    await pick('New session…');
    dialog()?.querySelectorAll<HTMLInputElement>('input[type="radio"]')[1]?.click();
    type(input(), 'fresh');
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'error';
    enter();
    await until(() => backend.count('session.create') === 1, 'the request');
    await settle();
    button('Cancel', dialog() as HTMLElement).click();
    await pick('Rename…');
    backend.letIn();
    await settle();
    expect([title(), document.querySelectorAll('dialog').length]).toEqual(['Rename session', 1]);
  });

  it('a menu that comes late is dropped when the user has gone elsewhere', async () => {
    const { backend } = await open(three());
    const elsewhere = $('toggle-theme');
    for (const go of [
      () => elsewhere.focus(),
      () => elsewhere.dispatchEvent(new Event('pointerdown', { bubbles: true })),
      () => press('Tab', elsewhere),
    ]) {
      backend.reply = ({ op }) => (op === 'session.list' ? 'hold' : undefined);
      sessionButton().click();
      go();
      backend.release();
      await settle();
      expect(menu()).toBeNull();
    }
    elsewhere.focus();
    await openMenuOfButton();
  });

  it('an export asks first', async () => {
    const { backend } = await open({ ...three(), exporting: true });
    await pick('march import');
    await until(() => title() === 'An export is running', 'the question');
    expect(dialog()?.textContent).toContain('Opening another session stops it.');
    expect([...(dialog()?.querySelectorAll('footer button') ?? [])].map((b) => b.textContent)).toEqual([
      'Cancel',
      'Stop it and switch',
    ]);
    expect([shownName(), overlay()]).toEqual(['api errors', null]);
    button('Cancel', dialog() as HTMLElement).click();
    expect(backend.count('session.open')).toBe(1);
    await pick('march import');
    await until(() => title() === 'An export is running', 'the question again');
    enter();
    await until(() => shownName() === 'march import', 'the other session');
    expect(backend.requests('session.open').at(-1)).toMatchObject({ force: true });
  });

  it('standard input asks first', async () => {
    const inputOf = async (state: 'arriving' | 'ended', inSession: boolean) => {
      closePages();
      const page = await open(inSession ? three() : {});
      page.backend.push({
        ev: 'files.updated',
        files: page.session.files.map(({ info }, n) =>
          n === 0 ? { ...info, name: 'stdin', input: state } : info,
        ),
      });
      page.backend.reply = ({ op, force }: { op: string; force?: boolean }) =>
        op === 'session.open' && !force ? failure('busy') : undefined;
      await pick('march import');
      await until(() => dialog() !== undefined, 'the question');
      return page;
    };
    const reading = 'Opening another session ends the reading.';
    const lost = 'What was piped in is deleted. It cannot be opened again.';
    for (const [state, inSession, expected] of [
      ['arriving', false, [reading, lost]],
      ['arriving', true, [reading]],
      ['ended', false, [reading, lost]],
    ] as const) {
      const page = await inputOf(state, inSession);
      expect(title()).toBe('Standard input is open');
      expect([...(dialog()?.querySelectorAll('.dialog-body p') ?? [])].map((p) => p.textContent)).toEqual(
        expected,
      );
      expect(primary().textContent).toBe('Switch');
      enter();
      await until(() => shownName() === 'march import', 'the other session');
      expect(page.backend.requests('session.open').at(-1)).toMatchObject({ force: true });
    }
    // A copy that the session keeps and that has ended does not stop anything.
    await inputOf('ended', true);
    expect(title()).toBe('An export is running');
  });

  it('a session that cannot be saved is left only after a question', async () => {
    const sentence = 'The session api errors cannot be saved: No space. Switch and lose what changed?';
    const refuse = ({ op, force }: { op: string; force?: boolean }) =>
      (op === 'session.open' || op === 'session.create') && !force ? failure('busy', sentence) : undefined;
    const create = (label: string, choice: number) => async () => {
      await pick(label);
      dialog()?.querySelectorAll<HTMLInputElement>('input[type="radio"]')[choice]?.click();
      type(input(), 'fresh');
      enter();
    };
    for (const [op, fields, name, ask] of [
      ['session.open', {}, 'march import', () => pick('march import')],
      ['session.create', { files: 'none' }, 'fresh', create('New session…', 1)],
      ['session.create', { files: 'current' }, 'fresh', create('New session…', 0)],
    ] as const) {
      closePages();
      // An export of another tab makes no difference.
      const { backend } = await open({ ...three(), exporting: true });
      backend.reply = refuse;
      await ask();
      await until(() => title() === 'The session cannot be saved', 'the question');
      expect(document.querySelectorAll('dialog')).toHaveLength(1);
      expect([...(dialog()?.querySelectorAll('.dialog-body p') ?? [])].map((p) => p.textContent)).toEqual([
        sentence,
      ]);
      expect(primary().textContent).toBe('Switch anyway');
      button('Cancel', dialog() as HTMLElement).click();
      await settle();
      expect([shownName(), backend.count(op)]).toEqual(['api errors', 1]);
      await ask();
      await until(() => title() === 'The session cannot be saved', 'the question again');
      enter();
      await until(() => shownName() === name, 'the other session');
      expect(backend.requests(op).at(-1)).toMatchObject({ ...fields, force: true });
    }
    // Leaving it does not say that all is saved.
    // Neither after another question: it can have become so since then.
    for (const [exporting, question] of [
      [false, 'The session cannot be saved'],
      [true, 'An export is running'],
    ] as const) {
      closePages();
      const page = await open({ ...three(), exporting });
      if (!exporting) page.backend.reply = refuse;
      void switchTo(page.session, null);
      await until(() => title() === question, 'the question');
      enter();
      await until(() => toasts() !== '', 'the message');
      expect(toasts()).toBe('Left api errors.');
    }
    // Both reasons at once are one question, with the sentence of the server.
    closePages();
    const both = 'An export is running, and the session a cannot be saved: No space. Switch, and lose both?';
    const page = await open({ ...three(), exporting: true });
    page.backend.reply = ({ op, force }: { op: string; force?: boolean }) =>
      op === 'session.open' && !force ? failure('busy', both) : undefined;
    void switchTo(page.session, null);
    await until(() => title() === 'The session cannot be saved', 'the question');
    expect(dialog()?.querySelector('.dialog-body p')?.textContent).toBe(both);
    // Another tab has opened a session while this dialog was open.
    closePages();
    const { backend } = await open();
    backend.reply = refuse;
    await create('Save as session…', 0)();
    await until(() => title() === 'The session cannot be saved', 'the question');
    enter();
    await until(() => shownName() === 'fresh', 'the new session');
    expect(backend.requests('session.create').at(-1)).toMatchObject({ files: 'current', force: true });
  });

  // Each builds a page of its own: on a busy computer that takes its time.
  describe('switching asks once', { timeout: 20_000 }, () => {
    const said = () => [...(dialog()?.querySelectorAll('.dialog-body p') ?? [])].map((p) => p.textContent);
    const asked = () => [title(), said(), primary()?.textContent];
    /** Another tab changes a record of an open file. */
    const changeIn = async ({ server }: TestBackend, at = 0, text = '{"a":1}') => {
      const other = connect(server);
      const { id } = server.files[at] as { id: number };
      const record = server.file(id).root.record(0).id;
      await other.ask('change.add', {
        file: id,
        change: { kind: 'replace', container: [], id: record, text },
      });
      await settle();
      other.transport.close();
    };
    const [DISCARD, STOP] = ['Discard changes and switch', 'Stop the save and switch'];
    const ways: [string, () => Promise<void>, () => string | null | undefined][] = [
      ['open', () => pick('march import'), () => 'march import'],
      ['leave', () => pick('Leave the session'), () => 'No session'],
      [
        'make',
        async () => {
          await pick('New session…');
          dialog()?.querySelectorAll<HTMLInputElement>('input[type="radio"]')[1]?.click();
          type(input(), 'fresh');
          enter();
        },
        () => 'fresh',
      ],
    ];

    it.each(ways)('%s, with the sentence of the server', async (_way, ask, name) => {
      const { backend, session } = await open(three());
      await changeIn(backend);
      const file = session.files[0]?.info.name ?? '';
      const sentence = editing.discardAndSwitch(file);
      await ask();
      await until(() => title() === 'There are pending changes', 'the question');
      expect(asked()).toEqual(['There are pending changes', [sentence], DISCARD]);
      expect(document.querySelectorAll('dialog')).toHaveLength(1);
      button('Cancel', dialog() as HTMLElement).click();
      await settle();
      expect([shownName(), session.files[0]?.pending.count]).toEqual(['api errors', 1]);

      // A change that comes while the dialog is open was not asked about.
      await ask();
      await until(() => title() === 'There are pending changes', 'the question');
      await changeIn(backend, 0, '{"a":2}');
      enter();
      await until(() => title() === 'Switch anyway?', 'the question again');
      expect(asked()).toEqual(['Switch anyway?', [sentence], 'Switch anyway']);
      expect([shownName(), session.files[0]?.pending.count]).toEqual(['api errors', 2]);
      enter();
      await until(() => shownName() === name(), 'the other session');
      expect(dialog()).toBeUndefined();
    });

    it('changes and an export that runs', async () => {
      const { backend, session } = await open({ ...three(), exporting: true });
      await changeIn(backend);
      const { count } = { count: () => session.files[0]?.pending.count };
      await pick('march import');
      await until(() => title() === 'There are pending changes', 'the first question');
      expect(said()).toEqual([editing.discardAndSwitch(session.files[0]?.info.name ?? '')]);
      enter();
      // The server names the next reason, and nothing is lost before the last yes.
      await until(() => title() === 'Switch anyway?', 'the second question');
      expect(asked()).toEqual(['Switch anyway?', ['An export is running.'], 'Switch anyway']);
      expect([shownName(), count()]).toEqual(['api errors', 1]);
      button('Cancel', dialog() as HTMLElement).click();
      await settle();
      expect([shownName(), count(), backend.server.sessions.isExporting]).toEqual(['api errors', 1, true]);
      await pick('march import');
      await until(() => title() === 'There are pending changes', 'the first question');
      enter();
      await until(() => title() === 'Switch anyway?', 'the second question');
      enter();
      await until(() => shownName() === 'march import', 'the other session');
    });

    it('a change that this tab has not heard of is no export', async () => {
      const { backend, session } = await open(three());
      backend.keepsBack = (message) => 'ev' in message && message.ev !== 'error';
      await changeIn(backend);
      expect(session.files[0]?.pending.count).toBe(0);
      await pick('march import');
      await until(() => dialog() !== undefined, 'the question');
      expect(title()).toBe('There are pending changes');
      backend.letIn();
    });

    it('two presses are one question', async () => {
      const { backend, session } = await open(three());
      const [{ id = '' } = {}] = backend.server.sessions.list().filter(({ name }) => name === 'march import');
      await changeIn(backend);
      backend.keepsBack = (message) => 'ev' in message && message.ev === 'changes.updated';
      for (let press = 0; press < 2; press++) void switchTo(session, { id, name: 'march import' });
      // While the page looks for changes, too.
      await until(() => backend.count('session.open') === 1, 'the request');
      void switchTo(session, { id, name: 'march import' });
      await until(() => dialog() !== undefined, 'the question');
      await settle();
      expect([document.querySelectorAll('dialog').length, backend.count('session.open')]).toEqual([1, 1]);
    });

    it('a save that runs', async () => {
      const stepper = new Stepper();
      const { backend, session } = await open({ ...three(), saving: { steps: 1, step: stepper } });
      await changeIn(backend);
      const file = session.files[0]?.info.name ?? '';
      $('pending-save').click();
      await until(() => backend.server.file(session.files[0]?.info.id ?? 0).saving !== null, 'the save');
      await pick('march import');
      await until(() => title() === 'A file is being saved', 'the question');
      expect(asked()).toEqual(['A file is being saved', [editing.stopSaveAndSwitch(file)], STOP]);
      enter();
      await until(() => shownName() === 'march import', 'the other session');
    });

    it('a save as without changes that runs', async () => {
      const stepper = new Stepper();
      const as = await open({ ...three(), saving: { steps: 1, step: stepper } });
      const other = connect(as.backend.server);
      const { id, path } = as.session.files[0]?.info ?? { id: 0, path: '' };
      other.ask('save.as', { file: id, path: `${path}.2` }).catch(() => {});
      await until(() => as.session.files[0]?.pending.saving === 0, 'the save');
      await pick('march import');
      await until(() => title() === 'A file is being saved', 'the question');
      other.transport.close();
    });

    it('piped data and changes', async () => {
      const { backend, session } = await open();
      await changeIn(backend);
      const files = session.files.map(({ info }, n) =>
        n === 0 ? { ...info, name: 'stdin', input: 'arriving' } : info,
      );
      backend.push({ ev: 'files.updated', files });
      await pick('march import');
      await until(() => title() === 'There are pending changes', 'the question');
      expect(said().slice(1)).toEqual([
        'Opening another session ends the reading.',
        'What was piped in is deleted. It cannot be opened again.',
      ]);
    });

    const UNSAVED = 'a.jsonl has pending changes, and the session cannot be written: No space.';

    it.each(ways)('%s, when the session cannot be written: a code of its own', async (_way, ask, name) => {
      const { backend } = await open(three());
      backend.reply = ({ op, force }: { op: string; force?: boolean }) =>
        (op === 'session.open' || op === 'session.create') && !force
          ? failure('unsaved', UNSAVED)
          : undefined;
      await ask();
      await until(() => title() === 'The session cannot be saved', 'the question');
      expect(asked()).toEqual(['The session cannot be saved', [UNSAVED], 'Switch anyway']);
      enter();
      await until(() => shownName() === name(), 'the other session');
    });

    it('a session that cannot be written, when the open files are kept, after another question', async () => {
      const { backend, session } = await open();
      const refusals = [failure('busy'), failure('unsaved', UNSAVED)];
      backend.reply = ({ op }) => (op === 'session.create' ? refusals.shift() : undefined);
      await pick('Save as session…');
      type(input(), 'fresh');
      enter();
      await until(() => primary().textContent === 'Save without it', 'the first question');
      enter();
      await until(() => title() === 'The session cannot be saved', 'the second question');
      enter();
      await until(() => session.saved?.name === 'fresh', 'the session');
    });

    it('the sentence of the server is text, cleaned', async () => {
      const { backend } = await open(three());
      await changeIn(backend);
      backend.reply = ({ op }) =>
        op === 'session.open' ? failure('busy', '<img src=x>\u202e has pending changes') : undefined;
      await pick('march import');
      await until(() => title() === 'There are pending changes', 'the question');
      expect(said()).toEqual(['<img src=x>\ufffd has pending changes']);
      expect(dialog()?.querySelector('img')).toBeNull();
    });
  });

  it('the new name shows at once, with what is being opened', async () => {
    const { backend } = await open(three(), (b) => {
      b.reply = ({ op }) => (op === 'session.open' ? 'hold' : undefined);
    });
    await pick('march import');
    await until(() => overlay() !== null, 'the message');
    expect([shownName(), overlay()?.textContent]).toEqual(['march import', 'Opening march import…']);
    backend.release();
    await until(() => overlay() === null, 'the session');
    expect(shownName()).toBe('march import');
    backend.reply = ({ op }) => (op === 'session.open' ? failure('internal', 'No.') : undefined);
    await pick('api errors');
    await until(() => toasts() === 'No.', 'the refusal');
    expect([shownName(), overlay()]).toEqual(['march import', null]);
    backend.reply = ({ op }) => (op === 'session.open' ? 'hold' : undefined);
    await pick('api errors');
    await until(() => overlay() !== null, 'the message');
    backend.lose();
    await until(() => overlay() === null, 'the end');
    expect(shownName()).toBe('march import');
  });

  it('leaving says what is saved', async () => {
    const { session } = await open(three());
    await pick('Leave the session');
    await until(() => shownName() === 'No session', 'no session');
    expect(toasts()).toBe('Left api errors. Everything in it is saved.');
    expect(session.files).toHaveLength(0);
  });

  it('what a switch refuses is told', async () => {
    const { backend } = await open(three());
    for (const [code, message, told] of [
      ['session_busy', 'x', 'The session march import is open in another bigjson.'],
      [
        'session_damaged',
        'The session march import cannot be read: its state is damaged',
        'The session march import cannot be read: its state is damaged',
      ],
    ] as const) {
      backend.reply = ({ op }) => (op === 'session.open' ? failure(code, message) : undefined);
      await pick('march import');
      await until(() => toasts() === told, told);
      resetLayers();
      expect([shownName(), sessionButton().disabled, overlay()]).toEqual(['api errors', false, null]);
    }
  });

  it('a second press sends nothing twice', async () => {
    const { backend } = await open(three());
    // A second press before the list is there takes the first one back.
    backend.reply = ({ op }) => (op === 'session.list' ? 'hold' : undefined);
    sessionButton().click();
    sessionButton().click();
    backend.release();
    await settle();
    expect(menu()).toBeNull();
    await pick('New session…');
    backend.reply = ({ op }) => (op === 'session.create' ? 'hold' : undefined);
    type(input(), 'once');
    enter();
    primary().disabled = false; // as a key that was pressed before the button was disabled
    enter();
    await until(() => backend.count('session.create') > 0, 'the request');
    await settle();
    expect(backend.count('session.create')).toBe(1);
  });

  it('a failure after its dialog was closed is told all the same', async () => {
    const { backend } = await open(three());
    await pick('Rename…');
    backend.reply = ({ op }) => (op === 'session.rename' ? 'hold' : undefined);
    type(input(), 'other');
    enter();
    dialog()?.close();
    backend.lose();
    await until(() => toasts() !== '', 'the reason');
    expect(toasts()).toBe(common.connectionLost);
  });

  // ------------------------------------------------------------- the dialog `Sessions`

  it('the list says what each one is', async () => {
    const info: SessionInfo[] = [
      {
        id: 'a',
        name: 'api errors',
        state: 'open',
        files: 3,
        first: ['events.jsonl', 'users.jsonl', 'x.jsonl'],
        bytes: 1.2e9,
        usedAt: Date.now(),
      },
      {
        id: 'b',
        name: 'march import',
        state: 'free',
        files: 212,
        first: ['part-0001.jsonl', 'part-0002.jsonl', 'part-0003.jsonl'],
        bytes: 96e6,
        usedAt: Date.now() - 2 * 86_400_000,
      },
      {
        id: 'c',
        name: 'old audit',
        state: 'elsewhere',
        files: 1,
        first: ['audit.json'],
        bytes: 4e6,
        usedAt: Date.now() - 21 * 86_400_000,
      },
      {
        id: 'broken-one-11aa22bb',
        name: 'broken-one-11aa22bb',
        state: 'damaged',
        files: 0,
        first: [],
        bytes: 100,
        usedAt: Date.now(),
      },
    ];
    await open(three(), (backend) => {
      backend.reply = ({ op }) =>
        op === 'session.list' ? { folder: '~/work/shop/sessions', sessions: info } : undefined;
    });
    await openList();
    const parts = (at: number) =>
      ['name', 'state', 'count', 'names', 'size', 'used'].map((part) => rowText(options()[at], part));
    expect(parts(0)).toEqual([
      'api errors',
      'open',
      '3 files',
      'events.jsonl, users.jsonl, x.jsonl',
      '1.2 GB',
      'now',
    ]);
    expect(parts(1)).toEqual([
      'march import',
      '',
      '212 files',
      'part-0001.jsonl, part-0002.jsonl, part-0003.jsonl, …',
      '96.0 MB',
      '2 days',
    ]);
    expect(parts(2)).toEqual(['old audit', 'open elsewhere', '1 file', 'audit.json', '4.0 MB', '3 weeks']);
    expect(parts(3)).toEqual(['broken-one-11aa22bb', 'cannot be read', '', '', '', '']);
    expect(dialog()?.textContent).toContain('In ~/work/shop/sessions');
    expect(dialog()?.getAttribute('aria-label')).toBe('Sessions');
    expect(dialog()?.querySelector('[role="listbox"]')).not.toBeNull();
  });

  it('the list of sessions holds rows only', async () => {
    await open({ sessions: many(3) });
    await openList();
    const box = dialog()?.querySelector('[role="listbox"]') as HTMLElement;
    expect([...box.children]).toEqual(options());
    expect(box.querySelector('button, [tabindex] [tabindex]')).toBeNull();
    // `More` of a row is beside it.
    const mores = [...(dialog()?.querySelectorAll<HTMLElement>('.session-list .more') ?? [])];
    expect(mores).toHaveLength(3);
    const describedBy = (more: HTMLElement | undefined) =>
      document.getElementById(more?.getAttribute('aria-describedby') ?? '')?.textContent;
    expect(mores.map(describedBy)).toEqual(names());
    press('ArrowDown');
    press('ArrowRight');
    expect(document.activeElement).toBe(mores[1]);
    expect(mores.map(({ tabIndex }) => tabIndex)).toEqual([-1, 0, -1]);
    press('ArrowDown'); // a key of the rows, not of the button
    expect(document.activeElement).toBe(mores[1]);
    press('ArrowLeft');
    expect(document.activeElement).toBe(options()[1]);
    press('ArrowLeft');
    expect(document.activeElement).toBe(options()[1]);
    press('ArrowRight');
    (document.activeElement as HTMLElement).click();
    expect(labels()).toContain('Rename…');
    expect(chosen()).toBe('work 1');
  });

  it('the button of a session goes with it', async () => {
    const { backend } = await open({ sessions: many(8) });
    await openList();
    const shownButtons = () =>
      [...(dialog()?.querySelectorAll<HTMLElement>('.session-list .more:not([hidden])') ?? [])].map(
        (more) => document.getElementById(more.getAttribute('aria-describedby') ?? '')?.textContent,
      );
    expect(shownButtons()).toEqual(names());
    type(input(), 'work 3');
    expect(names()).toEqual(['work 3']);
    expect(shownButtons()).toEqual(['work 3']);
    type(input(), '');
    const id = backend.server.sessions.list()[1]?.id ?? '';
    backend.server.sessions.delete(id);
    backend.push({ ev: 'session.updated', session: null });
    await until(() => names().length === 7, 'the list');
    expect(dialog()?.querySelectorAll('.session-list .more')).toHaveLength(7);
    expect(shownButtons()).toEqual(names());
  });

  it('the arrows move and enter opens', async () => {
    const { backend } = await open({ sessions: many(3) });
    await openList();
    expect(chosen()).toBe('work 0');
    expect(document.activeElement).toBe(options()[0]);
    for (const [key, name] of [
      ['ArrowDown', 'work 1'],
      ['ArrowDown', 'work 2'],
      ['ArrowDown', 'work 2'],
      ['ArrowUp', 'work 1'],
      ['End', 'work 2'],
      ['Home', 'work 0'],
    ] as const) {
      press(key);
      expect([chosen(), rowText(document.activeElement as HTMLElement, 'name')]).toEqual([name, name]);
    }
    press('ArrowDown');
    press('Enter');
    expect(dialog()).toBeUndefined();
    await until(() => shownName() === 'work 1', 'it to open');
    await openList();
    options()[2]?.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await until(() => shownName() === 'work 2', 'it to open');
    expect(backend.count('session.open')).toBe(2);
  });

  it('a session elsewhere cannot be opened', async () => {
    const { backend } = await open({
      sessions: [api, ...DEMO_SESSIONS.slice(1), { name: 'broken', files: [], state: 'damaged' }],
    });
    await openList();
    for (const [name, isDisabled] of [
      ['api errors', true],
      ['march import', false],
      ['old audit', true],
      ['broken', true],
    ] as const) {
      const row = options().find((o) => rowText(o, 'name').startsWith(name)) as HTMLElement;
      row.click();
      expect([name, openButton().disabled]).toEqual([name, isDisabled]);
      if (isDisabled) {
        row.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
        row.focus();
        press('Enter');
      }
    }
    expect(backend.count('session.open')).toBe(0);
    expect(dialog()).not.toBeUndefined();
    // Its menu: a damaged one can only be deleted, and the open one only after leaving.
    const moreOf = (name: string) => {
      moreAt(options().find((o) => rowText(o, 'name').startsWith(name))).click();
    };
    moreOf('broken');
    expect(labels()).toEqual(['Delete…']);
    press('Escape');
    moreOf('api errors');
    expect(labels()).toEqual(['Open', 'Rename…', 'Duplicate…', 'Delete…']);
    expect([item('Delete…').disabled, item('Delete…').textContent]).toEqual([true, 'Delete…leave it first']);
  });

  it('deleting says what goes', async () => {
    const gone: SessionInfo = {
      id: 'g',
      name: 'logs',
      state: 'free',
      files: 2,
      first: ['a.jsonl', 'stdin'],
      bytes: 5e6,
      usedAt: 0,
    };
    const plain: SessionInfo = { ...gone, id: 'p', name: 'plain', first: ['a.jsonl', 'b.jsonl'] };
    const long: SessionInfo = { ...gone, id: 'l', name: 'long', files: 9, first: ['a', 'b', 'c'] };
    const { backend } = await open({}, (b) => {
      b.reply = ({ op }) => {
        if (op === 'session.list') return { folder: '/f', sessions: [gone, plain, long] };
        if (op === 'storage.get') {
          return {
            folder: '/f',
            cache: 0,
            copies: 0,
            unused: 0,
            fieldIndexes: 0,
            fieldIndexesMax: 1,
            sessions: [
              {
                id: 'l',
                name: 'long',
                state: 'free',
                usedAt: 0,
                recordIndexes: 0,
                fieldIndexes: 0,
                copies: 4,
              },
            ],
          };
        }
        return op === 'session.delete' ? {} : undefined;
      };
    });
    await openList();
    const text = () =>
      [...(dialog()?.querySelectorAll('.dialog-body p:not([hidden])') ?? [])].map((p) => p.textContent);
    const askAbout = (name: string) => {
      moreAt(options().find((o) => rowText(o, 'name') === name)).click();
      item('Delete…').click();
    };
    const what = (size: string) =>
      `This deletes the session, its filters, indexes and copies (${size}). Your files stay as they are.`;
    askAbout('logs');
    expect(title()).toBe('Delete logs?');
    expect(text()).toEqual([
      what('5.0 MB'),
      'It also deletes 1 copy of data that came through a pipe. There is no other copy.',
    ]);
    expect(primary().classList.contains('destructive')).toBe(true);
    dialog()?.close();
    askAbout('plain');
    await settle();
    expect(text()).toEqual([what('5.0 MB')]);
    dialog()?.close();
    // More than three files: a pipe can be among those that are not named.
    askAbout('long');
    await until(() => text().length === 2, 'the storage');
    expect(text()[1]).toBe(
      'It also deletes its copies. For data that came through a pipe there is no other copy.',
    );
    enter();
    await until(() => toasts() === 'Deleted long', 'the toast');
    expect(backend.requests('session.delete')).toMatchObject([{ session: 'l' }]);
  });

  it('the menu of a row opens that session, also when another tab has deleted it', async () => {
    const { backend } = await open({ sessions: many(3) });
    await openList();
    const more = moreAt(options()[1]);
    const id = (await (async () => backend.server.sessions.list())())[1]?.id ?? '';
    more.click();
    backend.server.sessions.delete(id);
    // Another tab has done it, and the list is read again while the menu is open.
    backend.push({ ev: 'session.updated', session: null });
    await until(() => names().length === 2, 'the list');
    item('Open').click();
    await until(() => backend.count('session.open') === 1, 'the request');
    expect(backend.requests('session.open')[0]?.session).toBe(id);
  });

  it('the focus goes to the next row', async () => {
    await open({ sessions: many(4) });
    await openList();
    const more = (name: string, label: string) => {
      moreAt(options().find((o) => rowText(o, 'name') === name)).click();
      item(label).click();
    };
    const focused = () => rowText(document.activeElement as HTMLElement, 'name');
    const kept = options()[2];
    more('work 1', 'Delete…');
    enter();
    await until(() => names().length === 3 && focused() === 'work 2', 'the next row');
    // A row is changed, never made again.
    expect(options()[1]).toBe(kept);
    more('work 3', 'Delete…');
    enter();
    await until(() => names().length === 2 && focused() === 'work 2', 'the one before');
    more('work 0', 'Rename…');
    type(input(), 'zero');
    enter();
    await until(() => focused() === 'zero', 'the changed row');
    expect(toasts()).not.toBe('');
    more('zero', 'Duplicate…');
    expect(input().value).toBe('zero copy');
    expect(dialog()?.textContent).toContain('Indexes are built again when it is opened.');
    enter();
    await until(() => focused() === 'zero copy', 'the new row');
    expect(dialog()?.getAttribute('aria-label')).toBe('Sessions');
  });

  it('finding from eight on', async () => {
    await open({ sessions: many(7) });
    await openList();
    const search = () => dialog()?.querySelector('input[type="search"]') as HTMLInputElement;
    expect(search().hidden).toBe(true);
    closePages();
    await open({
      sessions: [
        ...many(7),
        { name: 'Audit', files: [orders.dir + orders.name, users.dir + users.name], age: 9e6 },
      ],
    });
    await openList();
    expect(search().hidden).toBe(false);
    type(search(), 'WORK 3');
    expect(names()).toEqual(['work 3']);
    expect(chosen()).toBe('work 3');
    type(search(), 'users.js');
    expect(names()).toEqual(['Audit']);
    type(search(), 'nothing');
    expect(names()).toEqual([]);
    expect(dialog()?.textContent).toContain('No matching session');
    expect(openButton().disabled).toBe(true);
    type(search(), '');
    expect(names()).toHaveLength(8);
  });

  it('a name is text', async () => {
    const bad = '<img src=x onerror=alert(1)>';
    await open({ sessions: [{ name: bad, files: [`/data/${bad}`], state: 'free' }] });
    await openList();
    expect(rowText(options()[0], 'name')).toBe(bad);
    expect(rowText(options()[0], 'names')).toBe(bad);
    expect(document.querySelectorAll('img')).toHaveLength(0);
    openButton().click();
    await until(() => shownName() === bad, 'it to open');
    expect(document.querySelectorAll('img')).toHaveLength(0);
  });

  it('another tab changes the list', async () => {
    const { session, backend } = await open(three());
    await openList();
    const first = options()[0];
    await session.client.request('session.rename', {
      session: (await session.sessions()).sessions[0]?.id ?? '',
      name: 'new name',
    });
    await until(() => names().includes('new name'), 'the new name');
    expect(options()[0]).toBe(first);
    expect(backend.count('session.list')).toBeGreaterThan(1);
  });

  it('an older list does not take the place of a newer one', async () => {
    const { session, backend } = await open(three());
    await openList();
    let sends = 0;
    // The first of two reads is answered last: it must not be taken.
    backend.reply = ({ op }) => {
      if (op !== 'session.list') return undefined;
      sends += 1;
      return sends === 1 ? 'hold' : undefined;
    };
    session.emit('session');
    session.emit('session');
    await settle();
    backend.reply = () => undefined;
    backend.server.sessions.create('newest', 'none', false);
    backend.release();
    await settle();
    expect(names()).not.toContain('newest');
  });

  // As when the files of a switch are still arriving.
  it('the list takes the focus also when it was asked for twice', async () => {
    const { session, backend } = await open(three());
    backend.reply = (message) => (message.op === 'session.list' ? 'hold' : undefined);
    const keys = { key: 'S', shiftKey: true, bubbles: true, cancelable: true };
    document.body.dispatchEvent(new KeyboardEvent('keydown', keys));
    await until(() => title() === 'Sessions', 'the dialog');
    session.emit('session');
    backend.release();
    await until(() => options().length === 3, 'the list');
    await settle();
    expect(backend.count('session.list')).toBe(2);
    expect(document.activeElement).toBe(options()[0]);
  });

  it('a list that cannot be read says so', async () => {
    const { backend } = await open(three(), (b) => {
      b.reply = ({ op }) => (op === 'session.list' ? failure('internal', 'It cannot be read.') : undefined);
    });
    // The menu tells the reason, and offers what it can.
    await openMenuOfButton();
    expect(toasts()).toBe('It cannot be read.');
    item('All sessions…').click();
    await until(() => complaint() === 'It cannot be read.', 'the reason');
    expect(openButton().disabled).toBe(true);
    backend.reply = () => undefined;
    backend.lose();
    await until(() => options().length === 3, 'the list again');
    expect(complaint()).toBeNull();
  });
});

it('the time of the last use', () => {
  const now = Date.UTC(2026, 2, 12, 12);
  const ago = (ms: number) => lastUsed(now - ms, now);
  const [minute, hour, day] = [60_000, 3_600_000, 86_400_000];
  expect([0, minute - 1, minute, 5 * minute, hour - 1, hour, 23 * hour, day, 6 * day].map(ago)).toEqual([
    'now',
    'now',
    '1 minute',
    '5 minutes',
    '59 minutes',
    '1 hour',
    '23 hours',
    '1 day',
    '6 days',
  ]);
  expect([7 * day, 21 * day, 34 * day, 35 * day].map(ago)).toEqual([
    '1 week',
    '3 weeks',
    '4 weeks',
    '5 Feb 2026',
  ]);
});
