// "Export…": the button beside the filter, and its dialog. What is written, and where to,
// only the server decides.

import { startDownload } from './changes.ts';
import { RequestError } from './client.ts';
import { cut } from './completion.ts';
import { $, h, icon } from './dom.ts';
import type { Place } from './files.ts';
import { formatCount, plural } from './format.ts';
import { arrowKeys, closePopover, type Dialog, openDialog, openPopover, togglePopover } from './layers.ts';
import { suggestedName } from './paths.ts';
import type {
  ExportAnswer,
  ExportFormat,
  ExportPreviewAnswer,
  HistoryEntry,
  MissingValue,
  OpenFile,
  TextRange,
} from './protocol/index.ts';
import { queryField } from './queryfield.ts';
import { type ExportSettings, isQuery, type Session } from './session.ts';
import { shownLabel, shownText } from './stagebar.ts';
import { wayTo } from './stages.ts';
import { data } from './text.ts';

/** The last part of a path, with either separator. */
const nameOf = (path: string) => path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1);

/** Beside the file. A copy lies in a folder of the program, so for that it is only a name. */
function suggestedPath({ path, name }: OpenFile, format: ExportFormat, isFiltered: boolean): string {
  const own = nameOf(path);
  const folder = own === name ? path.slice(0, path.length - own.length) : '';
  return `${folder}${suggestedName(name, format, isFiltered)}`;
}

/** An ending of a path that goes with a format. */
const ENDING = /\.(jsonl|ndjson|json|csv|tsv)$/i;

/** So long after the last change a preview is asked for. */
export const PREVIEW_PAUSE = 300;
/** A preview that is still looking is asked for again at most this often. */
export const PREVIEW_AGAIN = 2_000;
/** A longer query is not checked while it is typed (see `queryfield.ts`), so none waits for it. */
const CHECKED_LENGTH = 20_000;

const START = 'Start from the fields';
const NO_START =
  'These records have too many fields for this, or too long names. Write a query with those that you want.';
/** So much of a query of the history is shown. */
const SHOWN_QUERY = 300;
/** The path of a field of the record itself: one name, quoted or not. */
const RECORD_FIELD = /^\.?(?:"(?:[^"\\]|\\.)*"|[^."[\]]+)$/;

const NOT_JSON = 'The value must be JSON: text needs double quotes';
const WHOLE_NOTE = 'This query needs whole records and is slower';
const COLUMNS_NOTE = 'The columns are the fields of the records. Start from the fields to choose them.';
const SOME_FIELDS_NOTE = ' A field that only few records have can be missing.';
const GUARD_NOTE = 'Texts that begin with = + - @ can run as formulas in a spreadsheet';

const FORMATS: [ExportFormat, string][] = [
  ['jsonl', 'JSONL, one record per line'],
  ['json', 'JSON array'],
  ['csv', 'CSV, a table with commas'],
  ['tsv', 'TSV, a table with tabs'],
];

/**
 * The records of the view, as far as they are counted, and of them the broken ones. Without a
 * filter there is no count of the view: what is indexed is what is there, and of the broken
 * ones nothing is known. `null`: nothing is counted yet.
 */
function amountOf(place: Place): { records: number; broken: number | null; isWhole: boolean } | null {
  const { filter, count } = place;
  if (filter) return count && { records: count.matched, broken: count.broken, isWhole: count.done };
  const records = place.path.length === 0 ? place.file.found : place.found;
  return { records, broken: null, isWhole: place.indexed === 1 };
}

/**
 * `null`: the user has stopped it. A download is written under a path that means
 * nothing to the user: a message that could name one is not shown.
 */
function reasonOf({ code, message }: RequestError, isDownload: boolean): string | null {
  if (code === 'cancelled') return null;
  if (!isDownload) return message;
  if (code === 'no_space') return 'There is not enough space for the download.';
  // Such as "8 downloads are waiting already", which says what to do.
  if (code === 'write_failed' && !/[\\/]/.test(message)) return message;
  const isAboutPath = ['write_failed', 'exists', 'outside_root', 'not_found', 'no_permission', 'read_only'];
  return isAboutPath.includes(code) ? 'The download cannot be written.' : message;
}

