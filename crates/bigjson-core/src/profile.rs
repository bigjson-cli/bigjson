//! The field profile: which fields the records of a container have, and what is
//! in them, seen in a sample (design spec, section 8, "Field profile and
//! suggestions" and "Object containers").
//!
//! The result is plain data. `cond` takes it for completions, and the server
//! sends it to the UI. [`Shape::to_schema`] makes a schema from it.

mod fields;
#[cfg(test)]
mod long_tests;
mod members;
#[cfg(test)]
mod now_tests;
mod number;
mod sample;
mod shape;
mod suggest;
#[cfg(test)]
mod usual_tests;

use std::cell::Cell;
use std::sync::Mutex;

use crate::cancel::Cancel;
use crate::container::{Container, LongRecords, Record, Walk};
use crate::error::Error;
use crate::formats::Format;
use crate::kind::ContainerKind;
use crate::limits::{
    CHUNK_BYTES, LONG_RECORD_ABOVE_BYTES, SAMPLE_AFTER_INDEX_UNDER_BYTES, SAMPLE_MAX_RECORDS,
    SAMPLE_PLACE_MAX_BYTES, SAMPLE_PLACES, TESTED_ALONE_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES,
};
use crate::overlay::{Laid, Look, Mark, Now, Untouched};
use crate::path::FieldPath;
use crate::source::ReadAt;
use crate::span::Span;

pub use shape::{Inferred, Shape};

/// What a sample of a container shows. Shares are between 0 and 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    /// Records that were read, broken ones included.
    pub sampled: u64,
    /// Whether these are all records of the container, and all their values were
    /// looked at. Then the shares are exact, otherwise the UI marks them with `≈`.
    pub whole: bool,
    /// Whether the container was not yet indexed far enough for the final
    /// sample. The caller takes the profile again when the index is complete.
    pub provisional: bool,
    /// The fields, depth first: each field before the fields inside it, and
    /// siblings in the order in which they were first seen.
    ///
    /// The items of an array are a field with [`FieldStep::Each`] at the end of
    /// its path. It is left out when fields inside the items were seen:
    /// `items[].price` is listed and `items[]` is not. The record itself is not
    /// listed.
    ///
    /// # Limits
    ///
    /// A file can hold any number of names and nest without end, so not every
    /// field of every file is listed. [`partly`](Self::partly) says that one is
    /// missing.
    ///
    /// - At most 10,000 fields. When there are more, the less deep ones are
    ///   kept: a field takes the place of a deeper one, the deepest and latest
    ///   first, and from then on no field as deep as a dropped one is added.
    ///   Among fields of one depth, the ones seen first are listed. What is
    ///   listed was counted in the whole sample.
    /// - The names of the record itself take at most 8,000 of these places as
    ///   long as fields inside them want the others: a later name does not take
    ///   the place of a deeper field, and a field inside another one takes the
    ///   place of the latest name that has no fields inside it. A table with
    ///   10,000 columns and nothing inside them keeps them all.
    /// - At most 1,000 fields with a name directly inside one field; the items
    ///   of an array do not count to these. The record itself has no such
    ///   limit.
    /// - Of one record only what is in its first
    ///   [`SAMPLE_RECORD_MAX_VALUES`](crate::limits::SAMPLE_RECORD_MAX_VALUES) values,
    ///   counted with those inside lists and objects. The rest of it is checked, and
    ///   not looked at. When a name comes again there, the one before counts.
    ///   [`whole`](Self::whole) is then `false` too.
    /// - No path of more than 64 steps.
    /// - No path whose names take more than 4 KiB together.
    ///
    /// What a listed field says is limited too: see [`Field::values`] and
    /// [`Numbers`].
    ///
    /// [`FieldStep::Each`]: crate::path::FieldStep::Each
    pub fields: Vec<Field>,
    /// The members of an object container, in the order of the file. `None` for
    /// a list, and for an object in which more than
    /// [`LISTED_MEMBERS_MAX`](crate::limits::LISTED_MEMBERS_MAX) members were
    /// found. While `provisional`, the members found so far.
    pub members: Option<Vec<Member>>,
    /// Conditions worth trying, by group in the order of [`SuggestionGroup`],
    /// and inside a group in the order of `fields`.
    ///
    /// A wide file has more than can be sent, so at most 1,000 are listed, and
    /// no more than fit in 1 MiB: the groups take turns, and each keeps its
    /// first ones. A field whose path has more than 200 characters gets none.
    /// [`partly`](Self::partly) says nothing about this, it is about fields.
    pub suggestions: Vec<Suggestion>,
    /// Fields were left out: see "Limits" at [`fields`](Self::fields).
    pub partly: bool,
    /// What a schema is made from: see [`Shape::to_schema`]. Of an object container, the
    /// shape of the values of its members.
    pub shape: Shape,
}

