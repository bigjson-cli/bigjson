//! Which files, tabs and views there are, and who is told what.
//!
//! # The order of the locks
//!
//! Whoever holds one of these takes only those behind it:
//!
//! 1. what lets one thing happen at a time: `Files::in_one_step`, then `FilePending::steps`,
//!    then the turn for the trees of a session;
//! 2. the turn of a view to go on to a new state, `Filter::turn`. One for each view, and nobody
//!    has two of them;
//! 3. the hub;
//! 4. what is held only for a look or a change of a few values: the pass and the count of a
//!    view, the route of the views with one filter, the state of the changes
//!    (`FilePending::now`), the disk of a file, and the passes. Of these nobody holds two of
//!    one kind. Whoever goes on from the count of another view takes the passes under the
//!    route, so nobody takes a route under the passes.
//!
//! Under the first a thread can read a file and wait for a pass. **Under the others nobody
//! reads a file, tests a record or waits**, and nothing large is dropped there. The threads of
//! the passes take only the last kind, and tell of news without a lock, so whoever waits for a
//! pass under `steps` waits for somebody who needs nothing of him.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bigjson_core::overlay::changes::Applied;
use bigjson_text::{exporting, files};

use super::save::Hinted;
use super::{File, NotOpen, Track, lock, not_open};
use crate::failure::Failure;
use crate::protocol::{
    ContainerPath, ErrorCode, FileId, FilesUpdated, OpenFile, ServerEvent, View as ShownView,
    ViewId,
};
use crate::session::filter::Filter;
use crate::session::tab::{Event, Load, Tab};
use crate::stages::Trees;

/// The most views that one tab may have. The page has one for each container
/// that it has shown, and people do not zoom that often.
const VIEWS_PER_TAB_MAX: usize = 4_096;

#[derive(Default)]
pub(crate) struct Hub {
    /// In the order in which they were opened.
    files: Vec<Arc<File>>,
    tabs: Vec<Arc<Tab>>,
    views: HashMap<ViewId, Arc<View>>,
    /// The stages of the containers that some tab has shown.
    pub trees: Trees,
    /// Paths to which a Save as is just giving a new file: see [`take_path`](Self::take_path).
    taken: Vec<TakenPath>,
    last_taken: u64,
    last_file: u64,
    last_view: u64,
    last_tab: u64,
    /// What went wrong at the start. The first tab takes it.
    pub startup: Vec<Failure>,
    /// How often the list of files was told.
    lists_told: AtomicU64,
    /// The server has stopped: nothing is added any more.
    is_stopped: bool,
    /// How often all files were closed for another session.
    switches: u64,
    /// They are closed, and those of the other session are not open yet. Until then no
    /// page hears of a part of them.
    is_switching: bool,
}

struct TakenPath {
    /// The same file can be saved again before the end of its last save has let go.
    ticket: u64,
    by: FileId,
    path: PathBuf,
}

/// A container on the screen of one tab.
pub(crate) struct View {
    pub id: ViewId,
    pub tab: u64,
    /// The `id` of its `view.open`. A `cancel` with it stops the count.
    pub opened_by: u64,
    pub file: Arc<File>,
    pub track: Arc<Track>,
    /// `None` when it shows all records.
    pub filter: Option<Filter>,
    /// The last `view.hint`, for the next save. It goes with the view.
    pub hinted: Mutex<Hinted>,
}

/// Views that have ended. Dropped, they give their passes back at once, also
/// when a task still holds one of them for a moment. That happens without the
/// lock of the hub.
#[must_use]
pub(crate) struct Ended(Vec<Arc<View>>);

impl Drop for Ended {
    fn drop(&mut self) {
        let filters = self.0.iter().filter_map(|view| view.filter.as_ref());
        filters.for_each(Filter::end);
    }
}

/// What was taken out of the hub. Dropping it can close files, so that happens
/// without the lock.
pub(crate) struct Gone {
    pub file: Arc<File>,
    _views: Ended,
}