function resultOf(answer: ExportAnswer): string {
  const where = 'path' in answer ? ` to ${answer.path}` : '';
  const leftOut = answer.skipped > 0 ? `, ${plural(answer.skipped, 'broken record')} left out` : '';
  const { failed, firstFailed } = answer;
  const first = firstFailed === undefined ? '' : `: the first is record ${formatCount(firstFailed)}`;
  const unfinished = failed > 0 ? `, ${formatCount(failed)} not finished${first}` : '';
  return `Exported ${plural(answer.records, 'record')}${where}${leftOut}${unfinished}`;
}

/** The line below a preview. */
function previewSentence({ outputs, looked, skipped, failed, end }: ExportPreviewAnswer): string {
  const leftOut =
    (skipped > 0 ? ` · ${formatCount(skipped)} broken left out` : '') +
    (failed > 0 ? ` · ${formatCount(failed)} not finished` : '');
  const sentence =
    end === 'time'
      ? `${plural(outputs, 'output')} so far, still looking for matching records`
      : end === 'all'
        ? `All ${plural(outputs, 'output')} of ${plural(looked, 'record')}`
        : outputs === 0
          ? `None of the first ${plural(looked, 'record')} gives an output`
          : `The first ${plural(outputs, 'output')} of ${plural(looked, 'record')}`;
  return sentence + leftOut;
}

/** The text of `Write this value` as JSON; `null` when it is none. */
function jsonValue(text: string): { value: string } | null {
  try {
    JSON.parse(text);
    return { value: text };
  } catch {
    return null;
  }
}

/**
 * The queries that were used, below the button, as the history of filters: a click puts one
 * into the field, the star keeps it. `isWanted` says whether the list is still asked for when
 * the server has answered.
 */
async function openQueries(
  session: Session,
  anchor: Element,
  put: (text: string) => void,
  isWanted: () => boolean,
): Promise<void> {
  const entries = await session.queries();
  if (!isWanted()) return;

  const list = h('div.menu');
  /** The rows by their text, so that a button that has the focus stays. */
  const rows = new Map<string, HTMLElement>();
  let shown = entries;

  function rowOf({ text, starred }: HistoryEntry): HTMLElement {
    let row = rows.get(text);
    if (!row) {
      const use = () => {
        closePopover();
        put(text);
      };
      row = h(
        'div.item-row',
        {},
        h('button.item', { type: 'button', onclick: use }, h('span.text.mono', {}, cut(text, SHOWN_QUERY))),
        h('button.icon-btn.star', { type: 'button', onclick: () => void star(text) }, icon('star')),
      );
      rows.set(text, row);
    }
    const button = row.querySelector('.star') as HTMLElement;
    button.classList.toggle('on', starred);
    button.setAttribute('aria-pressed', String(starred));
    button.setAttribute('aria-label', starred ? 'Remove star' : 'Star');
    button.title = starred ? 'Remove star' : 'Keep at the top';
    return row;
  }

  function fill(next: readonly HistoryEntry[]): void {
    shown = next;
    const focused = document.activeElement as HTMLElement | null;
    const hadFocus = list.contains(focused);
    // A sort keeps the order inside each half: newest first.
    const sorted = [...next].sort((a, b) => Number(b.starred) - Number(a.starred));
    const parts: HTMLElement[] = sorted.map(rowOf);
    if (next.length === 0) parts.push(h('div.empty-note', {}, 'Queries you use appear here.'));
    if (next.some(({ starred }) => !starred)) {
      const clear = () => void change(() => session.clearQueries());
      parts.push(
        h('hr'),
        h('button.item', { type: 'button', onclick: clear }, h('span.text', {}, 'Clear history')),
      );
    }
    list.replaceChildren(...parts);
    if (!hadFocus) return;
    // A node that is moved loses the focus. One that is gone gives it to the list.
    if (focused?.isConnected) focused.focus();
    else (list.querySelector<HTMLElement>('button') ?? list.parentElement)?.focus();
  }

  async function change(run: () => Promise<void>): Promise<void> {
    await run(); // the session tells what was refused
    if (list.isConnected) fill(await session.queries());
  }
  const star = (text: string) =>
    change(() => session.starQuery(text, !shown.find((entry) => entry.text === text)?.starred));

  fill(entries);
  arrowKeys(list, 'button.item');
  openPopover(anchor, list, { align: 'right', width: 420, cls: 'has-menu', label: 'Recent queries' });
}