/// One field of the records.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Where it is. Its text form is what the filter and the UI show. In an
    /// object container the path starts at the value of the member.
    pub path: FieldPath,
    /// Share of the valid sampled records that have the field. For a field
    /// inside the items of an array: share of the objects directly around it
    /// that have it, so for `items[].meta.x` of the `meta` objects. 1 for the
    /// items themselves.
    pub presence: f64,
    /// The types seen, most frequent first, with the share of the field's values
    /// that have it. The shares add up to 1. Never empty. Whole numbers and
    /// other numbers are one type, [`SeenType::Number`], when both occur.
    pub types: Vec<(SeenType, f64)>,
    /// The most frequent values that are not arrays or objects, most frequent
    /// first, at most [`TOP_VALUES_MAX`](crate::limits::TOP_VALUES_MAX). On a
    /// tie, the one seen first. Empty when more than
    /// [`DISTINCT_VALUES_MAX`](crate::limits::DISTINCT_VALUES_MAX) different
    /// ones were seen, or a text above
    /// [`ONE_LINE_MAX_BYTES`](crate::limits::ONE_LINE_MAX_BYTES), or a number
    /// written with more than 4 KiB. Also empty when the values of all fields
    /// together would take more than about 32 MiB and this field needs more.
    pub values: Vec<SeenValue>,
    /// Statistics of the numbers, if there are any.
    pub numbers: Option<Numbers>,
    /// The format that fits most of the field's texts, if it fits a share of at
    /// least [`PROFILE_FORMAT_MIN_SHARE`](crate::limits::PROFILE_FORMAT_MIN_SHARE).
    /// Only `email`, `uuid`, `date-time`, `url` and `int` are tried; on a tie
    /// the first of them in this order.
    pub format: Option<(Format, f64)>,
}

/// The type of a value as the field list shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SeenType {
    /// Text.
    String,
    /// Only whole numbers, by the rule of the Conditions reference, section
    /// 14.3: `1.0` and `1e2` are whole.
    Integer,
    /// Numbers, not all of them whole.
    Number,
    /// `true` or `false`.
    Boolean,
    /// `null`.
    Null,
    /// A list of values.
    Array,
    /// Members with names.
    Object,
}

/// A value and how often it occurs.
#[derive(Clone, Debug, PartialEq)]
pub struct SeenValue {
    /// The value.
    pub value: Scalar,
    /// Share of the records that have this value in the field; inside the items
    /// of an array, share of the objects directly around the field. For the items
    /// themselves, share of the arrays, which can be above 1.
    pub share: f64,
}

/// A value that is neither an array nor an object.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scalar {
    /// `null`.
    Null,
    /// `true` or `false`.
    Boolean(bool),
    /// A number as it is written in the file, so that no digit is lost. Equal
    /// numbers, such as `1` and `1.0`, count as one value, written as it was
    /// first seen.
    Number(String),
    /// A text, with its escapes decoded.
    String(String),
}

/// Statistics of the numbers of a field. Each is a number that occurs in the
/// sample, as it is written in the file.
///
/// `minimum` and `maximum` are those of the whole sample. When the numbers of
/// all fields would take more than about 32 MiB, the fields with the most keep
/// a pseudo-random selection, the same for the same file, and their `median`
/// and `p95` are estimates from it, also when [`Profile::whole`] is true. A
/// number written with more than 4 KiB is in none of the four.
///
/// The number at percentile `p` of `n` sorted numbers is the one at position
/// `floor(p * n)`, counted from 0, and at most `n - 1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numbers {
    /// The smallest.
    pub minimum: String,
    /// The number at percentile 0.5.
    pub median: String,
    /// The number at percentile
    /// [`NUMBERS_PERCENTILE`](crate::limits::NUMBERS_PERCENTILE).
    pub p95: String,
    /// The largest.
    pub maximum: String,
    /// `median` and `p95` come from a part of the numbers.
    pub estimated: bool,
}

/// A condition worth trying.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// What it is about.
    pub group: SuggestionGroup,
    /// The condition. It always compiles.
    pub text: String,
    /// The share of the sampled records that match, except for `path > x` of a
    /// field whose numbers are [`estimated`](Numbers::estimated). There it is an
    /// estimate, also when the profile is [`whole`](Profile::whole), and `x` is
    /// not always the field's `p95`: whoever shows it marks it with `≈`.
    ///
    /// The estimate is the share among the numbers that the field kept, which
    /// are picked as if at random from those written with at most 4 KiB;
    /// longer ones are counted exactly. With `m` kept it is almost always within
    /// `5 * sqrt(s * (1 - s) / m) + 1 / m` of the true share, `s` being the true
    /// share among the shorter numbers. A table with
    /// tens of number columns keeps thousands for each, and the estimate is
    /// then off by a few hundredths at most. A table with 10,000 columns keeps
    /// about ten, and the share can then be wrong several times over.
    pub share: f64,
    /// The field it is about. `None` when it is about whole records.
    pub field: Option<FieldPath>,
}

/// What a suggestion is about, in the order of display.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SuggestionGroup {
    /// A value that occurs often.
    Values,
    /// Records without the field.
    Missing,
    /// Values of a type that is rare in the field.
    Types,
    /// Texts that do not fit the format of the field.
    Formats,
    /// Numbers that are unusual in the field.
    Numbers,
    /// `null`, and texts, lists and objects with nothing in them.
    Empties,
    /// Records that are not valid JSON.
    Broken,
    /// Records that are much larger than the others.
    Large,
}

/// A member of an object container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The offset of the record, for jumping to it and zooming into it.
    pub start: u64,
    /// The name, with its escapes decoded.
    pub name: String,
    /// The type of the value.
    pub seen: SeenType,
    /// Number of items or members of the value. `None` when it has none because
    /// of its type, and when the index has not reached its end.
    pub children: Option<u64>,
}

