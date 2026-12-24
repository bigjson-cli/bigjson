// What the page says about its state: that a list is empty or cannot be opened,
// that the file changed on disk, or that the server is gone.
import type { ClientState } from './client.ts';
import { $, h } from './dom.ts';
import { plural } from './format.ts';
import type { FileId } from './protocol/index.ts';
import type { Session } from './session.ts';

/** How the program is started. The empty screen and the banner name it. */
export const START_COMMAND = 'npx bigjson';

/** A file that goes on growing is told once in so many milliseconds. */
const GROWTH_PAUSE = 10_000;

export function mountBanners(session: Session): void {
  mountDiskBanner(session);
  mountConnectionBanner(session);
  mountNothing(session);
}

/** The file on screen is not what is on disk any more. */
function mountDiskBanner(session: Session): void {
  const banner = h('div.banner.disk', { role: 'alert', hidden: true });
  $('viewport').before(banner);

  function show(): void {
    const { active } = session;
    const what = active?.disk?.what;
    banner.hidden = what !== 'changed' && what !== 'gone';
    if (banner.hidden || !active) banner.replaceChildren();
    else if (what === 'changed') {
      const reload = h('button.btn', { type: 'button', onclick: () => session.reload(active) }, 'Reload');
      banner.replaceChildren(h('span', {}, 'This file changed on disk.'), reload);
    } else {
      banner.replaceChildren(h('span', {}, 'This file was deleted. bigjson still shows what it had open.'));
    }
  }

  session.on('disk files', show);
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
    const said = Number.isNaN(added)
      ? 'Records were added.'
      : `${plural(added, 'record')} ${added === 1 ? 'was' : 'were'} added.`;
    // A file that is not on screen is named.
    session.tell(file === session.active ? said : `${file.info.name}: ${said}`);
    lately.set(id, 0);
    setTimeout(() => {
      const more = lately.get(id);
      lately.delete(id);
      if (more !== 0 && more !== undefined) grew(id, more);
    }, GROWTH_PAUSE);
  }
}

/** PowerShell reads each of these as a quote, so none of them may stand between quotes. */
const CURLY = /[\u2018-\u201f]/;

/**
 * A path as one word of the command line; `null` when no quoting is safe. The
 * command is pasted into a shell that the page does not know, and a file name can
 * be hostile: what cannot be written safely everywhere is left out.
 */
export function quoted(path: string): string | null {
  if (/\p{Cc}/u.test(path)) return null;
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

/** The command that starts bigjson with the open files, the one on screen first. */
function startCommand(session: Session): string {
  const { active, files } = session;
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
    if (state === 'reconnecting') banner.replaceChildren('Connecting again…');
    else if (state === 'stopped') {
      banner.replaceChildren(
        h('strong', {}, 'bigjson stopped.'),
        h('span', {}, 'Start it again: ', h('code', {}, startCommand(session))),
      );
    } else banner.replaceChildren();
  }

  session.client.onState(show);
  show(session.client.state);
}

function mountNothing(session: Session): void {
  const viewport = $('viewport');
  const message = h('div.nothing', { hidden: true });

  /** The message stands where the records would be, when there are none. */
  function showNothing(): void {
    const { place } = session;
    const reason = place ? session.view.nothing : null;
    const text = place && reason ? reasonText(session, reason) : '';
    message.textContent = text;
    message.hidden = text === '';
    // The data view may have replaced all that was in the viewport.
    if (text !== '' && !message.isConnected) viewport.append(message);
  }

  session.on('frame place files', showNothing);
}

function reasonText(session: Session, reason: 'empty' | 'failed'): string {
  const { place } = session;
  if (!place) return '';
  if (reason === 'failed') {
    // A fault of the page is not told to the user.
    return place.failed && place.failed.code !== 'bad_request' ? place.failed.message : '';
  }
  if (place.windows?.view.kind === 'object') return 'This object has no members.';
  return place.path.length === 0 ? 'This file has no records.' : 'This list is empty.';
}
