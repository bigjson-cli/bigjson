//! What each request does.
//!
//! After the last message of a request nothing may be awaited: a request that
//! can be stopped is dropped then.

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use axum::extract::ws::Utf8Bytes;
use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::limits::{
    COPY_MAX_BYTES, DUPLICATE_MAX_BYTES, IDENTITY_PART_BYTES, KEPT_IDS_MAX, MESSAGE_MAX_BYTES,
    RAW_EDIT_MAX_BYTES, WHOLE_TEXT_MAX_BYTES, WINDOW_MAX_RECORDS,
};
use futures_util::FutureExt;
use serde::Serialize;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

use super::chain::Chain;
use super::filter::{self, CompiledFilter, Filter};
use super::message::{self, LARGE_BYTES, Received, bad_request};
use super::tab::{Call, Holder, Kind, Tab};
use super::{analyze, export, indexes, query, records, saved, stages, storage, switch, windows};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::files::conditions::List;
use crate::files::convert::record_offset;
use crate::files::{Ended, File, Files, Histories, Hub, ReadAgain, Track, View, lock};
use crate::protocol::{
    ClientRequest, ContainerPath, Empty, ErrorCode, FileAnswer, FileClose, FileId, FileKind,
    FileOpen, FileReload, FsLocate, HelloAnswer, Limits, Prefs, PrefsSet, ProfileGet, ViewClose,
    ViewHint, ViewOpen, ViewOpenAnswer, ViewSpec,
};
use crate::saved_sessions::Origin;
use crate::server::work::internal;
use crate::server::{App, remember};

/// Bytes of requests of one tab that have not been worked off. This holds two of
/// the largest messages.
const INTAKE_BYTES: usize = 2 * MESSAGE_MAX_BYTES as usize;

/// Takes the messages of one tab in their order.
pub(super) struct Reader {
    app: Arc<App>,
    tab: Arc<Tab>,
    intake: Arc<Semaphore>,
    /// Closed when the last request about preferences has ended. They are worked
    /// off one after the other, because the newest value has to win.
    last_prefs: Option<oneshot::Receiver<()>>,
}

impl Reader {
    pub fn new(app: Arc<App>, tab: Arc<Tab>) -> Self {
        Self {
            app,
            tab,
            intake: Arc::new(Semaphore::new(INTAKE_BYTES)),
            last_prefs: None,
        }
    }

    pub fn refuse_binary(&self) {
        let failure = bad_request("it is not text");
        self.tab.push_failure(None, &failure);
    }

    pub async fn receive(&mut self, text: Utf8Bytes) {
        let bytes = u32::try_from(text.len().clamp(1, INTAKE_BYTES)).unwrap_or(u32::MAX);
        let intake = Arc::clone(&self.intake);
        // Nobody closes the semaphore.
        let charge = intake.acquire_many_owned(bytes).await.ok();
        let read_only = self.app.read_only;
        let received = if text.len() > LARGE_BYTES {
            let read = tokio::task::spawn_blocking(move || message::read(&text, read_only));
            read.await.unwrap_or_else(|_| Received {
                id: None,
                op: String::new(),
                request: Err(internal()),
            })
        } else {
            message::read(&text, read_only)
        };
        match (received.id, received.request) {
            (Some(id), Ok(request)) => self.start(id, received.op, request, charge),
            (id, Err(failure)) => self.tab.push_failure(id, &failure),
            // Not possible: a request that can be read has an id.
            (None, Ok(_)) => self.tab.push_failure(None, &internal()),
        }
    }