/** So much of the label of a stage, and of the filter of the bar, stands at the top, as in the chain. */
const LABEL_SHOWN = 200;

/**
 * The lines at the top of a dialog that say which records it is about: the stage, the filter of
 * the bar, or all records.
 */
export function viewLines(place: Place): (HTMLElement | null)[] {
  const filter = place.filter?.text ?? '';
  /** The way to the stage: `All records › errors › pay`. Each part is isolated from the others. */
  const way = [
    'All records',
    ...wayTo(place.stages, place.stage).map((one) => shownLabel(place.stages, one, LABEL_SHOWN)),
  ].flatMap((label, at) => [...(at > 0 ? [' › '] : []), h('bdi', {}, label)]);
  return [
    place.stage !== null ? h('p.where-line.stage-line', {}, 'In ', h('strong', {}, ...way)) : null,
    filter
      ? h('p.where-line', {}, 'Where ', h('code', {}, h('bdi', {}, shownText(filter, LABEL_SHOWN))))
      : null,
    place.filter === null ? h('p.where-line', {}, 'All records') : null,
  ];
}

/** What a preview of these settings is about. The mark for Excel is no part of it. */
const previewOf = ({ excel: _, ...of }: ExportSettings): string => JSON.stringify(of);

/** The dialog of an export, and its button `#bulk-edit`. */
export function mountExport(session: Session): { open(): void } {
  const button = $('bulk-edit') as HTMLButtonElement;
  // A filter that matches nothing has nothing to write; all records of a list always have.
  const canExport = () => {
    const { place } = session;
    return Boolean(place?.windows && (!place.filter || place.count?.matched));
  };

  const open = () => {
    if (session.place && canExport()) openExport(session, session.place);
  };
  button.onclick = open;
  session.on('filter count place files', () => {
    button.disabled = !canExport();
  });
  return { open };
}

