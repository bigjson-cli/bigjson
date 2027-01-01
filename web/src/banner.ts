// What the page says about its state: that a list is empty or cannot be opened,
// that the file changed on disk, or that the server is gone.
import { type ClientState, messageOf } from './client.ts';
import { $, h, icon, say } from './dom.ts';
import type { FileTab } from './files.ts';
import { openDialog } from './layers.ts';
import type { FileId, MendHow, MissingFile } from './protocol/index.ts';
import { reloadFile, shownName } from './saveas.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as banners from './texts/banners.ts';
import * as common from './texts/common.ts';
import * as editing from './texts/editing.ts';
import * as pending from './texts/pending.ts';
import * as terminal from './texts/terminal.ts';

/** How the program is started. The empty screen and the banner name it. */
export const START_COMMAND = 'npx @bigjson/cli'; // not a text: a command, the same in every language

/** A file that goes on growing is told once in so many milliseconds. */
const GROWTH_PAUSE = 10_000;

export function mountBanners(session: Session, saveAs: (reason?: string, file?: FileTab) => void): void {
  mountDiskBanner(session, saveAs);
  mountLateBanner(session);
  mountSinceBanner(session);
  mountHeldBanner(session);
  mountConnectionBanner(session);
  mountNothing(session);
}

const isNews = ({ disk }: FileTab) => disk?.what === 'changed' || disk?.what === 'gone';

/** That of the first row, unless this is so only for another one in view. */
function fileInView({ active, inView, isOneOfSeveral }: Session, isSo: (file: FileTab) => boolean) {
  return (isOneOfSeveral && active && !isSo(active) && inView.find(isSo)) || active;
}

/** The file on screen is not what is on disk any more. */
function mountDiskBanner(session: Session, saveAs: (reason?: string, file?: FileTab) => void): void {
  const banner = h('div.banner.disk', { role: 'alert', hidden: true });
  $('viewport').before(banner);
  const action = (label: Text, onclick: () => void) => h('button.btn', { type: 'button', onclick }, label);
  /** What the banner says. While a save runs or changes come, it stays as it is, with its focus. */
  let said = '';

  function show(): void {
    const { isOneOfSeveral } = session;
    const active = fileInView(session, isNews);
    const what = active?.disk?.what;
    const name = active ? shownName(active.info.name) : '';
    const hasChanges = (active?.pending.count ?? 0) > 0;
    const canSaveAs = active?.disk?.canSaveAs ?? false;
    const now = JSON.stringify([active?.info.id, name, what, hasChanges, canSaveAs, isOneOfSeveral]);
    if (now === said) return;
    said = now;
    const hadFocus = banner.contains(document.activeElement);
    banner.hidden = what !== 'changed' && what !== 'gone';
    if (banner.hidden || !active) {
      banner.replaceChildren();
    } else if (what === 'changed') {
      const { cannotBeApplied } = pending;
      const why = isOneOfSeveral ? pending.barOf(active.info.name, cannotBeApplied) : cannotBeApplied;
      banner.replaceChildren(
        h('span', {}, hasChanges ? why : banners.changed(name)),
        ...(hasChanges
          ? [action(pending.exportChanges, () => void session.changes.exportChanges(active))]
          : []),
        action(banners.reload, () => reloadFile(session, active)),
      );
    } else {
      banner.replaceChildren(
        h('span', {}, banners.deleted(name)),
        ...(canSaveAs ? [action(pending.saveAs, () => saveAs(undefined, active))] : []),
      );
    }
    if (!hadFocus) return;
    const button = banner.querySelector('button');
    if (button) button.focus();
    else session.view.focus();
  }

  session.on('disk files place changes connection', show);
  session.client.on('file.changed', ({ file, what, added }) => {
    // None is new when a half-written last line was completed: that goes without a word.
    if (what === 'grown' && added !== 0) grew(file, added ?? Number.NaN);
  });

  /**
   * The files that were told a short time ago, with the records that came since. Not
   * a number: some were added, and nobody knows how many.
   */
  const lately = new Map<FileId, number>();

  function grew(id: FileId, added: number): void {
    const before = lately.get(id);
    if (before !== undefined) {
      lately.set(id, before + added);
      return;
    }
    const file = session.files.find(({ info }) => info.id === id);
    if (!file) return;
    const said = Number.isNaN(added) ? banners.recordsAddedUnknown : banners.recordsAdded(added);
    // A file that is not on screen is named.
    session.tell(file === session.active ? said : banners.ofFile(file.info.name, said));
    lately.set(id, 0);
    setTimeout(() => {
      const more = lately.get(id);
      lately.delete(id);
      if (more !== 0 && more !== undefined) grew(id, more);
    }, GROWTH_PAUSE);
  }
}

