//! What each request does.
//!
//! After the last message of a request nothing may be awaited: a request that
//! can be stopped is dropped then.

use std::collections::HashMap;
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
use bigjson_text::terminal;
use futures_util::FutureExt;
use serde::Serialize;
use tokio::sync::oneshot::error::TryRecvError;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

use super::chain::Chain;
use super::filter::{self, CompiledFilter, Filter};
use super::message::{self, LARGE_BYTES, Received, bad_request};
use super::tab::{Call, Holder, Kind, Stops, Tab};
use super::{
    analyze, bulk, changes, export, indexes, query, records, save, save_as, saved, show, stages,
    storage, switch, tally, windows,
};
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
    /// The same for what changes, saves or closes a file, for each file.
    last_steps: HashMap<FileId, oneshot::Receiver<()>>,
    /// Whether the page is on this computer.
    pub is_here: bool,
}

impl Reader {
    pub fn new(app: Arc<App>, tab: Arc<Tab>) -> Self {
        Self {
            app,
            tab,
            intake: Arc::new(Semaphore::new(INTAKE_BYTES)),
            last_prefs: None,
            last_steps: HashMap::new(),
            is_here: false,
        }
    }

    pub fn refuse_binary(&self) {
        let failure = bad_request(terminal::MESSAGE_NOT_TEXT.as_str());
        self.tab.push_failure(None, &failure);
    }