/// The same for the end of the server.
pub(super) struct AllGone {
    files: Vec<Arc<File>>,
    _tabs: Vec<Arc<Tab>>,
    _views: Ended,
}

impl AllGone {
    pub fn files(&self) -> &[Arc<File>] {
        &self.files
    }
}

impl Hub {
    // ---------------------------------------------------------------- files

    pub(super) fn new_file_id(&mut self) -> FileId {
        self.last_file += 1;
        FileId(self.last_file)
    }

    pub(super) fn file_at(&self, path: &Path) -> Option<Arc<File>> {
        self.files.iter().find(|file| file.path == path).cloned()
    }

    pub fn file(&self, id: FileId) -> Result<Arc<File>, Failure> {
        let file = self.files.iter().find(|file| file.id == id);
        file.cloned().ok_or_else(|| not_open(NotOpen::File))
    }

    pub fn files(&self) -> &[Arc<File>] {
        &self.files
    }

    /// Keeps a path for the new file that a Save as is about to give this name. Until
    /// [`give_path_back`](Self::give_path_back) nobody else opens or takes it: what was read
    /// there before is gone by then. Gives a ticket for [`let_go_of`](Self::let_go_of). `None`:
    /// another file is open there, or somebody else has the path.
    pub(super) fn take_path(&mut self, path: &Path, by: FileId) -> Option<u64> {
        let is_open = self.files.iter().any(|it| it.path == path && it.id != by);
        if is_open || self.is_taken(path) {
            return None;
        }
        self.last_taken += 1;
        self.taken.push(TakenPath {
            ticket: self.last_taken,
            by,
            path: path.to_owned(),
        });
        Some(self.last_taken)
    }

    pub(super) fn is_taken(&self, path: &Path) -> bool {
        self.taken.iter().any(|taken| taken.path == path)
    }

    /// In the step in which the save of this file is answered: whoever hears of it can open the
    /// new file at once.
    pub(super) fn give_path_back(&mut self, of: FileId) {
        self.taken.retain(|taken| taken.by != of);
    }

    /// At the end of a save, whatever has become of it.
    pub(super) fn let_go_of(&mut self, ticket: u64) {
        self.taken.retain(|taken| taken.ticket != ticket);
    }

    /// The caller has looked whether the path is [taken](Self::is_taken).
    pub(super) fn add_file(&mut self, file: Arc<File>) -> Result<(), Failure> {
        if self.is_stopped {
            return Err(stopped());
        }
        debug_assert!(!self.is_taken(&file.path), "a save has this path");
        self.files.push(file);
        Ok(())
    }

    /// Takes a file out and ends its views.
    pub fn remove_file(&mut self, id: FileId) -> Result<Gone, Failure> {
        let at = self.files.iter().position(|file| file.id == id);
        let file = self
            .files
            .remove(at.ok_or_else(|| not_open(NotOpen::File))?);
        Ok(self.end_file(file, false))
    }

    /// Puts the new state of a file in the place of the old one, whose views
    /// end.
    pub fn replace_file(&mut self, new: Arc<File>) -> Result<Gone, Failure> {
        let old = self.files.iter_mut().find(|file| file.id == new.id);
        let old = old.ok_or_else(|| not_open(NotOpen::File))?;
        let old = std::mem::replace(old, new);
        Ok(self.end_file(old, true))
    }

    /// A step was made: each view of the file with a filter is woken, and goes on to the new
    /// state without the hub. The caller has put that state into the file, and tells the tabs
    /// afterwards.
    pub(super) fn follow_change(&mut self, file: &Arc<File>, _applied: &Applied) {
        let now = file.pending_now();
        // After "Discard all" the list is empty, and the step before can be taken back and not
        // forward. So it is when the only change was reverted, which comes to the same.
        let is_settled = now.count == 0 && now.is_undoable && !now.is_redoable;
        let filters = self.views_of(file).filter_map(|view| view.filter.as_ref());
        filters.for_each(|filter| filter.note_step(&now, is_settled));
    }

