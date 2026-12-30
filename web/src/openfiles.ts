// The Open dialog: a file browser served by bigjson.

import { RequestError } from './client.ts';
import { $, icon } from './dom.ts';
import { h, openDialog, say } from './doors.ts';
import { formatBytes } from './format.ts';
import { arrowKeys } from './layers.ts';
import type { FsEntry, RecentFile } from './protocol/index.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as pending from './texts/pending.ts';
import * as texts from './texts/sidebar.ts';

/** How many completions of a path are offered. */
const COMPLETIONS = 20;
/** How many recent files the dialog shows. */
const RECENT = 4;
/** What the list of files can show. */
const KINDS: [string, Text][] = [
  ['json', texts.jsonFiles],
  ['all', texts.allFiles],
];

/** One file is picked for something else than opening it. Rejects with the reason it cannot be. */
type Choose = (path: string) => Promise<void>;

/** The Open dialog that picks one file, from the folder of `from` on. */
export function pickFile(session: Session, from: string, choose: Choose): void {
  showBrowser(session, () => {}, { from: parentOf(from), choose });
}

export interface OpenFiles {
  /** Shows the Open dialog. */
  open(): void;
}

// A path comes from the server, so it can be one of Windows.
const separatorOf = (path: string): string => (path.includes('\\') && !path.includes('/') ? '\\' : '/');

export const join = (folder: string, name: string): string =>
  folder.endsWith(separatorOf(folder)) ? folder + name : `${folder}${separatorOf(folder)}${name}`;

const withSeparator = (folder: string): string => join(folder, '');

/** The path without its last part. The root keeps its separator. */
export function parentOf(path: string): string {
  const separator = separatorOf(path);
  const parent = path.slice(0, path.lastIndexOf(separator));
  return parent === '' || parent.endsWith(':') ? parent + separator : parent;
}

/** The folders from the root to a folder, each with its name and its path. */
function stepsTo(folder: string): [string, string][] {
  const separator = separatorOf(folder);
  const parts = folder.split(separator).filter(Boolean);
  let root = '/';
  // A network folder of Windows starts with `\\server\share`, which is one step.
  if (folder.startsWith('\\\\')) root = `\\\\${parts.splice(0, 2).join('\\')}`;
  else if (separator === '\\') root = `${parts.shift() ?? ''}\\`;
  const steps: [string, string][] = [[root, root]];
  for (const part of parts) steps.push([part, join(steps.at(-1)?.[1] ?? root, part)]);
  return steps;
}

const DATE = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });

export function mountOpenFiles(session: Session): OpenFiles {
  let isShown = false;

  function open(): void {
    if (isShown) return;
    isShown = true;
    showBrowser(session, () => {
      isShown = false;
    });
  }

  for (const id of ['open-files', 'add-file', 'empty-open']) $(id).onclick = open;

  // A folder on the command line opens the dialog there, once.
  let hasOpenedFolder = false;
  const openFolder = () => {
    if (hasOpenedFolder || session.openDialog === null) return;
    hasOpenedFolder = true;
    open();
  };
  session.client.onState(openFolder);
  openFolder();
  return { open };
}

/** Starts at a root: `/`, `C:\` or `\\server`. */
const ABSOLUTE = /^(?:\/|[a-z]:[\\/]|\\\\)/i;

