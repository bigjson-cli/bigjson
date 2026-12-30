// The menu `Bulk edit` and its four dialogs. The export dialog is in `bulk.ts`.
import { PREVIEW_AGAIN, PREVIEW_PAUSE, viewLines, whyClosed } from './bulk.ts';
import { RequestError } from './client.ts';
import { $ } from './dom.ts';
import { h, openDialog, openMenu, type StrictItem, say, sayAs, toast } from './doors.ts';
import type { Place } from './files.ts';
import { togglePopover } from './layers.ts';
import { TESTED_RECORD_MAX_BYTES } from './limits.ts';
import type { BulkAction, BulkPreviewAnswer, BulkSample } from './protocol/index.ts';
import type { Session } from './session.ts';
import { noRepeats, shownText } from './stagebar.ts';
import { data, type Text, told } from './text.ts';
import * as texts from './texts/bulk_edit.ts';
import * as common from './texts/common.ts';
import * as editing from './texts/editing.ts';

type Kind = BulkAction['op'];

/** The server cuts its values; a name of the user is cut here. */
const SHOWN = 1_000;

const TITLES: Record<Kind, Text> = {
  set: texts.setTitle,
  remove: texts.removeTitle,
  rename: texts.renameTitle,
  delete: texts.deleteTitle,
};

/** One word, without dots or brackets. */
const NAME = /^[^\s.[\]"]+$/;

/** `items[].price`: the dots and brackets of a quoted name do not count. */
const isOfEach = (path: string): boolean => path.replace(/"(?:[^"\\]|\\.)*"/g, '').includes('[]');

/** The path of the field after it has another name. */
const renamed = (path: string, to: string): string =>
  path.replace(/(?:"(?:[^"\\]|\\.)*"|[^.[\]"]*)$/, () => to);

/** The button `Bulk edit` and its menu. */
export function mountBulkEdit(session: Session, openExport: () => void): void {
  const button = $('bulk-menu') as HTMLButtonElement;

  /** Without a filter there is no count. A count that found nothing so far offers nothing. */
  const canChange = (): boolean => {
    const { place } = session;
    return Boolean(place?.windows && place.count?.matched && place.file.pending.saving === null);
  };

  function show(): void {
    const { place } = session;
    button.hidden = !session.canEdit || !place;
    button.disabled = !canChange();
    if (place && !place.filter) sayAs(button, 'title', texts.applyFirst);
    else button.removeAttribute('title');
  }

  const dialogOf = (kind: Kind) => () => {
    const { place } = session;
    if (place && canChange()) openBulk(session, place, kind);
  };
  button.onclick = () =>
    togglePopover(button, () => {
      const items: (StrictItem | '-')[] = [
        { label: texts.setField, run: dialogOf('set') },
        { label: texts.removeField, run: dialogOf('remove') },
        { label: texts.renameField, run: dialogOf('rename') },
        { label: texts.deleteMatches, run: dialogOf('delete') },
        '-',
        { label: texts.exportMatches, run: openExport },
      ];
      button.setAttribute('aria-expanded', 'true');
      const menu = openMenu(button, items, {
        align: 'right',
        label: texts.bulkEdit,
        onClose: () => button.setAttribute('aria-expanded', 'false'),
      });
      menu.el.querySelectorAll('button')[3]?.classList.add('bad');
    });

  session.on('filter count place files changes', show);
  show();
}