    /// The same after a save: the bytes of the old state are still there, so its exports go
    /// on to their end, with their passes and the index that they wait for. The views end, as
    /// after a reload. [`Files::let_go_of_saved`](super::Files::let_go_of_saved) follows
    /// without the lock.
    ///
    /// # Errors
    ///
    /// `not_open`.
    pub fn replace_saved(&mut self, new: Arc<File>) -> Result<Gone, Failure> {
        let old = self.files.iter_mut().find(|file| file.id == new.id);
        let old = old.ok_or_else(|| not_open(NotOpen::File))?;
        let old = std::mem::replace(old, new);
        // Nothing new is opened on it. The work on its containers ends with the last one who
        // holds them.
        old.is_closed.store(true, Ordering::Release);
        Ok(self.end_views(old))
    }

    fn end_file(&mut self, file: Arc<File>, is_read_again: bool) -> Gone {
        file.close();
        if !is_read_again {
            self.trees.forget(file.id);
        }
        for tab in &self.tabs {
            tab.end_file(file.id, is_read_again);
        }
        self.end_views(file)
    }

    /// Ends the views of a file that stays as it is: for the pages, a save without a change
    /// ends as every other one.
    pub fn end_views_of(&mut self, file: &Arc<File>) -> Gone {
        self.end_views(Arc::clone(file))
    }

    fn end_views(&mut self, file: Arc<File>) -> Gone {
        let ended: Vec<Arc<View>> = self
            .views
            .extract_if(|_, view| Arc::ptr_eq(&view.file, &file))
            .map(|(_, view)| view)
            .collect();
        for view in &ended {
            if let Some(tab) = self.tabs.iter().find(|tab| tab.id == view.tab) {
                tab.end_view(view.id);
            }
        }
        Gone {
            file,
            _views: Ended(ended),
        }
    }

    /// None while the session changes.
    pub fn list(&self) -> Vec<OpenFile> {
        if self.is_switching {
            return Vec::new();
        }
        self.files.iter().map(|file| file.info()).collect()
    }

    // ------------------------------------------------------------- switching

    pub fn is_stopped(&self) -> bool {
        self.is_stopped
    }

    pub fn is_switching(&self) -> bool {
        self.is_switching
    }

    /// Changes whenever all files are closed for another session.
    pub fn switches(&self) -> u64 {
        self.switches
    }

    pub fn has_export(&self) -> bool {
        self.tabs.iter().any(|tab| tab.has_export())
    }

    /// Whether a step of changes is on its way in some tab.
    pub(super) fn has_step(&self) -> bool {
        self.tabs.iter().any(|tab| tab.has_step())
    }

    /// Stops the saves that can still be stopped, also those whose tab is gone. For the moment in
    /// which all files are closed.
    fn stop_saves(&self) {
        for file in &self.files {
            if let Some(save) = file.pending_now().saving {
                save.cancel();
            }
        }
    }

    /// Stops the exports, saves and steps, and closes all files. Until [`end_switch`](Self::end_switch),
    /// the pages are told nothing.
    pub(super) fn begin_switch(&mut self) -> Result<Vec<Gone>, Failure> {
        if self.is_stopped {
            return Err(stopped());
        }
        // Before the files: an export of a closed file would say that it is not open.
        for tab in &self.tabs {
            tab.stop_exports();
            tab.stop_steps();
        }
        self.stop_saves();
        self.switches += 1;
        self.is_switching = true;
        let files = std::mem::take(&mut self.files);
        Ok(files
            .into_iter()
            .map(|file| self.end_file(file, false))
            .collect())
    }

    /// Whether a switch has ended with this.
    pub(super) fn end_switch(&mut self) -> bool {
        std::mem::take(&mut self.is_switching)
    }

    // ----------------------------------------------------------------- tabs