    fn start(
        &mut self,
        id: u64,
        op: String,
        request: ClientRequest,
        charge: Option<OwnedSemaphorePermit>,
    ) {
        // Done here and at once: it must get through when all others wait.
        if let ClientRequest::Cancel(cancel) = &request
            && !self.tab.stop(cancel.target)
        {
            filter::stop_counts(&self.app.files, &self.tab, cancel.target);
        }
        let is_stoppable = matches!(
            request,
            ClientRequest::ViewWindow(_)
                | ClientRequest::ViewOpen(_)
                | ClientRequest::RecordGet(_)
                | ClientRequest::ProfileGet(_)
                | ClientRequest::Export(_)
                | ClientRequest::ExportPreview(_)
        );
        let Some(call) = self.tab.begin(id, is_stoppable) else {
            return;
        };
        // In the order in which they came.
        let number = if matches!(request, ClientRequest::SessionSave(_)) {
            self.app.files.number_of_view()
        } else {
            0
        };
        let mut before = None;
        let mut done = None;
        if matches!(
            request,
            ClientRequest::PrefsGet(_) | ClientRequest::PrefsSet(_)
        ) {
            let (sender, receiver) = oneshot::channel::<()>();
            before = self.last_prefs.replace(receiver);
            done = Some(sender);
        }
        let context = Context {
            app: Arc::clone(&self.app),
            tab: Arc::clone(&self.tab),
            call,
            number,
        };
        tokio::spawn(async move {
            // Until the request has ended.
            let _done = done;
            let work = async {
                if let Some(before) = before {
                    // It is closed, not sent.
                    let _ = before.await;
                }
                if let Some(hook) = context.app.hooks.before_request.clone() {
                    let op = op.clone();
                    apart(move || hook(&op)).await;
                }
                context.work(request, charge).await
            };
            let work = AssertUnwindSafe(work).catch_unwind();
            let outcome = if is_stoppable {
                tokio::select! {
                    outcome = work => outcome,
                    () = context.call.ended() => return,
                }
            } else {
                work.await
            };
            let failure = match outcome {
                Ok(Ok(())) => return,
                Ok(Err(failure)) => failure,
                Err(_) => internal(),
            };
            tracing::debug!("{op}: {:?}", failure.code);
            context.tab.fail(&context.call, &failure);
        });
    }
}

/// A request at work.
pub(super) struct Context {
    pub app: Arc<App>,
    pub tab: Arc<Tab>,
    pub call: Arc<Call>,
    /// Of a `session.save`: which one it is.
    pub number: u64,
}

