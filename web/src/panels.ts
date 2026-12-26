// Everything around the records: the bars, the sidebar and all that floats.
// Each module fills its own elements and calls the session; they do not know
// one another, except for what is passed here.
import { mountBanners } from './banner.ts';
import { mountExport } from './bulk.ts';
import { makeDrawers } from './drawers.ts';
import { mountDrop } from './drop.ts';
import { mountFilterBar, showNotices } from './filterbar.ts';
import { mountHelp } from './help.ts';
import { mountIndexes } from './indexpanel.ts';
import { resetLayers, toast } from './layers.ts';
import { mountOpenFiles } from './openfiles.ts';
import { mountRowActions } from './rowactions.ts';
import type { Session } from './session.ts';
import { mountSessions } from './sessionspanel.ts';
import { mountSidebar } from './sidebar.ts';
import { mountStageBar } from './stagebar.ts';
import { mountStagesPanel } from './stagespanel.ts';
import { mountStatusBar } from './statusbar.ts';
import { mountStorage } from './storagepanel.ts';
import { mountSuggestBar } from './suggestbar.ts';
import { mountTopbar } from './topbar.ts';
import { mountViewbar } from './viewbar.ts';

/** Ends the listeners of an earlier page on the window and the document. */
let mounted: AbortController | null = null;

export function mountPanels(session: Session): void {
  mounted?.abort();
  mounted = new AbortController();
  const { signal } = mounted;
  resetLayers();
  // First of the listeners: the filter bar keeps the reason of a refused filter to itself.
  showNotices(session, toast);
  // The top bar stays the first of the panels: the sidebar relies on it when the last file
  // is closed. So these look for what is mounted further down only when they are called.
  const openSessions = () => sessions.open();
  const openIndexes = () => indexes.open();
  const addIndexes = (fields: readonly string[]) => indexes.add(fields);
  mountTopbar(session, { openSessions }, signal);
  mountViewbar(session);
  mountFilterBar(session, signal);
  mountStageBar(session, signal);
  mountSuggestBar(session);
  mountExport(session);
  mountSidebar(session, { openIndexes });
  const { focus: focusStages } = mountStagesPanel(session);
  const { goTo } = mountStatusBar(session, { openIndexes, addIndexes });
  const { open: openFiles } = mountOpenFiles(session);
  mountDrop(session, signal);
  mountBanners(session);
  mountRowActions(session);
  const storage = mountStorage(session);
  const openStorage = () => storage.open();
  const sessions = mountSessions(session, { openStorage }, signal);
  const drawers = makeDrawers();
  const indexes = mountIndexes(session, { openStorage, saveAs: () => sessions.saveAs(), drawers });
  const nextStage = () => void session.stages.next();
  mountHelp(session, { openFiles, goTo, openSessions, openIndexes, nextStage, focusStages }, signal);
}
