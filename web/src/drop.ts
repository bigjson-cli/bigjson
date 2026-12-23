// Files that are dropped on the page. A browser never tells where such a file
// lives, so bigjson looks for it on the disk; what it does not find can be copied.
import { RequestError } from './client.ts';
import { $, h, icon } from './dom.ts';
import { formatBytes } from './format.ts';
import { type Dialog, openDialog } from './layers.ts';
import { IDENTITY_PART_BYTES } from './limits.ts';
import type { FsLocateAnswer } from './protocol/index.ts';
import type { Session } from './session.ts';

export function mountDrop(session: Session, signal: AbortSignal): void {
  const overlay = $('drop-overlay');
  // `dragenter` and `dragleave` come for every element that the pointer crosses.
  let depth = 0;
  const transfer = (event: Event) => (event as DragEvent).dataTransfer;
  const hasFiles = (event: Event) => transfer(event)?.types.includes('Files') ?? false;
  const stop = () => {
    depth = 0;
    overlay.hidden = true;
  };
  const listen = (type: string, run: (event: Event) => void) =>
    window.addEventListener(
      type,
      (event) => {
        if (!hasFiles(event)) return;
        run(event);
      },
      { signal },
    );

  listen('dragenter', (event) => {
    event.preventDefault();
    depth += 1;
    overlay.hidden = false;
  });
  listen('dragover', (event) => event.preventDefault());
  listen('dragleave', () => {
    depth -= 1;
    if (depth <= 0) stop();
  });
  listen('drop', (event) => {
    event.preventDefault();
    stop();
    const files = [...(transfer(event)?.files ?? [])];
    if (files.length > 0) showDropped(session, files);
  });
}

/** SHA-256 as 64 hex digits. */
async function sha256(part: Blob): Promise<string> {
  const bytes = await crypto.subtle.digest('SHA-256', await part.arrayBuffer());
  return [...new Uint8Array(bytes)].map((byte) => byte.toString(16).padStart(2, '0')).join('');
}

/** The hashes of the start and the end, when the page can make them. */
async function hashes(file: File, part: number): Promise<{ head?: string; tail?: string }> {
  // A page that came over plain HTTP from another address has no `crypto.subtle`.
  if (!globalThis.crypto?.subtle) return {};
  try {
    const head = await sha256(file.slice(0, part));
    const tail = await sha256(file.slice(Math.max(0, file.size - part)));
    return { head, tail };
  } catch {
    return {}; // the file cannot be read; the name and the size can still find it
  }
}