/** One showing of the dialog. It starts fresh every time. */
function showBrowser(session: Session, closed: () => void, pick?: { from: string; choose: Choose }): void {
  const { client } = session;
  const chosen = new Set<string>();
  /** The folder that is listed; empty before the first answer. */
  let folder = '';
  /** What this page has written into the path field, until the user changes it. */
  let written = '';
  let entries: FsEntry[] = [];
  let all = false;
  let listed = 0;
  let completed = 0;
  let isOpening = false;
  let isClosed = false;
  /** All files of the listed folder, also those that the switch leaves out. */
  let everything: { folder: string; entries: Promise<FsEntry[]> } | null = null;

  /** A file of the listed folder that only "All files" shows. */
  function hiddenFile(name: string): Promise<FsEntry | undefined> {
    if (everything?.folder !== folder) {
      const answer = client.request('fs.list', { path: folder, all: true });
      everything = {
        folder,
        entries: answer.then(
          ({ entries }) => entries,
          () => [],
        ),
      };
    }
    return everything.entries.then((all) =>
      all.find((entry) => entry.name === name && entry.kind === 'file'),
    );
  }

  const input = h('input.text-input.mono', {
    'aria-label': pending.path,
    autocomplete: 'off',
    spellcheck: false,
    autofocus: true,
  });
  input.setAttribute('list', 'path-options');
  const options = h('datalist', { id: 'path-options' });
  const crumbs = h('nav.crumbs', { 'aria-label': texts.folder });
  const list = h('div.browser-list', {
    role: 'listbox',
    'aria-multiselectable': 'true',
    'aria-label': texts.files,
  });
  const kinds = h(
    'select.text-input',
    { 'aria-label': texts.whichFiles },
    ...KINDS.map(([value, label]) => h('option', { value: data(value) }, label)),
  );
  const recent = h('div.browser-recent', {}, h('h3', {}, texts.recent));
  const error = h('p.dialog-error', { role: 'alert', hidden: true });

  function tell(messages: Text[]): void {
    error.replaceChildren(...messages.map((message) => h('span', {}, message, h('br'))));
    error.hidden = messages.length === 0;
  }

  function showButton(): void {
    const button = dialog.buttons[1] as HTMLButtonElement;
    button.disabled = chosen.size === 0 || isOpening;
    say(button, chosen.size > 1 ? texts.openCount(chosen.size) : texts.openFile);
  }

  /** Selects a file; when one is picked, it takes the place of the other. */
  function add(path: string): void {
    if (pick) chosen.clear();
    chosen.add(path);
  }

  /** A row is changed in place, so that a double click reaches it. */
  function mark(row: Element, path: string): void {
    const isChosen = chosen.has(path);
    row.setAttribute('aria-selected', String(isChosen));
    row.querySelector('.i')?.replaceWith(icon(isChosen ? 'check' : 'file'));
  }

  function markAll(): void {
    for (const row of list.querySelectorAll<HTMLElement>('[data-file]')) {
      mark(row, join(folder, row.dataset.file ?? ''));
    }
    showButton();
  }

  function rowOf(entry: FsEntry): HTMLElement {
    const path = join(folder, entry.name);
    const attributes = { type: 'button', role: 'option', 'aria-selected': 'false' };
    if (entry.kind === 'folder') {
      return h(
        'button.browser-row',
        { ...attributes, onclick: () => show(path) },
        icon('folder'),
        h('span.text', {}, data(entry.name)),
        h('span'),
        h('span'),
      );
    }
    const row = h(
      'button.browser-row',
      attributes,
      icon('file'),
      h('span.text', {}, data(entry.name)),
      h('span.hint', {}, data(entry.size === null ? '' : formatBytes(entry.size))),
      h('span.hint', {}, data(entry.mtime === null ? '' : DATE.format(entry.mtime))),
    );
    row.dataset.file = entry.name;
    row.onclick = () => {
      if (!chosen.delete(path)) add(path);
      markAll();
    };
    row.ondblclick = () => {
      add(path);
      openChosen();
    };
    mark(row, path);
    return row;
  }

  function render(cut: boolean): void {
    crumbs.replaceChildren(
      ...stepsTo(folder).flatMap(([label, path], index, steps) => {
        const button = h('button', { type: 'button', onclick: () => show(path) }, data(label));
        const separator = separatorOf(folder);
        // A root such as `/` or `C:\` ends with the separator already.
        const before = steps[index - 1]?.[0];
        return before === undefined || before.endsWith(separator)
          ? [button]
          : [h('span', {}, data(separator)), button];
      }),
    );
    // Of a long path the folder itself is shown, and not the way to it.
    const last = crumbs.lastElementChild;
    if (last) crumbs.scrollLeft += last.getBoundingClientRect().left - crumbs.getBoundingClientRect().left;
    list.replaceChildren(...entries.map(rowOf));
    if (cut) list.append(h('p.browser-note', {}, texts.firstEntries(entries.length)));
    showButton();
  }

  /** Lists a folder. `false`: it cannot be listed, or a newer request has taken over. */
  async function load(path: string): Promise<boolean | RequestError> {
    listed += 1;
    const request = listed;
    try {
      const answer = await client.request('fs.list', { path, all });
      if (request !== listed || isClosed) return false;
      folder = answer.path;
      entries = answer.entries;
      render(answer.cut);
      return true;
    } catch (failure) {
      return request === listed && !isClosed && failure instanceof RequestError ? failure : false;
    }
  }

  /** Goes to a folder by a click: the path field follows. */
  async function show(path: string): Promise<void> {
    const before = input.value;
    const result = await load(path);
    if (result === true) {
      // What was typed since then is newer.
      if (input.value === before) {
        written = withSeparator(folder);
        input.value = written;
      }
      tell([]);
    } else if (result && result.code !== 'bad_request') tell([result.message]);
  }

  /** Shows what the typed path names: a folder, or a file in its folder. */
  async function follow(typed: string): Promise<void> {
    const separator = separatorOf(typed);
    const at = typed.lastIndexOf(separator);
    if (at < 0) return;
    const inside = parentOf(typed);
    const name = typed.slice(at + 1);
    if (inside !== folder && (await load(inside)) !== true) return;
    if (input.value !== typed || name === '') return;
    let entry = entries.find((known) => known.name === name);
    if (!entry && !all) {
      // A full path selects its file, whatever the switch says.
      entry = await hiddenFile(name);
      if (input.value !== typed) return;
      if (entry) {
        entries = [...entries, entry];
        render(false);
      }
    }
    if (entry?.kind === 'folder') await load(join(folder, name));
    if (entry?.kind !== 'file') return;
    add(join(folder, name));
    markAll();
  }

  async function complete(prefix: string): Promise<void> {
    completed += 1;
    const request = completed;
    const paths = prefix
      ? await client.request('fs.complete', { prefix }).then(
          (answer) => answer.paths,
          () => [],
        )
      : [];
    if (request !== completed) return;
    options.replaceChildren(
      ...paths.slice(0, COMPLETIONS).map((value) => h('option', { value: data(value) })),
    );
  }

  async function openChosen(): Promise<void> {
    if (isOpening || chosen.size === 0) return;
    isOpening = true;
    showButton();
    tell([]);
    if (pick) {
      const [path = ''] = chosen;
      try {
        await pick.choose(path);
        dialog.close();
      } catch (failure) {
        const message = failure instanceof RequestError ? failure.message : data(String(failure));
        if (isClosed) session.tell(message);
        else tell([message]);
      }
      isOpening = false;
      if (!isClosed) showButton();
      return;
    }
    const errors = (await session.openFiles([...chosen])).filter(
      // A fault of the page is not told to the user.
      ({ error: { code } }) => code !== 'bad_request',
    );
    isOpening = false;
    if (errors.length === 0) {
      dialog.close();
      return;
    }
    if (isClosed) {
      for (const { error: failure } of errors) session.tell(failure.message);
      return;
    }
    chosen.clear();
    for (const { path } of errors) chosen.add(path);
    markAll();
    tell(errors.map(({ error: failure }) => failure.message));
  }

  async function listRecent(): Promise<void> {
    const files: RecentFile[] = await client.request('fs.recent', {}).then(
      (answer) => answer.files,
      () => [],
    );
    recent.append(
      ...files.slice(0, RECENT).map((file) => {
        const select = async () => {
          chosen.clear();
          add(file.path);
          await show(parentOf(file.path));
          markAll();
        };
        return h(
          'button.item',
          { type: 'button', title: data(file.path), onclick: select },
          h('span.text', {}, data(file.name)),
          file.size === null ? null : h('span.hint', {}, data(formatBytes(file.size))),
        );
      }),
    );
  }

  input.oninput = () => {
    // A whole path that is put behind the folder, all at once, is meant alone. The
    // folder can appear just before a paste.
    const added = written && input.value.startsWith(written) ? input.value.slice(written.length) : '';
    if (added.length > 1 && ABSOLUTE.test(added)) input.value = added;
    written = '';
    // What was selected does not stand for another path: `Enter` must not open it.
    if (chosen.size > 0) {
      chosen.clear();
      markAll();
    }
    complete(input.value);
    follow(input.value);
  };
  kinds.onchange = () => {
    all = kinds.value === 'all';
    load(folder);
  };
  arrowKeys(list);
  const dialog = openDialog({
    title: texts.openTitle,
    cls: 'browser',
    body: h(
      'div.browser-body',
      {},
      input,
      options,
      h(
        'div.browser-main',
        {},
        recent,
        h('div.browser-pane', {}, h('div.browser-bar', {}, crumbs, h('span.grow'), kinds), list),
      ),
      error,
    ),
    actions: [
      { label: common.cancel },
      {
        label: texts.openFile,
        primary: true,
        run: () => {
          openChosen();
          return false;
        },
      },
    ],
    onClose: () => {
      isClosed = true;
      closed();
    },
  });
  showButton();
  input.focus();
  if (pick) {
    // The folder of the file can be gone with it: then where the command line starts.
    void show(pick.from).then(() => {
      // Unless the user has typed another path meanwhile: that list is on its way.
      if (folder === '' && listed === 1 && !isClosed) void show(session.openDialog ?? '');
    });
  } else void show(session.openDialog ?? '');
  listRecent();
}
