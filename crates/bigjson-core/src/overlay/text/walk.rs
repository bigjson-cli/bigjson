//! Finds in one pass what a path leads to, and gives the splices of an [`Act`].
//!
//! The text is not trusted before its end was reached: a fault anywhere means that nothing
//! changes. A path can have thousands of steps, so no part of the text is read again for
//! each of them.

use std::collections::HashMap;
use std::sync::Arc;

use crate::error::Error;
use crate::kind::ValueKind;
use crate::limits::{CHUNK_BYTES, CURRENT_SPLICES_MAX, TESTED_RECORD_MAX_BYTES};
use crate::overlay::Splice;
use crate::overlay::text::{Act, is_same_but_for_space, name_text};
use crate::path::FieldStep;
use crate::scan::machine::{Machine, Step};
use crate::scan::text::{is_name, is_space};
use crate::span::Span;

/// So many bytes are read between two looks at the signal: a small part of a large record.
const PIECE_BYTES: u64 = CHUNK_BYTES / 4;

/// Asked before each piece, with the offset of its end. `true` stops the walk.
pub(super) type Stop<'s> = dyn FnMut(usize) -> bool + 's;

/// Why the text is not read on.
enum Halt {
    Stopped,
    /// It is not one valid value.
    Broken,
    TooLarge(Error),
}

pub(super) fn splices(
    record: &[u8],
    path: &[FieldStep],
    act: Act<'_>,
    stop: &mut Stop<'_>,
) -> Result<Vec<Splice>, Error> {
    // The path tells already that nothing changes.
    let changes_nothing = match (act, path.last()) {
        (Act::Set(_), _) => false,
        (Act::Rename(to), Some(FieldStep::Key(name))) => name == to,
        (Act::Remove, Some(FieldStep::Key(_))) => false,
        _ => true,
    };
    if changes_nothing {
        return Ok(Vec::new());
    }
    match edit(record, path, act, stop) {
        Ok(splices) => Ok(splices),
        Err(Halt::Broken) => Ok(Vec::new()),
        Err(Halt::Stopped) => Err(Error::Cancelled),
        Err(Halt::TooLarge(error)) => Err(error),
    }
}

/// The tokens of a text, read in pieces.
struct Reader<'t, 's, 'f> {
    text: &'t [u8],
    machine: Machine,
    /// The end of the piece that is being read.
    end: usize,
    stop: &'s mut Stop<'f>,
}

impl<'t, 's, 'f> Reader<'t, 's, 'f> {
    /// Of the value that starts at `start` and ends with the text. Offsets count from the
    /// start of the text.
    fn new(text: &'t [u8], start: u64, stop: &'s mut Stop<'f>) -> Self {
        Self {
            text,
            machine: Machine::strict(start),
            end: index(start),
            stop,
        }
    }

    /// The next token. `None` behind the value.
    #[inline]
    fn next(&mut self) -> Result<Option<Step>, Halt> {
        loop {
            let is_last = self.end == self.text.len();
            match self.machine.next(&self.text[..self.end], 0, is_last) {
                Step::More => {
                    self.end = self.text.len().min(self.end + index(PIECE_BYTES));
                    if (self.stop)(self.end) {
                        return Err(Halt::Stopped);
                    }
                }
                Step::Done => return Ok(None),
                Step::Fault(_) => return Err(Halt::Broken),
                step => return Ok(Some(step)),
            }
        }
    }

    /// Whether the name that was read last stands for `name`.
    #[inline]
    fn is_name(&self, literal: Span, name: &str) -> bool {
        let literal = &self.text[literal.range()];
        if self.machine.name_is_plain() {
            return literal[1..literal.len() - 1] == *name.as_bytes();
        }
        is_name(literal, name)
    }

    /// Leaves out the value of the member whose name was read last, if it can be done at
    /// once, and gives its end.
    #[inline]
    fn skip(&mut self) -> Option<u64> {
        self.machine
            .skip_plain_value(&self.text[..self.end], 0)
            .then(|| self.machine.at())
    }
}

fn index(offset: u64) -> usize {
    usize::try_from(offset).expect("the text is in memory")
}

