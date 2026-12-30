//! Containers by the names that lead to them, so that a list is found again after the
//! file has changed (design spec, section 14a, "Opening a session").

use crate::cancel::Cancel;
use crate::container::{Container, Direction, Place, Query};
use crate::doc::locate::{Search, Spot};
use crate::doc::pass::name;
use crate::doc::value::Registry;
use crate::error::Error;
use crate::kind::{ContainerKind, ValueKind};
use crate::path::{ContainerPath, PathStep};

/// See [`Containers::find`](super::Containers::find).
pub(super) fn find(
    registry: &Registry,
    file: &dyn Container,
    names: &[String],
    cancel: &Cancel,
) -> Result<ContainerPath, Error> {
    if file.kind() != ContainerKind::Object {
        return Err(Error::ContainerGone);
    }
    if names.is_empty() {
        return Ok(ContainerPath::File);
    }
    find_spot(registry, file, names, cancel).map(|(path, _)| path)
}

/// The same, and where the list or the object is. No names lead to nothing here.
pub(super) fn find_spot(
    registry: &Registry,
    file: &dyn Container,
    names: &[String],
    cancel: &Cancel,
) -> Result<(ContainerPath, Spot), Error> {
    let names = names.split_first();
    let names = names.filter(|_| file.kind() == ContainerKind::Object);
    let (first, others) = names.ok_or(Error::ContainerGone)?;
    let bytes = file.bytes();
    let search = Search {
        bytes: &*bytes,
        limit: bytes.size(),
        registry: Some(registry),
        cancel,
    };
    let root = Spot {
        start: file.extent().span.start,
        kind: ValueKind::Object,
        end: None,
    };
    let member = search.member_and_start(root, first)?;
    let (record, value) = member.ok_or(Error::ContainerGone)?;
    let steps: Vec<_> = others.iter().cloned().map(PathStep::Key).collect();
    match search.go(Some(value), &steps)? {
        Some(spot) if matches!(spot.kind, ValueKind::Array | ValueKind::Object) => {
            Ok((ContainerPath::Inside { record, steps }, spot))
        }
        _ => Err(Error::ContainerGone),
    }
}

/// See [`Containers::names_of`](super::Containers::names_of).
pub(super) fn names_of(
    file: &dyn Container,
    path: &ContainerPath,
    cancel: &Cancel,
) -> Result<Option<Vec<String>>, Error> {
    if file.kind() != ContainerKind::Object {
        return Ok(None);
    }
    let ContainerPath::Inside { record, steps } = path else {
        return Ok(Some(Vec::new()));
    };
    let query = Query {
        from: Place::Record(*record),
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let found = match file.records(&query, cancel) {
        Ok(found) => found,
        Err(Error::BadId { .. }) => return Ok(None),
        Err(error) => return Err(error),
    };
    let key = found.records.first().and_then(|record| record.key);
    let Some(first) = key.and_then(|key| name(&*file.bytes(), key)) else {
        return Ok(None);
    };
    let others = steps.iter().map(|step| match step {
        PathStep::Key(name) => Some(name.clone()),
        PathStep::Position(_) => None,
    });
    Ok([Some(first)].into_iter().chain(others).collect())
}
