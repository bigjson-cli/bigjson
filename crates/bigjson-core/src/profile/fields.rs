//! The fields of the sampled records, in the order in which they were first
//! seen, and what was counted in each.
//!
//! A file can hold any number of names, and nest its values without end. So
//! everything here has a limit: see the constants.

use std::collections::{BinaryHeap, HashMap};

use super::number::{Equal, Number};
use super::shape::{self, Shape};
use super::suggest::{self, Evidence, NumberEvidence, Suggestions};
use super::{Field, Numbers, Scalar, SeenType, SeenValue};
use crate::cancel::Cancel;
use crate::error::Error;
use crate::formats::Format;
use crate::kind::ValueKind;
use crate::limits::{
    DISTINCT_VALUES_MAX, INFERRED_ENUM_MAX_VALUES, INFERRED_FORMAT_MIN_SHARE,
    INFERRED_TYPE_MIN_SHARE, KIB, MIB, NUMBERS_PERCENTILE, ONE_LINE_MAX_BYTES,
    PROFILE_FORMAT_MIN_SHARE, SAMPLE_RECORD_MAX_VALUES, TOP_VALUES_MAX,
};
use crate::path::{FieldPath, FieldStep};
use crate::scan::machine::{Machine, Step};
use crate::scan::text::is_space;
use crate::scan::{decode_string, validate_within};
use crate::span::Span;

/// Most fields that are listed. When there are more, the less deep ones are
/// kept: see [`Tree::make`].
const FIELDS_MAX: usize = 10_000;
/// Most places that the names of the record itself take while fields inside
/// them want the others, so that records that are keyed by ids do not use up
/// all the fields.
const RECORD_NAMES_KEPT: usize = 8_000;
/// Most fields with a name directly inside one field, so that one object that
/// is keyed by ids does not use up all the fields. The record itself has no
/// such limit: a table can have any number of columns up to all the fields.
const NAMES_MAX: usize = 1_000;
/// Deepest path of a field.
const DEPTH_MAX: usize = 64;
/// Most bytes that the names of one path take together.
const PATH_MAX_BYTES: u64 = 4 * KIB;
/// Most bytes that the different values of all fields take together. A field
/// that needs more lists none.
const VALUES_MAX_BYTES: u64 = 32 * MIB;
/// About the most bytes that the numbers of all fields take together. Beyond
/// it, the field that holds the most keeps a pseudo-random half of its numbers,
/// and so on.
const NUMBERS_MAX_BYTES: u64 = 32 * MIB;

/// Most characters of a text in an inferred `enum` (Schema reference, section 12).
const ENUM_TEXT_MAX_CHARS: usize = 200;

/// How many tokens of a record are read between two looks at the cancel signal.
const TOKENS_BETWEEN_CHECKS: u32 = 4096;

/// The formats that are tried, the first of them winning a tie.
const TRIED: [Format; 5] = [
    Format::Email,
    Format::Uuid,
    Format::DateTime,
    Format::Url,
    Format::Int,
];

/// So much of a long text is decoded first. When a blank is in it, the text has none of the
/// formats, and it is too long to be a value: then the rest is not decoded. With escapes in
/// it that would take as much memory again as the record has.
const FIRST_TEXT_BYTES: usize = 64 << 10;

/// One byte of text takes at most six in a literal.
const _: () = assert!(FIRST_TEXT_BYTES as u64 > 6 * (ONE_LINE_MAX_BYTES + 1) + 2);

/// The node of the record itself.
const RECORD: usize = 0;

#[derive(Clone, PartialEq, Eq, Hash)]
enum ValueKey {
    Null,
    Boolean(bool),
    Number(Equal),
    String(String),
}

#[derive(Default)]
struct Values {
    /// In the order in which they were first seen.
    list: Vec<(Scalar, u64)>,
    places: HashMap<ValueKey, usize>,
    /// What the texts of `list` and `places` take.
    text_bytes: u64,
    /// What all of this takes, as it is counted in the budget.
    bytes: u64,
}

impl Values {
    /// The list and the map with the room that they have, and the texts.
    fn held(&self) -> u64 {
        let list = self.list.capacity() * size_of::<(Scalar, u64)>();
        // One byte beside each place of a hash map is its own.
        let places = self.places.capacity() * (size_of::<(ValueKey, usize)>() + 1);
        (list + places) as u64 + self.text_bytes
    }
}

/// Numbers of one field: a selection of those that were seen, and the
/// smallest and the largest of all.
///
/// A number is selected by a hash of its field and of how many came before it,
/// so the same file always gives the same selection, and no pattern in the data
/// decides what is left. At `level` n, one in 2 to the power of n is kept.
struct Kept {
    /// Each with its hash.
    list: Vec<(u32, Number, Box<str>)>,
    level: u32,
    seen: u64,
    minimum: (Number, Box<str>),
    maximum: (Number, Box<str>),
    /// What the texts of `list` take.
    text_bytes: u64,
}

impl Kept {
    /// Everything that this holds: itself, the list with the room that it has,
    /// and the texts.
    fn held(&self) -> u64 {
        let list = self.list.capacity() * size_of::<(u32, Number, Box<str>)>();
        (size_of::<Self>() + list) as u64
            + self.text_bytes
            + allocated(&self.minimum.1)
            + allocated(&self.maximum.1)
    }
}

/// About what a text takes on the heap, the share of the allocator included.
fn allocated(text: &str) -> u64 {
    (text.len() as u64 + 8).next_multiple_of(16).max(32)
}

struct Node {
    parent: usize,
    /// `None` for the record itself.
    step: Option<FieldStep>,
    depth: usize,
    path_bytes: u64,
    /// In the order in which they were made.
    children: Vec<usize>,
    /// The types of the values, in the order in which they were first seen.
    types: Vec<(SeenType, u64)>,
    /// `None` when there are too many different ones.
    values: Option<Values>,
    /// The different texts for an `enum`, when [`values`](Self::values) were dropped for
    /// other values than texts. `None`: there is no `enum`, or `values` has the texts.
    texts: Option<Vec<String>>,
    numbers: Option<Box<Kept>>,
    /// Counted for every number, so that thinning does not change them.
    zeros: u64,
    negatives: u64,
    /// The different numbers, until there are more than a field needs to be
    /// measured: then `None`. Counted for every number, as `zeros`. A list is
    /// faster than a set at this length.
    different: Option<Vec<Equal>>,
    /// The numbers that are too long to be kept, without their text.
    long_numbers: Vec<Equal>,
    empty_strings: u64,
    empty_arrays: u64,
    empty_objects: u64,
    formats: [u64; TRIED.len()],
}

impl Node {
    fn new(parent: usize, step: Option<FieldStep>, depth: usize, path_bytes: u64) -> Self {
        Self {
            parent,
            step,
            depth,
            path_bytes,
            children: Vec::new(),
            types: Vec::new(),
            values: Some(Values::default()),
            texts: None,
            numbers: None,
            zeros: 0,
            negatives: 0,
            different: Some(Vec::new()),
            long_numbers: Vec::new(),
            empty_strings: 0,
            empty_arrays: 0,
            empty_objects: 0,
            formats: [0; TRIED.len()],
        }
    }

    fn total(&self) -> u64 {
        self.types.iter().map(|(_, count)| count).sum()
    }

    fn count(&self, seen: SeenType) -> u64 {
        let of_type = self.types.iter().find(|(other, _)| *other == seen);
        of_type.map_or(0, |(_, count)| *count)
    }
}