impl Context {
    /// Answers the request, or gives the reason why it cannot be answered.
    /// `charge` is given back when the message is no longer needed.
    async fn work(
        &self,
        request: ClientRequest,
        charge: Option<OwnedSemaphorePermit>,
    ) -> Result<(), Failure> {
        match request {
            ClientRequest::Hello(_) => self.hello(),
            ClientRequest::PrefsGet(_) => self.in_prefs(|app| Ok(prefs(app))).await,
            ClientRequest::PrefsSet(change) => {
                self.in_prefs(|app| set_pref(app, change).map(|()| Empty {}))
                    .await
            }
            ClientRequest::FsList(request) => {
                self.in_folders(move |app| app.browser.list(&request)).await
            }
            ClientRequest::FsComplete(request) => {
                self.in_folders(move |app| Ok(app.browser.complete(&request)))
                    .await
            }
            ClientRequest::FsRecent(_) => {
                self.in_folders(|app| Ok(app.browser.recent(&app.store.recent())))
                    .await
            }
            ClientRequest::FsLocate(request) => self.locate(request).await,
            ClientRequest::FileOpen(request) => self.open(request).await,
            ClientRequest::FileClose(request) => self.close(request).await,
            ClientRequest::FileReload(request) => self.reload(request).await,
            ClientRequest::ViewOpen(request) => self.open_view(request).await,
            ClientRequest::ViewWindow(request) => windows::answer(self, request, charge).await,
            ClientRequest::ViewHint(request) => self.hint(&request),
            ClientRequest::ViewClose(request) => self.close_view(&request).await,
            ClientRequest::RecordGet(request) => records::answer(self, request).await,
            ClientRequest::ProfileGet(request) => self.profile(request, charge).await,
            ClientRequest::Analyze(request) => analyze::answer(self, request).await,
            ClientRequest::Export(request) => export::answer(self, request).await,
            ClientRequest::QueryAnalyze(request) => query::analyze(self, request).await,
            ClientRequest::ExportPreview(request) => query::preview(self, request).await,
            ClientRequest::SessionList(request) => switch::list(self, request).await,
            ClientRequest::SessionOpen(request) => switch::open(self, request).await,
            ClientRequest::SessionCreate(request) => switch::create(self, request).await,
            ClientRequest::SessionRename(request) => switch::rename(self, request).await,
            ClientRequest::SessionDuplicate(request) => switch::duplicate(self, request).await,
            ClientRequest::SessionDelete(request) => switch::delete(self, request).await,
            ClientRequest::StorageGet(request) => storage::get(self, request).await,
            ClientRequest::StorageClear(request) => storage::clear(self, request).await,
            ClientRequest::SessionSave(request) => saved::save(self, request).await,
            ClientRequest::SessionMend(request) => saved::mend(self, request).await,
            ClientRequest::IndexList(request) => indexes::list(self, request).await,
            ClientRequest::IndexCreate(request) => indexes::create(self, request).await,
            ClientRequest::IndexStop(request) => indexes::stop(self, request).await,
            ClientRequest::IndexDelete(request) => indexes::delete(self, request).await,
            ClientRequest::IndexRebuild(request) => indexes::rebuild(self, request).await,
            ClientRequest::StagesGet(request) => stages::get(self, request).await,
            ClientRequest::StagesChange(request) => stages::change(self, request).await,
            ClientRequest::StagesText(request) => stages::text(self, request).await,
            // Done when it was read.
            ClientRequest::Cancel(_) => {
                self.answer(&Empty {});
                Ok(())
            }
            _ => Err(not_yet()),
        }
    }

    pub fn answer<T: Serialize>(&self, answer: &T) -> bool {
        self.tab.answer(&self.call, answer)
    }

