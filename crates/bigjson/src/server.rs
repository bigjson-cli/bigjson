//! The local server: it opens the files, binds a port of this computer, and
//! answers the page (design spec, section 12).
//!
//! It is the security boundary: any page in the user's browser and any program
//! on the computer can send requests to it. `http` holds the checks.

use std::ffi::OsStr;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::Router;
use bigjson_core::cancel::Cancel;
use bigjson_core::limits::{
    FIRST_PORT, LAST_PORT, PIPE_START_WAIT, RESERVED_HANDLES, SOURCE_FILES_MAX,
    SOURCE_FILES_UNASKED_MAX, START_FAILURES_TOLD,
};
use bigjson_text::{Text, files as files_texts, sessions as sessions_texts, terminal};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

mod access;
mod addresses;
mod connection;
mod download;
mod http;
mod program;
#[doc(hidden)]
pub mod testing;
mod upload;
pub(crate) mod work;

#[cfg(test)]
pub(crate) use program::tests::use_the_stack;
pub(crate) use program::{
    END_TIME_MAX, Interrupts, complain, hide_panics, printable, runtime, say_problem,
};

use access::{Hosts, Token};
use connection::{Closer, Connections};
use download::Downloads;
use testing::{Handles, Hooks};
use work::Work;

use crate::browse::{Access, Browser, shown_path};
use crate::cli::Options;
use crate::failure::Failure;
use crate::files::{Added, Files, Loss, no_handles};
use crate::folders::{Folders, random_name};
use crate::pipe::{self, DeletedAtEnd, Notices};
use crate::prefs::{Store, starred};
use crate::protocol::{ErrorCode, FileKind, SessionInfo, SessionState};
use crate::saved_sessions::{Locked, SavedSessions, State, same_name};
use crate::session::saved::{Current, no_locks};
use crate::session::switch::Sessions;
use crate::sources::{self, Step, TooMany};

/// How long each step of [`Running::stop`] waits for what does not end by
/// itself. What still runs then hangs in the system.
const STOP_TIME_MAX: Duration = Duration::from_millis(700);

/// How much longer it waits for exports and saves that were stopped. One that is bringing
/// its last bytes to the disk ends only then, and until it has ended its
/// unfinished file is still there.
const WRITERS_STOP_TIME_MAX: Duration = Duration::from_secs(10);

/// How long it waits for the session to be written. On a disk that hangs that never ends.
const SESSION_END_TIME_MAX: Duration = Duration::from_secs(10);

/// Whether the page of the program offers editing. `false` for a release in which a save
/// does not work yet, so the page shows nothing of editing. **To take out when the last
/// package of phase 3 is merged**, with [`editing_offered`] and its variable.
const EDITING_OFFERED: bool = false;

/// Switches editing on all the same, with the value `yes`: for contributors and tests.
const EDITING_VARIABLE: &str = "BIGJSON_EDITING";

fn editing_offered(variable: Option<&OsStr>) -> bool {
    EDITING_OFFERED || variable.is_some_and(|value| value == "yes")
}

/// What all requests share.
pub(crate) struct App {
    /// A random name for this run.
    pub run: String,
    token: Token,
    hosts: Hosts,
    pub read_only: bool,
    /// Whether the page offers editing. Requests are answered either way.
    pub editing: bool,
    /// The folder of the command line in which the file dialog opens.
    pub open_dialog: Option<String>,
    pub browser: Browser,
    pub store: Store,
    pub files: Files,
    pub sessions: Sessions,
    pub downloads: Downloads,
    pub work: Work,
    pub hooks: Hooks,
    /// Becomes true, or is closed, when the server stops.
    stop: watch::Receiver<bool>,
}

impl App {
    /// Returns when the server stops.
    pub async fn stopped(&self) {
        let _ = self.stop.clone().wait_for(|stop| *stop).await;
    }
}

