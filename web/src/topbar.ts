// The top bar, the title of the tab, the empty screen, and whether the sidebar
// is open.
import { START_COMMAND } from './banner.ts';
import { $, keyLabel } from './dom.ts';
import type { Session } from './session.ts';

/** Below this width the sidebar lies over the records. */
export const NARROW = '(max-width: 900px)';

export type TopbarActions = { openSessions(): void };

export function mountTopbar(session: Session, _to: TopbarActions, signal: AbortSignal): void {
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
    document.title = info ? `${info.name} · bigjson` : 'bigjson';
    // A copy has another name than the file on disk, so the folder is cut at the separator.
    const path = info?.path ?? '';
    dir.textContent = path.slice(0, Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1);
    name.textContent = info?.name ?? '';
    whole.title = path; // it is cut when there is no room
    format.textContent = info?.kind.toUpperCase() ?? '';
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
    if ((event.target as Element).closest('.open') && matchMedia(NARROW).matches) setSidebar(false);
  });

  $('toggle-theme').onclick = () => session.setTheme(session.theme === 'dark' ? 'light' : 'dark');
  $('open-key').textContent = keyLabel('O');
  $('empty-command').textContent = `${START_COMMAND} big.jsonl`;
  session.on('files look place', showFile);
}