/// Samples a container and describes its fields.
///
/// 1. **Under
///    [`SAMPLE_AFTER_INDEX_UNDER_BYTES`](crate::limits::SAMPLE_AFTER_INDEX_UNDER_BYTES):**
///    this calls [`Container::index`] first and so waits for it. With
///    [`SAMPLE_MAX_RECORDS`](crate::limits::SAMPLE_MAX_RECORDS) records or fewer
///    it then reads all of them, otherwise it samples evenly.
/// 2. **Larger, and [`Progress::reach`](crate::container::Progress::reach) is
///    the end of the container:** it samples evenly. This holds for a JSONL file
///    at once, and for a document when it is indexed.
/// 3. **Larger, and not indexed to the end:** it reads the first
///    [`SAMPLE_MAX_RECORDS`](crate::limits::SAMPLE_MAX_RECORDS) records, or as
///    many as are found so far. The profile is `provisional`.
///
/// An even sample has [`SAMPLE_PLACES`](crate::limits::SAMPLE_PLACES) places.
/// Place `i` starts at [`Extent::at`](crate::container::Extent::at) of
/// `i / SAMPLE_PLACES`. From there on it reads the records that start before the
/// next place, at most
/// [`SAMPLE_RECORDS_PER_PLACE`](crate::limits::SAMPLE_RECORDS_PER_PLACE), and
/// none that starts
/// [`SAMPLE_PLACE_MAX_BYTES`](crate::limits::SAMPLE_PLACE_MAX_BYTES) or more
/// after the first one of the place.
///
/// Broken records, records above
/// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES) and
/// records whose end is not known count in `sampled` and in nothing else. When a
/// name occurs twice in an object, the last member counts.
///
/// # Errors
///
/// [`Error::Cancelled`] soon after `cancel` is set, [`Error::Changed`] and
/// [`Error::Read`].
///
/// It has room for long records of its own. Beside filters it is
/// [`profile_within`] that keeps memory low.
pub fn profile(container: &dyn Container, cancel: &Cancel) -> Result<Profile, Error> {
    profile_over(container, &Untouched, cancel)
}

/// As [`profile`]. Holds what a walk holds while it has the text of a long record, so
/// that the profile and the filters together have no more of them in memory than the
/// filters alone (design spec, section 8, "Testing one record"). It holds nothing while
/// it looks for a record, and waits for a place with nothing in its hands.
///
/// # Errors
///
/// As [`profile`]. [`Error::Cancelled`] also soon after the signal of `how` is set while
/// it waits.
pub fn profile_within(container: &dyn Container, how: Walk<'_>) -> Result<Profile, Error> {
    taken(container, &Untouched, None, how)
}

/// [`profile`] of the records as they look now. The places of the sample are those of the
/// file. A record that is marked deleted is left out, and those that are not in the file are
/// not sampled, except when the sample holds every record: all of the file, and with the new
/// ones no more than [`SAMPLE_MAX_RECORDS`]. Without them the profile is not
/// [`whole`](Profile::whole).
///
/// # Errors
///
/// As [`profile`].
pub fn profile_over(
    container: &dyn Container,
    laid: &dyn Laid,
    cancel: &Cancel,
) -> Result<Profile, Error> {
    let (alone, long) = (Mutex::default(), LongRecords::default());
    let how = Walk {
        cancel,
        alone: &alone,
        long: &long,
    };
    taken(container, laid, None, how)
}

/// [`profile_over`] in the room that `how` gives: as [`profile_within`].
///
/// # Errors
///
/// As [`profile_within`].
pub fn profile_over_within(
    container: &dyn Container,
    laid: &dyn Laid,
    how: Walk<'_>,
) -> Result<Profile, Error> {
    taken(container, laid, None, how)
}

/// [`profile_over_within`] for the columns of a table. When the sample does not hold every
/// record, it also has the fields of the new records and of those that were changed on their
/// own, of as many as a sample has, and those that a bulk change makes: whoever has made a
/// field looks for it in the file. They come behind the fields of the sample. The shares and
/// the values of the fields are not right then.
///
/// # Errors
///
/// As [`profile_within`].
pub fn profile_of_table(
    container: &dyn Container,
    laid: &dyn Laid,
    how: Walk<'_>,
) -> Result<Profile, Error> {
    taken(container, laid, Some(Beside::MOST), how)
}

/// The fewest records of one list in the profile of several, when it has as many.
const LEAST_OF_A_LIST: u64 = 20;

/// One of the lists of [`profile_of_lists`].
#[derive(Clone, Copy)]
pub struct Listed<'a> {
    /// Its records.
    pub container: &'a dyn Container,
    /// What was changed in them.
    pub laid: &'a dyn Laid,
}

