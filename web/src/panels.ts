// Everything around the records: the bars, the sidebar and all that floats.
// Each module fills its own elements and calls the session; they do not know
// one another, except for what is passed here.
import { mountBanners } from './banner.ts';
import { mountExport } from './bulk.ts';
import { mountBulkEdit } from './bulkedit.ts';
import { toast } from './doors.ts';
import { makeDrawers } from './drawers.ts';
import { mountDrop } from './drop.ts';
import { mountEditing } from './editing.ts';
import type { FileTab } from './files.ts';
import { filterLists } from './filterlists.ts';
import { mountFilterPopup } from './filterpopup.ts';
import { filterTree } from './filtertree.ts';
import { mountHelp } from './help.ts';
import { mountIndexes } from './indexpanel.ts';
import { resetLayers } from './layers.ts';
import { mountOpenFiles } from './openfiles.ts';
import { mountPending } from './pending.ts';
import { mountRecordEditor } from './recordeditor.ts';
import { mountRowActions } from './rowactions.ts';
import { mountSaveAs } from './saveas.ts';
import { mountSearchBar } from './searchbar.ts';
import type { Session } from './session.ts';
import { mountSessions } from './sessionspanel.ts';
import { mountSidebar } from './sidebar.ts';
import { mountStageBar } from './stagebar.ts';
import { mountStagesPanel } from './stagespanel.ts';
import { mountStatusBar } from './statusbar.ts';
import { mountStorage } from './storagepanel.ts';
import { told } from './text.ts';
import { mountTopbar } from './topbar.ts';
import { mountViewMenu } from './viewmenu.ts';

/** Ends the listeners of an earlier page on the window and the document. */
let mounted: AbortController | null = null;

export function mountPanels(session: Session): void {
  mounted?.abort();
  mounted = new AbortController();
  const { signal } = mounted;
  resetLayers();
  session.on('notice', () => {
    if (session.notice !== null) toast(told(session.notice));
  });
  // The top bar stays the first of the panels: the sidebar relies on it when the last file
  // is closed. So these look for what is mounted further down only when they are called.
  const openSessions = () => sessions.open();
  const openIndexes = () => indexes.open();
  const addIndexes = (fields: readonly string[]) => indexes.add(fields);
  mountTopbar(session, { openSessions }, signal);
  const popup = mountFilterPopup(session, { tree: filterTree, lists: filterLists });
  const openFilter = (field?: string) => popup.open(field === undefined ? {} : { field });
  mountSearchBar(session, popup);
  mountStageBar(session, signal);
  const exports = mountExport(session);
  const bulk = mountBulkEdit(session);
  mountViewMenu(session, { exportRecords: () => exports.open(), bulkEdit: (what) => bulk.open(what) });
  const drawers = makeDrawers();
  const saveAs = mountSaveAs(session, (file) => editor.hasDraft(file));
  const openSaveAs = (reason?: string, file?: FileTab) => saveAs.open(file, reason);
  const editor = mountRecordEditor(session);
  const editing = mountEditing(session, editor);
  session.attachEditors({ editing, editor });
  const pending = mountPending(session, {
    saveAs: openSaveAs,
    drawers,
    commit: () => editing.commit(),
    hasDraft: (file) => editor.hasDraft(file),
  });
  mountSidebar(session, { openIndexes, openFilter });
  const { focus: focusStages } = mountStagesPanel(session);
  const { goTo } = mountStatusBar(session, { openIndexes, addIndexes });
  const { open: openFiles } = mountOpenFiles(session);
  mountDrop(session, signal);
  mountBanners(session, openSaveAs);
  mountRowActions(session);
  const storage = mountStorage(session);
  const openStorage = () => storage.open();
  const sessions = mountSessions(session, { openStorage }, signal);
  const indexes = mountIndexes(session, { openStorage, saveAs: () => sessions.saveAs(), drawers });
  const nextStage = () => void session.stages.next();
  const save = () => pending.save();
  const others = {
    openFilter: () => openFilter(),
    openSessions,
    openIndexes,
    nextStage,
    focusStages,
    save,
    editing,
  };
  mountHelp(session, { openFiles, goTo, ...others }, signal);
}
