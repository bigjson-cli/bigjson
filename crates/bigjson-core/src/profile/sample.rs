//! Which records of a container are read for its profile (design spec, section
//! 8, "Field profile and suggestions").

use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Extent, Found, Place, Query, Record};
use crate::error::Error;
use crate::limits::{
    SAMPLE_AFTER_INDEX_UNDER_BYTES, SAMPLE_MAX_RECORDS, SAMPLE_PLACE_MAX_BYTES, SAMPLE_PLACES,
    SAMPLE_RECORDS_PER_PLACE,
};
use crate::span::Span;

/// How many records are asked for first at a place. Then twice as many, so
/// that a place of long records is not read far past its end.
const FIRST_BATCH: usize = 16;

/// What kind of sample was taken.
pub(super) struct Taken {
    /// How many records were given to `take`.
    pub sampled: u64,
    /// Whether these are all records of the container.
    pub whole: bool,
    /// Whether the index was too far behind for the final sample.
    pub provisional: bool,
}

/// Gives every record of the sample to `take`, in the order of the file.
pub(super) fn sample(
    container: &dyn Container,
    cancel: &Cancel,
    take: &mut dyn FnMut(&Record) -> Result<(), Error>,
) -> Result<Taken, Error> {
    check(cancel)?;
    let small = container.extent().span.len() < SAMPLE_AFTER_INDEX_UNDER_BYTES;
    if small {
        container.index(cancel)?;
    }
    let progress = container.progress();
    let extent = container.extent();
    let start = extent.span.start;
    let mut sampler = Sampler {
        container,
        cancel,
        take,
        sampled: 0,
    };

    let read_whole = small && progress.records <= SAMPLE_MAX_RECORDS;
    // A document with a syntax error is complete without reaching its end.
    let indexed = small || progress.done || progress.reach >= extent.span.end;
    if read_whole || !indexed {
        let ended = sampler.the_first_records(start)?;
        return Ok(Taken {
            sampled: sampler.sampled,
            whole: indexed && ended,
            provisional: !indexed,
        });
    }

    let end = extent.span.end.min(progress.reach).max(start);
    sampler.at_even_places(Extent {
        span: Span::new(start, end),
        end_known: true,
    })?;
    let progress = container.progress();
    Ok(Taken {
        sampled: sampler.sampled,
        whole: progress.done && sampler.sampled == progress.records,
        provisional: false,
    })
}

fn check(cancel: &Cancel) -> Result<(), Error> {
    if cancel.is_cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

struct Sampler<'a> {
    container: &'a dyn Container,
    cancel: &'a Cancel,
    take: &'a mut dyn FnMut(&Record) -> Result<(), Error>,
    sampled: u64,
}

impl Sampler<'_> {
    fn records(&self, from: Place, inclusive: bool, count: usize) -> Result<Found, Error> {
        check(self.cancel)?;
        let query = Query {
            from,
            direction: Direction::Forward,
            count,
            inclusive,
        };
        self.container.records(&query, self.cancel)
    }

    fn give(&mut self, record: &Record) -> Result<(), Error> {
        check(self.cancel)?;
        self.sampled += 1;
        (self.take)(record)
    }

    /// The first [`SAMPLE_MAX_RECORDS`] records. `true` when the container ends
    /// with them or before.
    fn the_first_records(&mut self, start: u64) -> Result<bool, Error> {
        let mut from = Place::Offset(start);
        let mut inclusive = true;
        loop {
            let left = SAMPLE_MAX_RECORDS - self.sampled;
            let count = usize::try_from(left).unwrap_or(usize::MAX);
            // With no record left to take, one more shows whether there is one.
            let found = self.records(from, inclusive, count.max(1))?;
            if left == 0 {
                return Ok(found.records.is_empty() && found.end == End::End);
            }
            for record in &found.records {
                self.give(record)?;
            }
            match (found.end, found.records.last()) {
                (End::More, Some(last)) => from = Place::Record(last.start),
                (end, _) => return Ok(end == End::End),
            }
            inclusive = false;
        }
    }

    /// Up to [`SAMPLE_RECORDS_PER_PLACE`] records at each of the
    /// [`SAMPLE_PLACES`] places.
    fn at_even_places(&mut self, extent: Extent) -> Result<(), Error> {
        let at = |place: u64| extent.at(place as f64 / SAMPLE_PLACES as f64);
        // The first record at or after an earlier place, when it is known. A
        // long record is then looked for once, not once for each place in it.
        let mut ahead: Option<u64> = None;
        for place in 0..SAMPLE_PLACES {
            let low = at(place);
            let high = if place + 1 == SAMPLE_PLACES {
                u64::MAX
            } else {
                at(place + 1)
            };
            let known = ahead.filter(|&start| start >= low);
            if low >= high || known.is_some_and(|start| start >= high) {
                continue;
            }
            ahead = None;

            let mut from = known.map_or(Place::Offset(low), Place::Record);
            let mut inclusive = true;
            let mut first = None;
            let mut taken = 0;
            let mut batch = FIRST_BATCH;
            'place: loop {
                let count = batch.min(SAMPLE_RECORDS_PER_PLACE - taken);
                let found = self.records(from, inclusive, count)?;
                for record in &found.records {
                    // Only the last record is given for an offset past its
                    // start: nothing follows.
                    if record.start < low {
                        return Ok(());
                    }
                    if record.start >= high {
                        ahead = Some(record.start);
                        break 'place;
                    }
                    let first = *first.get_or_insert(record.start);
                    if record.start - first >= SAMPLE_PLACE_MAX_BYTES {
                        break 'place;
                    }
                    self.give(record)?;
                    taken += 1;
                    if taken == SAMPLE_RECORDS_PER_PLACE {
                        break 'place;
                    }
                }
                match (found.end, found.records.last()) {
                    (End::More, Some(last)) => from = Place::Record(last.start),
                    (End::End, _) => return Ok(()),
                    _ => break,
                }
                inclusive = false;
                batch = batch.saturating_mul(2);
            }
        }
        Ok(())
    }
}