/// A server that runs. Dropped without [`stop`](Self::stop), it stops too, but
/// nobody waits for it.
pub struct Running {
    urls: Vec<String>,
    address: SocketAddr,
    failures: Vec<Failure>,
    app: Arc<App>,
    stop: watch::Sender<bool>,
    server: JoinHandle<()>,
    /// What comes up later about standard input.
    notices: mpsc::UnboundedReceiver<String>,
    /// Another thread closes the files. It can hang, and nobody else may do the same then.
    is_stopping: bool,
    /// Dropped after everything has stopped.
    _pipe: DeletedAtEnd,
}

/// Opens the files, binds the port, and serves until [`Running::stop`]. Does
/// not open a browser and prints nothing. `--clear-cache` empties the cache
/// first.
///
/// # Errors
///
/// See [`StartError`].
pub async fn start(options: Options, folders: Folders) -> Result<Running, StartError> {
    start_with(options, folders, Hooks::default()).await
}

/// [`start`] with changes for tests.
///
/// # Errors
///
/// See [`StartError`].
pub async fn start_with(
    options: Options,
    folders: Folders,
    hooks: Hooks,
) -> Result<Running, StartError> {
    let work = Work::new();
    let host = options.host.unwrap_or(addresses::OWN_COMPUTER);
    let port = options.port;
    let read_only = options.read_only;
    // Held here, so that the copy of standard input also goes when the start
    // fails, or when nobody waits for it any more.
    let pipe = DeletedAtEnd::default();
    let (notifier, notices) = mpsc::unbounded_channel();
    let prepared = {
        let (work, hooks) = (work.clone(), hooks.clone());
        let pipe = PipeLinks {
            place: pipe.0.clone(),
            notices: notifier,
        };
        tokio::task::spawn_blocking(move || prepare(options, folders, work, hooks, pipe))
            .await
            .map_err(|_| StartError::Other(work::internal()))??
    };
    let bound = async {
        let (token, run) = secrets().map_err(StartError::Other)?;
        let listener = bind(host, port).await?;
        let address = listener.local_addr().map_err(not_bound)?;
        Ok((token, run, listener, address))
    };
    let (token, run, listener, address) = match bound.await {
        Ok(bound) => bound,
        Err(error) => {
            stop_files(&prepared.files, &hooks).await;
            return Err(error);
        }
    };

    let reachable = addresses::reachable(host);
    let urls = reachable
        .iter()
        .map(|&host| addresses::link(host, address.port(), token.as_str()))
        .collect();
    let (stop, stopping) = watch::channel(false);
    let app = Arc::new(App {
        run,
        token,
        hosts: Hosts {
            addresses: reachable,
        },
        read_only,
        editing: editing_offered(std::env::var_os(EDITING_VARIABLE).as_deref()),
        open_dialog: prepared.open_dialog,
        browser: prepared.browser,
        store: prepared.store,
        files: prepared.files,
        sessions: prepared.sessions,
        downloads: prepared.downloads,
        work,
        hooks,
        stop: stopping,
    });
    let router = Router::new()
        .fallback(http::answer)
        .with_state(Arc::clone(&app))
        .into_make_service_with_connect_info::<Closer>();
    let until = Arc::clone(&app);
    let server = tokio::spawn(async move {
        let serving = axum::serve(Connections(listener), router)
            .with_graceful_shutdown(async move { until.stopped().await });
        if let Err(error) = serving.await {
            tracing::error!("The server ended: {error}");
        }
    });
    tracing::info!("Serving on {address}");
    Ok(Running {
        urls,
        address,
        failures: prepared.failures,
        app,
        stop,
        server,
        notices,
        is_stopping: false,
        _pipe: pipe,
    })
}

impl Running {
    /// The links to print, one for each address, with the token.
    #[must_use]
    pub fn urls(&self) -> &[String] {
        &self.urls
    }

    #[must_use]
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// What to say in the terminal at the start: files of the command line that
    /// could not be opened, and folders of the cache that are left alone.
    #[must_use]
    pub fn failures(&self) -> &[Failure] {
        &self.failures
    }

    /// The next sentence for the terminal about something that came up after the
    /// start. Waits for one, and for ever when none can come any more.
    pub async fn notice(&mut self) -> String {
        match self.notices.recv().await {
            Some(notice) => notice,
            None => std::future::pending().await,
        }
    }

