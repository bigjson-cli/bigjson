// The top bar, the title of the tab, the empty screen, and whether the sidebar
// is open.
import { START_COMMAND } from './banner.ts';
import { allInView } from './chosen.ts';
import { $, keyLabel } from './dom.ts';
import { h, say, sayAs } from './doors.ts';
import type { SessionInfo } from './protocol/index.ts';
import type { Session } from './session.ts';
import { lastUsed, STATES, switchTo } from './sessionspanel.ts';
import { data, type Text } from './text.ts';
import * as filesInView from './texts/files_in_view.ts';
import * as topBar from './texts/top_bar.ts';

/** The empty screen offers so many sessions, the ones used last. */
const GO_ON = 5;

/** Below this width the sidebar lies over the records. */
export const NARROW = '(max-width: 900px)';

export type TopbarActions = { openSessions(): void };

/**
 * The list on the empty screen: the sessions to go on with. Without a session, and
 * only while the screen is shown.
 */
function mountGoOn(session: Session, to: TopbarActions): void {
  const empty = $('empty');
  const big = empty.querySelector('.big') as HTMLElement;
  const bigText = big.textContent;
  const goOn = $('go-on');
  const all = h('button', { type: 'button', onclick: () => to.openSessions() }, topBar.allSessions);
  const rows = new Map<string, HTMLButtonElement>();
  let asked = 0;

  function row({ id }: SessionInfo): HTMLButtonElement {
    const known = rows.get(id);
    if (known) return known;
    const made = h('button', { type: 'button' }, h('span.name'), h('span.count'), h('span.used'));
    rows.set(id, made);
    return made;
  }

  function show(sessions: readonly SessionInfo[]): void {
    const some = sessions.slice(0, GO_ON);
    goOn.hidden = some.length === 0;
    if (some.length === 0) {
      goOn.replaceChildren();
      return;
    }
    const buttons = some.map((info) => {
      const button = row(info);
      const [name, count, used] = button.children as unknown as [HTMLElement, HTMLElement, HTMLElement];
      say(name, data(info.name));
      say(count, topBar.sessionFiles(info.files));
      // The words for the times and the states are those of the list of sessions.
      say(used, data(lastUsed(info.usedAt)));
      button.disabled = info.state === 'elsewhere' || info.state === 'damaged';
      const state = STATES[info.state];
      sayAs(button, 'title', state === '' ? data(info.name) : topBar.sessionState(info.name, state));
      button.onclick = () => void switchTo(session, info);
      return button;
    });
    const wanted = [h('h2', {}, topBar.goOnWith), ...buttons, all];
    // Rows are changed, never made again, so that the focus stays on one.
    wanted.forEach((each, index) => {
      const at = goOn.children[index];
      if (index === 0 && at?.tagName === 'H2') return;
      if (at !== each) goOn.insertBefore(each, at ?? null);
    });
    while (goOn.children.length > wanted.length) goOn.lastElementChild?.remove();
  }

  async function refresh(): Promise<void> {
    const { saved, files, client } = session;
    // The line that says what this is: it depends on the session.
    say(
      big,
      !saved
        ? data(bigText ?? '') // the words of the page as it came
        : saved.missing.length > 0
          ? topBar.noneOpened
          : topBar.noFiles(saved.name),
    );
    if (saved || files.length > 0 || empty.hidden || client.state !== 'open') {
      asked += 1;
      goOn.hidden = true;
      return;
    }
    asked += 1;
    const own = asked;
    const sessions = await session.sessions().then(
      (answer) => answer.sessions,
      () => [],
    );
    if (own === asked) show(sessions);
  }

  // After the one that shows the empty screen.
  session.on('files session connection look', () => void refresh());
}

/** What the title says of several files in view. */
const namesOf = ({ chosen, listed, inView }: Session): Text =>
  allInView(chosen, listed) === true
    ? filesInView.allTitle(inView.length)
    : filesInView.filesTitle(inView.length);

export function mountTopbar(session: Session, to: TopbarActions, signal: AbortSignal): void {
  const main = $('main');
  const content = $('content');
  const empty = $('empty');
  const toggle = $('toggle-side');
  const dir = $('file-dir');
  const name = $('file-name');
  const format = $('file-format');
  const whole = name.parentElement as HTMLElement;

  function showFile(): void {
    // Before `hello` nobody knows whether a file is open.
    if (!session.client.hello) return;
    const info = session.active?.info;
    document.body.classList.toggle('no-file', !info);
    content.hidden = !info;
    empty.hidden = Boolean(info);
    // What `document.title` writes, through a door.
    const title =
      document.querySelector('title') ?? document.head.appendChild(document.createElement('title'));
    // not a text: the name of the product
    const product = data('bigjson');
    const { inView } = session;
    const several = inView.length > 1 ? namesOf(session) : null;
    say(title, info ? topBar.tabTitle(several ?? info.name) : product);
    // A copy has another name than the file on disk, so the folder is cut at the separator.
    const path = several ? '' : (info?.path ?? '');
    say(dir, data(path.slice(0, Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1)));
    say(name, several ?? data(info?.name ?? ''));
    // It is cut when there is no room. Of several files it has the names, one in each line.
    sayAs(whole, 'title', data(several ? inView.map((file) => file.info.name).join('\n') : path));
    say(format, data(several ? '' : (info?.kind.toUpperCase() ?? '')));
    format.hidden = several !== null;
  }

  function setSidebar(open: boolean): void {
    main.classList.toggle('no-side', !open);
    toggle.setAttribute('aria-expanded', String(open));
  }

  toggle.onclick = () => setSidebar(main.classList.contains('no-side'));
  const narrow = matchMedia(NARROW);
  narrow.addEventListener('change', (event) => setSidebar(!event.matches), { signal });
  setSidebar(!narrow.matches);
  $('files').addEventListener('click', (event) => {
    // A file was chosen alone. Who adds one goes on in the list.
    const isMore = event.shiftKey || event.ctrlKey || event.metaKey;
    // not a text: a selector
    const isFile = (event.target as Element).closest('.file .open') !== null;
    if (isFile && !isMore && matchMedia(NARROW).matches) setSidebar(false);
  });

  $('toggle-theme').onclick = () => session.setTheme(session.theme === 'dark' ? 'light' : 'dark');
  // Not a text of this package: the names of the keys, which `keyLabel` of `dom.ts` puts together.
  say($('open-key'), data(keyLabel('O')));
  // not a text: a command, the same in every language
  say($('empty-command'), data(`${START_COMMAND} big.jsonl`));
  session.on('files look place', showFile);
  mountGoOn(session, to);
}
