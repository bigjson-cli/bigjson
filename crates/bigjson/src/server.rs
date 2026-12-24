//! The local server: it opens the files, binds a port of this computer, and
//! answers the page (design spec, section 12).
//!
//! It is the security boundary: any page in the user's browser and any program
//! on the computer can send requests to it. `http` holds the checks.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::Router;
use bigjson_core::limits::{
    FIRST_PORT, LAST_PORT, PIPE_START_WAIT, RESERVED_HANDLES, SOURCE_FILES_MAX,
    SOURCE_FILES_UNASKED_MAX, START_FAILURES_TOLD,
};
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

use access::{Hosts, Token};
use connection::{Closer, Connections};
use download::Downloads;
use testing::Hooks;
use work::Work;

use crate::browse::{Access, Browser, shown_path};
use crate::cli::Options;
use crate::failure::Failure;
use crate::files::Files;
use crate::folders::{Folders, random_name};
use crate::pipe::{self, DeletedAtEnd, Notices};
use crate::prefs::Store;
use crate::protocol::{ErrorCode, FileKind};
use crate::sources::{self, Step, TooMany};

/// How long each step of [`Running::stop`] waits for what does not end by
/// itself. What still runs then hangs in the system.
const STOP_TIME_MAX: Duration = Duration::from_millis(700);

/// How much longer it waits for exports that were stopped. One that is bringing
/// its last bytes to the disk ends only then, and until it has ended its
/// unfinished file is still there.
const EXPORT_STOP_TIME_MAX: Duration = Duration::from_secs(10);

/// What all requests share.
pub(crate) struct App {
    /// A random name for this run.
    pub run: String,
    token: Token,
    hosts: Hosts,
    pub read_only: bool,
    /// The folder of the command line in which the file dialog opens.
    pub open_dialog: Option<String>,
    pub browser: Browser,
    pub store: Store,
    pub files: Files,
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
            prepared.files.stop();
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
        open_dialog: prepared.open_dialog,
        browser: prepared.browser,
        store: prepared.store,
        files: prepared.files,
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

    /// Closes all connections, stops all work, and returns.
    pub async fn stop(mut self) {
        self.stop.send_replace(true);
        self.app.files.stop();
        self.app.downloads.stop();
        if tokio::time::timeout(STOP_TIME_MAX, &mut self.server)
            .await
            .is_err()
        {
            self.server.abort();
        }
        self.app.work.exports_ended(EXPORT_STOP_TIME_MAX).await;
        self.app.work.idle(STOP_TIME_MAX).await;
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.send_replace(true);
        self.app.files.stop();
        self.app.downloads.stop();
    }
}

/// Why the server did not start.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("Port {0} is in use. Choose another with --port.")]
    PortInUse(u16),
    #[error("No port from {FIRST_PORT} to {LAST_PORT} is free. Choose another with --port.")]
    NoFreePort,
    /// The reason for each file is inside.
    #[error("None of the files can be opened.")]
    NoFileOpened(Vec<Failure>),
    #[error("These are {0} files. Add --yes to open more than {SOURCE_FILES_UNASKED_MAX} at once.")]
    NeedsYes(usize),
    #[error(
        "These are more than {SOURCE_FILES_MAX} files. That is the most that bigjson opens at \
         once from a manifest, a folder or a list."
    )]
    TooManyFiles,
    /// A wrong `--root`, no home folder, an address that is not of this
    /// computer.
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

/// The whole program: `main` calls it with `Options::parse()`. A
/// [`StartError`] gives its [`exit_code`](StartError::exit_code).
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
    let files = Files::new(folders, access, !options.no_cache, work, hooks);

    let Opened {
        open_dialog,
        mut failures,
        is_any_open,
    } = open_all(steps, options.kind, &files, &browser, &store, &pipe);
    if !options.sources.list.is_empty() && !is_any_open && open_dialog.is_none() {
        files.stop();
        return Err(StartError::NoFileOpened(failures));
    }
    files.report_to_first_tab(prefs_failure.into_iter().chain(in_short(&failures)));
    // Only for the terminal: the page says it when somebody drops or exports a
    // file.
    failures.extend(
        left_alone
            .into_iter()
            .map(|text| Failure::new(ErrorCode::Internal, text)),
    );
    Ok(Prepared {
        open_dialog,
        browser,
        store,
        files,
        downloads,
        failures,
    })
}

/// What opening the files of the command line has given.
struct Opened {
    open_dialog: Option<String>,
    failures: Vec<Failure>,
    /// Also when standard input can still open.
    is_any_open: bool,
}