    /// The pending changes that nobody has saved, and the saves that run.
    pub(crate) fn changes_at_risk(&self) -> Loss {
        self.app.files.changes_at_risk()
    }

    /// Closes all connections, stops all work, writes the session, and returns. Gives
    /// what to say in the terminal: that the session could not be written. A save that
    /// is giving its file the name comes to its end; pending changes are lost.
    pub async fn stop(self) -> Vec<Failure> {
        self.stop_within(WRITERS_STOP_TIME_MAX).await
    }

    /// The same for somebody who waits only so long for what is being written, and looks
    /// afterwards what is left of it.
    pub(crate) async fn stop_within(mut self, writers: Duration) -> Vec<Failure> {
        let App {
            files, work, hooks, ..
        } = &*self.app;
        // The hub does it again when it closes the files. But the pages hear of the end before
        // that, and a save must not get past its last moment in between.
        files.stop_saves();
        self.stop.send_replace(true);
        self.is_stopping = true;
        let told = stop_files(files, hooks).await;
        self.app.downloads.stop();
        if tokio::time::timeout(STOP_TIME_MAX, &mut self.server)
            .await
            .is_err()
        {
            self.server.abort();
        }
        tokio::join!(work.saves_ended(writers), work.exports_ended(writers));
        work.idle(STOP_TIME_MAX).await;
        told
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.send_replace(true);
        if !self.is_stopping {
            self.app.files.stop();
        }
        self.app.downloads.stop();
    }
}

/// Closes the files and writes the session, on a thread that may hang.
async fn stop_files(files: &Files, hooks: &Hooks) -> Vec<Failure> {
    let files = files.clone();
    let stopped = tokio::task::spawn_blocking(move || files.stop());
    let most = hooks.session_end_max.unwrap_or(SESSION_END_TIME_MAX);
    match tokio::time::timeout(most, stopped).await {
        Ok(told) => told.unwrap_or_else(|_| vec![work::internal()]),
        Err(_) => vec![Failure::said(
            ErrorCode::WriteFailed,
            sessions_texts::ENDS_WITHOUT_DISK.clone(),
        )],
    }
}

/// Why the server did not start.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("{}", terminal::port_in_use(u64::from(*.0)))]
    PortInUse(u16),
    #[error(
        "{}",
        terminal::no_free_port(u64::from(FIRST_PORT), u64::from(LAST_PORT))
    )]
    NoFreePort,
    /// The reason for each file is inside.
    #[error("{}", terminal::NO_FILE_OPENED)]
    NoFileOpened(Vec<Failure>),
    #[error("{}", terminal::needs_yes(*.0 as u64, SOURCE_FILES_UNASKED_MAX as u64))]
    NeedsYes(usize),
    #[error("{}", terminal::too_many_files(SOURCE_FILES_MAX as u64))]
    TooManyFiles,
    /// A wrong `--root`, no home folder, an address that is not of this
    /// computer, a session that cannot be opened.
    #[error("{0}")]
    Other(Failure),
}

impl StartError {
    /// 2 when other options are needed, as clap does for wrong ones.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::NeedsYes(_) | Self::TooManyFiles => 2,
            Self::PortInUse(_) | Self::NoFreePort | Self::NoFileOpened(_) | Self::Other(_) => 1,
        }
    }
}

/// The whole program without `export`: `main` calls it with the options of
/// [`Command::Serve`](crate::cli::Command::Serve). A [`StartError`] gives its [`exit_code`](StartError::exit_code).
#[must_use]
pub fn run(options: Options) -> ExitCode {
    program::run(options)
}

/// What is there before the port is bound.
struct Prepared {
    open_dialog: Option<String>,
    browser: Browser,
    store: Store,
    files: Files,
    sessions: Sessions,
    downloads: Downloads,
    failures: Vec<Failure>,
}

/// What the reader of standard input needs from the server around it.
struct PipeLinks {
    place: pipe::Place,
    notices: Notices,
}

