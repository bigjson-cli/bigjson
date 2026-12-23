//! Stopping a long operation from another thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A signal to stop. Clones share it: one thread keeps a clone and calls
/// [`Cancel::cancel`], the operation asks [`Cancel::is_cancelled`] at least
/// once for every [`CHUNK_BYTES`](crate::limits::CHUNK_BYTES) it reads.
///
/// A signal stays set. Every operation gets a new one.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// A signal that is not set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the signal, for all clones. Setting it again changes nothing.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Whether the signal is set.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
