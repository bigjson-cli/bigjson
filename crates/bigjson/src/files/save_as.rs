//! Save as of an open file, and what may not be saved in its place (design spec, sections 11
//! and 14).

#![allow(dead_code, reason = "packages g1 and g2 fill it in")]

use std::path::Path;

use bigjson_core::cancel::Cancel;

use super::save::Saved;
use super::{File, Files};
use crate::failure::Failure;
use crate::protocol::FileId;

impl Files {
    /// Writes the file with its changes to another path, which then takes its place here. The
    /// old file is closed as it is. Blocks.
    ///
    /// # Errors
    ///
    /// Those of [`save_file`](Self::save_file) and `exists`.
    pub(crate) fn save_file_as(
        &self,
        id: FileId,
        _asker: u64,
        _target: (&Path, bool),
        _answer: impl FnOnce(&Saved),
        _cancel: &Cancel,
    ) -> Result<(), Failure> {
        self.get(id)?;
        Err(Failure::not_yet())
    }

    /// Why a file cannot be saved in its place whatever is on the disk: it is a copy that
    /// bigjson has made and will delete. The caller holds `in_one_step`.
    pub(super) fn no_place_to_save(&self, _file: &File) -> Option<Failure> {
        None
    }
}