/// Blocks.
fn prepare(
    options: Options,
    folders: Folders,
    work: Work,
    hooks: Hooks,
    pipe: PipeLinks,
) -> Result<Prepared, StartError> {
    if options.clear_cache
        && let Err(failure) = folders.clear_cache()
    {
        // The files can be opened all the same.
        tracing::warn!("{failure}");
    }
    let old = folders.remove_old_copies(SystemTime::now());
    tracing::debug!("Deleted {old} old copies");
    let left_alone = folders.left_alone();
    let downloads = Downloads::new(folders.downloads());
    downloads.remove_old(SystemTime::now());
    let access = Access::new(&options.root, &folders).map_err(StartError::Other)?;
    let (store, prefs_failure) = Store::open(&folders.config);
    let browser = Browser::new(folders.clone(), access.clone());
    // Also without a session: what a crash has left in their folder is deleted.
    let sessions = open_sessions(&folders, options.session_dir.as_deref())?;
    let steps = sources::steps(
        &options.sources,
        options.kind,
        &browser,
        &folders.start,
        &mut io::stdin(),
    );
    let steps = steps.map_err(|too_many| match too_many {
        TooMany::Unasked(count) => StartError::NeedsYes(count),
        TooMany::Refused => StartError::TooManyFiles,
    })?;
    // Nothing is made before the number of files is known to be right.
    let session = options.session.as_deref();
    let session = session.map(|name| open_session(&sessions, name, &store));
    let session = session.transpose().map_err(StartError::Other)?;
    let is_given = options.session_dir.is_some();
    let sessions = Sessions::new(sessions, is_given, pipe.notices.clone(), &hooks);
    let files = Files::new(folders, access, !options.no_cache, work, hooks.clone());
    let mut said = Vec::new();
    let current = session.map(|(locked, notes)| {
        said = notes;
        let current = sessions.current(locked, &hooks);
        restore(&current, &steps, &files, &mut said);
        current
    });

    let Opened {
        open_dialog,
        mut failures,
        is_any_open,
        said_on_the_page,
    } = open_all(steps, options.kind, &files, &browser, &store, &pipe, &hooks);
    said.extend(said_on_the_page);
    let has_named = !options.sources.list.is_empty();
    if current.is_none() && has_named && !is_any_open && open_dialog.is_none() {
        files.stop();
        return Err(StartError::NoFileOpened(failures));
    }
    if let Some(current) = &current {
        // That it was used, and what was added to it.
        failures.extend(current.write());
        current.has_started();
    }
    files.report_to_first_tab(prefs_failure.into_iter().chain(in_short(&failures, true)));
    failures.extend(said);
    // Only for the terminal: the page says it when somebody drops or exports a
    // file.
    failures.extend(
        left_alone
            .into_iter()
            .map(|text| Failure::repeated(ErrorCode::Internal, text)),
    );
    Ok(Prepared {
        open_dialog,
        browser,
        store,
        files,
        sessions,
        downloads,
        failures,
    })
}

/// The folder of sessions: `given` with `--session-dir`, or that of the user.
fn open_sessions(folders: &Folders, given: Option<&Path>) -> Result<SavedSessions, StartError> {
    let given = given.map(|given| folders.start.join(given));
    SavedSessions::new(folders, given.as_deref()).map_err(StartError::Other)
}

/// Opens the session with this name, or makes it. Blocks. Also gives what to say in the
/// terminal.
fn open_session(
    sessions: &SavedSessions,
    name: &str,
    store: &Store,
) -> Result<(Locked, Vec<Failure>), Failure> {
    let note = |text: Text| Failure::said(ErrorCode::Internal, text);
    let mut notes = Vec::new();
    let locked = loop {
        if let Some(id) = sessions.find(name)? {
            let locked = sessions.open(&id)?;
            // Only somebody who copies folders by hand can do this.
            let entries = sessions.list()?;
            let count = entries
                .iter()
                .filter(|entry| same_name(&entry.info.name, name))
                .count();
            if count > 1 {
                notes.push(note(sessions_texts::same_name(count as u64, name)));
            }
            break locked;
        }
        // It starts with the filters and the queries that the user has marked.
        let prefs = store.prefs();
        let state = State {
            history: starred(prefs.history),
            queries: starred(prefs.queries),
            ..State::default()
        };
        match sessions.create(name, state) {
            // Another bigjson was faster.
            Err(failure) if failure.code == ErrorCode::Exists => {}
            created => break created?,
        }
    };
    if !locked.has_lock() {
        notes.push(note(no_locks(name)));
    }
    Ok((locked, notes))
}