/// Which of the values in a container the path goes on with.
#[derive(Clone, Copy)]
enum Way<'p> {
    /// The last member with this name.
    Name(&'p str),
    /// Every item.
    Each,
    /// The item at this position.
    Item(u64),
    /// None: the position is before the first item.
    Nowhere,
}

/// A container on the way, or the one whose child is changed.
struct Open<'p> {
    way: Way<'p>,
    /// How many splices there were when it began. Those of a member do not count when
    /// another one with its name follows.
    splices: usize,
    /// Items that have started.
    items: u64,
    /// The path goes on with the child that is being read.
    is_wanted: bool,
}

/// The object whose member is changed: what was seen of it so far.
struct Owner {
    /// Its `{`.
    start: u64,
    last: Option<Member>,
    /// The end of the member before `last`.
    end_before: Option<u64>,
    /// The last member with the name.
    found: Option<Member>,
    /// A rename has more to do than to change the name of `found`: there is an earlier member
    /// with the old name, or one that has the new name and goes.
    has_other: bool,
    gone: Gone,
}

#[derive(Clone, Copy)]
struct Member {
    /// With its quotes.
    name: Span,
    /// Where the value ends.
    end: u64,
}

fn edit(
    record: &[u8],
    path: &[FieldStep],
    act: Act<'_>,
    stop: &mut Stop<'_>,
) -> Result<Vec<Splice>, Halt> {
    let counts_items = |step: &FieldStep| matches!(step, FieldStep::Position(..0));
    let lengths = if path.iter().any(counts_items) {
        lengths(record, path, stop)?
    } else {
        Vec::new()
    };
    let mut lengths = lengths.into_iter().peekable();
    let mut length_at = |start: u64| {
        while lengths.next_if(|(array, _)| *array < start).is_some() {}
        lengths.next_if(|(array, _)| *array == start)
    };

    let mut sink = Sink::new(record, path, act);
    let mut reader = Reader::new(record, 0, stop);
    // The containers around the current place, as far as the path goes with them. A value at
    // depth `n` is a child of the last of them only when there are `n`.
    let mut open: Vec<Open<'_>> = Vec::new();
    // The last of them, when it is an object and the path ends in it.
    let mut owner: Option<Owner> = None;
    let mut name = Span::default();
    let mut value_start = 0;
    while let Some(step) = reader.next()? {
        match step {
            Step::Key { span, depth } if open.len() as u64 == depth => {
                let around = open.last_mut().expect("a name has an object around it");
                around.is_wanted =
                    matches!(around.way, Way::Name(name) if reader.is_name(span, name));
                name = span;
                if let Some(owner) = &mut owner {
                    let has_new_name = matches!(act, Act::Rename(to) if reader.is_name(span, to));
                    owner.has_other |= has_new_name || around.is_wanted && owner.found.is_some();
                }
                if around.is_wanted {
                    continue;
                }
                if let Some(end) = reader.skip()
                    && let Some(owner) = &mut owner
                {
                    owner.member(Member { name, end }, false, act, &mut sink);
                }
            }
            Step::Key { .. } => {
                reader.skip();
            }
            Step::Start { at, kind, depth } if open.len() as u64 == depth => {
                value_start = at;
                let is_wanted = match open.last_mut() {
                    None => true,
                    Some(around) => {
                        around.starts_item();
                        around.is_wanted
                    }
                };
                let Some(step) = path.get(open.len()).filter(|_| is_wanted) else {
                    continue;
                };
                if let Some(around) = open.last()
                    && let Way::Name(_) = around.way
                {
                    sink.cut(around.splices);
                }
                let way = match (step, kind) {
                    (FieldStep::Key(name), ValueKind::Object) => Way::Name(name),
                    (FieldStep::Each, ValueKind::Array) => Way::Each,
                    (&FieldStep::Position(position), ValueKind::Array) => {
                        match u64::try_from(position) {
                            Ok(position) => Way::Item(position),
                            Err(_) => length_at(at)
                                .and_then(|(_, length)| length.checked_sub(position.unsigned_abs()))
                                .map_or(Way::Nowhere, Way::Item),
                        }
                    }
                    _ => continue,
                };
                open.push(Open {
                    way,
                    splices: sink.count,
                    items: 0,
                    is_wanted: false,
                });
                if open.len() == path.len() && kind == ValueKind::Object {
                    owner = Some(Owner::new(at));
                }
            }
            // The last of the containers.
            Step::End { at, depth } if open.len() as u64 == depth + 1 => {
                open.pop();
                if let Some(owner) = owner.take() {
                    owner.close(at, path, act, &mut sink, reader.stop)?;
                }
            }
            // A child of it, or the record itself.
            Step::End { at, depth } if open.len() as u64 == depth => {
                let is_wanted = open.last().is_none_or(|around| around.is_wanted);
                if let Some(owner) = &mut owner {
                    owner.member(Member { name, end: at }, is_wanted, act, &mut sink);
                } else if is_wanted && open.len() == path.len() {
                    sink.replace(Span::new(value_start, at));
                }
            }
            _ => {}
        }
    }
    sink.finish()
}