/** What a dialog shows of one record, before and after. */
function sampleLines(kind: Kind, action: BulkAction, sample: BulkSample): HTMLElement[] {
  const before = sample.before === null ? null : shownText(sample.before, SHOWN);
  const after = sample.after === null ? null : shownText(sample.after, SHOWN);
  const code = (className: string, text: string) =>
    h(className ? `code.${className}` : 'code', {}, data(text));
  const missing = () => code('', texts.missing);
  // The whole record: struck through only when it goes, not while the fields are still wrong.
  if (action.op === 'delete')
    return [before === null ? missing() : code(kind === 'delete' ? 'before' : '', before)];
  const values = () => [
    before === null ? missing() : code('', before),
    code('after', after ?? texts.missing),
  ];
  if (action.op === 'set' || isOfEach(action.path)) return values();
  if (before === null) return [missing()];
  // The value is still there: an item of an array is not taken out or renamed.
  if (after !== null) return values();
  const named = (path: string) => `${shownText(path, SHOWN)}: ${before}`;
  if (action.op === 'remove') return [code('before', named(action.path))];
  return [code('', named(action.path)), code('after', named(renamed(action.path, action.to)))];
}

/** A record that the change would apply to: its number, and what becomes of it. */
function sampleOf(kind: Kind, action: BulkAction, sample: BulkSample): HTMLElement {
  const { number, id } = sample;
  const name =
    number !== null ? texts.sampleNumber(number) : id.includes('+') ? texts.sampleNew : ('' as const);
  return h(
    'div.bulk-sample',
    {},
    name ? h('span.muted', {}, name) : null,
    ...sampleLines(kind, action, sample),
  );
}

