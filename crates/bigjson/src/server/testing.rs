//! What tests of the server can change. The program never uses it.

use std::io::ErrorKind;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::profile::Profile;

use super::Running;
pub use super::program::runtime;
pub use super::start_with;
pub use crate::session::tab::Load;

/// Called with the name of each request, before its work starts.
pub type BeforeRequest = dyn Fn(&str) + Send + Sync;

/// Stands in for `bigjson_core::profile::profile`.
pub type MakeProfile = dyn Fn(&dyn Container, &Cancel) -> Result<Profile, Error> + Send + Sync;

/// The default changes nothing.
#[derive(Clone, Default)]
pub struct Hooks {
    /// No index starts to read before this gate is open.
    pub index_gate: Option<Gate>,
    /// Every index ends with this error of the system.
    pub index_failure: Option<ErrorKind>,
    /// No request about folders looks at the disk before this gate is open: a
    /// drive that hangs.
    pub folder_gate: Option<Gate>,
    /// Changes on disk are noticed only when the page gets the focus.
    pub no_watcher: bool,
    /// A panic in it is a panic in the work of the request.
    pub before_request: Option<Arc<BeforeRequest>>,
    pub profile: Option<Arc<MakeProfile>>,
    /// How long an upload may send nothing.
    pub upload_pause_max: Option<Duration>,
    /// How long the browser may take nothing of a download.
    pub download_pause_max: Option<Duration>,
}

/// How long changes on disk are collected before a file is looked at.
pub const COLLECT_TIME: Duration = crate::files::COLLECT_TIME;

/// What all tabs together cost at this moment.
#[must_use]
pub fn load(server: &Running) -> Load {
    server.app.files.hub().load()
}

/// Offers these bytes as a download, as an export will do, and gives the id. The
/// usual lifetime when `lifetime` is `None`.
#[must_use]
pub fn offer_download(
    server: &Running,
    bytes: &[u8],
    name: &str,
    lifetime: Option<Duration>,
) -> String {
    let downloads = &server.app.downloads;
    let file = downloads.place().expect("a path");
    std::fs::write(&file, bytes).expect("the file is written");
    let id = match lifetime {
        Some(lifetime) => downloads.offer_for(file, name.to_owned(), lifetime),
        None => downloads.offer(file, name.to_owned()),
    };
    id.expect("the file is offered")
}

/// How many downloads are being sent.
#[must_use]
pub fn running_downloads(server: &Running) -> usize {
    server.app.downloads.running()
}

/// How many `profile.get` wait for the first profile of an open file.
#[must_use]
pub fn waiting_for_profiles(server: &Running) -> usize {
    server.app.files.hub().waiting_for_profiles()
}

/// Holds threads until it is opened.
#[derive(Clone, Default)]
pub struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(&self) {
        let (open, changed) = &*self.0;
        *open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        changed.notify_all();
    }

    /// Returns when the gate is open, or soon after `cancel` is set.
    pub fn wait(&self, cancel: &Cancel) {
        let (open, changed) = &*self.0;
        let mut is_open = open.lock().unwrap_or_else(PoisonError::into_inner);
        while !*is_open && !cancel.is_cancelled() {
            is_open = changed
                .wait_timeout(is_open, Duration::from_millis(20))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}