/// How many items the arrays have for which the path counts from the end: their start and
/// the number, in the order of the text. Some of them may lie beside the path.
fn lengths(
    record: &[u8],
    path: &[FieldStep],
    stop: &mut Stop<'_>,
) -> Result<Vec<(u64, u64)>, Halt> {
    let mut lengths: Vec<(u64, u64)> = Vec::new();
    // For each depth the place in `lengths` of the array that is open there.
    let mut open: Vec<Option<usize>> = vec![None; path.len()];
    let mut reader = Reader::new(record, 0, stop);
    while let Some(step) = reader.next()? {
        match step {
            Step::Key { .. } => {
                reader.skip();
            }
            Step::Start { at, kind, depth } => {
                let depth = index(depth);
                let around = depth.checked_sub(1).and_then(|depth| open.get(depth));
                if let Some(&Some(array)) = around {
                    lengths[array].1 += 1;
                }
                let is_counted = kind == ValueKind::Array
                    && matches!(path.get(depth), Some(FieldStep::Position(..0)));
                if let Some(open) = open.get_mut(depth) {
                    *open = is_counted.then_some(lengths.len());
                }
                if is_counted {
                    lengths.push((at, 0));
                }
            }
            // Empty arrays need no memory.
            Step::End { depth, .. } => {
                let array = open.get(index(depth)).copied().flatten();
                if array.is_some_and(|at| at + 1 == lengths.len() && lengths[at].1 == 0) {
                    lengths.pop();
                }
            }
            _ => {}
        }
    }
    Ok(lengths)
}

impl Open<'_> {
    /// Finds out whether the path goes on with the child that starts now.
    #[inline]
    fn starts_item(&mut self) {
        self.is_wanted = match self.way {
            Way::Name(_) => self.is_wanted,
            Way::Each => true,
            Way::Item(position) => self.items == position,
            Way::Nowhere => false,
        };
        self.items += 1;
    }
}

impl Owner {
    fn new(start: u64) -> Self {
        Self {
            start,
            last: None,
            end_before: None,
            found: None,
            has_other: false,
            gone: Gone::default(),
        }
    }

    /// Takes in the member that has just ended.
    #[inline]
    fn member(&mut self, member: Member, has_name: bool, act: Act<'_>, sink: &mut Sink<'_>) {
        if let Act::Remove = act
            && let Some(span) = self.gone.member(member, has_name)
        {
            sink.take_out(span);
        }
        if has_name {
            self.found = Some(member);
        }
        self.end_before = self.last.replace(member).map(|before| before.end);
    }

    /// The object ends before `end`.
    fn close(
        self,
        end: u64,
        path: &[FieldStep],
        act: Act<'_>,
        sink: &mut Sink<'_>,
        stop: &mut Stop<'_>,
    ) -> Result<(), Halt> {
        let object = Span::new(self.start, end);
        match (act, self.found) {
            (Act::Set(_), Some(member)) => {
                let start = value_after(sink.record, member.name.end);
                sink.replace(Span::new(start, member.end));
            }
            (Act::Set(_), None) => sink.add(object, self.last, self.end_before),
            (Act::Remove, _) => {
                if let Some(span) = self.gone.close(object) {
                    sink.take_out(span);
                }
            }
            (Act::Rename(_), None) => {}
            (Act::Rename(_), Some(member)) if !self.has_other => sink.rename(member.name),
            (Act::Rename(to), Some(_)) => {
                let Some(FieldStep::Key(from)) = path.last() else {
                    return Ok(());
                };
                rename_all(object, from, to, sink, stop)?;
            }
        }
        Ok(())
    }
}