function openBulk(session: Session, place: Place, kind: Kind): void {
  const { windows } = place;
  const why = whyClosed(session, place);
  let isClosed = false;
  let isAdding = false;
  /** The server has refused the change itself. */
  let addFailure: Text | null = null;

  const field = (className: string, placeholder: Text) =>
    h(`input.text-input.mono.${className}`, { autocomplete: 'off', spellcheck: false, placeholder });
  // not a text: a path, as an example
  const path = kind === 'delete' ? null : field('bulk-path', data('user.plan'));
  path?.setAttribute('list', 'bulk-fields');
  // not a text: JSON values, as examples
  const value = kind === 'set' ? field('bulk-value', data('"pro", 12, true, null')) : null;
  // not a text: a key, as an example
  const to = kind === 'rename' ? field('bulk-to', data('tier')) : null;
  const names = h('datalist', { id: 'bulk-fields' });
  const label = (text: Text, input: HTMLInputElement | null) =>
    input ? h('label', {}, h('span', {}, text), input) : null;

  const problem = h('p.dialog-error', { id: 'bulk-problem', role: 'alert', hidden: true });
  const amount = h('p.affected.count-line', { role: 'status' });
  const broken = h('p.form-note.broken-stay', { hidden: true });
  const large = h('p.form-note.large-stay', { hidden: true });
  const replaced = kind === 'rename' ? h('p.form-note', {}, texts.sameNameGoes) : null;
  const heading = h('h3', { hidden: true });
  const samples = h('div.bulk-samples');
  const preview = h('div.bulk-preview', {}, heading, samples);

  /** What the fields say, and what is wrong with them. `null` while one is empty or wrong. */
  function read(): { action: BulkAction | null; fault: Text | null; at?: HTMLInputElement | null } {
    if (kind === 'delete') return { action: { op: 'delete' }, fault: null };
    const typed = [path, value, to].flatMap((input) => (input ? [input.value.trim()] : []));
    const [at = '', second = ''] = typed;
    if (typed.some((text) => text === '')) return { action: null, fault: null };
    if (kind === 'remove') return { action: { op: kind, path: at }, fault: null };
    if (kind === 'rename') {
      if (!NAME.test(second)) return { action: null, fault: texts.oneWord, at: to };
      return { action: { op: kind, path: at, to: second }, fault: null };
    }
    try {
      JSON.parse(second);
    } catch {
      return { action: null, fault: texts.notJsonValue, at: value };
    }
    return { action: { op: kind, path: at, text: second }, fault: null };
  }

  /** As long as the fields say no change, the records are shown as they are. */
  const asked = () => read().action ?? ({ op: 'delete' } as const);
  const keyOf = (action: BulkAction): string => JSON.stringify(action);

  // -------------------------------------------------------------- the preview

  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Of what was asked last: its settings, the state of the file and of the count, and when. */
  let last = { key: '', rev: -1, matched: -1, isDone: false, at: 0 };
  /** Numbers the questions, so that a late answer is not shown. */
  let questions = 0;
  /** The preview shows this, and the server has not refused it. */
  let answered = '';
  /** The state of the file for which what is shown was asked. */
  let shownRev = -1;
  /** So many are too large to be changed. Known once the count is complete. */
  let tooLarge = 0;
  let failure: { key: string; message: Text; isOfPath: boolean } | null = null;

  const state = () => ({
    rev: place.file.pending.rev,
    matched: place.count?.matched ?? -1,
    isDone: place.count?.done ?? false,
  });

  function later(wait: number): void {
    clearTimeout(timer);
    timer = setTimeout(() => void ask(), wait);
  }

  async function ask(): Promise<void> {
    timer = undefined;
    const action = asked();
    const key = keyOf(action);
    const mine = ++questions;
    last = { key, ...state(), at: Date.now() };
    const { rev } = last;
    let answer: BulkPreviewAnswer;
    try {
      answer = await session.changes.preview(place, action);
    } catch (error) {
      if (mine !== questions) return;
      const refused =
        error instanceof RequestError ? error : new RequestError('internal', data(String(error)));
      if (refused.code === 'cancelled' || refused.code === 'not_open') return;
      // The page has checked the other fields, so a change that cannot be made has a wrong path.
      failure = { key, message: told(refused.message), isOfPath: refused.code === 'change_refused' };
      answered = '';
      render();
      return;
    }
    if (mine !== questions) return;
    failure = null;
    answered = key;
    shownRev = rev;
    tooLarge = answer.tooLarge ?? 0;
    const { length } = answer.samples;
    heading.hidden = length === 0;
    say(heading, length === 1 ? texts.oneSample : texts.firstSamples(length));
    samples.replaceChildren(...answer.samples.map((sample) => sampleOf(kind, action, sample)));
    render();
  }

  /** The count has moved: asked again, not too often. */
  function countMoved(): void {
    const { matched, isDone } = state();
    if (timer !== undefined || (matched === last.matched && isDone === last.isDone)) return;
    later(Math.max(0, last.at + PREVIEW_AGAIN - Date.now()));
  }

  // -------------------------------------------------------------- what shows

  const isCounting = () => {
    const { count, isBroken } = place;
    return !isBroken && !count?.cancelled && !count?.done;
  };
  const isStopped = () => place.isBroken || Boolean(place.count?.cancelled);

  function canAdd(): boolean {
    const { action } = read();
    const { count, file } = place;
    return (
      action !== null &&
      !isAdding &&
      answered === keyOf(action) &&
      shownRev === file.pending.rev &&
      !isStopped() &&
      Boolean(count?.done && count.matched > 0) &&
      file.pending.saving === null
    );
  }

  /** A line that is hidden is empty: a dialog is described by its sentences, hidden or not. */
  function showLine(line: HTMLElement, text: Text | null): void {
    line.hidden = text === null;
    // The same words again would be said again.
    if (line.textContent !== (text ?? '')) say(line, text ?? '');
  }

  function render(): void {
    const { action, fault, at } = read();
    const { count } = place;
    const stopped = isStopped();
    // It is said once the count is done, and not with each step.
    amount.setAttribute('aria-busy', String(!count?.done));
    const affected = count?.done ? texts.affected : texts.affectedSoFar;
    showLine(amount, count && !stopped ? affected(count.matched) : null);
    const stays = kind !== 'delete' && !stopped ? (count?.broken ?? 0) : 0;
    showLine(broken, stays > 0 ? texts.brokenStay(stays) : null);
    // The preview of a delete, which is shown until the fields are filled, does not tell them.
    showLine(large, tooLarge > 0 && !stopped ? texts.tooLargeStay(tooLarge, TESTED_RECORD_MAX_BYTES) : null);
    const refusal = action && failure?.key === keyOf(action) ? failure : null;
    const refused = refusal?.message ?? null;
    const wrong = at ?? (refusal?.isOfPath ? path : null);
    for (const input of [path, value, to]) {
      if (input && input === wrong) {
        input.setAttribute('aria-invalid', 'true');
        input.setAttribute('aria-describedby', problem.id);
      } else {
        input?.removeAttribute('aria-invalid');
        input?.removeAttribute('aria-describedby');
      }
    }
    const saving = place.file.pending.saving !== null ? editing.waitForSave : null;
    const message = fault ?? refused ?? (stopped ? texts.countStopped : null) ?? saving ?? addFailure;
    problem.hidden = message === null;
    // Set only when it changes, or it is said again.
    if (message !== null && problem.textContent !== message) say(problem, message);
    preview.classList.toggle('stale', refused !== null);
    if (add) {
      say(add, isCounting() ? editing.stillCounting : texts.add);
      // The focus is not moved here: an `Enter` meant for `Cancel` would add the change.
      add.disabled = !canAdd();
    }
  }

  function fieldNames(): void {
    const offered = (place.profile?.fields ?? []).filter(
      // The list of the browser shows a name as it is: one with a sign that turns it is not offered.
      ({ path: name }) => shownText(name, SHOWN) === name,
    );
    names.replaceChildren(...offered.map(({ path: name }) => h('option', { value: data(name) })));
  }

  function typed(): void {
    addFailure = null;
    render();
    const key = keyOf(asked());
    if (key === last.key && !failure && timer === undefined) return;
    last = { ...last, key };
    later(PREVIEW_PAUSE);
  }

  async function send(): Promise<void> {
    const { action } = read();
    if (!action) return; // the button is off then
    isAdding = true;
    addFailure = null;
    render();
    try {
      await session.changes.addBulk(place, action);
    } catch (error) {
      isAdding = false;
      const message = told(error instanceof RequestError ? error.message : String(error));
      if (isClosed) session.tell(message);
      else {
        addFailure = message;
        render();
      }
      return;
    }
    // Whoever has left the dialog before is somewhere else by now.
    if (!isClosed) {
      dialog.close();
      // The button that opened it is turned off when no record matches any more.
      session.view.focus();
    }
    toast(texts.added);
  }

  // -------------------------------------------------------------- the dialog

  const body = h(
    'div.form.bulk-form',
    {},
    ...viewLines(place),
    label(texts.field, path),
    label(texts.valueAsJson, value),
    label(texts.newName, to),
    // The list of names last: nobody sees it, and the sentences describe the dialog of a delete.
    ...[replaced, problem, amount, broken, large, preview, names],
  );
  const dialog = openDialog({
    title: TITLES[kind],
    cls: 'wide',
    body,
    actions: [
      { label: common.cancel },
      {
        label: texts.add,
        primary: true,
        run: () => {
          void send();
          return false;
        },
      },
    ],
    onClose: () => {
      isClosed = true;
      clearTimeout(timer);
      for (const stop of stops) stop();
    },
  });
  const [cancel, add] = dialog.buttons;
  // The key that chose the item of the menu may still be held.
  noRepeats(dialog.el, ['Enter']);
  for (const input of [path, value, to]) input?.addEventListener('input', typed);

  const stops = [
    session.on('count', () => {
      render();
      countMoved();
    }),
    session.on('changes', () => {
      render();
      if (place.file.pending.rev !== last.rev) later(PREVIEW_PAUSE);
    }),
    session.on('profile', fieldNames),
    // What the dialog speaks of is not on screen any more.
    session.on('filter place files', () => {
      if (session.place === place && place.windows === windows) {
        render(); // a count that fails tells only this
        return;
      }
      dialog.close();
      const reason = why();
      if (reason) session.tell(reason);
    }),
  ];
  fieldNames();
  render();
  (path ?? cancel)?.focus();
  void ask();
}