function openExport(session: Session, place: Place): void {
  const { windows } = place;
  const isFiltered = place.filter !== null;
  const path = h('input.text-input.mono.write-to', {
    value: suggestedPath(place.file.info, 'jsonl', isFiltered),
    ...{ autocomplete: 'off', spellcheck: false },
  });
  const format = h(
    'select.text-input.format',
    {},
    ...FORMATS.map(([value, label]) => h('option', { value }, label)),
  );
  const missing = h(
    'select.text-input.missing',
    {},
    h('option', { value: 'omit' }, 'Leave them out'),
    h('option', { value: 'null' }, 'Write null'),
    h('option', { value: 'value' }, 'Write this value'),
  );
  const value = h('input.text-input.mono.missing-value', {
    ...{ autocomplete: 'off', spellcheck: false, hidden: true, 'aria-label': 'Value to write' },
  });
  const notJson = h('p.form-note.bad.not-json', { hidden: true }, NOT_JSON);
  const asTheyAre = h('input.as-they-are', { type: 'checkbox' });
  const forExcel = h('input.excel', { type: 'checkbox' });
  const notes = h('div.export-notes');
  const preview = h('pre.preview', { role: 'region', tabIndex: 0, 'aria-label': 'Preview' });
  const below = h('p.form-note.preview-status', { role: 'status' });
  const amount = h('p.affected');
  const broken = h('p.form-note', { hidden: true });
  const state = h('p.form-note', { role: 'status' });
  const problem = h('p.dialog-error', { role: 'alert', hidden: true });
  /** Of the export that runs. */
  let running: AbortController | null = null;
  let isClosed = false;
  /** Whether a file may be replaced. */
  let question: Dialog | null = null;
  /** `Start from the fields` waits for its answer. */
  let isStarting = false;

  /**
   * What the dialog speaks of is what an export would write. The same filter in a view
   * that was opened again is another one: the file may have changed.
   */
  const isCurrent = () => !isClosed && session.place === place && place.windows === windows;

  /**
   * The refusal that stands under the field: the format and the text that it is about, and
   * whether a preview brought it. The field drops it when one of the two changes.
   */
  let refusal: { about: string; message: string; span?: TextRange; isOfPreview: boolean } | null = null;

  /** The questions of the field about its query, counted. */
  let questions = 0;
  /** The text and the format of which the newest question got no answer. */
  let unanswered: string | null = null;

  const query = queryField({
    text: place.queryDraft || place.query || '',
    format: 'jsonl',
    analyze: async (text, cursor, of) => {
      const mine = ++questions;
      unanswered = null;
      const answer = await session.analyzeQuery(text, cursor, of);
      if (!answer && mine === questions && !isClosed) {
        // It failed, or `Start from the fields` took its place: a preview waits no longer.
        unanswered = `${of} ${text}`;
        if (isAwaited) {
          isAwaited = false;
          void ask();
        }
      }
      return answer;
    },
    changed: queryChanged,
  });
  /** As the draft of the container has it. */
  let drafted = query.text;
  const area = query.el.querySelector('textarea') as HTMLTextAreaElement;
  const start = h('button.btn', { type: 'button', onclick: () => void startFromFields() }, START);
  const clock = h(
    'button.icon-btn',
    { type: 'button', 'aria-label': 'Recent queries', title: 'Recent queries' },
    icon('clock'),
  );
  query.el.querySelector('.query-head')?.append(h('span.grow'), start, clock);
  let isAsking = false;
  clock.onclick = () =>
    togglePopover(clock, () => {
      if (isAsking) return;
      isAsking = true;
      const typed = query.text;
      const put = (text: string) => query.put(text);
      // Who has typed on, or closed the dialog, meanwhile is not called back.
      const isWanted = () => isCurrent() && !running && !question && query.text === typed;
      void openQueries(session, clock, put, isWanted).finally(() => (isAsking = false));
    });

  const formatOf = () => format.value as ExportFormat;
  const isTable = () => format.value === 'csv' || format.value === 'tsv';
  const hasQuery = () => isQuery(query.text);
  const showsMissing = () => hasQuery() || isTable();

  /** What is chosen, without what is at its default. `null`: the value to write is no JSON. */
  function settings(): ExportSettings | null {
    let written: MissingValue | null = 'omit';
    if (showsMissing() && missing.value === 'null') written = { value: 'null' };
    else if (showsMissing() && missing.value === 'value') written = jsonValue(value.value);
    if (written === null) return null;
    return {
      format: formatOf(),
      ...(hasQuery() && { query: query.text }),
      ...(written !== 'omit' && { missing: written }),
      ...(isTable() && asTheyAre.checked && { guard: false }),
      ...(isTable() && forExcel.checked && { excel: true }),
    };
  }
  const isWrongQuery = () => Boolean(query.answer?.error);
  const aboutField = () => `${format.value} ${query.text}`;

  /** With another text or format the field has dropped it. */
  function forgetRefusal(): void {
    if (refusal && refusal.about !== aboutField()) refusal = null;
  }

  function refuse(message: string, span?: TextRange, isOfPreview = false): void {
    query.refuse(message, span);
    refusal = { about: aboutField(), message, ...(span && { span }), isOfPreview };
  }

  /**
   * Only another format, and back, makes the field drop a refusal, or ask about a text that
   * it does not know. A refusal that still holds is shown again.
   */
  function renewField(): void {
    const chosen = formatOf();
    query.setFormat(chosen === 'json' ? 'jsonl' : 'json');
    query.setFormat(chosen);
    if (refusal) query.refuse(refusal.message, refusal.span);
    // The field knew nothing of its query in between, and the notes went.
    showControls();
  }
  const isBlocked = () => isWrongQuery() || settings() === null;

  // -------------------------------------------------------------- the preview

  let timer: ReturnType<typeof setTimeout> | undefined;
  /** What the preview that is asked for, or comes next, is about. */
  let wanted: string | null = null;
  /** It waits until the field knows whether the query is wrong. */
  let isAwaited = false;
  let asked = { at: 0, matched: 0, profile: place.profile };
  /** The last answer was still looking for records. */
  let isLooking = false;
  /** The preview could not be made. */
  let isFailed = false;

  const matched = () => amountOf(place)?.records ?? 0;
  const dim = () => preview.classList.toggle('stale', isBlocked() || isFailed);

  /**
   * A newer call is the only way to stop the last preview of the session. This one fails when
   * its format is read, before it asks for anything.
   */
  const stopPreview = () => {
    const nothing: ExportSettings = {
      get format(): ExportFormat {
        throw new Error('No preview is wanted.');
      },
    };
    void session.previewExport(nothing).catch(() => {});
  };

  function stopTimer(): void {
    clearTimeout(timer);
    timer = undefined;
    isAwaited = false;
  }

  /**
   * After a change: a preview, 300 ms after the last one.
   *
   * @param isNew  also for the same settings
   */
  function refresh(isNew = false): void {
    dim();
    const chosen = settings();
    if (running || !chosen || isWrongQuery()) {
      stopTimer();
      wanted = null;
      return;
    }
    const about = previewOf(chosen);
    // What was refused is asked again: the message may be gone with a change in the field.
    if (!isNew && !isFailed && about === wanted) return;
    wanted = about;
    stopTimer();
    timer = setTimeout(() => void ask(), PREVIEW_PAUSE);
  }

  async function ask(): Promise<void> {
    timer = undefined;
    const chosen = settings();
    if (!isCurrent() || running || !chosen || isWrongQuery()) return;
    // A query that may turn out wrong is not sent before the field knows.
    const isChecked = chosen.query && chosen.query.length <= CHECKED_LENGTH;
    if (isChecked && !query.answer && unanswered !== `${chosen.format} ${chosen.query}`) {
      isAwaited = true;
      return;
    }
    const profile = place.profile;
    asked = { at: Date.now(), matched: matched(), profile };
    isLooking = false;
    const { excel: _, ...of } = chosen;
    try {
      const answer = await session.previewExport(of);
      if (!answer || isClosed) return;
      isFailed = false;
      isLooking = answer.end === 'time';
      // What an earlier preview was refused for is accepted now.
      if (refusal?.isOfPreview) {
        refusal = null;
        renewField();
      }
      preview.textContent = answer.text;
      below.textContent = previewSentence(answer);
      dim();
      countMoved();
    } catch (error) {
      if (isClosed) return;
      const refused =
        error instanceof RequestError ? error : new RequestError('internal', data(String(error)));
      if (refused.code === 'cancelled' || refused.code === 'not_open') return;
      // A refusal of what is not chosen any more says nothing about what is.
      const now = settings();
      if (!now || previewOf(now) !== previewOf(chosen)) return;
      if (isTable() && !hasQuery() && place.profile !== profile) return;
      isFailed = true;
      if (refused.code === 'query') refuse(refused.message, refused.span, true);
      below.textContent = refused.code === 'query' ? '' : refused.message;
      dim();
    }
  }

  /** A preview that was still looking is asked for again, not too often. */
  function countMoved(): void {
    if (!isLooking || timer !== undefined || isAwaited || matched() === asked.matched) return;
    timer = setTimeout(() => void ask(), Math.max(0, asked.at + PREVIEW_AGAIN - Date.now()));
  }

  // -------------------------------------------------------------- what shows

  function showControls(): void {
    const table = isTable();
    missingRow.hidden = !showsMissing();
    switches.hidden = !table;
    value.hidden = missing.value !== 'value';
    notJson.hidden = !showsMissing() || missing.value !== 'value' || !value.value || Boolean(settings());
    const texts = [];
    if (hasQuery() && query.answer?.whole) texts.push(WHOLE_NOTE);
    if (table && !hasQuery()) {
      texts.push(COLUMNS_NOTE + (place.profile && !place.profile.whole ? SOME_FIELDS_NOTE : ''));
    }
    notes.replaceChildren(...texts.map((text) => h('p.form-note', {}, text)));
  }

  function showAmount(): void {
    const known = amountOf(place);
    if (!known) return;
    const { records, isWhole } = known;
    const what = hasQuery() ? `${records === 1 ? 'goes' : 'go'} into the query` : 'to export';
    amount.textContent = `${plural(records, 'record')} ${what}${isWhole ? '' : ' so far'}`;
    const counts = format.value !== 'jsonl' || hasQuery();
    const isLeftOut = counts && (!isWhole || known.broken !== 0);
    broken.hidden = !isLeftOut;
    const verb = known.broken === 1 ? 'record is' : 'records are';
    const text =
      isWhole && known.broken !== null
        ? `${formatCount(known.broken)} broken ${verb} left out`
        : 'Broken records are left out';
    broken.textContent = isLeftOut ? text : '';
  }

  function queryChanged(): void {
    forgetRefusal();
    if (query.text !== drafted && session.place === place) {
      drafted = query.text;
      session.draftQuery(drafted);
      tell(null);
    }
    showControls();
    showAmount();
    showState();
    // The answer that was waited for is there.
    if (isAwaited && query.answer) {
      isAwaited = false;
      dim();
      void ask();
    } else refresh();
  }

  function changed(): void {
    tell(null);
    showControls();
    showAmount();
    showState();
    refresh();
  }

  /**
   * Has the field ask about its query when it does not know it: a question of `Start from the
   * fields` takes the place of its own.
   */
  function askAgain(): void {
    if (hasQuery() && !query.answer) renewField();
  }

  async function startFromFields(): Promise<void> {
    if (isStarting || running) return;
    isStarting = true;
    showState();
    // A key that the user presses in the field wins.
    let isTyped = false;
    const typed = new AbortController();
    for (const type of ['keydown', 'input']) {
      area.addEventListener(type, () => (isTyped = true), { signal: typed.signal });
    }
    const answer = await session.analyzeQuery('', 0, formatOf());
    typed.abort();
    isStarting = false;
    if (!isCurrent()) return;
    askAgain();
    showState();
    // The field may be off by now, or the question what to replace is open.
    if (running || question || isTyped) return;
    const made = answer?.completions.find(({ label }) => label === START);
    if (made) query.put(made.insert);
    else {
      if (answer) refuse(NO_START);
      query.focus();
    }
  }

  // -------------------------------------------------------------- the dialog

  const field = (label: string, control: HTMLElement) => h('label', {}, h('span', {}, label), control);
  const missingRow = h(
    'div.export-row.missing-row',
    {},
    field('Values that are not there', missing),
    value,
    notJson,
  );
  const check = (box: HTMLInputElement, label: string) => h('label.export-switch', {}, box, label);
  const switches = h(
    'div.switches',
    {},
    h('div.export-checks', {}, check(asTheyAre, 'Write texts as they are'), check(forExcel, 'For Excel')),
    h('p.form-note', {}, GUARD_NOTE),
  );
  const body = h(
    'div.form',
    {},
    ...viewLines(place),
    query.el,
    h('div.export-row', {}, field('Format', format)),
    ...[missingRow, switches, notes],
    h('div.export-preview', {}, h('p.form-note', {}, 'Preview'), preview, below),
    ...[amount, broken],
    session.readOnly ? null : field('Write to', path),
    ...[state, problem],
  );
  const download = {
    label: 'Download',
    primary: session.readOnly,
    run: () => {
      void write(null);
      return false;
    },
  };
  const toPath = {
    label: 'Export',
    primary: true,
    run: () => {
      void write(path.value.trim());
      return false;
    },
  };
  const dialog: Dialog = openDialog({
    title: isFiltered ? 'Export matching records' : 'Export records',
    cls: 'wide',
    body,
    actions: [{ label: 'Cancel', run: cancel }, download, ...(session.readOnly ? [] : [toPath])],
    onClose: () => {
      isClosed = true;
      for (const stop of stops) stop();
      running?.abort();
      stopTimer();
      query.close();
      stopPreview();
    },
  });
  const [cancelButton, downloadButton, exportButton] = dialog.buttons;

  /** Without an export it closes the dialog. */
  function cancel(): boolean {
    if (!running) return true;
    // Until the end is known, the file may be there or not.
    running.abort();
    showState();
    return false;
  }

  function close(): void {
    question?.close();
    dialog.close();
  }

  function showState(): void {
    const isRunning = running !== null;
    const isStopping = running?.signal.aborted ?? false;
    state.textContent = isStopping ? 'Stopping…' : isRunning ? 'Exporting…' : '';
    if (cancelButton) cancelButton.disabled = isStopping;
    for (const control of [path, format, missing, value, asTheyAre, forExcel]) control.disabled = isRunning;
    query.setDisabled(isRunning);
    clock.disabled = isRunning;
    const fields = place.profile?.fields ?? [];
    start.disabled = isRunning || isStarting || !fields.some(({ path }) => RECORD_FIELD.test(path));
    if (downloadButton) downloadButton.disabled = isRunning || isBlocked();
    if (exportButton) exportButton.disabled = isRunning || isBlocked() || path.value.trim() === '';
  }

  function tell(message: string | null): void {
    problem.textContent = message ?? '';
    problem.hidden = message === null;
  }

  /** @param to  `null` is a download */
  async function write(to: string | null, overwrite = false): Promise<void> {
    if (running) return;
    if (!isCurrent()) {
      close();
      return;
    }
    const chosen = settings();
    if (!chosen || isWrongQuery()) return;
    const run = new AbortController();
    running = run;
    tell(null);
    // A list that is open would change what the export was asked for.
    closePopover(false);
    // A preview would wait for a place while the export runs.
    stopTimer();
    wanted = null;
    stopPreview();
    showState();
    const fields = {
      ...chosen,
      ...(to !== null && { path: to }),
      ...(overwrite && { overwrite }),
    };
    try {
      const answer = await session.exportMatches(fields, run.signal);
      running = null;
      close();
      const isStopped = run.signal.aborted;
      if ('download' in answer) {
        if (isStopped) return; // nobody fetches it, and the server deletes it
        startDownload(answer.download);
      }
      // A message in a dialog would go with it.
      session.tell(resultOf(answer) + (isStopped ? ' before it was stopped' : ''));
    } catch (error) {
      running = null;
      if (run.signal.aborted) {
        close();
        return;
      }
      showState();
      refresh();
      const refused =
        error instanceof RequestError ? error : new RequestError('internal', data(String(error)));
      // A browser takes the focus from what is turned off, so it is given back.
      if (!dialog.el.contains(document.activeElement)) {
        if (refused.code === 'query') query.focus();
        else (session.readOnly ? downloadButton : path)?.focus();
      }
      if (refused.code === 'exists' && to !== null) askToReplace(to);
      else if (refused.code === 'query') refuse(refused.message, refused.span);
      else tell(reasonOf(refused, to === null));
    }
  }

  function askToReplace(to: string): void {
    const name = nameOf(to);
    // The server never replaces it either. So nobody is asked.
    if (session.files.some(({ info }) => info.path === to)) {
      tell(`${name} is open here. Choose another name.`);
      return;
    }
    question = openDialog({
      title: 'Replace the file',
      body: h('p', {}, `${name} exists. Replace it?`),
      actions: [{ label: 'Cancel' }, { label: 'Replace', primary: true, run: () => void write(to, true) }],
      onClose: () => {
        question = null;
      },
    });
  }

  format.addEventListener('change', () => {
    forgetRefusal();
    path.value = path.value.replace(ENDING, `.${format.value}`);
    query.setFormat(formatOf());
    changed();
  });
  for (const control of [missing, asTheyAre, forExcel]) control.addEventListener('change', changed);
  value.addEventListener('input', changed);
  path.addEventListener('input', () => {
    tell(null);
    showState();
  });
  // A press on a button leaves the focus where it is: a field that is left can put a line
  // under it, and the button would move from under the pointer before it is let go.
  dialog.el.addEventListener('mousedown', (event) => {
    if ((event.target as Element).closest('button, label.export-switch')) event.preventDefault();
  });
  // `Ctrl Enter`, or `⌘ Enter`, presses the button of the dialog that writes.
  dialog.el.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter' || !(event.ctrlKey || event.metaKey) || event.isComposing) return;
    if ((event.target as Element).closest('.popover, .dialog') !== dialog.el) return;
    event.preventDefault();
    const main = session.readOnly ? downloadButton : exportButton;
    if (main && !main.disabled) main.click();
  });
  const stops = [
    session.on('count index files', () => {
      showAmount();
      countMoved();
    }),
    // The columns of a table without a query are the fields of the profile.
    session.on('profile', () => {
      if (session.place !== place) return;
      showControls();
      showState();
      if (isTable() && !hasQuery() && place.profile !== asked.profile) refresh(true);
    }),
    // What the dialog speaks of is not on screen any more.
    session.on('filter place files', () => {
      if (!isCurrent()) close();
    }),
  ];
  showControls();
  showAmount();
  showState();
  refresh();
  (session.readOnly ? downloadButton : path)?.focus();
}
