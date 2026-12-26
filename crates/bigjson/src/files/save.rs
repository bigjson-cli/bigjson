//! Save of an open file (design spec, section 11).

#![allow(dead_code, reason = "packages f2 and g1 fill it in")]

use std::sync::Arc;

use bigjson_core::cancel::Cancel;

use super::{File, Files};
use crate::failure::Failure;
use crate::protocol::{Anchor, FileId, RecordId};

/// What a view wants to have translated: the last `view.hint`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Hinted {
    pub anchor: Option<RecordId>,
    pub keep: Vec<RecordId>,
}

/// A file that was saved, with the anchors of each tab.
pub(crate) struct Saved {
    pub file: Arc<File>,
    /// By the number of the tab.
    pub anchors: Vec<(u64, Vec<Anchor>)>,
}

impl Files {
    /// Writes the file and puts the new one into its place, in one step with the answer and
    /// the events. `force`: also when it has grown since it was opened. Blocks for as long as it takes to write the file.
    ///
    /// # Errors
    ///
    /// `not_open`, `saving`, `busy`, and those of [`bigjson_core::save::save`]. Nothing has
    /// changed then.
    pub(crate) fn save_file(
        &self,
        id: FileId,
        _asker: u64,
        _force: bool,
        _answer: impl FnOnce(&Saved),
        _cancel: &Cancel,
    ) -> Result<(), Failure> {
        self.get(id)?;
        Err(Failure::not_yet())
    }

    /// Names of the files that are being saved now.
    pub(crate) fn saving_names(&self) -> Vec<String> {
        let hub = self.hub();
        let files = hub.files().iter();
        let saving = files.filter(|file| file.pending_now().saving.is_some());
        saving.map(|file| file.name().to_owned()).collect()
    }

    /// Stops all saves that can still be stopped. Their temporary files are gone when
    /// [`Work::saves_ended`](crate::server::work::Work) returns.
    pub(crate) fn stop_saves(&self) {
        let hub = self.hub();
        for file in hub.files() {
            if let Some(cancel) = file.pending_now().saving {
                cancel.cancel();
            }
        }
    }
}
