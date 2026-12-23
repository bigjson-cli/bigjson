//! What tests of the server can change. The program never uses it.

use std::io::ErrorKind;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::profile::Profile;

use super::Running;
pub use super::start_with;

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
}

/// Bytes of messages that wait for slow tabs, all tabs together.
#[must_use]
pub fn unsent_bytes(server: &Running) -> usize {
    server.app.files.hub().unsent_bytes()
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