/** Another program goes on writing to the file as it was before the last save. */
function mountLateBanner(session: Session): void {
  const text = h('span');
  const close = h('button.btn', { type: 'button', onclick: hide }, common.close);
  const banner = h('div.banner.late', { role: 'alert', hidden: true }, text, close);
  $('viewport').before(banner);
  /** The files whose banner was closed. It comes again after another save. */
  const closed = new Set<FileTab>();
  /**
   * The names of the files about which it has to be said, until the user closes it. Neither a save
   * nor the end of the file takes one away: what was written to it is lost all the same.
   */
  const lates = new Map<FileTab, string>();
  /** The file that it speaks of, and its name there. */
  let of: FileTab | null = null;
  let said = '';

  function hide(): void {
    if (of) {
      closed.add(of);
      lates.delete(of);
    }
    update();
    session.view.focus();
  }

  function update(): void {
    const { active, files } = session;
    for (const file of files) {
      if (file.late === null) closed.delete(file);
      else if (!closed.has(file)) lates.set(file, file.late);
    }
    const isShown = (file: FileTab) => file === active || !files.includes(file);
    const late = active && lates.has(active) ? active : ([...lates.keys()].find(isShown) ?? null);
    // It is said when it comes, and not again with each event.
    const name = (late && lates.get(late)) ?? '';
    if (late && (late !== of || name !== said)) say(text, pending.lateChanges(shownName(name)));
    of = late;
    said = name;
    banner.hidden = !late;
    if (banner.hidden) return;
    const place = files.length > 0 ? $('viewport') : $('empty').firstElementChild;
    if (place && banner.nextElementSibling !== place) place.before(banner);
  }

  session.on('changes files', update);
}

/**
 * The file on screen was another one when the session was used last (UI reference 15,
 * "Restoring"). A quiet note: nothing has to be done.
 */
function mountSinceBanner(session: Session): void {
  const close = h(
    'button.icon-btn',
    { type: 'button', 'aria-label': common.close, title: common.close, onclick: hide },
    icon('close'),
  );
  const text = h('span', {}, banners.sinceSession);
  const banner = h('div.banner.since', { role: 'status', hidden: true }, text, close);
  $('viewport').before(banner);

  /** The files whose note was closed, in the session that is open. */
  const closed = new Set<string>();
  let of: string | null = null;

  const isOld = (file: FileTab) => {
    const { path } = file.info;
    // What the disk banner says is newer, and asks for something.
    return !isNews(file) && !closed.has(path) && (session.saved?.changed?.includes(path) ?? false);
  };

  function hide(): void {
    const file = fileInView(session, isOld);
    if (file) closed.add(file.info.path);
    update();
    session.view.focus();
  }

  function update(): void {
    const { saved, isOneOfSeveral } = session;
    if ((saved?.id ?? null) !== of) {
      of = saved?.id ?? null;
      closed.clear();
    }
    const file = fileInView(session, isOld);
    banner.hidden = !file || !isOld(file);
    if (!file || banner.hidden) return;
    const { sinceSession } = banners;
    const note = isOneOfSeveral ? pending.barOf(file.info.name, sinceSession) : sinceSession;
    // It is read aloud when it changes.
    if (text.textContent !== note) say(text, note);
  }

  session.on('session files disk place', update);
}

/** Whether a file of the session was not even tried: it waits for a word of the user. */
export const isHeld = ({ why }: MissingFile): boolean => why === 'held' || why === 'link';

/** The files that a request to mend is out for. */
const mending = new WeakMap<Session, Set<string>>();

/**
 * Mends files, each with one request at a time, from wherever it is asked: those that
 * one is out for are left out. `false`: that left nothing to send.
 */
export async function mendOnce(
  session: Session,
  paths: readonly string[],
  how: MendHow,
  path?: string,
): Promise<boolean> {
  const out = mending.get(session) ?? new Set();
  mending.set(session, out);
  const free = paths.filter((each) => !out.has(each));
  if (free.length === 0) return false;
  for (const each of free) out.add(each);
  try {
    await session.mendFiles(free, how, path);
    return true;
  } finally {
    for (const each of free) out.delete(each);
  }
}

/**
 * Files of a session that somebody else made are not opened on sight, nor is one whose link
 * leads out of the project now. The banner
 * stands above the records, or on the empty screen when there are none.
 */
function mountHeldBanner(session: Session): void {
  const text = h('span');
  const show = h('button.btn', { type: 'button', onclick: showThem }, banners.showThem);
  const openAll = h('button.btn', { type: 'button', onclick: () => void open() }, banners.openAll);
  const banner = h('div.banner.held', { role: 'status', hidden: true }, text, show, openAll);

  const held = () => session.saved?.missing.filter(isHeld) ?? [];
  const paths = () => held().map(({ path }) => path);

  function showThem(): void {
    openDialog({
      title: banners.notOpenedTitle,
      body: h('ul.paths', {}, ...paths().map((path) => h('li', {}, data(path)))),
      actions: [{ label: common.close, primary: true }],
    });
  }

  async function open(): Promise<void> {
    openAll.disabled = true;
    try {
      await mendOnce(session, paths(), 'open');
    } catch (error) {
      session.tell(messageOf(error));
    }
    openAll.disabled = false;
  }

  function update(): void {
    const files = held();
    const { length } = files;
    banner.hidden = length === 0;
    if (length === 0) return;
    // Links alone are the reason only in a session of the user's own.
    const isLinks = files.every(({ why }) => why === 'link');
    say(text, isLinks ? banners.linksLeadOut(length) : banners.madeByAnother(length));
    const place = session.files.length > 0 ? $('viewport') : $('empty').firstElementChild;
    if (place && banner.nextElementSibling !== place) place.before(banner);
  }

  session.on('session files', update);
}