/// One profile of the records of several lists as they look now, as if they stood behind each
/// other in one: the shares are those of all records of the sample, and a field that only a
/// later list has comes behind those of the lists before.
///
/// Lists under [`SAMPLE_AFTER_INDEX_UNDER_BYTES`](crate::limits::SAMPLE_AFTER_INDEX_UNDER_BYTES)
/// are indexed first. When all are such and have no more than [`SAMPLE_MAX_RECORDS`] records
/// together, all of these are read. Otherwise each list has a sample of its own as in
/// [`profile`], with the part of [`SAMPLE_MAX_RECORDS`] that its bytes have of all, and at
/// least 20 records when it has as many.
///
/// It is [`whole`](Profile::whole) when that of each list would be, and
/// [`provisional`](Profile::provisional) and [`partly`](Profile::partly) when that of one
/// would be. It is never about [`members`](Profile::members). The profile of one list is that
/// of [`profile_over_within`].
///
/// # Errors
///
/// As [`profile_within`], with the place in `lists` of the one that was being read.
pub fn profile_of_lists(lists: &[Listed<'_>], how: Walk<'_>) -> Result<Profile, (usize, Error)> {
    let mut are_small = true;
    let mut sizes = Vec::with_capacity(lists.len());
    for (at, list) in lists.iter().enumerate() {
        let bytes = list.container.extent().span.len();
        if bytes < SAMPLE_AFTER_INDEX_UNDER_BYTES {
            let indexed = list.container.index(how.cancel);
            indexed.map_err(|error| (at, error))?;
        } else {
            are_small = false;
        }
        sizes.push((bytes, list.container.progress().records));
    }
    let bytes: u64 = sizes.iter().map(|size| size.0).sum();
    // Those of the lists that are still to come.
    let mut records: u64 = sizes.iter().map(|size| size.1).sum();
    let is_all_read = are_small && records <= SAMPLE_MAX_RECORDS;
    let mut found = Collected::default();
    for (at, (list, size)) in lists.iter().zip(sizes).enumerate() {
        records -= size.1;
        let much = if lists.len() == 1 {
            Much::OF_ONE
        } else if is_all_read {
            Much {
                room: SAMPLE_MAX_RECORDS.saturating_sub(found.sampled + records),
                ..Much::OF_ONE
            }
        } else {
            let part = u128::from(SAMPLE_MAX_RECORDS) * u128::from(size.0);
            let part = u64::try_from(part / u128::from(bytes.max(1))).unwrap_or(u64::MAX);
            let most = part.max(LEAST_OF_A_LIST);
            Much {
                most,
                least: LEAST_OF_A_LIST,
                room: most,
            }
        };
        let added = found.add(list.container, list.laid, much, None, how);
        added.map_err(|error| (at, error))?;
    }
    let last = lists.len().saturating_sub(1);
    let made = found.finish(None, how.cancel);
    made.map_err(|error| (last, error))
}

/// How many records of a list are looked at.
#[derive(Clone, Copy, Debug)]
struct Much {
    /// Of those in the file.
    most: u64,
    /// As many when there are, wherever they are.
    least: u64,
    /// With the new ones. When there are more, no new one is looked at.
    room: u64,
}

impl Much {
    const OF_ONE: Self = Self {
        most: SAMPLE_MAX_RECORDS,
        least: 0,
        room: SAMPLE_MAX_RECORDS,
    };
}

/// How much is read of the records that were changed on their own, beside a sample. The one
/// that comes to the end of the bytes is the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Beside {
    records: u64,
    bytes: u64,
}

impl Beside {
    /// As much as of a sample.
    const MOST: Self = Self {
        records: SAMPLE_MAX_RECORDS,
        bytes: SAMPLE_PLACES * SAMPLE_PLACE_MAX_BYTES,
    };
}

fn taken(
    container: &dyn Container,
    laid: &dyn Laid,
    beside: Option<Beside>,
    how: Walk<'_>,
) -> Result<Profile, Error> {
    let mut found = Collected::default();
    found.add(container, laid, Much::OF_ONE, beside, how)?;
    let members = match container.kind() {
        ContainerKind::Object => members::members(container, laid, how)?,
        ContainerKind::List => None,
    };
    found.finish(members, how.cancel)
}

/// What the samples of the lists so far have shown.
struct Collected {
    tree: fields::Tree,
    /// The size of each record.
    sizes: Vec<u64>,
    sampled: u64,
    whole: bool,
    provisional: bool,
}

impl Default for Collected {
    fn default() -> Self {
        Self {
            tree: fields::Tree::new(),
            sizes: Vec::new(),
            sampled: 0,
            whole: true,
            provisional: false,
        }
    }
}