    /// A new tab. `None` when the server has stopped.
    pub fn add_tab(&mut self) -> Option<Arc<Tab>> {
        if self.is_stopped {
            return None;
        }
        self.last_tab += 1;
        let tab = Arc::new(Tab::new(self.last_tab));
        self.tabs.push(Arc::clone(&tab));
        Some(tab)
    }

    /// Gives the views of the tab, to be dropped without the lock.
    pub fn remove_tab(&mut self, tab: &Tab) -> Ended {
        self.tabs.retain(|other| other.id != tab.id);
        let views = self.views.extract_if(|_, view| view.tab == tab.id);
        Ended(views.map(|(_, view)| view).collect())
    }

    pub fn tabs(&self) -> usize {
        self.tabs.len()
    }

    /// The load of all tabs together.
    pub fn load(&self) -> Load {
        let loads = self.tabs.iter().map(|tab| tab.load());
        loads.fold(Load::default(), |sum, load| Load {
            unsent_bytes: sum.unsent_bytes + load.unsent_bytes,
            working: sum.working + load.working,
            passes: sum.passes + load.passes,
        })
    }

    /// The `profile.get` that wait for the first profile of a file.
    pub fn waiting_for_profiles(&self) -> usize {
        let files = self.files.iter();
        files
            .map(|file| lock(&file.root.job().profile).waiting())
            .sum()
    }

    /// The tabs that have been greeted: a page listens after its `hello`.
    fn listening(&self) -> impl Iterator<Item = &Arc<Tab>> {
        self.tabs
            .iter()
            .filter(|tab| tab.is_greeted.load(Ordering::Acquire))
    }

    pub fn tell_all(&self, event: &Event) {
        self.listening().for_each(|tab| tab.tell(event));
    }

    /// An event that is another one for each tab, which `event` gets by its number.
    pub fn tell_each(&self, event: impl Fn(u64) -> Event) {
        self.listening().for_each(|tab| tab.tell(&event(tab.id)));
    }

    pub fn tell_all_but(&self, event: &Event, others: &[u64]) {
        self.listening()
            .filter(|tab| !others.contains(&tab.id))
            .for_each(|tab| tab.tell(event));
    }

    /// To the tabs with a view on a container.
    pub(super) fn tell_viewers(&self, event: &Event, track: &super::track::Job) {
        self.listening()
            .filter(|tab| {
                let mut views = self.views.values();
                views.any(|view| view.tab == tab.id && std::ptr::eq(&**view.track.job(), track))
            })
            .for_each(|tab| tab.tell(event));
    }

    /// Whether a tab shows the container.
    pub(super) fn has_viewer(&self, file: FileId, path: &ContainerPath) -> bool {
        self.listening().any(|tab| self.shows(tab.id, file, path))
    }

    fn shows(&self, tab: u64, file: FileId, path: &ContainerPath) -> bool {
        let mut views = self.views.values();
        views.any(|view| view.tab == tab && view.file.id == file && view.track.job().path() == path)
    }

    /// To the tabs that show the container, and to the one that has asked for something.
    pub(super) fn tell_viewers_of(
        &self,
        event: &Event,
        file: FileId,
        path: &ContainerPath,
        asker: Option<u64>,
    ) {
        self.listening()
            .filter(|tab| asker == Some(tab.id) || self.shows(tab.id, file, path))
            .for_each(|tab| tab.tell(event));
    }

    /// To all tabs, or to the next one when there is none.
    pub(super) fn tell_failure(&mut self, failure: Failure) {
        let mut is_told = false;
        for tab in self.listening() {
            tab.push_failure(None, &failure);
            is_told = true;
        }
        if !is_told {
            self.startup.push(failure);
        }
    }

    /// `files.updated`. Nothing during a switch, which tells the list at its end.
    pub fn tell_files(&self) {
        if self.is_switching {
            return;
        }
        self.lists_told.fetch_add(1, Ordering::Relaxed);
        let files = self.list();
        self.tell_all(&Event::new(ServerEvent::FilesUpdated(FilesUpdated {
            files,
        })));
    }