/// Opens the files of the session, and says in the terminal which are missing.
fn restore(current: &Arc<Current>, steps: &[Step], files: &Files, said: &mut Vec<Failure>) {
    for step in steps {
        if let Step::Open { path, kind, .. } = step {
            files.allow(current, path, *kind);
        }
    }
    files.restore(current);
    let state = current.locked().state();
    let held = state.files.iter().filter(|file| file.is_held).count();
    if held > 0 {
        let who = if current.locked().is_own() {
            &sessions_texts::PAGE_ASKS
        } else {
            &sessions_texts::PAGE_ASKS_AS_ANOTHER_MADE_IT
        };
        let text = sessions_texts::not_opened(held as u64, who);
        said.push(Failure::said(ErrorCode::Internal, text));
    }
    said.extend(current.why_missing());
}

/// Lists the sessions, one on a line, for `--sessions`.
///
/// # Errors
///
/// The folder of sessions cannot be used.
pub(crate) fn list_sessions(
    folders: &Folders,
    given: Option<&Path>,
) -> Result<Vec<String>, StartError> {
    let sessions = open_sessions(folders, given)?;
    let entries = sessions.list().map_err(StartError::Other)?;
    if entries.is_empty() {
        let folder = shown_path(sessions.folder());
        return Ok(vec![sessions_texts::none_in(folder).into()]);
    }
    let now = SystemTime::now();
    Ok(entries
        .iter()
        .map(|entry| line_of(&entry.info, now))
        .collect())
}

fn line_of(info: &SessionInfo, now: SystemTime) -> String {
    let SessionInfo {
        name,
        state,
        files,
        first,
        bytes,
        used_at,
        ..
    } = info;
    let word = match state {
        SessionState::Elsewhere => Some(&sessions_texts::WORD_ELSEWHERE),
        SessionState::Damaged => Some(&sessions_texts::WORD_DAMAGED),
        SessionState::Free | SessionState::Open => None,
    };
    let word = word.map_or_else(String::new, |word| format!("  {word}"));
    let more = if *files > first.len() as u64 {
        ", …"
    } else {
        ""
    };
    let named = if first.is_empty() {
        String::new()
    } else {
        format!(" ({}{more})", first.join(", "))
    };
    let count = sessions_texts::file_count(*files);
    let used = ago(now, *used_at);
    let bytes = size(*bytes);
    format!("{name}  {count}{named}  {bytes}  {used}{word}")
}

/// A size as the page writes it: 1 KB has 1,024 bytes.
fn size(bytes: u64) -> String {
    let mut unit = "B";
    let mut number = bytes as f64;
    for next in ["KB", "MB", "GB", "TB"] {
        if number < 1_024.0 {
            break;
        }
        number /= 1_024.0;
        unit = next;
    }
    if number < 10.0 && unit != "B" {
        format!("{number:.1} {unit}")
    } else {
        format!("{number:.0} {unit}")
    }
}

/// `used_at` is in milliseconds since 1970. A time that is still to come counts as now.
fn ago(now: SystemTime, used_at: i64) -> String {
    let used_at = Duration::from_millis(u64::try_from(used_at).unwrap_or(0));
    let now = now.duration_since(SystemTime::UNIX_EPOCH);
    let minutes = now.unwrap_or_default().saturating_sub(used_at).as_secs() / 60;
    let text = match minutes {
        0 => sessions_texts::USED_NOW.clone(),
        1..60 => sessions_texts::minutes_ago(minutes),
        60..1_440 => sessions_texts::hours_ago(minutes / 60),
        _ => sessions_texts::days_ago(minutes / 1_440),
    };
    text.into()
}

