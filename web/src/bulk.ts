// "Export matching records": the button beside the filter, and its dialog. What is
// written, and where to, only the server decides.
import { RequestError } from './client.ts';
import { $, h } from './dom.ts';
import type { Place } from './files.ts';
import { formatCount, plural } from './format.ts';
import { type Dialog, openDialog } from './layers.ts';
import { suggestedName } from './paths.ts';
import type { ExportAnswer, FileKind, OpenFile } from './protocol/index.ts';
import type { Session } from './session.ts';
import { labelOf, wayTo } from './stages.ts';

/** The last part of a path, with either separator. */
const nameOf = (path: string) => path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1);

/** Beside the file. A copy lies in a folder of the program, so for that it is only a name. */
function suggestedPath({ path, name }: OpenFile): string {
  const own = nameOf(path);
  const folder = own === name ? path.slice(0, path.length - own.length) : '';
  return `${folder}${suggestedName(name)}`;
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

/** The browser saves it: the server says so with the file. */
function startDownload(id: string): void {
  const link = h('a', { href: `/download/${encodeURIComponent(id)}`, download: '', hidden: true });
  document.body.append(link);
  link.click();
  link.remove();
}

function resultOf(answer: ExportAnswer): string {
  const where = 'path' in answer ? ` to ${answer.path}` : '';
  const leftOut = answer.skipped > 0 ? `, ${plural(answer.skipped, 'broken record')} left out` : '';
  return `Exported ${plural(answer.records, 'record')}${where}${leftOut}`;
}

/** The dialog "Export matching records", and its button `#bulk-edit`. */
export function mountExport(session: Session): { open(): void } {
  const button = $('bulk-edit') as HTMLButtonElement;
  const canExport = () => Boolean(session.place?.filter && session.place.count?.matched);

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
  const filter = place.filter?.text ?? '';
  /** The way to the stage: `All records › errors › pay`. */
  const stage = [
    'All records',
    ...wayTo(place.stages, place.stage).map((one) => labelOf(place.stages, one)),
  ].join(' › ');
  const { windows } = place;
  const path = h('input.text-input.mono', {
    value: suggestedPath(place.file.info),
    ...{ autocomplete: 'off', spellcheck: false },
  });
  const format = h(
    'select.text-input',
    {},
    h('option', { value: 'jsonl' }, 'JSONL, one record per line'),
    h('option', { value: 'json' }, 'JSON array'),
  );
  const amount = h('p.affected');
  const broken = h('p.form-note', { hidden: true });
  const state = h('p.form-note', { role: 'status' });
  const problem = h('p.dialog-error', { role: 'alert', hidden: true });
  /** Of the export that runs. */
  let running: AbortController | null = null;
  let isClosed = false;
  /** Whether a file may be replaced. */
  let question: Dialog | null = null;

  /**
   * What the dialog speaks of is what an export would write. The same filter in a view
   * that was opened again is another one: the file may have changed.
   */
  const isCurrent = () => !isClosed && session.place === place && place.windows === windows;

  const field = (label: string, control: HTMLElement) => h('label', {}, h('span', {}, label), control);
  const body = h(
    'div.form',
    {},
    place.stage !== null ? h('p.where-line.stage-line', {}, 'In ', h('strong', {}, stage)) : null,
    filter ? h('p.where-line', {}, 'Where ', h('code', {}, filter)) : null,
    session.readOnly ? null : field('Write to', path),
    field('Format', format),
    ...[amount, broken, state, problem],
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
    title: 'Export matching records',
    body,
    actions: [{ label: 'Cancel', run: cancel }, download, ...(session.readOnly ? [] : [toPath])],
    onClose: () => {
      isClosed = true;
      for (const stop of stops) stop();
      running?.abort();
    },
  });
  const [cancelButton, downloadButton, exportButton] = dialog.buttons;

  function showAmount(): void {
    const { count } = place;
    if (!count) return;
    const isWhole = count.done;
    amount.textContent = `${plural(count.matched, 'record')} to export${isWhole ? '' : ' so far'}`;
    const isLeftOut = format.value === 'json' && (!isWhole || count.broken > 0);
    broken.hidden = !isLeftOut;
    const verb = count.broken === 1 ? 'record is' : 'records are';
    const text = isWhole
      ? `${formatCount(count.broken)} broken ${verb} left out`
      : 'Broken records are left out';
    broken.textContent = isLeftOut ? text : '';
  }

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
    path.disabled = isRunning;
    format.disabled = isRunning;
    if (downloadButton) downloadButton.disabled = isRunning;
    if (exportButton) exportButton.disabled = isRunning || path.value.trim() === '';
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
    const run = new AbortController();
    running = run;
    tell(null);
    showState();
    const fields = {
      format: format.value as FileKind,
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
      const refused = error instanceof RequestError ? error : new RequestError('internal', String(error));
      if (refused.code === 'exists' && to !== null) askToReplace(to);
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
    path.value = path.value.replace(/\.jsonl?$/i, `.${format.value}`);
    tell(null);
    showAmount();
  });
  path.addEventListener('input', () => {
    tell(null);
    showState();
  });
  const stops = [
    session.on('count', showAmount),
    // What the dialog speaks of is not on screen any more.
    session.on('filter place files', () => {
      if (!isCurrent()) close();
    }),
  ];
  showAmount();
  showState();
  (session.readOnly ? downloadButton : path)?.focus();
}