    /// How often [`tell_files`](Self::tell_files) ran. A tab can get fewer lists:
    /// a new one takes the place of one that was not sent yet.
    pub fn lists_told(&self) -> u64 {
        self.lists_told.load(Ordering::Relaxed)
    }

    /// What a tab has missed that has just learned which files are open: those
    /// that are no longer the ones on the disk, and those whose index has ended
    /// early.
    pub fn tell_missed(&self, tab: &Tab) {
        for file in &self.files {
            let events = [file.disk_event(), file.root.job().missed_failure()];
            for event in events.iter().flatten() {
                tab.tell(event);
            }
        }
    }

    // ---------------------------------------------------------------- views

    /// The id for a view that is to be opened.
    ///
    /// # Errors
    ///
    /// The file is not open any more, or the tab has too many views.
    pub fn new_view(&mut self, tab: &Tab, file: &File) -> Result<ViewId, Failure> {
        // Closed or read again since the request came.
        if self.is_stopped || file.is_closed() {
            return Err(not_open(NotOpen::File));
        }
        let views = self.views.values().filter(|view| view.tab == tab.id);
        if views.count() >= VIEWS_PER_TAB_MAX {
            return Err(Failure::said(
                ErrorCode::Internal,
                files::TOO_MANY_VIEWS.clone(),
            ));
        }
        self.last_view += 1;
        Ok(ViewId(self.last_view))
    }

    pub fn add_view(&mut self, view: Arc<View>) {
        self.views.insert(view.id, view);
    }

    /// A view of this tab. That of another one is as good as none.
    pub fn view(&self, tab: &Tab, id: ViewId) -> Result<Arc<View>, Failure> {
        let view = self.views.get(&id).filter(|view| view.tab == tab.id);
        view.cloned().ok_or_else(|| not_open(NotOpen::List))
    }

    /// The views of a tab that this request has opened. A page gives each request
    /// an id of its own, so there is one at most.
    pub fn views_opened_by(&self, tab: &Tab, request: u64) -> Vec<Arc<View>> {
        let views = self.views.values();
        views
            .filter(|view| view.tab == tab.id && view.opened_by == request)
            .cloned()
            .collect()
    }

    /// The views of all tabs on this state of a file.
    pub fn views_of<'a>(&'a self, file: &'a File) -> impl Iterator<Item = &'a Arc<View>> {
        let views = self.views.values();
        views.filter(move |view| std::ptr::eq(&*view.file, file))
    }

    /// Whether the view is still open. Events about others are not told.
    pub fn has_view(&self, id: ViewId) -> bool {
        self.views.contains_key(&id)
    }

    pub fn remove_view(&mut self, tab: &Tab, id: ViewId) -> Result<Ended, Failure> {
        let view = self.view(tab, id)?;
        self.views.remove(&id);
        tab.end_view(id);
        Ok(Ended(vec![view]))
    }

    // ------------------------------------------------------------------ end

    pub(super) fn stop(&mut self) -> AllGone {
        self.is_stopped = true;
        self.stop_saves();
        for file in &self.files {
            file.close();
        }
        for tab in &self.tabs {
            tab.close();
        }
        AllGone {
            files: std::mem::take(&mut self.files),
            _tabs: std::mem::take(&mut self.tabs),
            _views: Ended(self.views.drain().map(|(_, view)| view).collect()),
        }
    }
}

impl Track {
    /// The caller holds the hub: what is not known here comes as an event.
    pub fn shown(&self, id: ViewId) -> ShownView {
        let container = self.job().container();
        let told = *lock(&self.job().told);
        ShownView {
            id,
            kind: super::convert::view_kind(container.kind()),
            records: told.map(|told| told.records),
            start: container.extent().span.start,
            end: told.map(|told| told.end),
            highlights: Vec::new(),
            unindexed: Vec::new(),
        }
    }
}

fn stopped() -> Failure {
    Failure::said(ErrorCode::Internal, exporting::STOPPED.clone())
}