/// What opening the files of the command line has given.
struct Opened {
    open_dialog: Option<String>,
    failures: Vec<Failure>,
    /// Also when standard input can still open.
    is_any_open: bool,
    /// Failures that the page shows in another way: the files are missing in the open
    /// session.
    said_on_the_page: Vec<Failure>,
}

/// Goes through the steps in their order. Blocks.
fn open_all(
    steps: Vec<Step>,
    kind: Option<FileKind>,
    files: &Files,
    browser: &Browser,
    store: &Store,
    pipe: &PipeLinks,
    hooks: &Hooks,
) -> Opened {
    let current = files.current();
    // The last one is on the screen.
    let mut last = None;
    let mut said_on_the_page = Vec::new();
    let mut not_opened = |path: &Path, kind, origin, failure: Failure, failures: &mut Vec<_>| {
        let Some(current) = &current else {
            failures.push(failure);
            return;
        };
        match files.add_missing(current, path, kind, origin, failure.clone()) {
            Added::New => said_on_the_page.push(failure),
            // It was said when the session was opened.
            Added::Known => {}
            Added::NotRemembered => failures.push(failure),
        }
    };
    let mut open_dialog = None;
    let mut failures = Vec::new();
    let mut is_any_open = false;
    let mut recent = Vec::new();
    let mut spare = SpareHandles::take(hooks);
    let mut left_out = 0_usize;
    for step in steps {
        match step {
            Step::Open {
                path, kind, origin, ..
            } if left_out > 0 => {
                // The session can have opened it already.
                if let Some(open) = files.open_at(&path) {
                    is_any_open = true;
                    last = Some(open);
                    continue;
                }
                left_out += 1;
                if current.is_some() {
                    not_opened(&path, kind, origin, no_handles(), &mut failures);
                }
            }
            Step::Open {
                path,
                kind,
                is_plain,
                origin,
            } => match files.open_from(&path, kind, origin.clone(), &Cancel::new()) {
                Ok(file) => {
                    is_any_open = true;
                    last = Some(file.path().to_owned());
                    recent.push(file);
                }
                Err(_) if spare.are_needed() => {
                    left_out = 1;
                    spare = SpareHandles::default();
                    if current.is_some() {
                        not_opened(&path, kind, origin, no_handles(), &mut failures);
                    }
                }
                Err(failure) if is_plain && failure.code == ErrorCode::IsFolder => {
                    match browser.access().resolve(&path) {
                        Ok(folder) => {
                            open_dialog.get_or_insert_with(|| shown_path(&folder));
                        }
                        Err(failure) => failures.push(failure),
                    }
                }
                Err(failure) => not_opened(&path, kind, origin, failure, &mut failures),
            },
            Step::Data => match open_input(kind, files, browser, pipe, hooks) {
                Ok(()) => {
                    is_any_open = true;
                    last = files.own_copy_if_open().or(last);
                }
                Err(failure) => failures.push(failure),
            },
            Step::Failed(failure) => failures.push(failure),
        }
    }
    if left_out > 0 {
        failures.push(Failure::said(
            ErrorCode::ReadFailed,
            files_texts::left_out(left_out as u64),
        ));
    }
    if let (Some(current), Some(last)) = (&current, &last) {
        files.show_first(current, last);
    }
    // Together, because the list is stored each time.
    if let Err(failure) = store.add_all_recent(recent.iter().map(|file| file.path())) {
        tracing::warn!("{failure}");
    }
    Opened {
        open_dialog,
        failures,
        is_any_open,
        said_on_the_page,
    }
}