/// An array, an object or a scalar that the walk is inside of.
struct Open {
    node: usize,
    kind: ValueKind,
    start: u64,
    /// In an object: where the next name is looked for first, among the children of
    /// `node`. Most objects of one kind have their members in one order.
    next_child: usize,
}

/// Where a field was last seen as a member of an object.
#[derive(Clone, Copy, Default)]
struct LastMember {
    /// The object, by its start and one more, counted through all records: 0 for none.
    object: u64,
    at: u64,
}

/// How many children are looked at before a name is looked up. More than one, because a
/// member can be missing.
const NEXT_CHILDREN: usize = 4;

/// The two walks over a record that is known to be valid. The first one finds the
/// members that do not count because their name comes again, the second one counts.
enum Walk<'a> {
    FindRepeated(&'a mut Vec<u64>),
    Count(&'a [u64]),
}

/// The fields of the records that were added.
pub(super) struct Tree {
    nodes: Vec<Node>,
    by_name: HashMap<(usize, String), usize>,
    /// The node of the items of each node.
    items: HashMap<usize, usize>,
    /// The nodes of each depth, in the order in which they were made.
    by_depth: Vec<Vec<usize>>,
    /// Places in `nodes` whose field was dropped.
    free: Vec<usize>,
    /// No new field is made at this depth or deeper.
    closed_depth: usize,
    values_bytes: u64,
    /// What the `texts` of all fields take.
    texts_bytes: u64,
    /// [`VALUES_MAX_BYTES`], or less in a test.
    texts_max: u64,
    numbers_bytes: u64,
    numbers_limit: u64,
    /// [`NUMBERS_MAX_BYTES`], or less in a test.
    numbers_max: u64,
    /// For each node, as far as one has been a member.
    last_members: Vec<LastMember>,
    /// The bytes of the records that were counted before.
    read: u64,
    /// Records that are not valid JSON.
    pub(super) broken: u64,
    /// A limit has left a field out.
    pub(super) partly: bool,
    /// Not all values of a valid record were looked at.
    pub(super) cut: bool,
}

impl Tree {
    pub(super) fn new() -> Self {
        Self {
            nodes: vec![Node::new(RECORD, None, 0, 0)],
            by_name: HashMap::new(),
            items: HashMap::new(),
            by_depth: vec![Vec::new(); DEPTH_MAX + 1],
            free: Vec::new(),
            closed_depth: DEPTH_MAX + 1,
            values_bytes: 0,
            texts_bytes: 0,
            texts_max: VALUES_MAX_BYTES,
            numbers_bytes: 0,
            numbers_limit: NUMBERS_MAX_BYTES,
            numbers_max: NUMBERS_MAX_BYTES,
            last_members: Vec::new(),
            read: 0,
            broken: 0,
            partly: false,
            cut: false,
        }
    }

    /// Counts the record `text`, if it is valid JSON. A name that comes twice
    /// in one object counts with its last value.
    ///
    /// Of a record with more than [`SAMPLE_RECORD_MAX_VALUES`] values inside it only
    /// the first ones count, and [`cut`](Self::cut) says so.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set.
    pub(super) fn add(&mut self, text: &[u8], cancel: &Cancel) -> Result<(), Error> {
        // All of it: a broken record must not make a field, wherever it breaks.
        let checked = validate_within(text, Some(cancel)).ok_or(Error::Cancelled)?;
        if checked.is_err() {
            self.broken += 1;
            return Ok(());
        }
        let mut repeated = Vec::new();
        self.walk(text, cancel, Walk::FindRepeated(&mut repeated))?;
        repeated.sort_unstable();
        self.walk(text, cancel, Walk::Count(&repeated))?;
        self.read += text.len() as u64;
        Ok(())
    }

    /// Reads a valid record once, from its start as far as its values count, and
    /// keeps only the values that are open, at most one for each step of a path.
    fn walk(&mut self, text: &[u8], cancel: &Cancel, mut walk: Walk<'_>) -> Result<(), Error> {
        let mut machine = Machine::strict(0);
        let mut open: Vec<Open> = Vec::new();
        // The field of the member whose name was read last.
        let mut named = None;
        // The depth of a value that is left out, with all that is inside it.
        let mut skipping = None;
        let mut tokens = 0_u32;
        // The values inside the record so far, those that are left out too: both walks
        // have to end at the same one.
        let mut values = 0;
        loop {
            tokens = tokens.wrapping_add(1);
            if tokens.is_multiple_of(TOKENS_BETWEEN_CHECKS) && cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let step = machine.next(text, 0, true);
            if let Step::Key { .. } | Step::Start { depth: 1.., .. } = step
                && values == SAMPLE_RECORD_MAX_VALUES
            {
                self.cut = true;
                if matches!(walk, Walk::Count(_)) {
                    self.count_open(open, text);
                }
                return Ok(());
            }
            if let Step::Start { depth: 1.., .. } = step {
                values += 1;
            }
            match step {
                Step::Key { span, .. } if skipping.is_none() => {
                    let is_plain = machine.name_is_plain();
                    named = open
                        .last_mut()
                        .and_then(|object| self.named(object, &text[span.range()], is_plain));
                }
                Step::Start { at, kind, depth } if skipping.is_none() => {
                    let node = match open.last() {
                        None => Some(RECORD),
                        Some(parent) if parent.kind == ValueKind::Object => named.take(),
                        Some(array) => self.items_of(array.node),
                    };
                    let left_out = matches!(walk, Walk::Count(repeated)
                        if repeated.binary_search(&at).is_ok());
                    let Some(node) = node.filter(|_| !left_out) else {
                        skipping = Some(depth);
                        continue;
                    };
                    if let Walk::FindRepeated(repeated) = &mut walk
                        && let Some(parent) = open.last()
                        && parent.kind == ValueKind::Object
                        && let Some(earlier) = self.earlier_member(parent.start, node, at)
                    {
                        repeated.push(earlier);
                    }
                    open.push(Open {
                        node,
                        kind,
                        start: at,
                        next_child: 0,
                    });
                }
                Step::End { at, depth } => {
                    if skipping.is_some() {
                        skipping = skipping.filter(|&skipped| skipped != depth);
                    } else if let Some(value) = open.pop()
                        && matches!(walk, Walk::Count(_))
                    {
                        let span = Span::new(value.start, at);
                        self.count(value.node, value.kind, &text[span.range()]);
                    }
                }
                // The record is valid and in one piece, so it can only be done.
                Step::Done | Step::Fault(_) | Step::More => return Ok(()),
                _ => {}
            }
        }
    }

    /// Counts the lists and objects that the walk is still inside of when it ends early.
    /// Each has something in it, so it is not taken for an empty one.
    fn count_open(&mut self, open: Vec<Open>, text: &[u8]) {
        for value in open.into_iter().rev() {
            let rest = Span::new(value.start, text.len() as u64);
            self.count(value.node, value.kind, &text[rest.range()]);
        }
    }

    /// Notes that the object that starts at `object` has the field `node` at `at`, and
    /// gives where it had it before.
    fn earlier_member(&mut self, object: u64, node: usize, at: u64) -> Option<u64> {
        if self.last_members.len() <= node {
            let nodes = self.nodes.len();
            self.last_members.resize(nodes, LastMember::default());
        }
        let object = self.read + object + 1;
        let last = std::mem::replace(&mut self.last_members[node], LastMember { object, at });
        (last.object == object).then_some(last.at)
    }

    /// The field of a member of `object` with the name `literal`, quotes included.
    /// `is_plain`: it has no escape.
    fn named(&mut self, object: &mut Open, literal: &[u8], is_plain: bool) -> Option<usize> {
        if is_plain && let Some(name) = literal.get(1..literal.len() - 1) {
            let children = &self.nodes[object.node].children;
            let next = children.iter().enumerate().skip(object.next_child);
            for (place, &child) in next.take(NEXT_CHILDREN) {
                if let Some(FieldStep::Key(other)) = &self.nodes[child].step
                    && other.as_bytes() == name
                {
                    object.next_child = place + 1;
                    return Some(child);
                }
            }
        }
        // An escape takes at most six bytes for one.
        if literal.len() as u64 > 6 * PATH_MAX_BYTES + 2 {
            self.partly = true;
            return None;
        }
        self.member(object.node, &decode_string(literal))
    }

    fn member(&mut self, parent: usize, name: &str) -> Option<usize> {
        let key = (parent, name.to_owned());
        if let Some(&node) = self.by_name.get(&key) {
            return Some(node);
        }
        let named =
            self.nodes[parent].children.len() - usize::from(self.items.contains_key(&parent));
        if parent != RECORD && named >= NAMES_MAX {
            self.partly = true;
            return None;
        }
        let step = FieldStep::Key(key.1.clone());
        let node = self.make(parent, step, name.len() as u64 + 1)?;
        self.by_name.insert(key, node);
        Some(node)
    }

    fn items_of(&mut self, parent: usize) -> Option<usize> {
        if let Some(&node) = self.items.get(&parent) {
            return Some(node);
        }
        let node = self.make(parent, FieldStep::Each, 1)?;
        self.items.insert(parent, node);
        Some(node)
    }

    /// A new node, unless a limit does not allow it.
    ///
    /// When all fields are taken, a field inside another one takes the place
    /// of a name of the record itself, as long as those have more than
    /// [`RECORD_NAMES_KEPT`] places. Otherwise a new field takes the place of
    /// the deepest one, if that one is deeper than it, which a name of the
    /// record does not do when the names have their places already. So one
    /// deep or wide part of the records never hides the fields above it,
    /// however late they are first seen. A dropped field cannot come back,
    /// because nothing is made that deep from then on, and no name of the
    /// record once its names have their places: what is listed was counted from
    /// the first time it was seen.
    fn make(&mut self, parent: usize, step: FieldStep, bytes: u64) -> Option<usize> {
        let depth = self.nodes[parent].depth + 1;
        let path_bytes = self.nodes[parent].path_bytes + bytes;
        if depth >= self.closed_depth || path_bytes > PATH_MAX_BYTES {
            self.partly = true;
            return None;
        }
        if self.nodes.len() - 1 - self.free.len() == FIELDS_MAX {
            // Some field is left out: the new one, or the one that it replaces.
            self.partly = true;
            let made_room = if depth > 1 {
                self.drop_record_name(parent) || self.drop_deeper_than(depth)
            } else {
                let is_name = !matches!(step, FieldStep::Each);
                !(is_name && self.record_names() >= RECORD_NAMES_KEPT)
                    && self.drop_deeper_than(depth)
            };
            if !made_room {
                return None;
            }
        }
        let new = Node::new(parent, Some(step), depth, path_bytes);
        let node = if let Some(node) = self.free.pop() {
            self.nodes[node] = new;
            node
        } else {
            self.nodes.push(new);
            self.nodes.len() - 1
        };
        self.nodes[parent].children.push(node);
        self.by_depth[depth].push(node);
        Some(node)
    }

    /// Drops the field that was made last among the deepest ones, if it is
    /// deeper than `depth`. A deepest field has no fields inside it, and the
    /// walk is not inside of it: it is inside of less deep ones only.
    fn drop_deeper_than(&mut self, depth: usize) -> bool {
        let Some(deepest) = self.by_depth.iter().rposition(|nodes| !nodes.is_empty()) else {
            return false;
        };
        if deepest <= depth {
            return false;
        }
        let Some(node) = self.by_depth[deepest].pop() else {
            return false;
        };
        self.closed_depth = self.closed_depth.min(deepest);
        self.remove(node);
        true
    }

    fn record_names(&self) -> usize {
        self.nodes[RECORD].children.len() - usize::from(self.items.contains_key(&RECORD))
    }

    /// Drops the latest name of the record that has no fields inside it, if the
    /// names have more places than they are promised. Never the field that
    /// `parent` is inside of, which is about to get one.
    fn drop_record_name(&mut self, parent: usize) -> bool {
        if self.record_names() <= RECORD_NAMES_KEPT {
            return false;
        }
        let mut around = parent;
        while self.nodes[around].depth > 1 {
            around = self.nodes[around].parent;
        }
        let latest = self.by_depth[1].iter().rposition(|&node| {
            let found = &self.nodes[node];
            node != around && found.children.is_empty() && found.step != Some(FieldStep::Each)
        });
        let Some(place) = latest else {
            return false;
        };
        let node = self.by_depth[1].remove(place);
        self.remove(node);
        true
    }

    /// Takes a field out, which the caller has taken out of its depth.
    fn remove(&mut self, node: usize) {
        self.drop_values(node);
        self.drop_texts(node);
        let dropped = std::mem::replace(&mut self.nodes[node], Node::new(RECORD, None, 0, 0));
        if let Some(kept) = &dropped.numbers {
            self.numbers_bytes -= kept.held();
        }
        let siblings = &mut self.nodes[dropped.parent].children;
        if let Some(place) = siblings.iter().rposition(|&sibling| sibling == node) {
            siblings.remove(place);
        }
        match dropped.step {
            Some(FieldStep::Key(name)) => {
                self.by_name.remove(&(dropped.parent, name));
            }
            _ => {
                self.items.remove(&dropped.parent);
            }
        }
        self.free.push(node);
    }

    /// Counts one value of a field.
    fn count(&mut self, node: usize, kind: ValueKind, literal: &[u8]) {
        let short = literal.len() as u64 <= ONE_LINE_MAX_BYTES;
        // The record itself is not listed, so its values are not kept.
        let is_listed = node != RECORD && self.nodes[node].values.is_some();
        let is_empty = || {
            let inside = literal.get(1..literal.len().saturating_sub(1));
            inside.is_some_and(|inside| inside.iter().all(|&byte| is_space(byte)))
        };
        let (seen, scalar) = match kind {
            ValueKind::Array => {
                self.nodes[node].empty_arrays += u64::from(is_empty());
                (SeenType::Array, None)
            }
            ValueKind::Object => {
                self.nodes[node].empty_objects += u64::from(is_empty());
                (SeenType::Object, None)
            }
            ValueKind::Null => (SeenType::Null, Some((ValueKey::Null, Scalar::Null))),
            ValueKind::Boolean => {
                let value = literal == b"true";
                let scalar = (ValueKey::Boolean(value), Scalar::Boolean(value));
                (SeenType::Boolean, Some(scalar))
            }
            ValueKind::Number => {
                // A valid number is ASCII.
                let text = std::str::from_utf8(literal).unwrap_or_default();
                let number = Number::written(text);
                let seen = if number.whole {
                    SeenType::Integer
                } else {
                    SeenType::Number
                };
                let (zero, negative) = suggest::sign(number.equal);
                self.nodes[node].zeros += u64::from(zero);
                self.nodes[node].negatives += u64::from(negative);
                self.tell_apart(node, number.equal);
                if short {
                    self.keep_number(node, number, text);
                    let scalar = is_listed.then(|| {
                        let scalar = Scalar::Number(text.to_owned());
                        (ValueKey::Number(number.equal), scalar)
                    });
                    (seen, scalar)
                } else {
                    self.drop_values_for_others(node);
                    self.nodes[node].long_numbers.push(number.equal);
                    (seen, None)
                }
            }
            ValueKind::String if is_long_with_blanks(literal) => {
                self.drop_values(node);
                self.drop_texts(node);
                (SeenType::String, None)
            }
            ValueKind::String => {
                self.nodes[node].empty_strings += u64::from(literal == b"\"\"");
                let text = decode_string(literal);
                #[cfg(test)]
                DECODED_BYTES.with(|decoded| decoded.set(decoded.get().max(text.len())));
                for (matches, format) in self.nodes[node].formats.iter_mut().zip(TRIED) {
                    *matches += u64::from(format.matches(&text));
                }
                if text.len() as u64 <= ONE_LINE_MAX_BYTES {
                    self.note_text(node, &text);
                    let scalar = is_listed.then(|| {
                        let text = text.into_owned();
                        (ValueKey::String(text.clone()), Scalar::String(text))
                    });
                    (SeenType::String, scalar)
                } else {
                    self.drop_values(node);
                    self.drop_texts(node);
                    (SeenType::String, None)
                }
            }
        };
        let types = &mut self.nodes[node].types;
        match types.iter_mut().find(|(other, _)| *other == seen) {
            Some((_, count)) => *count += 1,
            None => types.push((seen, 1)),
        }
        if let Some((key, scalar)) = scalar.filter(|_| is_listed) {
            self.keep_value(node, key, scalar);
        }
    }

    fn tell_apart(&mut self, node: usize, number: Equal) {
        if let Some(different) = &mut self.nodes[node].different
            && !different.contains(&number)
        {
            different.push(number);
            if different.len() > suggest::MEASURED_ABOVE {
                self.nodes[node].different = None;
            }
        }
    }

    /// Lists no values for this field, now or later.
    fn drop_values(&mut self, node: usize) {
        if let Some(values) = self.nodes[node].values.take() {
            self.values_bytes -= values.bytes;
        }
    }

    /// As [`drop_values`](Self::drop_values), when not the texts are the reason: a text can
    /// still get an `enum` from them.
    fn drop_values_for_others(&mut self, node: usize) {
        let Some(values) = &self.nodes[node].values else {
            return;
        };
        let texts = enum_texts(&values.list);
        self.drop_values(node);
        if let Some(texts) = texts {
            let bytes: u64 = texts.iter().map(|text| allocated(text)).sum();
            if self.texts_bytes + bytes <= self.texts_max {
                self.texts_bytes += bytes;
                self.nodes[node].texts = Some(texts);
            }
        }
    }

    /// Adds `text` to those that are kept for an `enum`, if any are.
    fn note_text(&mut self, node: usize, text: &str) {
        let Some(texts) = &mut self.nodes[node].texts else {
            return;
        };
        if texts.iter().any(|other| other == text) {
            return;
        }
        let bytes = allocated(text);
        if texts.len() == INFERRED_ENUM_MAX_VALUES
            || !fits_an_enum(text)
            || self.texts_bytes + bytes > self.texts_max
        {
            self.drop_texts(node);
        } else {
            texts.push(text.to_owned());
            self.texts_bytes += bytes;
        }
    }

    /// Keeps no texts for an `enum`, now or later.
    fn drop_texts(&mut self, node: usize) {
        if let Some(texts) = self.nodes[node].texts.take() {
            self.texts_bytes -= texts.iter().map(|text| allocated(text)).sum::<u64>();
        }
    }

    fn keep_value(&mut self, node: usize, key: ValueKey, scalar: Scalar) {
        let Some(values) = &mut self.nodes[node].values else {
            return;
        };
        if let Some(&place) = values.places.get(&key) {
            values.list[place].1 += 1;
            return;
        }
        if values.list.len() == DISTINCT_VALUES_MAX {
            self.drop_values_for_others(node);
            // The one that found no place was not noted: the list was still there.
            if let Scalar::String(text) = &scalar {
                self.note_text(node, text);
            }
            return;
        }
        // A text is held twice, in the list and in the map.
        values.text_bytes += match &scalar {
            Scalar::String(text) => 2 * allocated(text),
            Scalar::Number(text) => allocated(text),
            Scalar::Null | Scalar::Boolean(_) => 0,
        };
        values.places.insert(key, values.list.len());
        values.list.push((scalar, 1));
        let held = values.held();
        self.values_bytes = self.values_bytes - values.bytes + held;
        values.bytes = held;
        if self.values_bytes > VALUES_MAX_BYTES {
            self.drop_values(node);
        }
    }

    fn keep_number(&mut self, node: usize, number: Number, text: &str) {
        if node == RECORD {
            return;
        }
        let entry = || (number, Box::<str>::from(text));
        let found = &mut self.nodes[node].numbers;
        let before = found.as_ref().map_or(0, |kept| kept.held());
        let kept = found.get_or_insert_with(|| {
            Box::new(Kept {
                list: Vec::new(),
                level: 0,
                seen: 0,
                minimum: entry(),
                maximum: entry(),
                text_bytes: 0,
            })
        });
        if number.order(&kept.minimum.0).is_lt() {
            kept.minimum = entry();
        }
        if number.order(&kept.maximum.0).is_gt() {
            kept.maximum = entry();
        }
        let hash = scramble(kept.seen ^ ((node as u64) << 40));
        kept.seen += 1;
        if selected(hash, kept.level) {
            kept.text_bytes += allocated(text);
            kept.list.push((hash, number, text.into()));
        }
        self.numbers_bytes = self.numbers_bytes - before + kept.held();
        if self.numbers_bytes > self.numbers_limit {
            self.thin_the_numbers();
        }
    }

    /// Drops about half of the kept numbers of the field that holds the most,
    /// again and again, until a quarter of the budget is free. So a field with
    /// few numbers stays exact beside one with very many.
    fn thin_the_numbers(&mut self) {
        let mut largest: BinaryHeap<(u64, usize)> = self
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(node, found)| Some((found.numbers.as_ref()?, node)))
            .filter(|(kept, _)| kept.list.len() > 1)
            .map(|(kept, node)| (kept.held(), node))
            .collect();
        while self.numbers_bytes > self.numbers_max / 4 * 3
            && let Some((before, node)) = largest.pop()
        {
            let Some(kept) = &mut self.nodes[node].numbers else {
                continue;
            };
            kept.level += 1;
            let level = kept.level;
            kept.list.retain(|&(hash, ..)| selected(hash, level));
            kept.list.shrink_to_fit();
            let texts = kept.list.iter();
            kept.text_bytes = texts.map(|(_, _, text)| allocated(text)).sum();
            let after = kept.held();
            self.numbers_bytes = self.numbers_bytes - before + after;
            // At the latest after 33 halvings the list is empty.
            if kept.list.len() > 1 {
                largest.push((after, node));
            }
        }
        // With very many fields there is little to drop. Not again at once.
        self.numbers_limit = self
            .numbers_max
            .max(self.numbers_bytes + self.numbers_max / 4);
    }

    /// What a schema is made from. `is_partly`: fields were left out.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set.
    pub(super) fn shape(&self, is_partly: bool, cancel: &Cancel) -> Result<Shape, Error> {
        let mut nodes = Vec::new();
        // The fields that get a place, level by level: each with the place of the one around it
        // done before.
        let mut queue = Vec::new();
        if self.nodes[RECORD].total() > 0 {
            queue.push(RECORD);
        }
        let mut at = 0;
        while let Some(&node) = queue.get(at) {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let found = &self.nodes[node];
            let types = inferred_types(found);
            let is_item = found.step == Some(FieldStep::Each);
            // A field that counted nothing, because its only value was left out later,
            // would have no type.
            let counted = |&child: &usize| self.nodes[child].total() > 0;
            let children = || {
                found
                    .children
                    .iter()
                    .copied()
                    .filter(|child| counted(child))
            };
            let first = queue.len();
            if types.contains(&SeenType::Object) {
                queue.extend(children().filter(|&c| self.nodes[c].step != Some(FieldStep::Each)));
            }
            let properties = first..queue.len();
            let mut items = None;
            if types.contains(&SeenType::Array)
                && let Some(child) =
                    children().find(|&c| self.nodes[c].step == Some(FieldStep::Each))
            {
                items = Some(queue.len());
                queue.push(child);
            }
            let texts = self.inferred_enum(node, &types);
            let is_text = texts.is_empty() && types.contains(&SeenType::String);
            let format = is_text.then(|| inferred_format(found)).flatten();
            let name = match &found.step {
                Some(FieldStep::Key(name)) => Some(name.as_str().into()),
                _ => None,
            };
            let around = self.nodes[found.parent].count(SeenType::Object);
            nodes.push(shape::Node {
                name,
                is_always: node != RECORD && !is_item && found.total() == around,
                types,
                texts,
                format,
                properties,
                items,
            });
            at += 1;
        }
        Ok(Shape { nodes, is_partly })
    }

    /// The texts of an `enum` of a field whose types are `types`. Empty: it gets none.
    fn inferred_enum(&self, node: usize, types: &[SeenType]) -> Vec<String> {
        let is_text = types.contains(&SeenType::String)
            && types
                .iter()
                .all(|seen| matches!(seen, SeenType::String | SeenType::Null));
        // The record itself never gets one.
        if node == RECORD || !is_text {
            return Vec::new();
        }
        let found = &self.nodes[node];
        let texts = match &found.values {
            Some(values) => enum_texts(&values.list),
            None => found.texts.clone(),
        };
        texts.unwrap_or_default()
    }

    /// The fields, depth first. The conditions on each are given to
    /// `suggestions`.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set.
    pub(super) fn into_fields(
        mut self,
        cancel: &Cancel,
        suggestions: &mut Suggestions,
    ) -> Result<Vec<Field>, Error> {
        let records = self.nodes[RECORD].total();
        suggestions.valid = records;
        let mut fields = Vec::new();
        let mut path = Vec::new();
        let mut stack: Vec<usize> = self.nodes[RECORD].children.iter().rev().copied().collect();
        while let Some(node) = stack.pop() {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let found = &self.nodes[node];
            path.truncate(found.depth - 1);
            path.extend(found.step.clone());
            stack.extend(found.children.iter().rev().copied());

            let total = found.total();
            let is_items = found.step == Some(FieldStep::Each);
            let inside_seen = found
                .children
                .iter()
                .any(|&child| self.nodes[child].total() > 0);
            if total == 0 || (is_items && inside_seen) {
                continue;
            }
            let (presence_of, share_of) = if is_items {
                (total, self.nodes[found.parent].count(SeenType::Array))
            } else {
                let unit = self.objects_around(node).unwrap_or(records);
                (unit, unit)
            };
            let values = self.nodes[node].values.take();
            fields.push(self.field(
                node,
                FieldPath(path.clone()),
                share(total, presence_of),
                values,
                share_of,
                suggestions,
            ));
        }
        Ok(fields)
    }

    /// What the shares of a field are of. Inside an array: the objects
    /// directly around it. Outside: `None`, which means the records.
    fn objects_around(&self, node: usize) -> Option<u64> {
        let parent = self.nodes[node].parent;
        let mut above = node;
        while above != RECORD {
            above = self.nodes[above].parent;
            if self.nodes[above].step == Some(FieldStep::Each) {
                return Some(self.nodes[parent].count(SeenType::Object));
            }
        }
        None
    }

    fn field(
        &mut self,
        node: usize,
        path: FieldPath,
        presence: f64,
        values: Option<Values>,
        share_of: u64,
        suggestions: &mut Suggestions,
    ) -> Field {
        let node = &mut self.nodes[node];
        let total = node.total();

        let types = merged_types(node);

        let mut values = values.map(|values| values.list);
        if let Some(values) = &mut values {
            values.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
        }

        let texts = node.count(SeenType::String);
        let mut format: Option<(Format, u64)> = None;
        for (candidate, &matches) in TRIED.into_iter().zip(&node.formats) {
            if matches > format.map_or(0, |(_, most)| most) {
                format = Some((candidate, matches));
            }
        }
        let format =
            format.filter(|&(_, matches)| share(matches, texts) >= PROFILE_FORMAT_MIN_SHARE);

        let (numbers, evidence) = match node.numbers.take() {
            Some(kept) => {
                let (numbers, evidence) = measured(*kept, node);
                (Some(numbers), Some(evidence))
            }
            None => (None, None),
        };
        suggestions.field(&Evidence {
            path: &path,
            with: total,
            types: &types,
            values: values.as_deref(),
            format,
            empty_strings: node.empty_strings,
            empty_arrays: node.empty_arrays,
            empty_objects: node.empty_objects,
            numbers: evidence,
        });

        let mut values = values.unwrap_or_default();
        values.truncate(TOP_VALUES_MAX);

        Field {
            path,
            presence,
            types: types
                .into_iter()
                .map(|(seen, count)| (seen, share(count, total)))
                .collect(),
            values: values
                .into_iter()
                .map(|(value, count)| SeenValue {
                    value,
                    share: share(count, share_of),
                })
                .collect(),
            numbers,
            format: format.map(|(format, matches)| (format, share(matches, texts))),
        }
    }
}