/** PowerShell reads each of these as a quote, so none of them may stand between quotes. */
const CURLY = /[\u2018-\u201f]/;

/** A mark of the direction of writing can make a command look like another one. */
const DIRECTION = /[\u202a-\u202e\u2066-\u2069]/;

/**
 * A path as one word of the command line; `null` when no quoting is safe. The
 * command is pasted into a shell that the page does not know, and a file name can
 * be hostile: what cannot be written safely everywhere is left out.
 */
export function quoted(path: string): string | null {
  if (/\p{Cc}/u.test(path) || DIRECTION.test(path)) return null;
  if (/^([A-Za-z]:\\|\\\\)/.test(path)) {
    if (/^[\p{L}\p{N}_./:\\-]+$/u.test(path)) return path;
    // Between double quotes the shells of Windows still read `$`, `` ` ``, `%` and `!`.
    return /[$`%!"]/.test(path) || CURLY.test(path) ? null : `"${path}"`;
  }
  // No backslash here: bare, a POSIX shell would drop it.
  if (/^[\p{L}\p{N}_./:-]+$/u.test(path)) return path;
  // Between single quotes nothing is read. A quote in the name has no escape that
  // a POSIX shell and PowerShell both know.
  return path.includes("'") || CURLY.test(path) ? null : `'${path}'`;
}

/**
 * The name of a session as a word of the command line, or `null`: bare when only
 * plain characters are in it, else between double quotes, which every shell reads.
 */
function quotedName(name: string): string | null {
  if (DIRECTION.test(name)) return null;
  if (/^[\p{L}\p{N}_./:-]+$/u.test(name)) return name;
  return /[\p{Cc}$`%!"\\]/u.test(name) || CURLY.test(name) ? null : `"${name}"`;
}

/**
 * The command that starts bigjson again: with the session, or else with the open
 * files, the one on screen first. `null` when the session cannot be written safely.
 */
export function startCommand(session: Pick<Session, 'active' | 'files' | 'saved'>): string | null {
  const { active, files, saved } = session;
  if (saved) {
    const name = quotedName(saved.name);
    const folder = saved.folder === undefined ? undefined : quoted(saved.folder);
    if (name === null || folder === null) return null;
    const dir = folder === undefined ? [] : [`--session-dir=${folder}`];
    return [START_COMMAND, ...dir, `--session=${name}`].join(' ');
  }
  const paths = [...(active ? [active] : []), ...files.filter((file) => file !== active)]
    // The copy of standard input is gone when bigjson has ended.
    .filter((file) => file.info.input === undefined)
    .map((file) => quoted(file.info.path))
    .filter((path) => path !== null);
  return [START_COMMAND, ...paths].join(' ');
}

function mountConnectionBanner(session: Session): void {
  const banner = h('div.banner.connection', { role: 'alert', hidden: true });
  document.body.append(banner);

  function show(state: ClientState): void {
    banner.hidden = state !== 'reconnecting' && state !== 'stopped';
    if (state === 'reconnecting') banner.replaceChildren(banners.connecting);
    else if (state === 'stopped') {
      const command = startCommand(session);
      banner.replaceChildren(
        h('strong', {}, terminal.serverStopped),
        command === null
          ? h('span', {}, banners.startWithSession)
          : h('span', {}, banners.startAgain, h('code', {}, data(command))),
      );
    } else banner.replaceChildren();
  }

  session.client.onState(show);
  show(session.client.state);
}

function mountNothing(session: Session): void {
  const viewport = $('viewport');
  const said = h('span');
  const insert = h(
    'button.btn',
    { type: 'button', hidden: true, onclick: () => session.editors?.editing.insertAbove(null) },
    editing.insertRecord,
  );
  const message = h('div.nothing', { hidden: true }, said, insert);

  /** The message stands where the records would be, when there are none. */
  function showNothing(): void {
    const { place } = session;
    const reason = place ? session.view.nothing : null;
    const text = place && reason ? reasonText(session, reason) : '';
    say(said, text);
    // Without a record there is no line whose menu could offer it. Of several files nobody knows
    // which one is meant.
    insert.hidden = reason !== 'empty' || session.showsKeys || session.isOneOfSeveral;
    message.hidden = text === '';
    // The data view may have replaced all that was in the viewport.
    if (text !== '' && !message.isConnected) viewport.append(message);
  }

  session.on('frame place files', showNothing);
}

function reasonText(session: Session, reason: 'empty' | 'failed'): Text | '' {
  const { place } = session;
  if (!place) return '';
  if (reason === 'failed') {
    // A fault of the page is not told to the user.
    return place.failed && place.failed.code !== 'bad_request' ? place.failed.message : '';
  }
  if (session.showsKeys) return banners.objectEmpty;
  return place.path.length === 0 ? banners.fileEmpty : banners.listEmpty;
}
