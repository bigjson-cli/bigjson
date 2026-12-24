//! The pass that indexes a container, and with it the large containers inside.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::SyntaxError;
use crate::doc::marks::{Finished, Growing};
use crate::doc::stream::{Stream, fill, read};
use crate::doc::value::{List, Shape};
use crate::error::Error;
use crate::kind::{ContainerKind, ValueKind};
use crate::limits::{NESTED_INDEX_ABOVE_BYTES, ONE_LINE_MAX_BYTES, SYNTAX_ERROR_CONTEXT_BYTES};
use crate::path::{ContainerPath, PathStep};
use crate::scan::machine::{Machine, Step};
use crate::scan::{JsonError, decode_string};
use crate::source::ReadAt;
use crate::span::Span;

/// Containers that lie deeper are not watched, so that a file of nothing but
/// brackets does not fill the memory. They are indexed when they are opened.
const WATCHED_LEVELS: usize = 1_024;

/// A pass that has not finished. It can go on from where it stopped.
pub(super) struct Pass {
    machine: Machine,
    /// The containers around the current place, from the outermost on. The
    /// first one is the container that the pass is for.
    open: Vec<Growing>,
    /// The end of the root value, when it was read.
    end: Option<u64>,
    fault: Option<JsonError>,
}

impl Pass {
    pub(super) fn new(start: u64, kind: ContainerKind) -> Self {
        Self {
            machine: Machine::lenient(start),
            open: vec![Growing::new(start, kind)],
            end: None,
            fault: None,
        }
    }

    /// Reads to the end of the container. After an error, call it again.
    pub(super) fn run(&mut self, list: &List, cancel: &Cancel) -> Result<(), Error> {
        let bytes = &*list.bytes;
        if self.fault.is_none() {
            let machine = self.machine.clone();
            let mut stream = Stream::new(bytes, machine, list.limit, true, cancel);
            let result = self.read(list, &mut stream);
            self.machine = stream.machine().clone();
            result?;
        }
        let error = match self.fault {
            None => None,
            Some(error) => Some(SyntaxError {
                error,
                context: context(bytes, error.offset)?,
            }),
        };
        list.finish(&mut self.open[0], self.end, error);
        Ok(())
    }

    fn read(&mut self, list: &List, stream: &mut Stream<'_>) -> Result<(), Error> {
        // The depth of the records.
        let records = u64::from(list.shape != Shape::Single);
        loop {
            match stream.step() {
                Step::Key { span, depth } => {
                    if let Some(around) = self.around(depth, records) {
                        around.name(span);
                    }
                }
                Step::Start { at, kind, depth } => {
                    if let Some(around) = self.around(depth, records) {
                        around.begin(at);
                    }
                    let kind = match kind {
                        ValueKind::Array => ContainerKind::List,
                        ValueKind::Object => ContainerKind::Object,
                        _ => continue,
                    };
                    if depth == self.open.len() as u64 && self.open.len() < WATCHED_LEVELS {
                        self.open.push(Growing::new(at, kind));
                    }
                }
                Step::End { at, depth } => {
                    if depth > 0
                        && depth + 1 == self.open.len() as u64
                        && let Some(inner) = self.open.pop()
                        && at - inner.start > NESTED_INDEX_ABOVE_BYTES
                    {
                        list.registry.keep(Finished {
                            path: self.path_of_inner(list),
                            file_bytes: list.bytes.size(),
                            span: Span::new(inner.start, at),
                            kind: inner.kind,
                            count: inner.complete,
                            marks: Arc::new(inner.marks),
                        });
                    }
                    if let Some(around) = self.around(depth, records) {
                        around.end(at);
                    }
                    if depth == 0 {
                        self.end = Some(at);
                        if !list.is_document {
                            return Ok(());
                        }
                    }
                }
                Step::More => {
                    list.publish(&mut self.open[0], stream.machine().at(), self.end);
                    stream.fill()?;
                }
                Step::Done => return Ok(()),
                Step::Fault(error) => {
                    self.fault = Some(error);
                    return Ok(());
                }
            }
        }
    }

    /// The way to the container that has just ended inside all open ones. `None` when
    /// it cannot be told: a name on it is very long or cannot be read.
    fn path_of_inner(&self, list: &List) -> Option<ContainerPath> {
        let mut path = list.path.clone()?;
        for around in &self.open {
            let record = around.current?;
            path = match path {
                ContainerPath::File => ContainerPath::Inside {
                    record: record.start,
                    steps: Vec::new(),
                },
                ContainerPath::Inside {
                    record: first,
                    mut steps,
                } => {
                    steps.push(match (around.kind, record.key) {
                        (ContainerKind::List, _) => PathStep::Position(around.complete),
                        (ContainerKind::Object, key) => PathStep::Key(name(&*list.bytes, key?)?),
                    });
                    ContainerPath::Inside {
                        record: first,
                        steps,
                    }
                }
            };
        }
        Some(path)
    }

    /// The container that a value at this depth is a record of, if it is
    /// watched.
    fn around(&mut self, depth: u64, records: u64) -> Option<&mut Growing> {
        let level = usize::try_from(depth.checked_sub(records)?).ok()?;
        self.open.get_mut(level)
    }
}

/// The name of a member as a path says it. `None` when no path can: it is very long,
/// not valid UTF-8, or cannot be read.
pub(super) fn name(bytes: &dyn ReadAt, literal: Span) -> Option<String> {
    if literal.len() > ONE_LINE_MAX_BYTES {
        return None;
    }
    let literal = read(bytes, literal).ok()?;
    std::str::from_utf8(&literal).ok()?;
    Some(decode_string(&literal).into_owned())
}

fn context(bytes: &dyn ReadAt, offset: u64) -> Result<String, Error> {
    let mut buffer = [0; SYNTAX_ERROR_CONTEXT_BYTES as usize];
    let filled = fill(bytes, offset, &mut buffer)?;
    Ok(String::from_utf8_lossy(&buffer[..filled]).into_owned())
}