/// Goes through the steps in their order. Blocks.
fn open_all(
    steps: Vec<Step>,
    kind: Option<FileKind>,
    files: &Files,
    browser: &Browser,
    store: &Store,
    pipe: &PipeLinks,
) -> Opened {
    let mut open_dialog = None;
    let mut failures = Vec::new();
    let mut is_any_open = false;
    let mut recent = Vec::new();
    let mut spare = SpareHandles::take();
    let mut left_out = 0_usize;
    for step in steps {
        match step {
            Step::Open { .. } if left_out > 0 => left_out += 1,
            Step::Open {
                path,
                kind,
                is_plain,
            } => match files.open(&path, kind) {
                Ok(file) => {
                    is_any_open = true;
                    recent.push(file);
                }
                Err(_) if spare.are_needed() => {
                    left_out = 1;
                    spare = SpareHandles::default();
                }
                Err(failure) if is_plain && failure.code == ErrorCode::IsFolder => {
                    match browser.access().resolve(&path) {
                        Ok(folder) => {
                            open_dialog.get_or_insert_with(|| shown_path(&folder));
                        }
                        Err(failure) => failures.push(failure),
                    }
                }
                Err(failure) => failures.push(failure),
            },
            Step::Data => match open_input(kind, files, browser, pipe) {
                Ok(()) => is_any_open = true,
                Err(failure) => failures.push(failure),
            },
            Step::Failed(failure) => failures.push(failure),
        }
    }
    if left_out > 0 {
        failures.push(Failure::new(
            ErrorCode::ReadFailed,
            format!(
                "The system lets bigjson open no more files, so {left_out} of them {} left out. \
                 On macOS and Linux, \"ulimit -n\" with a higher number before the start allows \
                 more.",
                if left_out == 1 { "was" } else { "were" }
            ),
        ));
    }
    // Together, because the list is stored each time.
    if let Err(failure) = store.add_all_recent(recent.iter().map(|file| file.path())) {
        tracing::warn!("{failure}");
    }
    Opened {
        open_dialog,
        failures,
        is_any_open,
    }
}

/// Starts to read standard input, and waits a moment until it can be shown.
fn open_input(
    kind: Option<FileKind>,
    files: &Files,
    browser: &Browser,
    pipe: &PipeLinks,
) -> Result<(), Failure> {
    let (place, notices) = (pipe.place.clone(), pipe.notices.clone());
    let mut opening = pipe::follow(io::stdin(), kind, files, browser, place, notices)?;
    let wait = async { tokio::time::timeout(PIPE_START_WAIT, &mut opening).await };
    if let Ok(opened) = Handle::current().block_on(wait) {
        return opened.unwrap_or_else(|_| Err(work::internal()));
    }
    // From here on the reader tells a failure itself. It can have ended just now.
    opening.close();
    opening.try_recv().unwrap_or_else(|_| {
        let notice = "Standard input is not open yet. It opens on the page by itself: lines as \
                      soon as there are two, a JSON document when all of it is here.";
        let _ = pipe.notices.send(notice.to_owned());
        Ok(())
    })
}

/// File handles that nothing else gets while many files are opened. Without them
/// those files could take the last one, and the server could not even answer.
#[derive(Default)]
struct SpareHandles(Vec<std::fs::File>);

impl SpareHandles {
    fn take() -> Self {
        let nothing = if cfg!(windows) { "NUL" } else { "/dev/null" };
        let handles = (0..RESERVED_HANDLES).map(|_| std::fs::File::open(nothing));
        Self(handles.map_while(Result::ok).collect())
    }

    /// Whether the system gives no further one.
    fn are_needed(&self) -> bool {
        let one = self.0.first();
        one.is_some_and(|handle| handle.try_clone().is_err())
    }
}

/// The page shows one message after the other, so it is told only of the first
/// ones, and how many there are.
fn in_short(failures: &[Failure]) -> Vec<Failure> {
    let told = failures.iter().take(START_FAILURES_TOLD).cloned();
    let others = failures.len().saturating_sub(START_FAILURES_TOLD);
    let rest = (others > 0).then(|| {
        let problems = if others == 1 { "problem" } else { "problems" };
        Failure::new(
            ErrorCode::Internal,
            format!("{others} more {problems} at the start. The terminal names them all."),
        )
    });
    told.chain(rest).collect()
}

/// Puts a file first in the list of recent files. A failure is no reason not to
/// show the file.
pub(crate) fn remember(store: &Store, file: &std::path::Path) {
    if let Err(failure) = store.add_recent(file) {
        tracing::warn!("{failure}");
    }
}

/// The token and the name of this run.
fn secrets() -> Result<(Token, String), Failure> {
    let failure = |error: String| {
        Failure::new(
            ErrorCode::Internal,
            format!("The system gives no random numbers: {error}"),
        )
    };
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
    StartError::Other(Failure::new(
        ErrorCode::Internal,
        format!("The address cannot be used: {error}. Choose another with --host or --port."),
    ))
}