    /// Answers with the result of a job that looks at folders.
    async fn in_folders<T: Serialize + Send + 'static>(
        &self,
        job: impl FnOnce(&App) -> Result<T, Failure> + Send + 'static,
    ) -> Result<(), Failure> {
        let result = self.look_at_folders(job).await?;
        self.answer(&result);
        Ok(())
    }

    /// Runs a job that asks for files by their path. It is given up when it takes
    /// too long.
    pub async fn look_at_folders<T: Send + 'static>(
        &self,
        job: impl FnOnce(&App) -> Result<T, Failure> + Send + 'static,
    ) -> Result<T, Failure> {
        let _turn = self.tab.turn(Kind::Folder).await;
        let app = Arc::clone(&self.app);
        let work = &self.app.work;
        let result = work.run_in_time(&work.folders, move || {
            if let Some(gate) = &app.hooks.folder_gate {
                gate.wait(&Cancel::new());
            }
            job(&app)
        });
        result.await?
    }

    /// [`in_folders`](Self::in_folders) for the preferences.
    async fn in_prefs<T: Serialize + Send + 'static>(
        &self,
        job: impl FnOnce(&App) -> Result<T, Failure> + Send + 'static,
    ) -> Result<(), Failure> {
        let _turn = self.tab.turn(Kind::Prefs).await;
        let app = Arc::clone(&self.app);
        let work = &self.app.work;
        let result = work.run_in_time(&work.prefs, move || job(&app));
        let result = result.await??;
        self.answer(&result);
        Ok(())
    }

    fn hello(&self) -> Result<(), Failure> {
        let app = &self.app;
        let mut hub = app.files.hub();
        let roots = app.browser.access().roots();
        self.answer(&HelloAnswer {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            run: app.run.clone(),
            read_only: app.read_only,
            roots: roots.iter().map(|root| shown_path(root)).collect(),
            limits: limits(),
            files: hub.list(),
            open_dialog: app.open_dialog.clone(),
            session: app.files.session_in(&hub),
        });
        self.tab.is_greeted.store(true, Ordering::Release);
        for failure in hub.startup.drain(..) {
            self.tab.push_failure(None, &failure);
        }
        hub.tell_missed(&self.tab);
        Ok(())
    }

    async fn locate(&self, request: FsLocate) -> Result<(), Failure> {
        let _turn = self.tab.turn(Kind::Folder).await;
        let app = Arc::clone(&self.app);
        let work = &self.app.work;
        let answer = work.run(&work.searches, move || {
            let mut near = app.store.recent();
            near.extend(app.files.paths());
            app.browser.locate(&request, &near)
        });
        self.answer(&answer.await?);
        Ok(())
    }

    // ---------------------------------------------------------------- files

    async fn open(&self, request: FileOpen) -> Result<(), Failure> {
        let _turn = self.tab.turn(Kind::Open).await;
        let app = Arc::clone(&self.app);
        // Set when the tab goes.
        let cancel = self.call.cancel.clone();
        let work = &self.app.work;
        let opened = work.run(&work.opens, move || {
            let path = Path::new(&request.path);
            let (file, is_new) = app.files.add(path, request.kind, Origin::Named, &cancel)?;
            // A copy of the session is found there, and not without it.
            if !app.browser.access().is_copy_of_session(file.path()) {
                remember(&app.store, file.path());
            }
            Ok::<_, Failure>((file, is_new))
        });
        let (file, is_new) = opened.await??;
        let files = &self.app.files;
        {
            let hub = files.hub();
            let file = file.info();
            self.answer(&FileAnswer { file });
            if is_new {
                hub.tell_files();
                files.tell_missing(&hub);
            }
        }
        if is_new {
            files.start(&file);
        }
        Ok(())
    }

    /// Hundreds of files are closed at once, so this does not wait for a thread. Only when a
    /// step of the file is being made does it go on where it may wait for that.
    async fn close(&self, request: FileClose) -> Result<(), Failure> {
        let (id, dropped) = (request.file, request.drop);
        let closed = |files: &Files, gone| {
            files.tell_files_soon();
            files.closed(gone);
        };
        let files = &self.app.files;
        let answer = || {
            self.answer(&Empty {});
        };
        if let Some(gone) = files.try_to_take_out(id, dropped, answer)? {
            closed(files, gone);
            return Ok(());
        }
        let app = Arc::clone(&self.app);
        let (tab, call) = (Arc::clone(&self.tab), Arc::clone(&self.call));
        let work = tokio::task::spawn_blocking(move || {
            let gone = app.files.take_out(id, dropped, || {
                tab.answer(&call, &Empty {});
            })?;
            closed(&app.files, gone);
            Ok(())
        });
        work.await.unwrap_or_else(|_| Err(internal()))
    }

    async fn reload(&self, request: FileReload) -> Result<(), Failure> {
        let _turn = self.tab.turn(Kind::Open).await;
        {
            let hub = self.app.files.hub();
            // Before it is read: that can take long, and would be for nothing.
            hub.file(request.file)?.may_be_dropped(request.drop)?;
            // One that is closed need not be read again.
            self.call.end_with(Holder::AnyStateOf(request.file));
        }
        loop {
            let app = Arc::clone(&self.app);
            let cancel = self.call.cancel.clone();
            let work = &self.app.work;
            let read = work.run(&work.opens, move || {
                app.files.read_again(request.file, request.kind, &cancel)
            });
            let read: ReadAgain = read.await??;
            let answer = |file: &File| FileAnswer { file: file.info() };
            let how = (request.kind, request.drop);
            if self.put_back(read, how, answer).await? {
                return Ok(());
            }
        }
    }

    /// [`Files::put_back`] on a thread that may wait: a step of the file can be at work.
    /// The answer is that of this request.
    pub async fn put_back<T: Serialize>(
        &self,
        read: ReadAgain,
        (kind, dropped): (Option<FileKind>, Option<u64>),
        answer: impl FnOnce(&File) -> T + Send + 'static,
    ) -> Result<bool, Failure> {
        let app = Arc::clone(&self.app);
        let (tab, call) = (Arc::clone(&self.tab), Arc::clone(&self.call));
        let work = tokio::task::spawn_blocking(move || {
            app.files.put_back(&read, kind, dropped, |file| {
                tab.answer(&call, &answer(file));
            })
        });
        work.await.unwrap_or_else(|_| Err(internal()))
    }

    // ---------------------------------------------------------------- views

    /// The container that a request names.
    pub async fn track(
        &self,
        file: FileId,
        path: ContainerPath,
    ) -> Result<(Arc<File>, Arc<Track>), Failure> {
        let file = self.app.files.get(file)?;
        let _turn = self.tab.turn(Kind::Record).await;
        let work = &self.app.work;
        let (of, cancel) = (Arc::clone(&file), self.call.cancel.clone());
        let track = work.run(&work.records, move || of.track(&path, &cancel));
        let track = track.await?;
        self.note_change(&file, &track);
        Ok((file, track?))
    }

    /// Looks at the disk when reading has shown that the file is another one.
    pub fn note_change<T>(&self, file: &Arc<File>, result: &Result<T, Failure>) {
        if let Err(failure) = result
            && failure.code == ErrorCode::Changed
        {
            self.app.files.check(file);
        }
    }

    async fn open_view(&self, request: ViewOpen) -> Result<(), Failure> {
        let condition = match request.spec {
            None => None,
            Some(ViewSpec::Schema { .. }) => return Err(not_yet()),
            Some(ViewSpec::Filter { text, within }) => match Chain::of(text, within)? {
                None => None,
                Some(chain) => {
                    let list = List {
                        tab: self.tab.id,
                        file: request.file,
                        container: request.container.clone(),
                    };
                    Some(CompiledFilter::new(&self.app.files, &self.app.work, chain, &list).await?)
                }
            },
        };
        let (file, track) = self.track(request.file, request.container).await?;
        let files = &self.app.files;
        if condition.is_some() {
            // So that the pass has them from its first chunk on.
            let work = &self.app.work;
            let (files, file, track) = (files.clone(), Arc::clone(&file), Arc::clone(&track));
            let open = move || files.open_indexes(&file, track.job().path());
            work.run(&work.records, open).await?;
        }
        // Everything that is opened here is also dropped here, without the lock
        // of the hub, when the request has ended meanwhile.
        let filter = match condition {
            Some(condition) => Some(Filter::open(files, &track, condition, file.rev())?),
            None => None,
        };
        let (view, is_wanted) = {
            let mut hub = files.hub();
            let id = hub.new_view(&self.tab, &file)?;
            let view = View {
                id,
                tab: self.tab.id,
                opened_by: self.call.id(),
                file,
                track: Arc::clone(&track),
                filter,
                hinted: Mutex::default(),
            };
            show(&mut hub, &self.tab, &self.call, view)
        };
        if !is_wanted {
            drop(view);
            return Ok(());
        }
        // After the pass was opened: an index that fails ends it.
        files.start_track(&track);
        filter::follow_count(files, &self.tab, &view);
        Ok(())
    }

    /// `keep` is for Save, in phase 3.
    fn hint(&self, request: &ViewHint) -> Result<(), Failure> {
        let files = &self.app.files;
        let view = files.hub().view(&self.tab, request.view)?;
        let keep = request.keep.as_ref();
        if keep.is_some_and(|keep| keep.len() > KEPT_IDS_MAX) {
            return Err(bad_request("`keep` has too many ids"));
        }
        {
            let mut hinted = lock(&view.hinted);
            hinted.anchor.clone_from(&request.anchor);
            if let Some(keep) = keep {
                hinted.keep.clone_from(keep);
            }
        }
        if let Some(offset) = request.anchor.as_ref().and_then(record_offset) {
            view.track.focus(offset);
            if let Some(filter) = &view.filter {
                filter.focus(offset);
            }
        }
        if request.focus {
            files.check(&view.file);
        }
        self.answer(&Empty {});
        Ok(())
    }

    async fn close_view(&self, request: &ViewClose) -> Result<(), Failure> {
        let view = self.app.files.hub().remove_view(&self.tab, request.view)?;
        // Without the lock of the hub: this can be the last use of a file. And
        // before the answer: after it, the pass of the view reads nothing more.
        self.give_back(view).await;
        self.answer(&Empty {});
        Ok(())
    }

    async fn give_back(&self, ended: Ended) {
        if let Some(gate) = self.app.hooks.end_gate.clone() {
            apart(move || gate.wait(&Cancel::new())).await;
        }
        drop(ended);
    }

    async fn profile(
        &self,
        request: ProfileGet,
        charge: Option<OwnedSemaphorePermit>,
    ) -> Result<(), Failure> {
        let (_file, track) = self.track(request.file, request.container).await?;
        drop(charge);
        let files = &self.app.files;
        files.answer_profile(&self.tab, &self.call, &track);
        // It is taken only as long as somebody holds the container.
        self.call.ended().await;
        Ok(())
    }
}

