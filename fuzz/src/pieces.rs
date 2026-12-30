//! A container that hands out the records of another one in pieces of a few bytes. An input
//! has at most 4 KiB, and the pieces of the program have 4 MiB: without this everything
//! would lie in one, and no change would ever stand at the border of two.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{
    Chunk, Chunks, Container, Direction, End, Extent, Found, Place, Progress, Query, Record,
    SyntaxError, Walk, Walked,
};
use bigjson_core::error::Error;
use bigjson_core::kind::ContainerKind;
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;

pub(crate) struct Pieces {
    inner: Arc<dyn Container>,
    records: Vec<Record>,
    chunks: Vec<Chunk>,
}

impl Pieces {
    /// Indexes `inner`. A piece has `bytes`, and in a document it ends before a record.
    pub(crate) fn new(inner: Arc<dyn Container>, bytes: u64, is_lines: bool) -> Self {
        inner.index(&Cancel::new()).expect("the index is made");
        let records = records(&*inner);
        let Extent { span, .. } = inner.extent();
        let mut chunks = Vec::new();
        let mut start = span.start;
        while start < span.end && !records.is_empty() {
            let mut end = (start + bytes.max(1)).min(span.end);
            if !is_lines {
                let next = records.iter().map(|record| record.start);
                end = next.clone().find(|next| *next >= end).unwrap_or(span.end);
            }
            let before = records.partition_point(|record| record.start < start) as u64;
            chunks.push(Chunk {
                index: chunks.len() as u64,
                span: Span::new(start, end),
                first: Some(before + 1),
            });
            start = end.max(start + 1);
        }
        Self {
            inner,
            records,
            chunks,
        }
    }

    /// The places in `records` of those of a chunk.
    pub(crate) fn of_chunk(&self, chunk: &Chunk) -> std::ops::Range<usize> {
        let at = |offset| self.records.partition_point(|one| one.start < offset);
        at(chunk.span.start)..at(chunk.span.end)
    }

    pub(crate) fn records(&self) -> &[Record] {
        &self.records
    }

    pub(crate) fn all_chunks(&self) -> &[Chunk] {
        &self.chunks
    }
}

/// All records of a container whose index is complete.
pub(crate) fn records(container: &dyn Container) -> Vec<Record> {
    let mut query = Query {
        from: Place::Offset(0),
        direction: Direction::Forward,
        count: 1_000,
        inclusive: true,
    };
    let mut all: Vec<Record> = Vec::new();
    loop {
        let found = container.records(&query, &Cancel::new());
        let found = found.expect("the records are found");
        all.extend(&found.records);
        match all.last() {
            Some(last) if found.end == End::More => query.from = Place::Record(last.start),
            _ => return all,
        }
        query.inclusive = false;
    }
}

impl Container for Pieces {
    fn kind(&self) -> ContainerKind {
        self.inner.kind()
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        self.inner.bytes()
    }

    fn extent(&self) -> Extent {
        self.inner.extent()
    }

    fn progress(&self) -> Progress {
        self.inner.progress()
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        self.inner.syntax_error()
    }

    fn focus(&self, offset: u64) {
        self.inner.focus(offset);
    }

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        self.inner.index(cancel)
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        self.inner.records(query, cancel)
    }

    fn chunks(&self) -> Chunks {
        Chunks {
            known: self.chunks.len() as u64,
            complete: true,
        }
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        self.chunks.get(usize::try_from(index).ok()?).copied()
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        let behind = self
            .chunks
            .partition_point(|chunk| chunk.span.start <= offset);
        (!self.chunks.is_empty()).then(|| behind.saturating_sub(1) as u64)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        let mut count = 0;
        for index in 0..self.inner.chunks().known {
            let inner = self.inner.chunk(index).expect("a known chunk");
            self.inner.walk(&inner, how, &mut |walked| {
                let start = walked.record.start;
                if start < chunk.span.start || start >= chunk.span.end {
                    return Ok(());
                }
                let position = count;
                count += 1;
                each(Walked { position, ..walked })
            })?;
        }
        Ok(count)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let here = &self.records[self.of_chunk(chunk)];
        let pick = positions.iter().map(|at| here[*at as usize]);
        Ok(pick.collect())
    }
}