/// Starts to read standard input, and waits a moment until it can be shown.
fn open_input(
    kind: Option<FileKind>,
    files: &Files,
    browser: &Browser,
    pipe: &PipeLinks,
    hooks: &Hooks,
) -> Result<(), Failure> {
    let (place, notices) = (pipe.place.clone(), pipe.notices.clone());
    // A test gives its own.
    let given = hooks
        .piped_input
        .as_ref()
        .and_then(testing::PipedInput::take);
    let input: Box<dyn io::Read + Send> = match given {
        Some(given) => Box::new(given),
        None => Box::new(io::stdin()),
    };
    let mut opening = pipe::follow(input, kind, files, browser, place, notices)?;
    let wait = async { tokio::time::timeout(PIPE_START_WAIT, &mut opening).await };
    if let Ok(opened) = Handle::current().block_on(wait) {
        return opened.unwrap_or_else(|_| Err(work::internal()));
    }
    // From here on the reader tells a failure itself. It can have ended just now.
    opening.close();
    opening.try_recv().unwrap_or_else(|_| {
        let _ = pipe
            .notices
            .send(terminal::INPUT_NOT_OPEN_YET.as_str().to_owned());
        Ok(())
    })
}

/// File handles that nothing else gets while many files are opened. Without them
/// those files could take the last one, and the server could not even answer.
#[derive(Default)]
pub(crate) struct SpareHandles {
    held: Vec<std::fs::File>,
    /// Of a test.
    counted: Option<Handles>,
}

impl SpareHandles {
    pub fn take(hooks: &Hooks) -> Self {
        let nothing = if cfg!(windows) { "NUL" } else { "/dev/null" };
        let handles = (0..RESERVED_HANDLES).map(|_| std::fs::File::open(nothing));
        Self {
            held: handles.map_while(Result::ok).collect(),
            counted: hooks.handles.clone(),
        }
    }

    /// Whether the system gives no further one.
    pub fn are_needed(&self) -> bool {
        let one = self.held.first();
        one.is_some_and(|handle| handle.try_clone().is_err())
            || self.counted.as_ref().is_some_and(Handles::are_gone)
    }
}

/// The page shows one message after the other, so it is told only of the first
/// ones, and how many there are.
pub(crate) fn in_short(failures: &[Failure], is_at_start: bool) -> Vec<Failure> {
    let told = failures.iter().take(START_FAILURES_TOLD).cloned();
    let others = failures.len().saturating_sub(START_FAILURES_TOLD);
    let rest = (others > 0).then(|| {
        let text = if is_at_start {
            terminal::more_problems_at_start(others as u64)
        } else {
            terminal::more_problems(others as u64)
        };
        Failure::said(ErrorCode::Internal, text)
    });
    told.chain(rest).collect()
}

/// Puts a file first in the list of recent files. A failure is no reason not to
/// show the file.
pub(crate) fn remember(store: &Store, file: &Path) {
    if let Err(failure) = store.add_recent(file) {
        tracing::warn!("{failure}");
    }
}

/// The token and the name of this run.
fn secrets() -> Result<(Token, String), Failure> {
    let failure = |error: String| Failure::said(ErrorCode::Internal, terminal::no_random(error));
    let token = Token::new().map_err(|error| failure(error.to_string()))?;
    let run = random_name().map_err(|error| failure(error.to_string()))?;
    Ok((token, run))
}

async fn bind(host: IpAddr, port: Option<u16>) -> Result<TcpListener, StartError> {
    if let Some(port) = port {
        return TcpListener::bind((host, port)).await.map_err(|error| {
            if error.kind() == io::ErrorKind::AddrInUse {
                StartError::PortInUse(port)
            } else {
                not_bound(error)
            }
        });
    }
    for port in FIRST_PORT..=LAST_PORT {
        match TcpListener::bind((host, port)).await {
            Ok(listener) => return Ok(listener),
            // Windows refuses ports that it keeps for itself.
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied
                ) => {}
            Err(error) => return Err(not_bound(error)),
        }
    }
    Err(StartError::NoFreePort)
}

fn not_bound(error: io::Error) -> StartError {
    StartError::Other(Failure::said(
        ErrorCode::Internal,
        terminal::address_unusable(error),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_variable_with_yes_switches_editing_on() {
        assert!(!editing_offered(None));
        for other in ["", "no", "1", "true", "YES", "yes "] {
            assert!(!editing_offered(Some(OsStr::new(other))), "{other:?}");
        }
        assert!(editing_offered(Some(OsStr::new("yes"))));
    }
}
