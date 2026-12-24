//! From a value to a value inside it.

use crate::cancel::Cancel;
use crate::doc::stream::Stream;
use crate::doc::value::Registry;
use crate::error::Error;
use crate::kind::{ContainerKind, ValueKind};
use crate::limits::NESTED_INDEX_ABOVE_BYTES;
use crate::path::PathStep;
use crate::scan::machine::{Machine, Step};
use crate::source::ReadAt;

/// Where a value was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spot {
    pub(super) start: u64,
    pub(super) kind: ValueKind,
    /// `None` when the search did not come to the end.
    pub(super) end: Option<u64>,
}

/// A search in one record. The text of the record may be broken: what can be
/// read before the fault is found.
pub(super) struct Search<'a> {
    pub(super) bytes: &'a dyn ReadAt,
    /// The end of the record, or of the file.
    pub(super) limit: u64,
    /// Knows some values, which then need not be read.
    pub(super) registry: Option<&'a Registry>,
    pub(super) cancel: &'a Cancel,
}

impl Search<'_> {
    /// Goes from the record whose text starts at `start` along the steps.
    /// `None` when they lead to nothing.
    pub(super) fn follow(&self, start: u64, steps: &[PathStep]) -> Result<Option<Spot>, Error> {
        self.go(self.first(start)?, steps)
    }

    /// Goes on along the steps from a value.
    pub(super) fn go(
        &self,
        mut spot: Option<Spot>,
        steps: &[PathStep],
    ) -> Result<Option<Spot>, Error> {
        for step in steps {
            let Some(around) = spot else {
                return Ok(None);
            };
            spot = match (around.kind, step) {
                (ValueKind::Array, PathStep::Position(position)) => self.item(around, *position)?,
                (ValueKind::Object, PathStep::Key(name)) => self.member(around, name)?,
                _ => None,
            };
        }
        Ok(spot)
    }

    /// The value at `start` or behind white space.
    fn first(&self, start: u64) -> Result<Option<Spot>, Error> {
        let known = self.registry.and_then(|registry| registry.kind_at(start));
        if let Some(kind) = known {
            let kind = match kind {
                ContainerKind::List => ValueKind::Array,
                ContainerKind::Object => ValueKind::Object,
            };
            return Ok(Some(Spot {
                start,
                kind,
                end: None,
            }));
        }
        match self.read(Machine::lenient(start), self.limit).next()? {
            Step::Start { at, kind, .. } => Ok(Some(Spot {
                start: at,
                kind,
                end: None,
            })),
            _ => Ok(None),
        }
    }

    /// The end of a value. `None` when it is broken.
    pub(super) fn end_of(&self, spot: Spot) -> Result<Option<u64>, Error> {
        if spot.end.is_some() {
            return Ok(spot.end);
        }
        let mut stream = self.read(Machine::lenient(spot.start), self.limit);
        loop {
            match stream.next()? {
                Step::End { at, depth: 0 } => return Ok(Some(at)),
                Step::More | Step::Done | Step::Fault(_) => return Ok(None),
                _ => {}
            }
        }
    }

    fn read(&self, machine: Machine, limit: u64) -> Stream<'_> {
        let ends = limit == self.limit;
        Stream::new(self.bytes, machine, limit, ends, self.cancel)
    }

    /// The end of a value in the container at `around`, when it is known. It
    /// starts at `start`, or its name does.
    fn known_end(&self, around: u64, start: u64) -> Option<u64> {
        self.registry?
            .ask(around, |marks| marks.large_at(start))?
            .text_end
    }

    fn item(&self, around: Spot, position: u64) -> Result<Option<Spot>, Error> {
        let mark = self
            .registry
            .and_then(|registry| registry.ask(around.start, |marks| marks.up_to_index(position)));
        let (mut index, machine) = match mark {
            Some((index, start)) => (index, Machine::before_child(false, start)),
            None => (0, Machine::lenient(around.start)),
        };
        let mut stream = self.read(machine, self.limit);
        loop {
            match stream.next()? {
                Step::Start { at, kind, depth: 1 } => {
                    let end = self.known_end(around.start, at);
                    if index == position {
                        return Ok(Some(Spot {
                            start: at,
                            kind,
                            end,
                        }));
                    }
                    index += 1;
                    if let Some(end) = end {
                        stream.skip_value(end);
                    }
                }
                Step::End { depth: 0, .. } | Step::More | Step::Done | Step::Fault(_) => {
                    return Ok(None);
                }
                _ => {}
            }
        }
    }

    /// The member that [`PathStep::Key`] says.
    fn member(&self, around: Spot, name: &str) -> Result<Option<Spot>, Error> {
        let found = self.member_and_start(around, name)?;
        Ok(found.map(|(_, spot)| spot))
    }

    /// The same, and where the member starts: at its name.
    pub(super) fn member_and_start(
        &self,
        around: Spot,
        name: &str,
    ) -> Result<Option<(u64, Spot)>, Error> {
        // An object that ends before this is not too large to be read whole.
        let whole = self.limit.min(around.start + NESTED_INDEX_ABOVE_BYTES);
        let mut stream = self.read(Machine::lenient(around.start), whole);
        let mut is_large = false;
        let mut first: Option<(u64, Spot)> = None;
        let mut last: Option<(u64, Spot)> = None;
        // The start of the current member, and whether it has the name.
        let mut member = 0;
        let mut fits = false;
        loop {
            match stream.next()? {
                Step::Key { span, depth: 1 } => {
                    member = span.start;
                    fits = stream.is_name(span, name)?;
                }
                Step::Start { at, kind, depth: 1 } => {
                    let end = self.known_end(around.start, member);
                    if fits {
                        let value = Spot {
                            start: at,
                            kind,
                            end,
                        };
                        let spot = (member, value);
                        if is_large {
                            return Ok(Some(spot));
                        }
                        first = first.or(Some(spot));
                        last = Some(spot);
                    }
                    if let Some(end) = end {
                        if end >= whole && whole < self.limit && !is_large {
                            if first.is_some() {
                                return Ok(first);
                            }
                            is_large = true;
                            stream.go_on_to(self.limit);
                        }
                        stream.skip_value(end);
                    }
                }
                Step::End { at, depth: 1 } if fits => {
                    if let Some((_, last)) = &mut last {
                        last.end = Some(at);
                    }
                    if let Some((_, first)) = &mut first {
                        first.end = first.end.or(Some(at));
                    }
                }
                Step::More => {
                    if first.is_some() {
                        return Ok(first);
                    }
                    is_large = true;
                    stream.go_on_to(self.limit);
                }
                Step::End { depth: 0, .. } | Step::Done | Step::Fault(_) => return Ok(last),
                _ => {}
            }
        }
    }
}
