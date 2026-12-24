//! Tests the records of one chunk.

use std::sync::{Arc, Mutex};

use super::density::Density;
use super::matches::{Collector, Matches};
use super::{Candidate, RecordTest};
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, Walk};
use crate::error::Error;
use crate::scan::validate_within;
use crate::span::Span;
use crate::truth::Truth;

/// A chunk that a thread has to test.
pub(super) struct Job {
    /// The number of its pass.
    pub(super) pass: u64,
    pub(super) chunk: Chunk,
    pub(super) container: Arc<dyn Container>,
    pub(super) test: Arc<dyn RecordTest>,
    pub(super) cancel: Cancel,
    /// The cells of the density.
    pub(super) cell: u64,
}

/// What is kept of a chunk that was tested.
pub(super) struct Checked {
    pub(super) span: Span,
    pub(super) records: u32,
    pub(super) matches: Matches,
    pub(super) matched: u32,
    pub(super) too_large: u32,
    pub(super) broken: u32,
    pub(super) density: Density,
    /// Where the file ended, when the last record ended with it and not with a
    /// line end. When the file grows, that record can go on, although it may start
    /// many chunks before the end.
    pub(super) open_end: Option<u64>,
}

impl Checked {
    /// The bytes that it takes.
    pub(super) fn bytes(&self) -> u64 {
        size_of::<Self>() as u64 + self.matches.bytes() + self.density.bytes()
    }

    /// Whether the container has other records in this chunk now.
    pub(super) fn is_stale(&self, index: u64, container: &dyn Container) -> bool {
        container.chunk(index).map(|chunk| chunk.span) != Some(self.span)
            || self
                .open_end
                .is_some_and(|end| end != container.extent().span.end)
    }
}

impl Job {
    /// Tests all records of the chunk.
    pub(super) fn run(&self, alone: &Mutex<()>) -> Result<Checked, Error> {
        // Asked before: when the file grows during the walk, this is at most the
        // end that the walk sees, and the chunk is tested once too often.
        let end = self.container.extent().span.end;
        let mut collector = Collector::default();
        let mut density = Density::new(self.cell);
        let (mut too_large, mut broken) = (0, 0);
        let mut last_end = None;
        let how = Walk {
            cancel: &self.cancel,
            alone,
        };
        let records = self.container.walk(&self.chunk, how, &mut |walked| {
            // Also here, because a test can be slow and ignore the signal, and one
            // read can hold very many records.
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            last_end = walked.record.text_end;
            if walked.text.is_some_and(|text| self.test.cannot_match(text)) {
                return Ok(());
            }
            let candidate = Candidate {
                text: walked.text,
                bytes: walked.record.text().map_or(0, Span::len),
                number: walked.record.number.exact(),
                key: walked.key.as_deref(),
            };
            let verdict = self.test.test(&candidate, &self.cancel)?;
            match (verdict.truth, walked.text) {
                (Truth::True, text) => {
                    collector.add(walked.position);
                    density.add(walked.record.start);
                    let valid = match (verdict.valid, text) {
                        (Some(valid), _) => valid,
                        (None, Some(text)) => validate_within(text, Some(&self.cancel))
                            .ok_or(Error::Cancelled)?
                            .is_ok(),
                        // It was not read, so nobody knows.
                        (None, None) => true,
                    };
                    broken += u32::from(!valid);
                }
                (Truth::Unknown, None) => too_large += 1,
                _ => {}
            }
            Ok(())
        })?;
        density.shrink();
        Ok(Checked {
            span: self.chunk.span,
            records,
            matched: collector.count(),
            matches: collector.finish(records),
            too_large,
            broken,
            density,
            open_end: last_end.is_some_and(|last| last >= end).then_some(end),
        })
    }
}
