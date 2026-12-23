// Everything around the records: the bars, the sidebar and all that floats.
// Each module fills its own elements and calls the session; they do not know
// one another, except for what is passed here.
import { mountBanners } from './banner.ts';
import { mountDrop } from './drop.ts';
import { mountHelp } from './help.ts';
import { resetLayers, toast } from './layers.ts';
import { mountOpenFiles } from './openfiles.ts';
import { mountRowActions } from './rowactions.ts';
import type { Session } from './session.ts';
import { mountSidebar } from './sidebar.ts';
import { mountStatusBar } from './statusbar.ts';
import { mountTopbar } from './topbar.ts';
import { mountViewbar } from './viewbar.ts';

/** Ends the listeners of an earlier page on the window and the document. */
let mounted: AbortController | null = null;

export function mountPanels(session: Session): void {
  mounted?.abort();
  mounted = new AbortController();
  const { signal } = mounted;
  resetLayers();
  session.on('notice', () => {
    if (session.notice !== null) toast(session.notice);
  });
  mountTopbar(session, signal);
  mountViewbar(session);
  mountSidebar(session);
  const { goTo } = mountStatusBar(session);
  const { open: openFiles } = mountOpenFiles(session);
  mountDrop(session, signal);
  mountBanners(session);
  mountRowActions(session);
  mountHelp(session, { openFiles, goTo }, signal);
}