/// Where the value of a member starts whose name ends at `at`.
fn value_after(text: &[u8], at: u64) -> u64 {
    let between = text[index(at)..].iter();
    let is_between = |byte: &&u8| is_space(**byte) || **byte == b':';
    at + between.take_while(is_between).count() as u64
}

/// Reads an object once more: all members with the old name get the new one, and those that
/// had it go.
fn rename_all(
    object: Span,
    from: &str,
    to: &str,
    sink: &mut Sink<'_>,
    stop: &mut Stop<'_>,
) -> Result<(), Halt> {
    let text = &sink.record[..index(object.end)];
    let mut reader = Reader::new(text, object.start, stop);
    let mut gone = Gone::default();
    let (mut name, mut is_old, mut goes) = (Span::default(), false, false);
    while let Some(step) = reader.next()? {
        let end = match step {
            Step::Key { span, depth: 1 } => {
                name = span;
                is_old = reader.is_name(span, from);
                goes = reader.is_name(span, to);
                let Some(end) = reader.skip() else {
                    continue;
                };
                end
            }
            Step::Key { .. } => {
                reader.skip();
                continue;
            }
            Step::End { at, depth: 1 } => at,
            _ => continue,
        };
        if let Some(span) = gone.member(Member { name, end }, goes) {
            sink.take_out(span);
        }
        if is_old {
            sink.rename(name);
        }
    }
    if let Some(span) = gone.close(object) {
        sink.take_out(span);
    }
    Ok(())
}

/// The members of an object that go. Those side by side go as one, with one comma.
#[derive(Default)]
struct Gone {
    /// Where the last member that stays ends.
    stays: Option<u64>,
    /// Where the first of those starts that go behind it.
    from: Option<u64>,
    /// Where the last member ends.
    end: u64,
}

impl Gone {
    /// Takes in the next member, and gives what goes before it.
    #[inline]
    fn member(&mut self, member: Member, goes: bool) -> Option<Span> {
        self.end = member.end;
        if goes {
            self.from.get_or_insert(member.name.start);
            return None;
        }
        self.stays = Some(member.end);
        let from = self.from.take()?;
        Some(Span::new(from, member.name.start))
    }

    /// What goes at the end of the object: with the comma before it, or, when no member
    /// stays, all that is between the brackets.
    fn close(self, object: Span) -> Option<Span> {
        self.from?;
        Some(match self.stays {
            Some(stays) => Span::new(stays, self.end),
            None => Span::new(object.start + 1, object.end - 1),
        })
    }
}

/// What stands around a member that is added.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Around<'r> {
    /// A comma before all, because `before` has none.
    has_comma: bool,
    before: &'r [u8],
    /// From the name to the value.
    colon: &'r [u8],
    behind: &'r [u8],
}

/// The splices so far. Those above a limit are only counted: they may still turn out not to
/// count, or the text not to be valid.
struct Sink<'r> {
    record: &'r [u8],
    /// The JSON of a set, or the new name with its quotes.
    new: Arc<[u8]>,
    /// That of a member that is added, with its quotes.
    name: String,
    splices: Vec<Splice>,
    /// How many there are, with those that are not kept.
    count: usize,
    refused: Option<Refused>,
    nothing: Arc<[u8]>,
    /// The texts of added members. Most are alike.
    added: HashMap<Around<'r>, Arc<[u8]>>,
    /// The same in the order in which they were made.
    made: Vec<Made<'r>>,
    /// The bytes of these.
    added_bytes: u64,
}

/// A text of added members.
struct Made<'r> {
    around: Around<'r>,
    /// How many splices came before the first that has it.
    before: usize,
    bytes: u64,
}

/// Why splices from some on are not kept.
struct Refused {
    /// How many came before the first of them.
    before: usize,
    /// The bytes of added members, if it was for these.
    bytes: Option<u64>,
}