impl Collected {
    /// Takes a sample of one more list.
    fn add(
        &mut self,
        container: &dyn Container,
        laid: &dyn Laid,
        much: Much,
        beside: Option<Beside>,
        how: Walk<'_>,
    ) -> Result<(), Error> {
        let cancel = how.cancel;
        let is_untouched = laid.is_empty();
        let Self { tree, sizes, .. } = self;
        // For the records that are not long.
        let mut own = Vec::new();
        let mut awake = None;
        let deleted = Cell::new(0);
        let read = Cell::new(0);
        let mut take = |record: &Record| {
            let in_file = record.text();
            // A bulk change reads all of a record to tell how it looks, into memory of its own.
            // So its place is there before.
            let mut held = Some(match in_file {
                Some(text) if text.len() <= TESTED_RECORD_MAX_BYTES => {
                    // Among long records the memory is used again: new memory for each took a
                    // tenth of the time. It is let go as soon as there is none.
                    if text.len() > LONG_RECORD_ABOVE_BYTES {
                        awake.get_or_insert_with(|| how.long.stay_awake());
                    } else {
                        awake = None;
                    }
                    how.hold_for(text.len())?
                }
                _ => how.hold_for(0)?,
            });
            let (now, can_be_read) = if is_untouched {
                (None, true)
            } else {
                look(laid, record, cancel)?
            };
            if now.as_ref().is_some_and(|now| now.mark == Mark::Deleted) {
                deleted.set(deleted.get() + 1);
                return Ok(());
            }
            let bytes = container.bytes();
            let (source, text): (&dyn ReadAt, Option<Span>) = match &now {
                Some(now) => (&now.text, Some(Span::new(0, now.text.size()))),
                None => (&*bytes, in_file),
            };
            sizes.extend(text.map(Span::len));
            let is_read = |text: &Span| can_be_read && text.len() <= TESTED_RECORD_MAX_BYTES;
            let Some(text) = text.filter(is_read) else {
                return Ok(());
            };
            if room_of(text.len()) > in_file.map_or(0, |text| room_of(text.len())) {
                // Nobody asks for a place with one in his hands.
                held = None;
                awake.get_or_insert_with(|| how.long.stay_awake());
            }
            let mut held = match held {
                Some(held) => held,
                None => how.hold_for(text.len())?,
            };
            let memory = held.memory(&mut own, text.range().len());
            read_text(source, text, memory, cancel)?;
            read.set(read.get() + text.len());
            tree.add(memory, cancel)
        };
        let sample = sample::sample(container, (much.most, much.least), cancel, &mut take)?;
        let mut sampled = sample.sampled - deleted.get();
        if let Some(most) = beside.filter(|_| !sample.whole) {
            let before = read.get();
            let records = usize::try_from(most.records).unwrap_or(usize::MAX);
            for record in laid.changed_alone(records, cancel)? {
                take(&record)?;
                if read.get() - before >= most.bytes {
                    break;
                }
            }
        }
        // What follows takes time and reads no records.
        drop((own, awake));
        let new = laid.inserted(cancel)?;
        let has_room = sampled + new.len() as u64 <= much.room;
        let is_whole = sample.whole && (new.is_empty() || has_room);
        if is_whole {
            for new in new {
                sampled += 1;
                sizes.push(new.text.len() as u64);
                if new.text.len() as u64 <= TESTED_RECORD_MAX_BYTES {
                    tree.add(&new.text, cancel)?;
                }
            }
        } else if beside.is_some() {
            // They are in memory, so all of them can be looked at.
            for new in new {
                if new.text.len() as u64 <= TESTED_RECORD_MAX_BYTES {
                    tree.add(&new.text, cancel)?;
                }
            }
            if !sample.whole {
                for made in laid.made_by_bulks(cancel)? {
                    tree.add(&made, cancel)?;
                }
            }
        }
        self.sampled += sampled;
        self.whole &= is_whole;
        self.provisional |= sample.provisional;
        Ok(())
    }

    fn finish(self, members: Option<Vec<Member>>, cancel: &Cancel) -> Result<Profile, Error> {
        let Self {
            tree,
            sizes,
            sampled,
            ..
        } = self;
        let mut suggestions = suggest::Suggestions::default();
        suggestions.records(tree.broken, sampled, sizes);
        let (partly, cut) = (tree.partly, tree.cut);
        let shape = tree.shape(partly || cut, cancel)?;
        let fields = tree.into_fields(cancel, &mut suggestions)?;
        Ok(Profile {
            sampled,
            whole: self.whole && !cut,
            provisional: self.provisional,
            fields,
            members,
            suggestions: suggestions.finish(sampled, cancel)?,
            partly: partly || cut,
            shape,
        })
    }
}

/// How a record looks now. `None`: as in the file. `false`: it holds more changes than can be
/// looked at, so it is like one that is too large.
fn look(laid: &dyn Laid, record: &Record, cancel: &Cancel) -> Result<(Option<Now>, bool), Error> {
    match laid.now(record, Look::Whole, cancel) {
        Err(Error::TooLarge { .. }) => Ok((laid.now(record, Look::Beginning, cancel)?, false)),
        now => Ok((now?, true)),
    }
}

/// Which memory a text needs: that of the thread, that of a place among the long records, or
/// the one for large records. 0 also for one that is not read.
fn room_of(bytes: u64) -> u8 {
    if bytes > TESTED_RECORD_MAX_BYTES {
        return 0;
    }
    u8::from(bytes > LONG_RECORD_ABOVE_BYTES) + u8::from(bytes > TESTED_ALONE_ABOVE_BYTES)
}

