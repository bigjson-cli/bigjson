//! Which changes rest: the value or the record that each belongs to is not there now, so Save
//! leaves it out. Nothing is kept of it. Whoever wants to know asks for some changes, and the
//! places by which they would be made again tell it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::overlay::changes::Refused;
use crate::overlay::changes::bulk::{Bulk, Stands, positions};
use crate::overlay::changes::join::{Gone, List, State};
use crate::overlay::changes::single::{Change, Does, Maker, Target};

/// The record that a change is about: where it starts in the file, or its number as a new one.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum About {
    File(u64),
    New(u64),
}

impl About {
    /// `None` for a bulk change.
    fn of(change: &Change) -> Option<Self> {
        if let Some(sequence) = change.makes().or(change.edits()) {
            return Some(Self::New(sequence));
        }
        match change.target {
            Some(Target::File { start, .. }) => Some(Self::File(start)),
            _ => None,
        }
    }
}

/// The numbers of those of the changes in `wanted` that rest. `maker` works on the state of now
/// with all bulk changes, and `list` has all changes.
///
/// A change of which it cannot be found out is not among them: the list of changes has to come
/// also when the file cannot be read.
///
/// # Errors
///
/// [`Error::Cancelled`].
pub(super) fn resting(
    maker: &Maker<'_>,
    list: &[Arc<Change>],
    wanted: &[&Arc<Change>],
) -> Result<HashSet<u64>, Error> {
    let mut rests = HashSet::new();
    // All of one record are looked at together: what lies in it is worked out once.
    let mut records: HashMap<(List, About), Vec<&Change>> = HashMap::new();
    let mut facts = None;
    for change in wanted {
        go_on(maker.cancel)?;
        if let Some(about) = About::of(change) {
            records
                .entry((change.list, about))
                .or_default()
                .push(change);
        } else if let Some(bulk) = change.bulk() {
            let facts = facts.get_or_insert_with(|| Facts::of(maker.base, list));
            if is_true(bulk_rests(maker, facts, bulk))? {
                rests.insert(change.seq);
            }
        }
    }
    for changes in records.values() {
        go_on(maker.cancel)?;
        let resting = match maker.resting_in(changes) {
            Err(Refused::File(Error::Cancelled)) => return Err(Error::Cancelled),
            Err(_) => Vec::new(),
            Ok(resting) => resting,
        };
        rests.extend(resting);
    }
    Ok(rests)
}

fn go_on(cancel: &Cancel) -> Result<(), Error> {
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(())
}

fn is_true(found: Result<bool, Refused>) -> Result<bool, Error> {
    match found {
        Err(Refused::File(Error::Cancelled)) => Err(Error::Cancelled),
        found => Ok(found.unwrap_or(false)),
    }
}

/// What is known of all changes, for the bulk ones.
struct Facts {
    /// The new records that are pending, …
    made: HashSet<u64>,
    /// … and those of them that are there.
    shown: HashSet<u64>,
    /// The numbers of the records that single changes have marked deleted, when they were known.
    numbers: HashMap<(List, u64), Option<u64>>,
}

impl Facts {
    fn of(state: &State, list: &[Arc<Change>]) -> Self {
        let deleted = list.iter().filter_map(|change| {
            let (Does::Delete { .. }, Some(Target::File { start, .. })) =
                (&change.does, &change.target)
            else {
                return None;
            };
            Some(((change.list, *start), change.number))
        });
        let shown = state.groups.iter().flat_map(|group| group.shown());
        Self {
            made: list.iter().filter_map(|change| change.makes()).collect(),
            shown: shown.map(|(sequence, _)| sequence).collect(),
            numbers: deleted.collect(),
        }
    }
}

/// Whether its list is gone, or every record of its set.
fn bulk_rests(maker: &Maker<'_>, facts: &Facts, bulk: &Bulk) -> Result<bool, Refused> {
    let state = match maker.state_of_list(bulk.list) {
        Ok(state) => state,
        Err(refused) => return is_gone(refused),
    };
    // What it has deleted itself is no reason: it does that.
    let is_there = |sequence: &u64| {
        if bulk.is_delete() {
            facts.made.contains(sequence)
        } else {
            facts.shown.contains(sequence)
        }
    };
    if bulk.new_ones().any(|sequence| is_there(&sequence)) {
        return Ok(false);
    }
    if bulk.count_in_file() == 0 {
        return Ok(true);
    }
    if bulk.is_delete() {
        return Ok(false);
    }
    let state = state.as_ref().unwrap_or(maker.base);
    let deletes: Vec<&Arc<Bulk>> = state
        .bulks
        .iter()
        .filter(|one| one.list == bulk.list && one.is_delete())
        .collect();
    let singles: Vec<&Arc<Gone>> = state
        .gone
        .iter()
        .filter(|gone| gone.list == bulk.list)
        .collect();
    // The records of the set that no bulk change deletes. There can be millions, so this ends
    // as soon as there are more than single changes have deleted.
    let mut left = 0;
    for (chunk, matches) in &*bulk.set.chunks {
        go_on(maker.cancel)?;
        let gone: Vec<_> = deletes
            .iter()
            .filter_map(|one| one.matches(chunk))
            .collect();
        for position in positions(matches) {
            if !gone.iter().any(|gone| super::bulk::has(gone, position)) {
                left += 1;
                if left > singles.len() {
                    return Ok(false);
                }
            }
        }
    }
    for gone in singles {
        let number = facts.numbers.get(&(bulk.list, gone.span.start));
        let stands = Stands::Number(number.copied().flatten());
        let has = |bulk: &Bulk| bulk.holds(gone.span.start, stands, maker.cancel);
        if !has(bulk)? {
            continue;
        }
        let mut is_counted = false;
        for one in &deletes {
            is_counted |= has(one)?;
        }
        left -= usize::from(!is_counted);
    }
    Ok(left == 0)
}

/// Whether a refusal says that the list or the record is gone. Any other one is a fault of
/// reading.
pub(super) fn is_gone(refused: Refused) -> Result<bool, Refused> {
    match refused {
        Refused::IsDeleted | Refused::File(Error::ContainerGone | Error::BadId { .. }) => Ok(true),
        refused => Err(refused),
    }
}