impl<'r> Sink<'r> {
    fn new(record: &'r [u8], path: &[FieldStep], act: Act<'_>) -> Self {
        let new = match act {
            Act::Set(text) => Arc::from(text),
            Act::Remove => Arc::default(),
            Act::Rename(to) => Arc::from(name_text(to).into_bytes()),
        };
        let name = match (act, path.last()) {
            (Act::Set(_), Some(FieldStep::Key(name))) => name_text(name),
            _ => String::new(),
        };
        Self {
            record,
            new,
            name,
            splices: Vec::new(),
            count: 0,
            refused: None,
            nothing: Arc::default(),
            added: HashMap::new(),
            made: Vec::new(),
            added_bytes: 0,
        }
    }

    /// Takes away all splices but the first ones.
    fn cut(&mut self, count: usize) {
        self.splices.truncate(count);
        self.count = count;
        self.refused = self.refused.take().filter(|one| one.before < count);
        // Nothing before uses a text that was made later.
        while let Some(last) = self.made.pop_if(|one| one.before >= count) {
            self.added.remove(&last.around);
            self.added_bytes -= last.bytes;
        }
    }

    fn refuse(&mut self, bytes: Option<u64>) {
        let before = self.count;
        self.refused.get_or_insert(Refused { before, bytes });
    }

    fn push(&mut self, span: Span, text: Arc<[u8]>) {
        if self.count >= CURRENT_SPLICES_MAX {
            self.refuse(None);
        }
        if self.refused.is_none() {
            self.splices.push(Splice { span, text });
        }
        self.count += 1;
    }

    /// Puts the new value in the place of this one.
    fn replace(&mut self, value: Span) {
        if !is_same_but_for_space(&self.record[value.range()], &self.new) {
            self.push(value, Arc::clone(&self.new));
        }
    }

    fn rename(&mut self, name: Span) {
        self.push(name, Arc::clone(&self.new));
    }

    fn take_out(&mut self, span: Span) {
        self.push(span, Arc::clone(&self.nothing));
    }

    /// Adds the new value behind the last member of an object, spaced like that one.
    fn add(&mut self, object: Span, last: Option<Member>, end_before: Option<u64>) {
        let record = self.record;
        let part = |start: u64, end: u64| &record[index(start)..index(end)];
        let inside = object.start + 1;
        let (at, around) = match last {
            None => (
                object.end - 1,
                Around {
                    has_comma: false,
                    before: b"",
                    colon: b":",
                    behind: part(inside, object.end - 1),
                },
            ),
            Some(Member { name, end }) => {
                let colon = part(name.end, value_after(record, name.end));
                let mut before = part(end_before.unwrap_or(inside), name.start);
                if before.is_empty() && colon.ends_with(b" ") {
                    before = b" ";
                }
                let around = Around {
                    has_comma: end_before.is_none(),
                    before,
                    colon,
                    behind: b"",
                };
                (end, around)
            }
        };
        if let Some(text) = self.added.get(&around) {
            let text = Arc::clone(text);
            return self.push(Span::new(at, at), text);
        }
        let comma: &[u8] = if around.has_comma { b"," } else { b"" };
        let parts = [
            comma,
            around.before,
            self.name.as_bytes(),
            around.colon,
            &self.new,
            around.behind,
        ];
        let bytes = parts.iter().map(|part| part.len() as u64).sum::<u64>();
        let all_bytes = self.added_bytes + bytes;
        if all_bytes > TESTED_RECORD_MAX_BYTES {
            self.refuse(Some(all_bytes));
            self.count += 1;
            return;
        }
        let text: Arc<[u8]> = parts.concat().into();
        self.added_bytes = all_bytes;
        self.made.push(Made {
            around,
            before: self.count,
            bytes,
        });
        self.added.insert(around, Arc::clone(&text));
        self.push(Span::new(at, at), text);
    }

