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
use bigjson_core::limits::{FIRST_PORT, LAST_PORT};
use tokio::net::TcpListener;
use tokio::sync::watch;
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
use crate::prefs::Store;
use crate::protocol::ErrorCode;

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
    let prepared = {
        let (work, hooks) = (work.clone(), hooks.clone());
        tokio::task::spawn_blocking(move || prepare(options, folders, work, hooks))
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
    /// A wrong `--root`, no home folder, an address that is not of this
    /// computer.
    #[error("{0}")]
    Other(Failure),
}

/// The whole program: `main` calls it with `Options::parse()`. Every
/// [`StartError`] gives exit code 1.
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

/// Blocks.
fn prepare(
    options: Options,
    folders: Folders,
    work: Work,
    hooks: Hooks,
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
    let files = Files::new(folders, access, !options.no_cache, work, hooks);

    let mut open_dialog = None;
    let mut failures = Vec::new();
    let mut is_any_open = false;
    for path in &options.files {
        match files.open(path, options.kind) {
            Ok(file) => {
                is_any_open = true;
                remember(&store, file.path());
            }
            Err(failure) if failure.code == ErrorCode::IsFolder => {
                match browser.access().resolve(path) {
                    Ok(folder) => {
                        open_dialog.get_or_insert_with(|| shown_path(&folder));
                    }
                    Err(failure) => failures.push(failure),
                }
            }
            Err(failure) => failures.push(failure),
        }
    }
    if !options.files.is_empty() && !is_any_open && open_dialog.is_none() {
        files.stop();
        return Err(StartError::NoFileOpened(failures));
    }
    files.report_to_first_tab(prefs_failure.into_iter().chain(failures.iter().cloned()));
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