/// The types of the values of a field as the field list has them: whole and other numbers
/// are one type when both occur, the more frequent type comes first, and of two that are
/// equally frequent the one that was seen first.
fn merged_types(node: &Node) -> Vec<(SeenType, u64)> {
    let mut types = node.types.clone();
    if node.count(SeenType::Number) > 0 {
        let numbers = node.count(SeenType::Number) + node.count(SeenType::Integer);
        let number = |seen| matches!(seen, SeenType::Number | SeenType::Integer);
        let place = types.iter().position(|&(seen, _)| number(seen));
        types.retain(|&(seen, _)| !number(seen));
        types.insert(place.unwrap_or(0), (SeenType::Number, numbers));
    }
    // Stable, so that the first seen stays first on a tie.
    types.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    types
}

/// The types that a schema names: the one that nearly all values have, or all of them.
fn inferred_types(node: &Node) -> Vec<SeenType> {
    let types = merged_types(node);
    let total = node.total();
    let most = types
        .first()
        .filter(|&&(_, count)| share(count, total) >= INFERRED_TYPE_MIN_SHARE);
    match most {
        Some(&(only, _)) => vec![only],
        None => types.into_iter().map(|(seen, _)| seen).collect(),
    }
}

/// The first of the three formats that nearly all texts of a field have.
fn inferred_format(node: &Node) -> Option<Format> {
    let texts = node.count(SeenType::String);
    let mut formats = TRIED.into_iter().zip(node.formats);
    let found = formats.find(|&(format, matches)| {
        matches!(format, Format::Email | Format::Uuid | Format::DateTime)
            && share(matches, texts) >= INFERRED_FORMAT_MIN_SHARE
    });
    found.map(|(format, _)| format)
}

