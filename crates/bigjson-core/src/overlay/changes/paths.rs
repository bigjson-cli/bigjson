//! The ways to containers before and after a save. Package b2 builds them: until then only
//! [`path_after`] of a container that is gone is right.

use crate::cancel::Cancel;
use crate::doc::Containers;
use crate::error::Error;
use crate::overlay::changes::{Overlay, Place};
use crate::path::{ContainerPath, PathStep};
use crate::record::RecordId;

/// See [`Overlay::path_after`].
pub(super) fn path_after(
    overlay: &Overlay,
    path: &ContainerPath,
    _first: Option<u64>,
    cancel: &Cancel,
) -> Result<Option<ContainerPath>, Error> {
    if *path != ContainerPath::File {
        let container = Containers::new().open(&*overlay.file, path, cancel)?;
        let list = Some(container.extent().span.start);
        if overlay.state.fate_of_list(list).is_some() {
            return Ok(None);
        }
    }
    Ok(Some(path.clone()))
}

/// See [`Overlay::path_in_file`].
pub(super) fn path_in_file(
    _overlay: &Overlay,
    _at: &Place,
    _record: RecordId,
    _steps: &[PathStep],
    _cancel: &Cancel,
) -> Result<Option<ContainerPath>, Error> {
    Ok(None)
}