/** The dialog for the files of one drop. */
function showDropped(session: Session, files: File[]): void {
  const { client } = session;
  const closed = new AbortController();
  const rows = files.map((file) => {
    const state = h('div.drop-state', {}, `Locating ${file.name} on disk…`);
    const element = h(
      'div.drop-file',
      {},
      h('div', {}, h('strong', {}, file.name), ' ', h('span.muted', {}, formatBytes(file.size))),
      state,
    );
    return { file, state, element, isOpen: false, hasFocus: false };
  });
  type Row = (typeof rows)[number];
  const dialog: Dialog = openDialog({
    title: files.length === 1 ? 'Opening the dropped file' : `Opening ${files.length} dropped files`,
    cls: 'dropped',
    body: h('div.form', {}, ...rows.map((row) => row.element)),
    actions: [{ label: 'Done' }],
    onClose: () => closed.abort(),
  });

  /** Puts something in the place of what a row says. */
  function say(row: Row, ...parts: (Node | string | null)[]): void {
    const hadFocus = row.hasFocus || row.state.contains(document.activeElement);
    row.state.className = 'drop-state';
    row.state.replaceChildren(...parts.filter((part) => part !== null));
    row.hasFocus = false;
    if (!hadFocus) return;
    // The focus stays with the row. Until it has something to take it, the
    // dialog holds it.
    const next = row.state.querySelector<HTMLElement>('input, button');
    row.hasFocus = !next;
    (next ?? dialog.buttons[0])?.focus();
  }

  async function openPath(row: Row, path: string): Promise<void> {
    say(row, `Opening ${path}…`);
    const [failed] = await session.openFiles([path]);
    if (closed.signal.aborted) {
      if (failed && failed.error.code !== 'bad_request') session.tell(failed.error.message);
      return;
    }
    if (failed) {
      missing(row, failed.error.code === 'bad_request' ? null : failed.error.message);
      return;
    }
    row.isOpen = true;
    say(row, icon('check'), h('span', {}, 'Found: ', h('code', {}, path)));
    row.state.classList.add('ok');
    if (rows.every((other) => other.isOpen)) dialog.close();
  }

  /** The user names the file, or has it copied. */
  function missing(row: Row, reason: string | null): void {
    const input = h('input.text-input.mono', {
      placeholder: 'Paste its full path',
      'aria-label': 'Full path',
      autocomplete: 'off',
      spellcheck: false,
    });
    const openTyped = () => {
      if (input.value.trim() !== '') openPath(row, input.value.trim());
    };
    input.onkeydown = (event: KeyboardEvent) => {
      if (event.key !== 'Enter') return;
      event.preventDefault();
      openTyped();
    };
    say(
      row,
      reason ? h('span.bad', { role: 'alert' }, reason) : null,
      h('span', {}, 'Could not find this file. Browsers do not reveal where a dropped file lives.'),
      h('div.drawer-row', {}, input, h('button.btn', { type: 'button', onclick: openTyped }, 'Open')),
      h(
        'div.drawer-row',
        {},
        h(
          'button.btn',
          { type: 'button', onclick: () => copy(row) },
          `Open a copy (needs ${formatBytes(row.file.size)} free)`,
        ),
      ),
      h('p.form-note', {}, 'Changes go to the copy, not to your file.'),
    );
  }

  async function copy(row: Row): Promise<void> {
    const stopped = new AbortController();
    const signal = AbortSignal.any([stopped.signal, closed.signal]);
    say(
      row,
      h('span', { role: 'status' }, 'Copying…'),
      h('div.drawer-row', {}, h('button.btn', { type: 'button', onclick: () => stopped.abort() }, 'Cancel')),
    );
    try {
      const path = await client.upload(row.file, signal);
      if (!signal.aborted) await openPath(row, path);
    } catch (error) {
      const code = error instanceof RequestError ? error.code : null;
      // A fault of the page is not told to the user. The upload does not go through
      // the client, which logs those of requests, so it is logged here.
      if (code === 'bad_request') console.error(`bigjson: ${(error as Error).message}`);
      if (closed.signal.aborted) return;
      const isSilent = code === 'cancelled' || code === 'bad_request';
      missing(row, isSilent ? null : (error as Error).message);
    }
  }

  /** A match can be wrong: then the path can be typed, or a copy made. */
  function refuse(row: Row, label: string): HTMLButtonElement {
    return h('button.btn', { type: 'button', onclick: () => missing(row, null) }, label);
  }

  function offer(row: Row, { matches, sure }: FsLocateAnswer): Promise<void> | void {
    const [first] = matches;
    if (!first) return missing(row, null);
    if (matches.length > 1) {
      say(
        row,
        h('span', {}, 'Several files fit. Choose one:'),
        ...matches.map(({ path }) =>
          h('button.item.mono', { type: 'button', onclick: () => openPath(row, path) }, path),
        ),
        h('div.drawer-row', {}, refuse(row, 'None of these')),
      );
      return;
    }
    if (sure) return openPath(row, first.path);
    say(
      row,
      h('span', {}, 'Found: ', h('code', {}, first.path)),
      h(
        'div.drawer-row',
        {},
        h('button.btn', { type: 'button', onclick: () => openPath(row, first.path) }, 'Open'),
        refuse(row, 'Not this file'),
      ),
    );
  }

  /** One file after the other, so that they open in the order of the drop. */
  async function locate(): Promise<void> {
    const part = client.hello?.limits.hash ?? IDENTITY_PART_BYTES;
    for (const row of rows) {
      if (closed.signal.aborted) return;
      const { name, size, lastModified: mtime } = row.file;
      const fields = { name, size, mtime, ...(await hashes(row.file, part)) };
      try {
        const answer = await client.request('fs.locate', fields, closed.signal);
        await offer(row, answer);
      } catch (error) {
        if (closed.signal.aborted) return;
        const reason = error instanceof RequestError && error.code !== 'bad_request' ? error.message : null;
        missing(row, reason);
      }
    }
  }

  locate();
}