/// Whether a text is short enough for an `enum`.
fn fits_an_enum(text: &str) -> bool {
    // A character has at least one byte, so a short text is not counted.
    text.len() <= ENUM_TEXT_MAX_CHARS || text.chars().count() <= ENUM_TEXT_MAX_CHARS
}

/// The texts among `values`, in the order in which they were seen. `None` when they are too
/// many or too long for an `enum`.
fn enum_texts(values: &[(Scalar, u64)]) -> Option<Vec<String>> {
    let mut texts = Vec::new();
    for (value, _) in values {
        if let Scalar::String(text) = value {
            if texts.len() == INFERRED_ENUM_MAX_VALUES || !fits_an_enum(text) {
                return None;
            }
            texts.push(text.clone());
        }
    }
    Some(texts)
}

/// Whether a text is so long that it is no value, and shows at its start that it has none of
/// the formats in [`TRIED`]: they allow no blank. `false` says nothing.
fn is_long_with_blanks(literal: &[u8]) -> bool {
    // An escape that is cut in two is left out.
    let first = literal.get(..FIRST_TEXT_BYTES);
    first.is_some_and(|first| decode_string(first).contains([' ', '\n', '\t']))
}

#[cfg(test)]
thread_local! {
    /// The longest text that was decoded whole on this thread.
    static DECODED_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether a number with this hash is kept at this level.
fn selected(hash: u32, level: u32) -> bool {
    hash.trailing_zeros() >= level
}

/// A number that looks random, the same for the same `seed` (SplitMix64).
fn scramble(seed: u64) -> u32 {
    let mut mixed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    #[expect(clippy::cast_possible_truncation, reason = "half of it is enough")]
    let low = (mixed ^ (mixed >> 31)) as u32;
    low
}

#[expect(clippy::cast_precision_loss, reason = "counts of a sample are small")]
fn count(number: u64) -> f64 {
    number as f64
}

#[expect(clippy::cast_precision_loss, reason = "counts of a sample are small")]
fn share(part: u64, whole: u64) -> f64 {
    part as f64 / whole.max(1) as f64
}

/// The statistics of the numbers of a field, and what its conditions need.
fn measured(mut kept: Kept, node: &Node) -> (Numbers, NumberEvidence) {
    let numbers = statistics(&mut kept);
    let above = |bound: Equal| {
        let kept = kept.list.iter();
        kept.filter(|entry| suggest::greater(entry.1.equal, bound))
            .count() as u64
    };
    // Those too long to be kept are all known, so they are counted.
    let long_above = |bound: Equal| {
        let long = node.long_numbers.iter();
        long.filter(|&&number| suggest::greater(number, bound))
            .count() as u64
    };
    let mut bound = numbers.p95.clone();
    let p95 = Number::written(&bound).equal;
    let above = if !numbers.estimated {
        count(above(p95) + long_above(p95))
    } else {
        let mut end = p95;
        let mut found = above(end);
        if found == 0 {
            // So much was thrown away that the percentile is the largest that
            // was kept. The next kept number below it is the bound, so that
            // the share is still one that was counted.
            let below = kept.list.iter().rev();
            let mut below = below.filter(|entry| suggest::greater(p95, entry.1.equal));
            if let Some(entry) = below.next() {
                bound = entry.2.to_string();
                end = entry.1.equal;
                found = above(end);
            }
        }
        // The same part of the short numbers as of the kept ones.
        share(found, kept.list.len() as u64) * count(kept.seen) + count(long_above(end))
    };
    let evidence = NumberEvidence {
        many: node.different.is_none(),
        bound,
        above,
        zeros: node.zeros,
        negatives: node.negatives,
    };
    (numbers, evidence)
}

fn statistics(kept: &mut Kept) -> Numbers {
    let estimated = (kept.list.len() as u64) < kept.seen;
    kept.list.sort_by(|a, b| a.1.order(&b.1));
    let at = |percentile: f64| {
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a position in a short list"
        )]
        let place = (percentile * kept.list.len() as f64).floor() as usize;
        // Only a selection that lost all of many numbers is empty.
        let found = kept.list.get(place.min(kept.list.len().saturating_sub(1)));
        found.map_or(&kept.minimum.1, |entry| &entry.2).to_string()
    };
    Numbers {
        median: at(0.5),
        p95: at(NUMBERS_PERCENTILE),
        minimum: kept.minimum.1.to_string(),
        maximum: kept.maximum.1.to_string(),
        estimated,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::cond::{self, Content, Subject};

    fn add(tree: &mut Tree, record: &str) {
        tree.add(record.as_bytes(), &Cancel::new())
            .expect("not cancelled");
    }

    /// What one text takes on the heap, the share of the allocator included.
    fn heap(text: &str) -> usize {
        (text.len() + 8).next_multiple_of(16).max(32)
    }

    /// Everything that the statistics of the numbers hold.
    fn held_by_numbers(tree: &Tree) -> u64 {
        let of_field = |kept: &Kept| {
            let entries = kept.list.capacity() * size_of_val(&kept.list[0]);
            let texts: usize = kept.list.iter().map(|entry| heap(&entry.2)).sum();
            size_of::<Kept>() + entries + texts + heap(&kept.minimum.1) + heap(&kept.maximum.1)
        };
        let fields = tree.nodes.iter().filter_map(|node| node.numbers.as_deref());
        fields.map(of_field).sum::<usize>() as u64
    }

    #[test]
    fn the_numbers_stay_within_their_budget() {
        let mut tree = Tree::new();
        for record in 0..10 {
            let numbers: Vec<String> = (0..100_000).map(|n| (record + n).to_string()).collect();
            add(&mut tree, &format!("{{\"n\":[{}]}}", numbers.join(",")));
            let held = held_by_numbers(&tree);
            assert!(held <= NUMBERS_MAX_BYTES, "{held} bytes are held");
        }
    }

    #[test]
    fn the_shape_can_be_cancelled() {
        let mut tree = Tree::new();
        add(&mut tree, r#"{"a":1}"#);
        let cancel = Cancel::new();
        cancel.cancel();
        assert!(matches!(tree.shape(false, &cancel), Err(Error::Cancelled)));
    }

    /// The kept texts of an `enum` have a budget of their own.
    #[test]
    fn the_texts_for_an_enum_stay_within_their_budget() {
        // Adds a text and then more numbers than values are listed.
        let filled = |tree: &mut Tree, texts: &[&str]| {
            for text in texts {
                add(tree, &format!("{{\"f\":\"{text}\"}}"));
            }
            for number in 0..=DISTINCT_VALUES_MAX {
                add(tree, &format!("{{\"f\":{number}}}"));
            }
        };
        let room = allocated("x");
        let mut tree = Tree::new();
        tree.texts_max = room;
        filled(&mut tree, &["x"]);
        assert_eq!(tree.nodes[1].texts, Some(vec!["x".to_owned()]));
        assert_eq!(tree.texts_bytes, room);
        // Seen already: nothing more is needed.
        add(&mut tree, r#"{"f":"x"}"#);
        assert_eq!(tree.texts_bytes, room);
        add(&mut tree, r#"{"f":"y"}"#);
        assert_eq!((tree.nodes[1].texts.clone(), tree.texts_bytes), (None, 0));

        // Already too many bytes when the values are dropped.
        let mut tree = Tree::new();
        tree.texts_max = room;
        filled(&mut tree, &["x", "y"]);
        assert_eq!((tree.nodes[1].texts.clone(), tree.texts_bytes), (None, 0));
    }

    #[test]
    fn a_long_text_and_a_removed_field_give_the_kept_texts_back() {
        let kept = || {
            let mut tree = Tree::new();
            add(&mut tree, r#"{"f":"x"}"#);
            for number in 0..=DISTINCT_VALUES_MAX {
                add(&mut tree, &format!("{{\"f\":{number}}}"));
            }
            assert!(tree.texts_bytes > 0);
            tree
        };
        let long = usize::try_from(ONE_LINE_MAX_BYTES).expect("small") + 1;
        for text in ["x".repeat(long), "a ".repeat(FIRST_TEXT_BYTES)] {
            let mut tree = kept();
            add(&mut tree, &format!("{{\"f\":\"{text}\"}}"));
            assert_eq!((tree.nodes[1].texts.clone(), tree.texts_bytes), (None, 0));
        }
        let mut tree = kept();
        tree.remove(1);
        assert_eq!(tree.texts_bytes, 0);
    }

    #[test]
    fn a_field_that_lists_no_values_gives_its_budget_back() {
        // Too many different ones.
        let mut tree = Tree::new();
        for value in 0..50 {
            add(&mut tree, &format!("{{\"f\":\"text {value}\"}}"));
        }
        assert!(tree.values_bytes > 0);
        add(&mut tree, r#"{"f":"one more"}"#);
        assert_eq!(tree.values_bytes, 0);

        // A text and a number that are too long to be listed.
        let long = usize::try_from(ONE_LINE_MAX_BYTES).expect("small") + 1;
        for value in [format!("\"{}\"", "x".repeat(long)), "1".repeat(long)] {
            let mut tree = Tree::new();
            add(&mut tree, r#"{"f":1}"#);
            assert!(tree.values_bytes > 0);
            add(&mut tree, &format!("{{\"f\":{value}}}"));
            assert_eq!(tree.values_bytes, 0);
        }
    }

    #[test]
    fn the_counts_of_zero_and_below_survive_thinning() {
        let mut tree = Tree::new();
        // In each record: 1,000 zeros, 2,000 numbers below 0 and 97,000 above.
        for _ in 0..12 {
            let numbers: Vec<String> = (-2_000..97_000)
                .chain(std::iter::repeat_n(0, 999))
                .map(|n: i32| n.to_string())
                .collect();
            add(&mut tree, &format!("{{\"n\":[{}]}}", numbers.join(",")));
        }
        let node = tree.nodes.iter().find(|node| node.numbers.is_some());
        let node = node.expect("numbers");
        let kept = node.numbers.as_ref().expect("numbers");
        assert!((kept.list.len() as u64) < kept.seen, "nothing was thinned");
        assert_eq!((node.zeros, node.negatives), (12_000, 24_000));
    }

    /// The names of the fields that were counted.
    fn names(tree: Tree) -> Vec<String> {
        let fields = tree.into_fields(&Cancel::new(), &mut Suggestions::default());
        let fields = fields.expect("not cancelled").into_iter();
        fields.map(|field| field.path.to_string()).collect()
    }

    /// `{"n":[1,1,...` and what follows. The list is a value too, so the record has one more
    /// than the list has.
    fn with_numbers(count: u64, rest: &str) -> String {
        let numbers = vec!["1"; usize::try_from(count).expect("small")];
        format!("{{\"n\":[{}{rest}", numbers.join(","))
    }

    #[test]
    fn values_behind_the_limit_are_not_counted() {
        let seen = |count: u64| {
            let mut tree = Tree::new();
            add(&mut tree, &with_numbers(count - 1, "]}"));
            let numbers = tree.nodes.iter().find_map(|node| node.numbers.as_ref());
            // The list itself is there also when it was not seen to its end.
            assert_eq!(tree.nodes[1].types, [(SeenType::Array, 1)]);
            assert_eq!(tree.nodes[1].empty_arrays, 0);
            assert_eq!(tree.nodes[RECORD].total(), 1);
            (numbers.expect("numbers").seen, tree.cut, tree.broken)
        };
        const MOST: u64 = SAMPLE_RECORD_MAX_VALUES;
        assert_eq!(seen(MOST), (MOST - 1, false, 0));
        assert_eq!(seen(MOST + 1), (MOST - 1, true, 0));
        assert_eq!(seen(3 * MOST), (MOST - 1, true, 0));
    }

    #[test]
    fn a_record_behind_the_limit_is_still_checked() {
        let mut tree = Tree::new();
        add(
            &mut tree,
            &with_numbers(2 * SAMPLE_RECORD_MAX_VALUES, ",]}"),
        );
        // It gives nothing, so nothing of it was left out.
        assert_eq!((tree.broken, tree.cut, tree.partly), (1, false, false));
        assert!(names(tree).is_empty());
    }

    #[test]
    fn the_last_of_equal_names_counts_within_the_limit() {
        let kind = |count: u64| {
            let mut tree = Tree::new();
            let list = with_numbers(count, r#"],"a":true}"#);
            add(&mut tree, &list.replacen('{', r#"{"a":"first","#, 1));
            let node = tree.by_name[&(RECORD, "a".to_owned())];
            tree.nodes[node].types.clone()
        };
        // The first `a`, the list, its numbers, the second `a`.
        let most = SAMPLE_RECORD_MAX_VALUES - 3;
        assert_eq!(kind(most), [(SeenType::Boolean, 1)]);
        assert_eq!(kind(most + 1), [(SeenType::String, 1)]);
    }

    #[test]
    fn values_that_are_left_out_count_too() {
        let mut tree = Tree::new();
        // Of the two lists the second one counts, and it is the last thing that is seen.
        let list = with_numbers(SAMPLE_RECORD_MAX_VALUES - 2, r#"],"n":{"x":1},"z":1}"#);
        add(&mut tree, &list);
        assert!(tree.cut);
        assert_eq!(names(tree), ["n"]);
    }

    #[test]
    fn what_is_open_at_the_limit_is_there() {
        let mut tree = Tree::new();
        let list = with_numbers(SAMPLE_RECORD_MAX_VALUES, "]}]}}");
        add(&mut tree, &list.replacen('{', r#"{"a":{"b":[{"#, 1));
        let found: Vec<_> = tree.nodes.iter().map(|node| node.types.clone()).collect();
        let (object, array) = ([(SeenType::Object, 1)], [(SeenType::Array, 1)]);
        // The record, `a`, `a.b`, its item, `n`. The numbers come last.
        assert_eq!(found[..5], [&object, &object, &array, &object, &array]);
        let empty = |node: &Node| node.empty_arrays + node.empty_objects;
        assert_eq!(tree.nodes.iter().map(empty).sum::<u64>(), 0);
    }

    #[test]
    fn a_name_at_the_limit_makes_no_field() {
        let mut tree = Tree::new();
        add(
            &mut tree,
            &with_numbers(SAMPLE_RECORD_MAX_VALUES - 1, r#"],"z":1}"#),
        );
        assert!(tree.cut);
        // It would take the place of another one.
        assert!(!tree.by_name.contains_key(&(RECORD, "z".to_owned())));
    }

    /// A name is first compared as it is written.
    #[test]
    fn a_name_with_an_escape_is_another_one() {
        let mut tree = Tree::new();
        // `a\n` with a backslash, then `a` and a line break, twice each and in this order.
        for _ in 0..2 {
            add(&mut tree, r#"{"a\\n":1,"a\n":"x","b":true}"#);
            add(&mut tree, r#"{"a\n":"x","b":true}"#);
        }
        let types = |name: &str| {
            tree.nodes[tree.by_name[&(RECORD, name.to_owned())]]
                .types
                .clone()
        };
        assert_eq!(types("a\\n"), [(SeenType::Integer, 2)]);
        assert_eq!(types("a\n"), [(SeenType::String, 4)]);
        assert_eq!(types("b"), [(SeenType::Boolean, 4)]);
    }

    #[test]
    fn a_long_text_with_blanks_is_not_decoded() {
        // What is behind the first piece is looked at only when there was no blank in it.
        let first = FIRST_TEXT_BYTES;
        let decoded = |blank_at: usize, blank: &str| {
            let mut tree = Tree::new();
            add(&mut tree, r#"{"f":1}"#);
            let (before, behind) = ("a".repeat(blank_at), "b".repeat(2 * first));
            DECODED_BYTES.with(|decoded| decoded.set(0));
            add(
                &mut tree,
                &format!("{{\"f\":\"{before}{blank}{behind}\\n\"}}"),
            );
            let node = &tree.nodes[1];
            assert_eq!(node.count(SeenType::String), 1);
            assert_eq!((node.formats, node.values.is_none()), ([0; 5], true));
            DECODED_BYTES.with(|decoded| decoded.get() > 0)
        };
        for blank in [" ", "\\n", "\\t", "\\u0020"] {
            assert!(!decoded(10, blank), "{blank}");
            // The quote is in the piece too. The last escape is cut.
            assert!(!decoded(first - 1 - blank.len(), blank), "{blank}");
            assert!(decoded(first - blank.len(), blank), "{blank}");
        }
        // As long as the piece, and one byte shorter.
        assert!(is_long_with_blanks(
            format!("\" {}\"", "a".repeat(first - 3)).as_bytes()
        ));
        assert!(!is_long_with_blanks(
            format!("\" {}\"", "a".repeat(first - 4)).as_bytes()
        ));
    }

    #[test]
    fn a_long_text_can_have_a_format() {
        let mut tree = Tree::new();
        let long = "a".repeat(3 * FIRST_TEXT_BYTES);
        add(
            &mut tree,
            &format!("{{\"f\":\"https:\\/\\/example.com\\/{long}\"}}"),
        );
        assert_eq!(tree.nodes[1].formats, [0, 0, 0, 1, 0]);
    }

    #[test]
    fn a_record_can_be_cancelled() {
        let cancel = Cancel::new();
        cancel.cancel();
        let stops = |record: &str| {
            let mut tree = Tree::new();
            let added = tree.add(record.as_bytes(), &cancel);
            assert_eq!((tree.broken, tree.cut), (0, false));
            matches!(added, Err(Error::Cancelled))
        };
        // While it is checked. It is broken, so nothing reads it after that.
        let blanks = " ".repeat(usize::try_from(5 * MIB).expect("small"));
        assert!(stops(&format!("[{blanks}x")));
        // While its fields are looked for: too short for the check to ask.
        assert!(stops(&with_numbers(5_000, "]}")));
    }

    #[test]
    fn the_conditions_can_be_cancelled() {
        let mut tree = Tree::new();
        add(&mut tree, r#"{"a":1}"#);
        let cancel = Cancel::new();
        cancel.cancel();
        let found = tree.into_fields(&cancel, &mut Suggestions::default());
        assert!(matches!(found, Err(Error::Cancelled)));
    }

    /// A column of numbers: `share` in 100 are its largest, 1,000, and the rest
    /// are spread over `different` values below.
    fn column() -> impl Strategy<Value = (u64, u64, u64)> {
        let share = prop::sample::select(&[0_u64, 2, 6, 10, 50, 94][..]);
        (share, 60..1_000_u64, 1..1_000_u64)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(60))]

        /// [`is_long_with_blanks`] counts on it.
        #[test]
        fn no_format_allows_a_blank(
            text in prop::sample::select(&[
                "ada@example.com",
                "123e4567-e89b-12d3-a456-426614174000",
                "2026-12-15T08:30:00.123Z",
                "https://example.com/a?b#c",
                "-123",
            ][..]),
            place in any::<prop::sample::Index>(),
            blank in prop::sample::select(&[' ', '\n', '\t'][..]),
        ) {
            prop_assert!(TRIED.iter().any(|format| format.matches(text)));
            let mut text = text.to_owned();
            text.insert(place.index(text.len() + 1), blank);
            prop_assert!(!TRIED.iter().any(|format| format.matches(&text)), "{text:?}");
        }

        /// The error that the doc comment of `Suggestion::share` states.
        #[test]
        fn an_estimated_share_is_near_what_the_condition_finds(
            columns in prop::collection::vec(column(), 3),
            records in 1_500..3_000_u64,
        ) {
            let cancel = Cancel::new();
            let mut tree = Tree::new();
            // Small, so that a few records are thinned.
            (tree.numbers_max, tree.numbers_limit) = (60_000, 60_000);
            let value = |row: u64, (share, different, step): (u64, u64, u64)| {
                let mixed = u64::from(scramble(row * 31 + step));
                if mixed % 100 < share { 1_000 } else { mixed / 100 % different }
            };
            let texts: Vec<String> = (0..records)
                .map(|row| {
                    let members: Vec<String> = columns
                        .iter()
                        .enumerate()
                        .map(|(at, &column)| format!("\"c{at}\":{}", value(row, column)))
                        .collect();
                    format!("{{{}}}", members.join(","))
                })
                .collect();
            for text in &texts {
                add(&mut tree, text);
            }
            let kept: Vec<(String, u64)> = tree.nodes[RECORD]
                .children
                .iter()
                .map(|&node| {
                    let step = tree.nodes[node].step.clone().expect("a field");
                    let numbers = tree.nodes[node].numbers.as_ref().expect("numbers");
                    prop_assert!(numbers.list.len() as u64 >= 50, "the premise");
                    prop_assert!((numbers.list.len() as u64) < records, "thinned");
                    Ok((FieldPath(vec![step]).to_string(), numbers.list.len() as u64))
                })
                .collect::<Result<_, _>>()?;

            let mut suggestions = Suggestions::default();
            tree.into_fields(&cancel, &mut suggestions).expect("not cancelled");
            let found = suggestions.finish(records, &cancel).expect("not cancelled");
            for suggestion in found {
                let Some((path, _)) = suggestion.text.split_once(" > ") else {
                    continue;
                };
                let condition = cond::compile(&suggestion.text).expect("it compiles");
                let matches = texts
                    .iter()
                    .filter(|text| {
                        let subject = Subject {
                            content: Content::Text(text.as_bytes()),
                            number: None,
                            key: None,
                        };
                        condition.test(&subject).is_true()
                    })
                    .count();
                prop_assert!(matches > 0, "{}", &suggestion.text);
                let truth = count(matches as u64) / count(records);
                let kept = kept.iter().find(|(other, _)| other == path).expect("a column");
                let kept = count(kept.1);
                let error = 5.0 * (truth * (1.0 - truth) / kept).sqrt() + 1.0 / kept;
                prop_assert!(
                    (suggestion.share - truth).abs() <= error,
                    "{}: {} given, {} true, {} kept",
                    &suggestion.text, suggestion.share, truth, kept
                );
            }
        }
    }
}