/// While a session is open, its histories take the place of the user's own.
pub(super) fn prefs(app: &App) -> Prefs {
    let own = app.store.prefs();
    match app.files.current() {
        Some(current) => {
            let Histories { filters, queries } = current.histories();
            Prefs {
                history: filters,
                queries,
                ..own
            }
        }
        None => own,
    }
}

fn set_pref(app: &App, change: PrefsSet) -> Result<(), Failure> {
    let change = match app.files.current() {
        Some(current) => current.change_history(change)?,
        None => Some(change),
    };
    change.map_or(Ok(()), |change| app.store.set(change))
}

/// Runs a hook of a test on a thread that may block. One that answers may not:
/// another task can wait for just this thread. A panic goes on here.
async fn apart(hook: impl FnOnce() + Send + 'static) {
    if let Err(error) = tokio::task::spawn_blocking(hook).await
        && error.is_panic()
    {
        std::panic::resume_unwind(error.into_panic());
    }
}

/// Answers a `view.open` and adds the view, in one step: no event about the view
/// comes before the answer, and no `cancel` between the two. When the request has
/// ended meanwhile, nothing is added. In both cases the view is given back, so that
/// it is not dropped under the lock of the hub.
pub(super) fn show(hub: &mut Hub, tab: &Tab, call: &Call, view: View) -> (Arc<View>, bool) {
    let mut shown = view.track.shown(view.id);
    if let Some(filter) = &view.filter {
        shown.highlights = filter.highlights();
        shown.unindexed = filter.unindexed();
    }
    let view = Arc::new(view);
    let is_wanted = tab.answer(call, &ViewOpenAnswer { view: shown });
    if is_wanted {
        hub.add_view(Arc::clone(&view));
        filter::tell_first_count(tab, &view);
    }
    (view, is_wanted)
}

/// For the requests of later phases.
pub(super) fn not_yet() -> Failure {
    Failure::not_yet()
}

fn limits() -> Limits {
    Limits {
        window_records: WINDOW_MAX_RECORDS as u64,
        open_whole: WHOLE_TEXT_MAX_BYTES,
        copy: COPY_MAX_BYTES,
        raw_edit: RAW_EDIT_MAX_BYTES,
        duplicate: DUPLICATE_MAX_BYTES,
        keep_ids: KEPT_IDS_MAX as u64,
        hash: IDENTITY_PART_BYTES,
        message: MESSAGE_MAX_BYTES,
    }
}