    pub async fn receive(&mut self, text: Utf8Bytes) {
        let bytes = u32::try_from(text.len().clamp(1, INTAKE_BYTES)).unwrap_or(u32::MAX);
        let intake = Arc::clone(&self.intake);
        // Nobody closes the semaphore.
        let charge = intake.acquire_many_owned(bytes).await.ok();
        let received = if text.len() > LARGE_BYTES {
            let read = tokio::task::spawn_blocking(move || message::read(&text));
            read.await.unwrap_or_else(|_| Received {
                id: None,
                op: String::new(),
                request: Err(internal()),
            })
        } else {
            message::read(&text)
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
        let stops = stops(&request);
        let Some(call) = self.tab.begin(id, stops) else {
            return;
        };
        if let Some(file) = changes::file_of_records(&request) {
            changes::note_seen(&self.app.files, &self.tab, &call, file);
        }
        // In the order in which they came.
        let number = match request {
            ClientRequest::SessionSave(_) => self.app.files.number_of_view(),
            ClientRequest::TallyOpen(_) => self.tab.new_tally(),
            _ => 0,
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
        if let Some(file) = in_order(&request) {
            let (sender, receiver) = oneshot::channel::<()>();
            // Of a file that has none at work any more, nothing is kept.
            self.last_steps
                .retain(|_, last| matches!(last.try_recv(), Err(TryRecvError::Empty)));
            before = self.last_steps.insert(file, receiver);
            done = Some(sender);
        }
        let done = Arc::new(Mutex::new(done));
        let context = Context {
            turn: done,
            app: Arc::clone(&self.app),
            tab: Arc::clone(&self.tab),
            call,
            number,
            is_here: self.is_here,
        };
        tokio::spawn(async move {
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
            let outcome = if stops == Stops::AtOnce {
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
            tracing::debug!("{op}: {:?}", failure.code());
            context.tab.fail(&context.call, &failure);
        });
    }
}

/// A request at work.
pub(super) struct Context {
    pub app: Arc<App>,
    pub tab: Arc<Tab>,
    pub call: Arc<Call>,
    /// Of a `session.save` and a `tally.open`: which one it is.
    pub number: u64,
    /// Whether the page is on this computer.
    pub is_here: bool,
    /// The next request that has to wait for this one begins when it is dropped.
    turn: Arc<Mutex<Option<oneshot::Sender<()>>>>,
}

/// How a request ends before its time.
fn stops(request: &ClientRequest) -> Stops {
    match request {
        ClientRequest::ViewWindow(_)
        | ClientRequest::ViewOpen(_)
        | ClientRequest::RecordGet(_)
        | ClientRequest::ProfileGet(_)
        | ClientRequest::Export(_)
        | ClientRequest::ExportPreview(_)
        | ClientRequest::ContainerNamed(_)
        | ClientRequest::FileShow(_) => Stops::AtOnce,
        ClientRequest::ChangeAdd(_)
        | ClientRequest::ChangeUndo(_)
        | ClientRequest::ChangeRedo(_)
        | ClientRequest::ChangeRevert(_)
        | ClientRequest::ChangeDiscard(_) => Stops::WhenItCan,
        ClientRequest::Save(_) | ClientRequest::SaveAs(_) => Stops::WhenItCanAndOnlyIfTold,
        _ => Stops::Never,
    }
}

/// The file whose requests of this kind are worked off in the order in which they came.
/// Each has done or refused its work before the next one begins; a save lets it begin when
/// it has noted that it runs, so that the next one hears `saving`.
fn in_order(request: &ClientRequest) -> Option<FileId> {
    match request {
        ClientRequest::ChangeAdd(request) => Some(request.file),
        ClientRequest::ChangeUndo(request) => Some(request.file),
        ClientRequest::ChangeRedo(request) => Some(request.file),
        ClientRequest::ChangeRevert(request) => Some(request.file),
        ClientRequest::ChangeDiscard(request) => Some(request.file),
        ClientRequest::Save(request) => Some(request.file),
        ClientRequest::SaveAs(request) => Some(request.file),
        ClientRequest::FileClose(request) => Some(request.file),
        ClientRequest::FileReload(request) => Some(request.file),
        ClientRequest::IndexRebuild(request) => Some(request.file),
        _ => None,
    }
}

impl Context {
    /// Lets the next request of this file begin. A save calls it once it is noted.
    pub fn next_may_begin(&self) {
        drop(lock(&self.turn).take());
    }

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
            ClientRequest::FileShow(request) => show::show(self, request).await,
            ClientRequest::ViewOpen(request) => self.open_view(request).await,
            ClientRequest::ViewWindow(request) => windows::answer(self, request, charge).await,
            ClientRequest::ViewHint(request) => self.hint(&request),
            ClientRequest::ViewClose(request) => self.close_view(&request).await,
            ClientRequest::TallyOpen(request) => tally::open(self, request).await,
            ClientRequest::TallyClose(request) => tally::close(self, request).await,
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
            ClientRequest::ChangeAdd(request) => changes::add(self, request).await,
            ClientRequest::ChangeUndo(request) => changes::undo(self, request).await,
            ClientRequest::ChangeRedo(request) => changes::redo(self, request).await,
            ClientRequest::ChangeDiscard(request) => changes::discard(self, request).await,
            ClientRequest::ChangeRevert(request) => changes::revert(self, request).await,
            ClientRequest::ChangeList(request) => changes::list(self, request).await,
            ClientRequest::BulkPreview(request) => bulk::preview(self, request).await,
            ClientRequest::ContainerFind(request) => changes::find(self, request).await,
            ClientRequest::ContainerNamed(request) => changes::find_named(self, request).await,
            ClientRequest::ChangesExport(request) => bulk::export(self, request).await,
            ClientRequest::Save(request) => save::save(self, request).await,
            ClientRequest::SaveAs(request) => save_as::save_as(self, request).await,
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
        // While a file is read again, the state gets the new places of its lists after the hub.
        let session = app.files.current();
        let _turn = session.as_ref().map(|it| it.trees_turn());
        let mut hub = app.files.hub();
        self.answer(&HelloAnswer {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            run: app.run.clone(),
            limits: limits(),
            files: hub.list(),
            open_dialog: app.open_dialog.clone(),
            session: app.files.session_in(&hub),
            shows_file: show::offered(self),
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
        self.begin_anew(request.file, request.drop)?;
        let _turn = self.tab.turn(Kind::Open).await;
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

    /// For what reads a file again. Asked before it is read: that can take long, and would be
    /// for nothing. From then on a close of the file ends the request, also one of the same
    /// tab, which therefore need not wait for it. [`put_back`](Self::put_back) asks again.
    pub fn begin_anew(&self, file: FileId, dropped: Option<u64>) -> Result<(), Failure> {
        {
            let hub = self.app.files.hub();
            hub.file(file)?.may_be_dropped(dropped)?;
            self.call.end_with(Holder::AnyStateOf(file));
        }
        self.next_may_begin();
        Ok(())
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
            && failure.code() == ErrorCode::Changed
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
        let laid = files.moment(&file, &track).laid;
        if !laid.is_empty() {
            let (work, cancel) = (&self.app.work, self.call.cancel.clone());
            let ask = move || laid.is_gone(&cancel);
            if work.run(&work.records, ask).await?? {
                return Err(bigjson_core::error::Error::ContainerGone.into());
            }
        }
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
            Some(condition) => {
                // A step that comes before the answer is seen in the turn of the answer.
                let moment = files.moment(&file, &track);
                Some(Filter::open_at(files, &track, condition, moment)?)
            }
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
            return Err(bad_request(terminal::TOO_MANY_KEPT_IDS.as_str()));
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
        let files = &self.app.files;
        let (file, container) = (request.file, &request.container);
        if let Some(ids) = analyze::several(files, file, container, &request.more)? {
            drop(charge);
            return files.answer_common(&self.tab, &self.call, &ids).await;
        }
        let (_file, track) = self.track(request.file, request.container).await?;
        drop(charge);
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

#[cfg(test)]
#[path = "../../tests/support/examples.rs"]
mod examples;

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use bigjson_core::limits::GIB;
    use clap::Parser;
    use serde_json::{Value, json};
    use tokio::runtime::{Builder, Runtime};

    use super::*;
    use crate::browse::shown_path;
    use crate::cli::Options;
    use crate::files::pending::{hold_steps, note_step, pretend};
    use crate::files::threads;
    use crate::folders::Folders;
    use crate::protocol::{RecordId, RequestMessage, ViewId};
    use crate::server::Running;
    use crate::server::testing::{Gate, Hooks, app, guessed_filter_bytes, start_with};
    use crate::session::saved::Gates;

    /// After this time a test ends, whatever it waits for.
    const PATIENCE: Duration = Duration::from_secs(20);

    /// A server whose requests come from here and not from a connection.
    struct Place {
        /// `None` when it has ended.
        running: Option<Running>,
        runtime: Runtime,
        folder: tempfile::TempDir,
    }

    impl Place {
        fn new(args: &[&str]) -> Self {
            Self::with(args, Hooks::default())
        }

        fn with(args: &[&str], hooks: Hooks) -> Self {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let mut runtime = Builder::new_multi_thread();
            // So few that they are all gone when requests wait on them.
            let runtime = runtime.worker_threads(2).enable_all().build();
            let runtime = runtime.expect("a runtime");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let args = [&["bigjson", "--port", "0"], args].concat();
            let options = Options::try_parse_from(args).expect("the options are right");
            let hooks = Hooks {
                no_watcher: true,
                ..hooks
            };
            let running = runtime.block_on(start_with(options, folders, hooks));
            Self {
                running: Some(running.expect("it starts")),
                runtime,
                folder,
            }
        }

        /// The path of a file here as a session has it: on a Mac the temporary folder is behind
        /// a link.
        fn real(&self, name: &str) -> PathBuf {
            let folder = std::fs::canonicalize(self.folder.path());
            folder.expect("it is there").join(name)
        }

        fn page(&self) -> Page<'_> {
            let app = app(self.running.as_ref().expect("it runs"));
            let tab = app.files.hub().add_tab().expect("it runs");
            Page {
                reader: Reader::new(app, tab),
                runtime: &self.runtime,
                last_id: 0,
                waiting: VecDeque::new(),
            }
        }

        fn write(&self, name: &str) -> PathBuf {
            let path = self.folder.path().join(name);
            std::fs::write(&path, "1\n2\n3\n").expect("it is written");
            path
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            if let Some(running) = self.running.take() {
                self.runtime.block_on(running.stop());
            }
        }
    }

    struct Page<'a> {
        reader: Reader,
        runtime: &'a Runtime,
        last_id: u64,
        waiting: VecDeque<Value>,
    }

    impl Page<'_> {
        fn send(&mut self, op: &str, mut fields: Value) -> u64 {
            self.last_id += 1;
            fields["id"] = self.last_id.into();
            fields["op"] = op.into();
            let text = fields.to_string();
            self.runtime.block_on(self.reader.receive(text.into()));
            self.last_id
        }

        /// Looks again and again: when all threads of the runtime are held, no timer runs.
        fn answer(&mut self, id: u64) -> Value {
            let until = Instant::now() + PATIENCE;
            loop {
                let mut waiting = self.waiting.iter();
                if let Some(at) = waiting.position(|message| message["re"] == id) {
                    return self.waiting.remove(at).expect("it was just there");
                }
                match self.reader.tab.next().now_or_never() {
                    Some(text) => {
                        let text = text.expect("the tab is open");
                        self.reader.tab.sent(text.len());
                        let message = serde_json::from_str(&text).expect("JSON");
                        self.waiting.push_back(message);
                    }
                    None => std::thread::sleep(Duration::from_millis(1)),
                }
                assert!(Instant::now() < until, "no answer to {id} came");
            }
        }

        fn ask(&mut self, op: &str, fields: Value) -> Value {
            let id = self.send(op, fields);
            let answer = self.answer(id);
            assert_eq!(answer.get("code"), None, "{op}: {answer}");
            answer
        }

        fn refused(&mut self, op: &str, fields: Value) -> String {
            let id = self.send(op, fields);
            let answer = self.answer(id);
            let code = answer["code"].as_str();
            code.unwrap_or_else(|| panic!("{op}: {answer}")).to_owned()
        }

        fn open(&mut self, path: &Path) -> Arc<File> {
            let path = shown_path(path);
            let file = self.ask("file.open", json!({ "path": path }));
            let id = FileId(file["file"]["id"].as_u64().expect("an id"));
            self.reader.app.files.get(id).expect("it is open")
        }

        /// The same, with its index done: only then a list in it has a name.
        fn open_known(&mut self, path: &Path) -> Arc<File> {
            let file = self.open(path);
            let itself = file.track(&ContainerPath(Vec::new()), &Cancel::new());
            let itself = itself.expect("it is open");
            let until = Instant::now() + PATIENCE;
            while !itself.progress().done {
                assert!(Instant::now() < until, "the index is not done");
                std::thread::sleep(Duration::from_millis(1));
            }
            file
        }

        fn view(&mut self, file: &File) -> ViewId {
            let fields = json!({ "file": file.id(), "container": [], "spec": null });
            let view = self.ask("view.open", fields);
            ViewId(view["view"]["id"].as_u64().expect("an id"))
        }

        /// What is noted of the hints of a view.
        fn hinted(&self, view: ViewId) -> (Option<RecordId>, Vec<RecordId>) {
            let view = self.reader.app.files.hub().view(&self.reader.tab, view);
            let view = view.expect("it is open");
            let hinted = lock(&view.hinted);
            (hinted.anchor.clone(), hinted.keep.clone())
        }
    }

    fn ids(ids: &[&str]) -> Vec<RecordId> {
        ids.iter().map(|id| RecordId((*id).to_owned())).collect()
    }

    /// While a file is read again, the hub has it before the state of the session knows where
    /// its lists are now. A tab that comes in between waits for both.
    #[test]
    fn a_tab_that_comes_during_a_reload_gets_the_new_places() {
        let place = Place::new(&["--session", "s"]);
        let path = place.real("a.json");
        let (old, new) = (r#"{"orders":[1]}"#, r#"{"before":0,"orders":[1]}"#);
        std::fs::write(&path, old).expect("it is written");
        let mut page = place.page();
        let file = page.open_known(&path);
        let path_of = |text: &str| json!([text.find("\"orders").expect("a list").to_string()]);
        let view = json!({
            "active": shown_path(&path),
            "places": [{
                "file": shown_path(&path),
                "container": path_of(old),
                "filter": "",
                "fraction": 0.0,
            }],
        });
        page.ask("session.save", json!({ "view": view }));
        let app = Arc::clone(&page.reader.app);
        let current = app.files.current().expect("a session");
        let gate = Gate::new();
        current.hold_at(Gates {
            reload: Some(gate.clone()),
            ..Gates::default()
        });
        std::fs::write(&path, new).expect("it is written");
        let until = Instant::now() + PATIENCE;
        let wait_until = |is_so: &dyn Fn() -> bool| {
            while !is_so() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let hello = std::thread::scope(|scope| {
            let reload = scope.spawn(|| {
                let _entered = place.runtime.enter();
                app.files.reload(file.id(), None).map(drop)
            });
            wait_until(&|| gate.waiting() == 1);
            let hello = scope.spawn(|| place.page().ask("hello", json!({})));
            wait_until(&|| current.waits() == 1 || hello.is_finished());
            gate.open();
            reload.join().expect("no panic").expect("it is read again");
            hello.join().expect("no panic")
        });
        let places = &hello["session"]["view"]["places"];
        assert_eq!(places[0]["container"], path_of(new), "{places}");
    }

    /// A window and a preview test the new records when the pass has not. That can take long, and
    /// ends when nobody waits for the answer any more: their threads are free again.
    #[test]
    fn a_test_of_new_records_ends_with_its_request() {
        let place = Place::new(&[]);
        let mut page = place.page();
        let file = page.open(&place.write("a.jsonl"));
        page.view(&file);
        // Each expression reads all of each text, slowly. Even a preview, which tests only some
        // of the records at first, has seconds of work.
        let text = format!("\"{}\"", "ab".repeat(500_000));
        let insert = json!({ "kind": "insert", "container": [], "after": null, "text": text });
        for _ in 0..64 {
            page.ask("change.add", json!({ "file": file.id(), "change": insert }));
        }
        let one = |n| format!("$raw matches /([ab]a|[ab]b|a[ab]|b[ab]){{{n}}}[ab]{{0,300}}[cd]/");
        // With more threads a filter needs more memory, so fewer of them are allowed.
        let filter = (301..348).fold(one(300), |filter, n| {
            let longer = format!("{filter} or {}", one(n));
            let is_allowed = guessed_filter_bytes(&longer, threads()) < 9 * GIB / 10;
            if is_allowed { longer } else { filter }
        });
        let spec = json!({ "mode": "filter", "text": filter });
        let open = json!({ "file": file.id(), "container": [], "spec": spec });
        let view = page.ask("view.open", open)["view"]["id"].clone();
        let app = Arc::clone(&page.reader.app);
        let until = Instant::now() + PATIENCE;
        let window = json!({
            "view": view,
            "from": { "fraction": 0 },
            "dir": 1,
            "count": 1,
            "inclusive": true,
        });
        let preview = json!({ "view": view, "format": "jsonl", "query": "$.map(r => r)" });
        for (op, fields, places) in [
            ("view.window", window, &app.work.windows),
            ("export.preview", preview, &app.work.looks),
        ] {
            let all = places.available_permits();
            let id = page.send(op, fields);
            // It has begun when it has a thread for a while.
            let mut looks = 0;
            while looks < 100 {
                let is_at_work = places.available_permits() < all;
                looks = if is_at_work { looks + 1 } else { 0 };
                assert!(Instant::now() < until, "{op} does not begin");
                std::thread::sleep(Duration::from_millis(1));
            }
            page.send("cancel", json!({ "target": id }));
            let until = Instant::now() + PATIENCE / 10;
            while places.available_permits() < all {
                assert!(Instant::now() < until, "{op} goes on");
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    /// The second reload begins when the hub has the first one and the state does not. It
    /// would look for the lists where they were before both.
    #[test]
    fn a_reload_right_after_another_one_loses_no_place() {
        let place = Place::new(&["--session", "s"]);
        let path = place.real("a.json");
        let texts = [
            r#"{"orders":[1]}"#,
            r#"{"b":0,"orders":[1]}"#,
            r#"{"b":0,"longer":0,"orders":[1]}"#,
        ];
        std::fs::write(&path, texts[0]).expect("it is written");
        let mut page = place.page();
        let file = page.open_known(&path);
        let path_of = |text: &str| json!([text.find("\"orders").expect("a list").to_string()]);
        let view = json!({
            "active": shown_path(&path),
            "places": [{
                "file": shown_path(&path),
                "container": path_of(texts[0]),
                "filter": "",
                "fraction": 0.0,
            }],
        });
        page.ask("session.save", json!({ "view": view }));
        let app = Arc::clone(&page.reader.app);
        let current = app.files.current().expect("a session");
        let gate = Gate::new();
        current.hold_at(Gates {
            reload: Some(gate.clone()),
            ..Gates::default()
        });
        let until = Instant::now() + PATIENCE;
        let wait_until = |is_so: &dyn Fn() -> bool| {
            while !is_so() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let reload = || {
            let _entered = place.runtime.enter();
            app.files.reload(file.id(), None).map(drop)
        };
        std::thread::scope(|scope| {
            std::fs::write(&path, texts[1]).expect("it is written");
            let first = scope.spawn(reload);
            wait_until(&|| gate.waiting() == 1);
            std::fs::write(&path, texts[2]).expect("it is written");
            let second = scope.spawn(reload);
            wait_until(&|| current.waits() == 1 || second.is_finished());
            gate.open();
            for reload in [first, second] {
                reload.join().expect("no panic").expect("it is read again");
            }
        });
        let hello = page.ask("hello", json!({}));
        let places = &hello["session"]["view"]["places"];
        assert_eq!(places[0]["container"], path_of(texts[2]), "{places}");
    }

    #[test]
    fn a_hint_is_kept_for_its_view() {
        let place = Place::new(&[]);
        let mut page = place.page();
        let file = page.open(&place.write("a.jsonl"));
        let [one, other] = [(); 2].map(|()| page.view(&file));
        assert_eq!(page.hinted(one), (None, Vec::new()));
        for (view, anchor, keep) in [
            (one, json!("0"), json!(["0", "2"])),
            (other, json!("2"), json!(["4"])),
        ] {
            page.ask(
                "view.hint",
                json!({ "view": view, "anchor": anchor, "keep": keep }),
            );
        }
        let anchor = |id: &str| Some(RecordId(id.to_owned()));
        assert_eq!(page.hinted(one), (anchor("0"), ids(&["0", "2"])));
        assert_eq!(page.hinted(other), (anchor("2"), ids(&["4"])));
        // Without a list the one before stays. The place is always the new one.
        page.ask("view.hint", json!({ "view": other, "anchor": "4" }));
        assert_eq!(page.hinted(other), (anchor("4"), ids(&["4"])));
        page.ask(
            "view.hint",
            json!({ "view": other, "anchor": null, "keep": [] }),
        );
        assert_eq!(page.hinted(other), (None, Vec::new()));
        page.ask(
            "view.hint",
            json!({ "view": other, "anchor": "2", "keep": ["2"] }),
        );
        // One that is refused changes nothing.
        let many = vec!["0"; KEPT_IDS_MAX + 1];
        let hint = json!({ "view": other, "anchor": "0", "keep": many });
        assert_eq!(page.refused("view.hint", hint), "bad_request");

        page.ask("view.close", json!({ "view": one }));
        let gone = json!({ "view": one, "anchor": "0", "keep": ["0"] });
        assert_eq!(page.refused("view.hint", gone), "not_open");
        assert_eq!(page.hinted(other), (anchor("2"), ids(&["2"])));
    }

    #[test]
    fn nothing_is_kept_of_requests_that_have_ended() {
        let place = Place::new(&[]);
        let mut page = place.page();
        for files in 0..100 {
            let sent: Vec<_> = (1..=100)
                .map(|file| page.send("change.undo", json!({ "file": files * 100 + file })))
                .collect();
            for id in sent {
                page.answer(id);
            }
        }
        // The end of a request is a moment after its answer.
        let until = Instant::now() + PATIENCE;
        while page.reader.last_steps.len() > 1 {
            page.refused("change.undo", json!({ "file": 1 }));
            assert!(Instant::now() < until, "{}", page.reader.last_steps.len());
        }
    }

    /// Whoever holds the steps of a file holds up only what is about this file.
    #[test]
    fn closing_never_waits_on_the_runtime() {
        for op in ["file.close", "file.reload"] {
            let place = Place::new(&[]);
            let (mut page, mut other) = (place.page(), place.page());
            let files: Vec<_> = (0..8)
                .map(|number| page.open(&place.write(&format!("{number}.jsonl"))))
                .collect();
            let steps: Vec<_> = files.iter().map(|file| hold_steps(file)).collect();
            let ended: Vec<_> = files
                .iter()
                .map(|file| page.send(op, json!({ "file": file.id() })))
                .collect();
            for _ in 0..20 {
                other.ask("fs.recent", json!({}));
                page.ask("fs.recent", json!({}));
            }
            let is_answered = |message: &Value| ended.iter().any(|&id| message["re"] == id);
            assert!(!page.waiting.iter().any(is_answered), "{op}");
            assert!(files.iter().all(|file| !file.is_closed()), "{op}");
            drop(steps);
            for id in &ended {
                let answer = page.answer(*id);
                assert_eq!(answer.get("code"), None, "{op}: {answer}");
            }
            assert!(files.iter().all(|file| file.is_closed()), "{op}");
        }
    }

    /// The session waits for all who take a file out of it, and everybody waits for the
    /// session. So nobody may wait for a step meanwhile.
    #[test]
    fn a_close_that_waits_holds_up_nobody() {
        for op in ["file.close", "file.reload"] {
            let place = Place::new(&[]);
            let mut pages = [place.page(), place.page(), place.page()];
            let [page, switching, other] = &mut pages;
            let files = ["a", "b", "c"].map(|name| page.open(&place.write(name)));
            let steps = hold_steps(&files[0]);
            let waits = note_step(&files[0]);
            let held = page.send(op, json!({ "file": files[0].id() }));
            let until = Instant::now() + PATIENCE;
            while !waits.is_cancelled() {
                assert!(Instant::now() < until, "{op} does not wait for the step");
                std::thread::sleep(Duration::from_millis(1));
            }
            // It needs all others out of the way.
            let name = json!({ "name": "s", "files": "current" });
            switching.ask("session.create", name);
            for file in &files[1..] {
                other.ask("file.close", json!({ "file": file.id() }));
            }
            other.ask("fs.recent", json!({}));
            drop(steps);
            page.answer(held);
        }
    }

    /// A drive can hang. Whoever closes the file need not wait for it, also in the tab that
    /// has asked for the reading, and when more are read again than may work at once.
    #[test]
    fn a_close_ends_what_reads_the_file_again() {
        for op in ["file.reload", "index.rebuild"] {
            let gate = Gate::new();
            gate.open();
            let hooks = Hooks {
                open_gate: Some(gate.clone()),
                ..Hooks::default()
            };
            let place = Place::with(&["--session", "a"], hooks);
            let mut page = place.page();
            let files: Vec<_> = (0..10)
                .map(|number| page.open(&place.write(&format!("{number}.jsonl"))))
                .collect();
            gate.close();
            let read: Vec<_> = files
                .iter()
                .map(|file| page.send(op, json!({ "file": file.id() })))
                .collect();
            let until = Instant::now() + PATIENCE;
            while gate.waiting() == 0 {
                assert!(Instant::now() < until, "nothing is read");
                std::thread::sleep(Duration::from_millis(1));
            }
            // From the last one on: it still waits for its turn.
            for (file, read) in files.iter().zip(&read).rev() {
                page.ask("file.close", json!({ "file": file.id() }));
                assert_eq!(page.answer(*read)["code"], "not_open", "{op}");
            }
            gate.open();
        }
    }

    /// A rebuild can wait for its turn for long. A change that is made meanwhile keeps the
    /// indexes.
    #[test]
    fn a_rebuild_asks_again_before_it_deletes() {
        let gate = Gate::new();
        gate.open();
        let hooks = Hooks {
            open_gate: Some(gate.clone()),
            ..Hooks::default()
        };
        let place = Place::with(&["--session", "a"], hooks);
        let mut page = place.page();
        let files: Vec<_> = (0..9)
            .map(|number| page.open(&place.write(&format!("{number}.jsonl"))))
            .collect();
        gate.close();
        // As many as may work at once.
        for file in &files[..8] {
            page.send("file.reload", json!({ "file": file.id() }));
        }
        let until = Instant::now() + PATIENCE;
        while page.reader.tab.load().working < 8 {
            assert!(Instant::now() < until, "not all of them work");
            std::thread::sleep(Duration::from_millis(1));
        }
        let folder = files[8].index_folder().expect("a session has one");
        let fields = json!({ "file": files[8].id() });
        let rebuild = page.send("index.rebuild", fields.clone());
        // It has asked, and lets the next one begin.
        page.ask("change.undo", fields);
        pretend(&files[8], 1, 3);
        gate.open();
        assert_eq!(page.answer(rebuild)["code"], "busy");
        let kept = folder.while_current(|| Ok(()));
        assert!(kept.expect("nothing is written").is_some());
    }

    #[test]
    fn a_switch_asks_about_pending_changes() {
        let place = Place::new(&[]);
        let mut page = place.page();
        let file = page.open(&place.write("a.jsonl"));
        pretend(&file, 1, 1);
        let fields = json!({ "name": "s", "files": "none" });
        let asked = page.send("session.create", fields);
        let asked = page.answer(asked);
        assert_eq!(
            (&asked["code"], &asked["message"]),
            (
                &json!("busy"),
                &json!("a.jsonl has pending changes. Discard them and switch?")
            )
        );
        assert!(!file.is_closed());
        page.ask(
            "session.create",
            json!({ "name": "s", "files": "none", "force": true }),
        );
        assert!(file.is_closed());
    }

    /// Whether a request waits for the one before it about its file, and how it ends before
    /// its time. A new request does not compile until somebody has said it here.
    fn life(request: &ClientRequest) -> (bool, Stops) {
        match request {
            ClientRequest::ChangeAdd(_)
            | ClientRequest::ChangeUndo(_)
            | ClientRequest::ChangeRedo(_)
            | ClientRequest::ChangeRevert(_)
            | ClientRequest::ChangeDiscard(_) => (true, Stops::WhenItCan),
            ClientRequest::Save(_) | ClientRequest::SaveAs(_) => {
                (true, Stops::WhenItCanAndOnlyIfTold)
            }
            ClientRequest::FileClose(_)
            | ClientRequest::FileReload(_)
            | ClientRequest::IndexRebuild(_) => (true, Stops::Never),
            ClientRequest::ViewWindow(_)
            | ClientRequest::ViewOpen(_)
            | ClientRequest::RecordGet(_)
            | ClientRequest::ProfileGet(_)
            | ClientRequest::Export(_)
            | ClientRequest::ExportPreview(_)
            | ClientRequest::ContainerNamed(_)
            | ClientRequest::FileShow(_) => (false, Stops::AtOnce),
            ClientRequest::Hello(_)
            | ClientRequest::PrefsGet(_)
            | ClientRequest::PrefsSet(_)
            | ClientRequest::FsList(_)
            | ClientRequest::FsComplete(_)
            | ClientRequest::FsRecent(_)
            | ClientRequest::FsLocate(_)
            | ClientRequest::FileOpen(_)
            | ClientRequest::ViewHint(_)
            | ClientRequest::ViewClose(_)
            | ClientRequest::TallyOpen(_)
            | ClientRequest::TallyClose(_)
            | ClientRequest::Analyze(_)
            | ClientRequest::QueryAnalyze(_)
            | ClientRequest::Cancel(_)
            | ClientRequest::SessionList(_)
            | ClientRequest::SessionOpen(_)
            | ClientRequest::SessionCreate(_)
            | ClientRequest::SessionRename(_)
            | ClientRequest::SessionDuplicate(_)
            | ClientRequest::SessionDelete(_)
            | ClientRequest::SessionSave(_)
            | ClientRequest::SessionMend(_)
            | ClientRequest::IndexList(_)
            | ClientRequest::IndexCreate(_)
            | ClientRequest::IndexStop(_)
            | ClientRequest::IndexDelete(_)
            | ClientRequest::StagesGet(_)
            | ClientRequest::StagesChange(_)
            | ClientRequest::StagesText(_)
            | ClientRequest::StorageGet(_)
            | ClientRequest::StorageClear(_)
            | ClientRequest::ChangeList(_)
            | ClientRequest::ChangesExport(_)
            | ClientRequest::BulkPreview(_)
            | ClientRequest::ContainerFind(_)
            | ClientRequest::SchemaInfer(_) => (false, Stops::Never),
        }
    }

    #[test]
    fn each_request_has_its_life() {
        for text in examples::all() {
            let message: RequestMessage = serde_json::from_str(text).expect("it is right");
            let fields: Value = serde_json::from_str(text).expect("JSON");
            let (is_in_order, how) = life(&message.request);
            let file = is_in_order.then(|| FileId(fields["file"].as_u64().expect("a file")));
            assert_eq!(in_order(&message.request), file, "{text}");
            assert_eq!(stops(&message.request), how, "{text}");
        }
    }

    /// Reading can take long, and it would be for nothing.
    #[test]
    fn a_refused_reload_reads_nothing() {
        let place = Place::new(&[]);
        let mut page = place.page();
        let path = place.write("a.jsonl");
        let file = page.open(&path);
        pretend(&file, 1, 3);
        std::fs::remove_file(path).expect("it is deleted");
        let fields = json!({ "file": file.id() });
        assert_eq!(page.refused("file.reload", fields), "busy");
        let fields = json!({ "file": file.id(), "drop": 3 });
        assert_eq!(page.refused("file.reload", fields), "not_found");
        assert!(!file.is_closed());
    }

    /// The indexes are deleted before the file is read, so it is asked before that.
    #[test]
    fn a_refused_rebuild_leaves_the_indexes() {
        let place = Place::new(&["--session", "a"]);
        let mut page = place.page();
        let file = page.open(&place.write("a.jsonl"));
        let folder = file.index_folder().expect("a session has one");
        assert!(folder.identity().is_some());
        // Whoever deletes the indexes gives the folder up.
        let is_kept = || {
            let kept = folder.while_current(|| Ok(()));
            kept.expect("nothing is written").is_some()
        };
        pretend(&file, 1, 3);
        for drop in [json!({}), json!({ "drop": 2 })] {
            let mut fields = drop;
            fields["file"] = json!(file.id());
            assert_eq!(page.refused("index.rebuild", fields.clone()), "busy");
            assert_eq!(page.refused("file.reload", fields), "busy");
        }
        assert!(is_kept());
        assert!(!file.is_closed());
        page.ask("index.rebuild", json!({ "file": file.id(), "drop": 3 }));
        let new = page.reader.app.files.get(file.id()).expect("it is open");
        assert_eq!((new.rev(), new.pending_now().count), (4, 0));
        assert!(!is_kept());
    }
}