/// Fills `memory` with `text`. What was in it before is another record, so this fails when
/// a byte is missing.
fn read_text(
    bytes: &dyn ReadAt,
    text: Span,
    memory: &mut [u8],
    cancel: &Cancel,
) -> Result<(), Error> {
    let mut at = text.start;
    for piece in memory.chunks_mut(Span::new(0, CHUNK_BYTES).range().len()) {
        if bytes.read_at(at, piece)? < piece.len() {
            return Err(Error::Changed);
        }
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        at += piece.len() as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::sync::Arc;

    use super::*;
    use crate::doc::Containers;
    use crate::jsonl::Lines;
    use crate::limits::SAMPLE_RECORD_MAX_VALUES;

    fn of_lines(text: &str) -> Profile {
        let file = Lines::new(Arc::new(text.as_bytes().to_vec()), 0, None);
        profile(&file, &Cancel::new()).expect("it reads")
    }

    fn of_document(text: &str) -> Profile {
        let bytes = Arc::new(text.as_bytes().to_vec());
        let root = Containers::new().document(bytes, 0).expect("it opens");
        profile(&*root, &Cancel::new()).expect("it reads")
    }

    /// One record on each line, each with the field `f`.
    fn of_values(values: impl IntoIterator<Item = String>) -> Profile {
        let lines = values
            .into_iter()
            .map(|value| format!("{{\"f\":{value}}}\n"));
        of_lines(&lines.collect::<String>())
    }

    fn paths(profile: &Profile) -> Vec<String> {
        profile
            .fields
            .iter()
            .map(|field| field.path.to_string())
            .collect()
    }

    fn field<'a>(profile: &'a Profile, path: &str) -> &'a Field {
        let found = profile
            .fields
            .iter()
            .find(|field| field.path.to_string() == path);
        found.expect("it is listed")
    }

    #[test]
    fn broken_records_count_only_in_sampled() {
        let profile = of_lines("{\"a\":1}\n{\"a\":2}\n{\"a\":\n{\"a\":3}\n");
        assert_eq!(profile.sampled, 4);
        assert_eq!(field(&profile, "a").presence, 1.0);
    }

    #[test]
    fn shares_inside_an_array_are_of_the_objects() {
        let profile = of_lines(r#"{"items":[{"a":1},{"b":1}]}"#);
        assert_eq!(field(&profile, "items[].a").presence, 0.5);
        assert_eq!(paths(&profile), ["items", "items[].a", "items[].b"]);
    }

    #[test]
    fn whole_and_fraction_numbers_are_one_type() {
        let types = |values: [&str; 2]| {
            let profile = of_values(values.map(str::to_owned));
            field(&profile, "f").types.clone()
        };
        assert_eq!(types(["1", "1.5"]), [(SeenType::Number, 1.0)]);
        assert_eq!(types(["1", "1.0"]), [(SeenType::Integer, 1.0)]);
    }

    #[test]
    fn numbers_keep_their_text() {
        let profile = of_values(["9007199254740993", "1.0"].map(str::to_owned));
        let numbers = field(&profile, "f").numbers.clone().expect("numbers");
        assert_eq!(numbers.maximum, "9007199254740993");
        assert_eq!(numbers.minimum, "1.0");
    }

    #[test]
    fn too_many_values_list_none() {
        let different = |count: u32| {
            let profile = of_values((0..count).map(|number| format!("\"t{number}\"")));
            field(&profile, "f").values.len()
        };
        assert_eq!(different(51), 0);
        assert_eq!(different(50), 12);
    }

    #[test]
    fn a_format_needs_nine_of_ten() {
        let format = |emails: usize, others: usize| {
            let email = std::iter::repeat_n("\"ada@example.com\"".to_owned(), emails);
            let other = std::iter::repeat_n("\"x\"".to_owned(), others);
            let profile = of_values(email.chain(other));
            field(&profile, "f").format
        };
        assert_eq!(format(9, 1), Some((Format::Email, 0.9)));
        assert_eq!(format(8, 2), None);
    }

    #[test]
    fn a_thousand_members_are_listed() {
        let members = |count: u32| {
            let mut text = "{".to_owned();
            for number in 0..count {
                write!(text, "\"m{number}\":{number},").expect("it is written");
            }
            text.pop();
            text.push('}');
            of_document(&text).members.map(|members| members.len())
        };
        assert_eq!(members(1_000), Some(1_000));
        assert_eq!(members(1_001), None);
    }

    #[test]
    fn the_last_of_two_names_counts() {
        let profile = of_lines(r#"{"a":{"x":1},"b":1,"a":"text"}"#);
        assert_eq!(paths(&profile), ["a", "b"]);
        assert_eq!(field(&profile, "a").types, [(SeenType::String, 1.0)]);
    }

    #[test]
    fn items_that_are_values_have_a_share_of_the_arrays() {
        let profile = of_lines(r#"{"t":["a","a","a"]}"#);
        let items = field(&profile, "t[]");
        assert_eq!(items.presence, 1.0);
        assert_eq!(items.values[0].share, 3.0);
    }

    #[test]
    fn a_hostile_record_gives_a_bounded_profile() {
        // Twenty objects with 1,000 names each: more than all fields together
        // may be.
        let mut names = "{".to_owned();
        for parent in 0..20 {
            write!(names, "\"p{parent}\":{{").expect("it is written");
            for number in 0..1_000 {
                write!(names, "\"n{number}\":1,").expect("it is written");
            }
            names.push_str("\"n0\":1},");
        }
        names.push_str("\"last\":1}\n");
        assert_eq!(of_lines(&names).fields.len(), 10_000);

        let deep = format!("{{\"d\":{}{}}}\n", "[".repeat(100_000), "]".repeat(100_000));
        let profile = of_lines(&deep);
        // `d`, and the deepest items that are still listed.
        let depths: Vec<_> = profile
            .fields
            .iter()
            .map(|field| field.path.0.len())
            .collect();
        assert_eq!(depths, [1, 64]);

        let long = format!("{{\"{}\":{{\"x\":1}},\"y\":1}}\n", "n".repeat(100_000));
        assert_eq!(paths(&of_lines(&long)), ["y"]);
    }

    #[test]
    fn many_numbers_keep_their_smallest_and_largest() {
        let line = |first: u64| {
            let numbers: Vec<String> = (first..first + 50_000).map(|n| n.to_string()).collect();
            format!("{{\"n\":[{}]}}\n", numbers.join(","))
        };
        let text: String = (0..24).map(|n| line(n * 50_000)).collect();
        let profile = of_lines(&text);
        let numbers = field(&profile, "n[]").numbers.clone().expect("numbers");
        assert_eq!(numbers.minimum, "0");
        assert_eq!(numbers.maximum, "1199999");
        let median: u64 = numbers.median.parse().expect("a number");
        assert!((590_000..610_000).contains(&median), "{median}");
    }

    #[test]
    fn a_member_tells_what_its_value_is() {
        let profile = of_document(r#"{"a":1.5,"b":{"x":[1,2]},"c":[],"d":"t","e":null,"a":2}"#);
        let members = profile.members.expect("an object");
        let seen: Vec<_> = members
            .iter()
            .map(|member| (member.name.as_str(), member.seen, member.children))
            .collect();
        assert_eq!(
            seen,
            [
                ("a", SeenType::Number, None),
                ("b", SeenType::Object, Some(1)),
                ("c", SeenType::Array, Some(0)),
                ("d", SeenType::String, None),
                ("e", SeenType::Null, None),
                ("a", SeenType::Integer, None),
            ]
        );
    }

    #[test]
    fn a_very_long_member_name_is_cut() {
        let text = format!("{{\"{}\":1}}", "n".repeat(100_000));
        let members = of_document(&text).members.expect("an object");
        assert!(members[0].name.ends_with('…'));
        assert!(members[0].name.len() < 5_000);
    }

    #[test]
    fn numbers_that_alternate_keep_both_their_parts() {
        // One low number, then three high ones, over and over: a quarter of all
        // is near 10, the rest is spread evenly from 50.0 to 50.0999.
        let mut high = 0_u64;
        let mut text = String::new();
        for _ in 0..2_500 {
            let mut numbers = Vec::new();
            for _ in 0..100 {
                numbers.push("10.5".to_owned());
                for _ in 0..3 {
                    high += 1;
                    numbers.push(format!("50.0{:03}", high * 7919 % 1000));
                }
            }
            writeln!(text, "{{\"c\":[{}]}}", numbers.join(",")).expect("it is written");
        }
        let profile = of_lines(&text);
        let numbers = field(&profile, "c[]").numbers.clone().expect("numbers");
        let near = |text: &str| text.parse::<f64>().expect("a number");
        let (median, p95) = (near(&numbers.median), near(&numbers.p95));
        assert!((50.02..50.05).contains(&median), "median {median}");
        assert!((50.085..50.1).contains(&p95), "p95 {p95}");
        assert_eq!(numbers.minimum, "10.5");
        assert_eq!(of_lines(&text), profile, "the same file, the same profile");
    }

    #[test]
    fn a_map_keyed_by_id_leaves_room_for_other_fields() {
        let mut text = String::new();
        for line in 0..5_000 {
            let late = if line >= 3_400 { ",\"error\":true" } else { "" };
            let ids = format!(
                "\"u{}\":1,\"u{}\":1,\"u{}\":1",
                3 * line,
                3 * line + 1,
                3 * line + 2
            );
            writeln!(text, "{{\"users\":{{{ids}}}{late}}}").expect("it is written");
        }
        let profile = of_lines(&text);
        let paths = paths(&profile);
        assert!(paths.iter().any(|path| path == "error"));
        let users = paths.iter().filter(|path| path.starts_with("users."));
        assert_eq!(users.count(), 1_000);
    }

    #[test]
    fn a_share_inside_an_array_is_of_the_objects_directly_around() {
        let profile = of_lines(r#"{"items":[{"meta":{"x":1}},{}]}"#);
        assert_eq!(field(&profile, "items[].meta").presence, 0.5);
        let x = field(&profile, "items[].meta.x");
        assert_eq!((x.presence, x.values[0].share), (1.0, 1.0));
    }

    #[test]
    fn a_share_outside_arrays_is_of_the_records() {
        let profile = of_lines("{\"user\":{\"email\":\"a\"}}\n{}\n");
        assert_eq!(field(&profile, "user.email").presence, 0.5);
    }

    /// `"name0":{...},"name1":{...}`: members that each have ten fields.
    fn members_of_ten(numbers: std::ops::Range<usize>) -> String {
        let ten: Vec<String> = (0..10).map(|field| format!("\"f{field}\":1")).collect();
        let ten = ten.join(",");
        let members = numbers.map(|number| format!("\"u{number}\":{{{ten}}}"));
        members.collect::<Vec<_>>().join(",")
    }

    #[test]
    fn a_large_map_does_not_hide_the_field_behind_it() {
        let line = format!(
            "{{\"users\":{{{}}},\"level\":\"info\"}}\n",
            members_of_ten(0..1_000)
        );
        let profile = of_lines(&line.repeat(3));
        assert_eq!(profile.fields.len(), 10_000);
        assert_eq!(field(&profile, "level").presence, 1.0);
        // What is listed is counted in every record that has it.
        assert!(profile.fields.iter().all(|field| field.presence == 1.0));
        assert_eq!(field(&profile, "users.u999").presence, 1.0);
    }

    #[test]
    fn a_map_of_objects_keyed_by_id_does_not_hide_a_later_field() {
        let mut text = String::new();
        for line in 0..5_000 {
            let late = if line >= 3_400 { ",\"error\":true" } else { "" };
            let users = members_of_ten(2 * line..2 * line + 2);
            writeln!(text, "{{\"users\":{{{users}}}{late}}}").expect("it is written");
        }
        let profile = of_lines(&text);
        assert_eq!(field(&profile, "error").presence, 0.32);
    }

    #[test]
    fn a_wide_table_keeps_all_its_columns() {
        for columns in [3_001, 10_000] {
            let members: Vec<String> = (0..columns).map(|n| format!("\"c{n}\":1")).collect();
            let line = format!("{{{}}}\n", members.join(","));
            let profile = of_lines(&line);
            assert_eq!(profile.fields.len(), columns);
            assert!(!profile.partly);
        }
    }

    #[test]
    fn ids_as_names_leave_room_for_nested_fields() {
        let mut text = String::new();
        for line in 0..20_000 {
            writeln!(
                text,
                "{{\"id{line}\":1,\"user\":{{\"email\":\"a@example.com\"}},\"items\":[{{\"p\":1}}]}}"
            )
            .expect("it is written");
        }
        let profile = of_lines(&text);
        assert_eq!(field(&profile, "user.email").presence, 1.0);
        assert_eq!(field(&profile, "items[].p").presence, 1.0);
        assert!(profile.fields.len() <= 10_000);
        assert!(profile.partly);
    }

    #[test]
    fn a_large_map_in_a_document_leaves_room_for_the_settings() {
        let packages: Vec<String> = (0..12_000)
            .map(|n| format!("\"pkg{n}\":{{\"version\":\"1.0.0\"}}"))
            .collect();
        let text = format!(
            "{{\"settings\":{{\"ui\":{{\"theme\":\"dark\"}}}},\"packages\":{{{}}}}}",
            packages.join(",")
        );
        let profile = of_document(&text);
        let theme = field(&profile, "ui.theme");
        // One of the two members has it: `settings`.
        assert_eq!((theme.presence, theme.values[0].share), (0.5, 0.5));
        assert!(profile.fields.len() <= 10_000);
        assert!(profile.partly);
    }

    #[test]
    fn nested_fields_that_come_late_get_their_places() {
        let members: Vec<String> = (0..10_000).map(|n| format!("\"c{n}\":1")).collect();
        let mut text = format!("{{{}}}\n", members.join(","));
        text.push_str(&"{\"c0\":{\"x\":{\"y\":1}}}\n".repeat(3));
        let profile = of_lines(&text);
        assert_eq!(field(&profile, "c0.x.y").presence, 0.75);
        assert_eq!(profile.fields.len(), 10_000);
        assert!(profile.partly);

        // The latest name is the one that gets a field inside: not it goes.
        text.push_str("{\"c9997\":{\"z\":1}}\n");
        let profile = of_lines(&text);
        assert_eq!(field(&profile, "c9997.z").presence, 0.2);
        assert_eq!(profile.fields.len(), 10_000);
    }

    #[test]
    fn thinned_numbers_say_so() {
        let line = |first: u64| {
            let numbers: Vec<String> = (first..first + 50_000).map(|n| n.to_string()).collect();
            format!("{{\"n\":[{}],\"m\":1}}\n", numbers.join(","))
        };
        let text: String = (0..24).map(|n| line(n * 50_000)).collect();
        let profile = of_lines(&text);
        let estimated = |path| field(&profile, path).numbers.as_ref().map(|n| n.estimated);
        assert_eq!(estimated("n[]"), Some(true));
        // The field with few numbers kept all of them.
        assert_eq!(estimated("m"), Some(false));

        let numbers = field(&of_lines("{\"n\":1}\n{\"n\":2}\n"), "n")
            .numbers
            .clone();
        assert_eq!(numbers.map(|numbers| numbers.estimated), Some(false));
    }

    #[test]
    fn a_cut_list_says_so() {
        let inside = |names: u32| {
            let names: Vec<String> = (0..names).map(|n| format!("\"n{n}\":1")).collect();
            of_lines(&format!("{{\"a\":{{{}}}}}\n", names.join(","))).partly
        };
        assert!(inside(1_001));
        assert!(!inside(1_000));
    }

    /// The tests of the limit itself are in `fields`.
    #[test]
    fn a_profile_that_has_not_seen_all_values_is_not_whole() {
        let list = |items: u64| {
            let numbers = vec!["1"; usize::try_from(items).expect("small")];
            of_lines(&format!("{{\"n\":[{}]}}\n{{}}\n", numbers.join(",")))
        };
        // The list is a value too.
        let all = list(SAMPLE_RECORD_MAX_VALUES - 1);
        assert_eq!((all.sampled, all.whole, all.partly), (2, true, false));
        let cut = list(SAMPLE_RECORD_MAX_VALUES);
        assert_eq!((cut.sampled, cut.whole, cut.partly), (2, false, true));
        assert_eq!((cut.provisional, field(&cut, "n").presence), (false, 0.5));
    }

    #[test]
    fn a_path_that_is_too_deep_or_too_long_is_said_to_be_left_out() {
        let deep = |levels: usize| {
            let line = format!("{{\"d\":{}{}}}\n", "[".repeat(levels), "]".repeat(levels));
            of_lines(&line).partly
        };
        assert!(!deep(64));
        assert!(deep(65));
        let long = |length: usize| of_lines(&format!("{{\"{}\":1}}\n", "n".repeat(length))).partly;
        assert!(!long(4_000));
        assert!(long(5_000));
        assert!(long(100_000));
    }

    #[test]
    fn a_small_field_stays_exact_beside_a_huge_one() {
        // `ms` has every number from 0 to 3999 once, `e` has a million numbers.
        let embedding = vec!["0.5"; 256].join(",");
        let mut text = String::new();
        for line in 0..4_000 {
            let ms = line * 7919 % 4_000;
            writeln!(text, "{{\"ms\":{ms},\"e\":[{embedding}]}}").expect("it is written");
        }
        let numbers = field(&of_lines(&text), "ms")
            .numbers
            .clone()
            .expect("numbers");
        assert_eq!((&*numbers.median, &*numbers.p95), ("2000", "3800"));
    }
}