    fn finish(self) -> Result<Vec<Splice>, Halt> {
        let Some(refused) = self.refused else {
            return Ok(self.splices);
        };
        let (bytes, limit) = match refused.bytes {
            Some(bytes) => (bytes, TESTED_RECORD_MAX_BYTES),
            None => (self.count as u64, CURRENT_SPLICES_MAX as u64),
        };
        Err(Halt::TooLarge(Error::TooLarge { bytes, limit }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> FieldStep {
        FieldStep::Key(name.to_owned())
    }

    /// Each reading of a record tells the ends of its pieces.
    #[test]
    fn a_long_path_reads_once() {
        const LEVELS: usize = 30_000;
        let record = format!(
            "{}1{} {}",
            r#"{"a":["#.repeat(LEVELS),
            "]}".repeat(LEVELS),
            " ".repeat(3 * index(PIECE_BYTES))
        );
        let mut path = vec![[key("a"), FieldStep::Each]; LEVELS].concat();
        let readings = |path: &[FieldStep], act: Act<'_>| {
            let mut ends = Vec::new();
            let found = splices(record.as_bytes(), path, act, &mut |end| {
                ends.push(end);
                false
            });
            assert_eq!(found.expect("nothing stops it").len(), 1);
            let whole = ends.iter().filter(|end| **end == record.len());
            assert!(ends.len() >= 4, "{ends:?}");
            whole.count()
        };
        assert_eq!(readings(&path, Act::Set(b"2")), 1);
        // The items are counted before.
        for step in &mut path {
            if *step == FieldStep::Each {
                *step = FieldStep::Position(-1);
            }
        }
        assert_eq!(readings(&path, Act::Set(b"2")), 2);
        path.pop();
        assert_eq!(readings(&path, Act::Remove), 2);
        assert_eq!(readings(&path, Act::Rename("b")), 2);
    }

    /// The signal comes at every piece in turn, also while an object is read again.
    #[test]
    fn nothing_is_read_after_the_stop() {
        let record = format!(
            r#"{{"b":1,"x":[{}],"a":2}}"#,
            vec!["1"; 2 * index(PIECE_BYTES)].join(",")
        );
        let from_the_end = [FieldStep::Position(-1)];
        for (path, act, pieces) in [
            (&[key("a")][..], Act::Set(b"0"), 5),
            (&[key("a")], Act::Remove, 5),
            (&[key("a")], Act::Rename("b"), 10),
            (&from_the_end, Act::Set(b"0"), 10),
        ] {
            for last in 0..=pieces {
                let mut asked = 0;
                let found = splices(record.as_bytes(), path, act, &mut |end| {
                    assert!(end <= (asked % 5 + 1) * index(PIECE_BYTES));
                    asked += 1;
                    asked > last
                });
                if last == pieces {
                    assert!(found.is_ok(), "{act:?}");
                    assert_eq!(asked, pieces);
                } else {
                    assert!(matches!(found, Err(Error::Cancelled)), "{act:?} {last}");
                    assert_eq!(asked, last + 1);
                }
            }
        }
    }

    /// Whenever the signal comes, less than a tenth of a large record is still read.
    #[test]
    fn a_piece_is_a_small_part_of_a_large_record() {
        let record = format!(r#"{{"a":"{}"}}"#, "x".repeat(32 << 20));
        let mut ends = vec![0];
        let act = Act::Set(b"0");
        let found = splices(record.as_bytes(), &[key("a")], act, &mut |end| {
            ends.push(end);
            false
        });
        assert_eq!(found.expect("nothing stops it").len(), 1);
        assert_eq!(ends.last(), Some(&record.len()));
        assert!(
            ends.windows(2)
                .all(|two| (two[1] - two[0]) * 10 < record.len())
        );
    }

    /// A record can have millions of empty arrays, and none of them has a last item.
    #[test]
    fn empty_arrays_are_not_kept() {
        let path = [FieldStep::Each, FieldStep::Position(-1)];
        let lengths = |record: &str| {
            let found = lengths(record.as_bytes(), &path, &mut |_| false);
            found.unwrap_or_else(|_| panic!("{record} is valid"))
        };
        assert_eq!(lengths(&format!("[{}[]]", "[],".repeat(1_000))), []);
        assert_eq!(lengths("[[],[1,[]],[ ],[[]],[]]"), [(4, 2), (15, 1)]);
    }
}
