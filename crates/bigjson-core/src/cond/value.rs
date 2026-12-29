//! Values while a record is tested.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher as _, DefaultHasher, Hash, Hasher, RandomState};
use std::rc::{Rc, Weak};

use super::moment::moment;
use super::number::Number;
use super::outside::Outside;
use super::tree::Literal;
use super::watch::Watch;
use crate::column::kind_of;
use crate::kind::ValueKind;
use crate::scan::Value;
use crate::span::Span;

/// One value. Values of the record are only read when a test needs them.
#[derive(Clone, Debug)]
pub(crate) enum Val<'a> {
    /// A path that leads to nothing, or a function without a result.
    Missing,
    /// The result of a calculation that has none (Conditions reference, section
    /// 14.1). Every test on it is false.
    NoNumber,
    /// A value of the record, without white space around it.
    Json(ValueKind, &'a [u8]),
    /// A value that `json` has read from a text which is not in the record.
    Made(ValueKind, Made),
    Text(Cow<'a, str>),
    Number(Number),
    Boolean(bool),
    Null,
    /// A date literal, in milliseconds since 1970.
    Moment(i64),
}

/// The JSON of a value inside of a text that was made. The text is there as long as a value
/// of it is.
#[derive(Clone, Debug)]
pub(crate) struct Made {
    text: Rc<String>,
    span: Span,
}

impl Made {
    pub(super) fn bytes(&self) -> &[u8] {
        &self.text.as_bytes()[self.span.range()]
    }

    /// A value inside of this one. The span is in its bytes.
    fn part(&self, part: Span) -> Self {
        Self {
            text: Rc::clone(&self.text),
            span: part.moved(self.span.start),
        }
    }
}

/// A value that `json` has made, for as long as somebody else has it.
pub(super) struct Shared {
    kind: ValueKind,
    text: Weak<String>,
    span: Span,
}

impl Shared {
    pub(super) fn is_there(&self) -> bool {
        self.text.strong_count() > 0
    }

    pub(super) fn get<'a>(&self) -> Option<Val<'a>> {
        let (text, span) = (self.text.upgrade()?, self.span);
        Some(Val::Made(self.kind, Made { text, span }))
    }
}

impl<'a> Val<'a> {
    /// To find it again. `None` when it holds no text of its own.
    pub(super) fn shared(&self) -> Option<Shared> {
        match self {
            Self::Made(kind, Made { text, span }) => Some(Shared {
                kind: *kind,
                text: Rc::downgrade(text),
                span: *span,
            }),
            _ => None,
        }
    }

    pub(super) fn literal(literal: &'a Literal) -> Self {
        match literal {
            Literal::String(text) => Self::Text(Cow::Borrowed(text)),
            Literal::Number(number) => Self::Number(*number),
            Literal::Boolean(value) => Self::Boolean(*value),
            Literal::Null => Self::Null,
            Literal::Moment(moment) => Self::Moment(*moment),
        }
    }

    /// The same value, read from its JSON unless it is an array or an object.
    #[inline]
    pub(super) fn read<O: Outside>(self, watch: &Watch<'_>) -> Self {
        match self {
            Self::Json(kind, json) => Self::read_json::<O>(kind, json, watch),
            Self::Made(kind, made) => Self::read_made::<O>(kind, made, watch),
            other => other,
        }
    }

    fn read_json<O: Outside>(kind: ValueKind, json: &'a [u8], watch: &Watch<'_>) -> Self {
        match kind {
            ValueKind::String | ValueKind::Number if !watch.scans(json) => Self::Missing,
            ValueKind::String => Self::Text(O::decode(json)),
            ValueKind::Number => Self::Number(number(json)),
            ValueKind::Boolean => Self::Boolean(json.starts_with(b"t")),
            ValueKind::Null => Self::Null,
            ValueKind::Array | ValueKind::Object => Self::Json(kind, json),
        }
    }

    /// On its own, because values of the record are read far more often.
    #[inline(never)]
    fn read_made<O: Outside>(kind: ValueKind, made: Made, watch: &Watch<'_>) -> Self {
        if matches!(kind, ValueKind::Array | ValueKind::Object) {
            return Self::Made(kind, made);
        }
        // It outlives the text that it was read from.
        match Val::read_json::<O>(kind, made.bytes(), watch) {
            Val::Text(text) => Self::Text(Cow::Owned(text.into_owned())),
            Val::Number(number) => Self::Number(number),
            Val::Boolean(value) => Self::Boolean(value),
            Val::Null => Self::Null,
            _ => Self::Missing,
        }
    }

    /// The JSON of a value that is not read.
    pub(super) fn json(&self) -> Option<(ValueKind, &[u8])> {
        match self {
            Self::Json(kind, json) => Some((*kind, json)),
            Self::Made(kind, made) => Some((*kind, made.bytes())),
            _ => None,
        }
    }

    /// A value inside of this one, which has JSON. The span is in its bytes.
    pub(super) fn part(&self, value: Value) -> Self {
        match self {
            Self::Json(_, json) => Self::Json(value.kind, &json[value.span.range()]),
            Self::Made(_, made) => Self::Made(value.kind, made.part(value.span)),
            _ => Self::Missing,
        }
    }

    /// The value of a text that is JSON, for any other value nothing.
    pub(super) fn parsed<O: Outside>(self, watch: &Watch<'_>) -> Self {
        let text = match self.read::<O>(watch) {
            Self::Text(text) => text,
            Self::NoNumber => return Self::NoNumber,
            _ => return Self::Missing,
        };
        if !O::is_json(text.as_bytes(), watch) {
            return Self::Missing;
        }
        let is_space = |sign: char| matches!(sign, ' ' | '\t' | '\n' | '\r');
        let start = text.len() - text.trim_start_matches(is_space).len();
        let end = text.trim_end_matches(is_space).len();
        let Some(kind) = kind_of(&text.as_bytes()[start..end]) else {
            return Self::Missing;
        };
        match text {
            Cow::Borrowed(text) => Self::Json(kind, &text.as_bytes()[start..end]),
            Cow::Owned(text) => {
                let span = Span::new(start as u64, end as u64);
                let text = Rc::new(text);
                Self::Made(kind, Made { text, span })
            }
        }
    }

    /// The type of the value. `None` for what is missing. A date literal is no
    /// value of its own (Conditions reference, section 14.6).
    pub(crate) fn kind(&self) -> Option<ValueKind> {
        Some(match self {
            Self::Missing | Self::NoNumber | Self::Moment(_) => return None,
            Self::Json(kind, _) | Self::Made(kind, _) => *kind,
            Self::Text(_) => ValueKind::String,
            Self::Number(_) => ValueKind::Number,
            Self::Boolean(_) => ValueKind::Boolean,
            Self::Null => ValueKind::Null,
        })
    }

    /// Whether the value alone counts as true (Conditions reference, section
    /// 10).
    pub(super) fn is_true(&self) -> bool {
        match self {
            Self::Missing | Self::NoNumber | Self::Null | Self::Boolean(false) => false,
            Self::Json(ValueKind::Null, _) | Self::Made(ValueKind::Null, _) => false,
            Self::Json(ValueKind::Boolean, json) => json.starts_with(b"t"),
            Self::Made(ValueKind::Boolean, made) => made.bytes().starts_with(b"t"),
            _ => true,
        }
    }

    /// The items of an array, or nothing for any other value.
    pub(super) fn items<O: Outside>(
        &self,
        watch: &'a Watch<'a>,
    ) -> Option<impl Iterator<Item = Val<'a>> + use<'a, O>> {
        match self {
            Self::Json(ValueKind::Array, json) => {
                let json = *json;
                let items = O::children(json, watch);
                let items =
                    items.map(|item| Self::Json(item.value.kind, &json[item.value.span.range()]));
                Some(Items::Json(items))
            }
            Self::Made(ValueKind::Array, made) => Some(Items::Made(MadeItems {
                array: made.clone(),
                at: 1,
                watch,
            })),
            _ => None,
        }
    }

    fn moment<O: Outside>(&self, watch: &Watch<'_>) -> Option<i64> {
        match self {
            Self::Moment(value) => Some(*value),
            Self::Text(text) if watch.scans(text.as_bytes()) => moment(text, O::DAY_EXISTS),
            _ => None,
        }
    }
}

/// The items of an array.
enum Items<'a, J> {
    Json(J),
    Made(MadeItems<'a>),
}

impl<'a, J: Iterator<Item = Val<'a>>> Iterator for Items<'a, J> {
    type Item = Val<'a>;

    fn next(&mut self) -> Option<Val<'a>> {
        match self {
            Self::Json(items) => items.next(),
            Self::Made(items) => items.next(),
        }
    }
}

/// Those of an array that was made. They hold its text, which the scanner cannot.
struct MadeItems<'a> {
    array: Made,
    /// Where it goes on.
    at: usize,
    watch: &'a Watch<'a>,
}

impl<'a> Iterator for MadeItems<'a> {
    type Item = Val<'a>;

    fn next(&mut self) -> Option<Val<'a>> {
        let json = self.array.bytes();
        let is_between = |byte: &u8| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b',');
        self.at += json[self.at..]
            .iter()
            .take_while(|byte| is_between(byte))
            .count();
        let value = value_at(json, self.at);
        // At the end there is a bracket, which begins no value.
        let kind = kind_of(value)?;
        if !self.watch.scans(value) {
            return None;
        }
        let end = self.at + value.len();
        let span = Span::new(self.at as u64, end as u64);
        self.at = end;
        Some(Val::Made(kind, self.array.part(span)))
    }
}

/// Goes over the members of a valid object: the span of the name with its quotes, and the
/// value. A name that occurs twice comes once, at its first place, with its last value.
///
/// Nothing is held of a member unless its name occurs twice.
pub(super) fn members<'a, O: Outside>(
    object: &'a [u8],
    watch: &'a Watch<'a>,
) -> impl Iterator<Item = (Cow<'a, str>, Value)> {
    let named = move || {
        O::children(object, watch).filter_map(|child| {
            let name = O::decode(&object[child.key?.range()]);
            Some((name, child.value))
        })
    };
    let hash = |name: &str| {
        let mut hasher = DefaultHasher::new();
        name.hash(&mut hasher);
        hasher.finish()
    };
    let mut hashes: Vec<_> = named().map(|(name, _)| hash(&name)).collect();
    hashes.sort_unstable();
    let twice = hashes.windows(2).filter(|pair| pair[0] == pair[1]);
    let twice: HashSet<u64> = twice.map(|pair| pair[0]).collect();
    drop(hashes);
    // The last value of each name that can be there twice.
    let mut last = HashMap::new();
    if !twice.is_empty() {
        last.extend(named().filter(|(name, _)| twice.contains(&hash(name))));
    }
    named().filter_map(move |(name, value)| {
        if twice.is_empty() || !twice.contains(&hash(&name)) {
            return Some((name, value));
        }
        // It is taken out at its first place.
        let value = last.remove(&name)?;
        Some((name, value))
    })
}

/// Whether two texts have the same bytes.
#[inline]
fn is_same(a: &[u8], b: &[u8], watch: &Watch<'_>) -> bool {
    a.len() == b.len() && watch.scans(a) && a == b
}

/// Whether two values are equal by `==`. Both have been [read](Val::read).
pub(super) fn equal<O: Outside>(a: &Val<'_>, b: &Val<'_>, watch: &Watch<'_>) -> bool {
    match (a, b) {
        (Val::Moment(_), _) | (_, Val::Moment(_)) => {
            let a = a.moment::<O>(watch);
            a.is_some_and(|a| b.moment::<O>(watch) == Some(a))
        }
        (Val::Text(a), Val::Text(b)) => is_same(a.as_bytes(), b.as_bytes(), watch),
        (Val::Number(a), Val::Number(b)) => a.equals(*b),
        (Val::Boolean(a), Val::Boolean(b)) => a == b,
        (Val::Null, Val::Null) => true,
        _ => match (a.json(), b.json()) {
            (Some((_, a)), Some((_, b))) => equal_json::<O>(a, b, watch),
            _ => false,
        },
    }
}

/// Which of two values is larger. `None` when they have no order. Both have been
/// [read](Val::read).
pub(super) fn order<O: Outside>(a: &Val<'_>, b: &Val<'_>, watch: &Watch<'_>) -> Option<Ordering> {
    match (a, b) {
        (Val::Moment(_), _) | (_, Val::Moment(_)) => {
            Some(a.moment::<O>(watch)?.cmp(&b.moment::<O>(watch)?))
        }
        // UTF-8 has the order of the code points.
        (Val::Text(a), Val::Text(b)) => watch.scans(a.as_bytes()).then(|| a.cmp(b)),
        (Val::Number(a), Val::Number(b)) => a.order(*b),
        _ => None,
    }
}

fn number(json: &[u8]) -> Number {
    Number::written(std::str::from_utf8(json).unwrap_or_default())
}

// ----------------------------------------------------- whole arrays and objects
//
// Values can be nested without limit, so nothing here uses the call stack for
// it. All texts are valid JSON.

/// A sign or a value in a JSON text.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece<'a> {
    OpenArray,
    OpenObject,
    Close,
    /// The name of a member, with its quotes.
    Key(&'a [u8]),
    /// A text, a number, `true`, `false` or `null`.
    Scalar(&'a [u8]),
}

/// The pieces of a valid JSON value, in the order of the text. They end early
/// when the signal is set.
struct Pieces<'a> {
    text: &'a [u8],
    at: usize,
    watch: &'a Watch<'a>,
}

impl<'a> Pieces<'a> {
    fn new(text: &'a [u8], watch: &'a Watch<'a>) -> Self {
        Self { text, at: 0, watch }
    }

    /// Goes over white space, `,` and `:`, and says whether there was a `:`.
    fn skip(&mut self) -> bool {
        let mut colon = false;
        while let Some(b' ' | b'\t' | b'\n' | b'\r' | b',' | b':') = self.text.get(self.at) {
            colon |= self.text[self.at] == b':';
            self.at += 1;
        }
        colon
    }
}

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        if !self.watch.go_on(1) {
            return None;
        }
        self.skip();
        let rest = &self.text[self.at..];
        let sign = match rest.first()? {
            b'[' => Piece::OpenArray,
            b'{' => Piece::OpenObject,
            b']' | b'}' => Piece::Close,
            b'"' => {
                let (string, _) = rest.split_at(string_length(rest));
                if !self.watch.scans(string) {
                    return None;
                }
                self.at += string.len();
                return Some(if self.skip() {
                    Piece::Key(string)
                } else {
                    Piece::Scalar(string)
                });
            }
            _ => {
                let ends = |byte: &u8| b" \t\n\r,]}".contains(byte);
                let length = rest.iter().position(ends).unwrap_or(rest.len());
                self.at += length;
                return Some(Piece::Scalar(&rest[..length]));
            }
        };
        self.at += 1;
        Some(sign)
    }
}

/// The length of the JSON string at the start, with its quotes.
fn string_length(text: &[u8]) -> usize {
    let mut at = 1;
    while let Some(found) = memchr::memchr2(b'"', b'\\', text.get(at..).unwrap_or_default()) {
        if text[at + found] == b'"' {
            return at + found + 1;
        }
        at += found + 2;
    }
    text.len()
}

/// The JSON of a value without white space outside its strings.
pub(super) fn compact(json: &[u8]) -> String {
    let mut compact = Vec::with_capacity(json.len());
    let mut at = 0;
    while let Some(byte) = json.get(at) {
        let length = match byte {
            b'"' => string_length(&json[at..]),
            _ => 1,
        };
        if !b" \t\n\r".contains(byte) {
            compact.extend_from_slice(&json[at..at + length]);
        }
        at += length;
    }
    String::from_utf8_lossy(&compact).into_owned()
}

fn equal_scalars<O: Outside>(a: &[u8], b: &[u8]) -> bool {
    match (a[0], b[0]) {
        _ if a == b => true,
        (b'"', b'"') => {
            let escape = |text| memchr::memchr(b'\\', text).is_some();
            (escape(a) || escape(b)) && O::decode(a) == O::decode(b)
        }
        (b'-' | b'0'..=b'9', b'-' | b'0'..=b'9') => number(a).equals(number(b)),
        _ => false,
    }
}

/// Whether two JSON texts say the same. Arrays are compared while they are read.
/// Only objects are kept in memory, because their members have no order.
fn equal_json<O: Outside>(a: &[u8], b: &[u8], watch: &Watch<'_>) -> bool {
    if is_same(a, b, watch) {
        return true;
    }
    let (mut a, mut b) = (Pieces::new(a, watch), Pieces::new(b, watch));
    loop {
        let equal = match (a.next(), b.next()) {
            (None, None) => return true,
            (Some(Piece::OpenObject), Some(Piece::OpenObject)) => {
                equal_objects::<O>(&Object::read::<O>(&mut a), &Object::read::<O>(&mut b))
            }
            (Some(Piece::Scalar(a)), Some(Piece::Scalar(b))) => equal_scalars::<O>(a, b),
            (a, b) => a == b,
        };
        if !equal {
            return false;
        }
    }
}

/// An object with everything in it. The first node is the object itself.
struct Object<'a> {
    nodes: Vec<Node<'a>>,
}

struct Node<'a> {
    kind: NodeKind<'a>,
    /// Its name, when it is a member.
    key: Option<Cow<'a, str>>,
    /// The node after this one and everything in it.
    next: usize,
}

#[derive(Clone, Copy)]
enum NodeKind<'a> {
    Array,
    Object,
    Scalar(&'a [u8]),
}

impl<'a> Object<'a> {
    /// Reads up to the end of the object whose `{` was the last piece.
    fn read<O: Outside>(pieces: &mut Pieces<'a>) -> Self {
        let mut nodes = vec![Node {
            kind: NodeKind::Object,
            key: None,
            next: 0,
        }];
        let mut open = vec![0];
        let mut key = None;
        while let Some(&inner) = open.last() {
            let kind = match pieces.next() {
                Some(Piece::Key(name)) => {
                    key = Some(O::decode(name));
                    continue;
                }
                Some(Piece::Close) | None => {
                    open.pop();
                    nodes[inner].next = nodes.len();
                    continue;
                }
                Some(Piece::OpenArray) => NodeKind::Array,
                Some(Piece::OpenObject) => NodeKind::Object,
                Some(Piece::Scalar(json)) => NodeKind::Scalar(json),
            };
            if !matches!(kind, NodeKind::Scalar(_)) {
                open.push(nodes.len());
            }
            nodes.push(Node {
                kind,
                key: key.take(),
                next: nodes.len() + 1,
            });
        }
        Self { nodes }
    }

    fn children(&self, parent: usize) -> impl Iterator<Item = usize> {
        let end = self.nodes[parent].next;
        let first = Some(parent + 1).filter(|&first| first < end);
        std::iter::successors(first, move |&child| {
            Some(self.nodes[child].next).filter(|&next| next < end)
        })
    }

    /// The members by name. When a name occurs twice, the last member counts.
    fn members(&self, parent: usize) -> Vec<(&str, usize)> {
        let name = |child: usize| self.nodes[child].key.as_deref().unwrap_or_default();
        last_of_each(self.children(parent).map(|child| (name(child), child)))
    }
}

/// Sorts by name and keeps the last entry of each name.
fn last_of_each<K: Ord, V>(entries: impl Iterator<Item = (K, V)>) -> Vec<(K, V)> {
    let mut entries: Vec<_> = entries.collect();
    entries.reverse();
    entries.sort_by(|(a, _), (b, _)| a.cmp(b));
    entries.dedup_by(|(a, _), (b, _)| a == b);
    entries
}

fn equal_objects<O: Outside>(a: &Object<'_>, b: &Object<'_>) -> bool {
    let mut pairs = vec![(0, 0)];
    while let Some((left, right)) = pairs.pop() {
        match (a.nodes[left].kind, b.nodes[right].kind) {
            (NodeKind::Scalar(a), NodeKind::Scalar(b)) => {
                if !equal_scalars::<O>(a, b) {
                    return false;
                }
            }
            (NodeKind::Array, NodeKind::Array) => {
                let mut others = b.children(right);
                for item in a.children(left) {
                    let Some(other) = others.next() else {
                        return false;
                    };
                    pairs.push((item, other));
                }
                if others.next().is_some() {
                    return false;
                }
            }
            (NodeKind::Object, NodeKind::Object) => {
                let (members, others) = (a.members(left), b.members(right));
                if members.len() != others.len() {
                    return false;
                }
                for ((name, member), (other_name, other)) in members.into_iter().zip(others) {
                    if name != other_name {
                        return false;
                    }
                    pairs.push((member, other));
                }
            }
            _ => return false,
        }
    }
    true
}

/// The items of an array that were seen, found by a hash of their value. All are in one
/// table: 16 bytes for each place in it, and at most one place in four is empty when it is
/// full.
struct Seen<'a> {
    array: &'a [u8],
    /// The hash, and one more than where the item begins in the text of the array. Zeros
    /// where there is none. An item stands at the place that its hash says or at the next
    /// one that was free.
    slots: Vec<[u64; 2]>,
    count: usize,
    /// Says where a hash is looked for, in another way each time. The hash itself is known
    /// to whoever writes the file: texts could be chosen that are all looked for at the same
    /// places. Nothing that is counted depends on it.
    keys: RandomState,
}

#[cfg(test)]
thread_local! {
    /// How many lists of items this thread has made, how many entries were put into them,
    /// and how many places the largest one had.
    static HELD: std::cell::Cell<[usize; 3]> = const { std::cell::Cell::new([0; 3]) };
    /// How many places of its tables this thread has gone over in search of an item or of a
    /// free place.
    static PASSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many items it has looked at once more, because there are large doubles.
    static AGAIN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The places of the first table, and how many items must be there before the length of an
/// array is taken from them.
const SLOTS_FIRST: usize = 16;
const KNOWN_FROM: usize = 1_024;

/// So many places of a table are moved to a larger one between two looks at the signal.
const MOVED_AT_ONCE: usize = 4_096;

impl<'a> Seen<'a> {
    fn new(array: &'a [u8]) -> Self {
        Self {
            array,
            slots: Vec::new(),
            count: 0,
            keys: RandomState::new(),
        }
    }

    /// Adds the item at a place, unless an equal one is there: then it says so. `None` when
    /// the search shall stop: nothing is added then.
    fn has_equal<O: Outside>(
        &mut self,
        hash: u64,
        place: usize,
        json: &[u8],
        watch: &Watch<'_>,
    ) -> Option<bool> {
        if self.count >= self.slots.len() / 4 * 3 {
            self.grow(place, watch)?;
        }
        let mut at = self.home(hash);
        while self.slots[at][1] != 0 {
            let [other, begin] = self.slots[at];
            if other == hash {
                if !watch.go_on(1) {
                    return None;
                }
                let other = value_at(self.array, to_place(begin - 1));
                if equal_json::<O>(json, other, watch) {
                    return Some(true);
                }
            }
            at = self.after(at);
        }
        self.slots[at] = [hash, place as u64 + 1];
        self.count += 1;
        #[cfg(test)]
        HELD.with(|held| held.set([held.get()[0], held.get()[1] + 1, held.get()[2]]));
        Some(false)
    }

    /// Where an item with this hash is looked for first.
    fn home(&self, hash: u64) -> usize {
        // The upper half of the product, which is below the length.
        let home = (u128::from(self.keys.hash_one(hash)) * self.slots.len() as u128) >> 64;
        usize::try_from(home).unwrap_or_default()
    }

    fn after(&self, at: usize) -> usize {
        #[cfg(test)]
        PASSED.set(PASSED.get() + 1);
        if at + 1 == self.slots.len() {
            0
        } else {
            at + 1
        }
    }

    /// Makes a larger table. `place` is how far the array was read: a large table gets no
    /// more places than are needed when the items to come are as long as those before.
    /// `None` when the search shall stop: some items are missing then.
    fn grow(&mut self, place: usize, watch: &Watch<'_>) -> Option<()> {
        let mut slots = (self.slots.len() * 2).max(SLOTS_FIRST);
        if self.count >= KNOWN_FROM {
            let all = self.count as u128 * self.array.len() as u128 / place.max(1) as u128;
            // A little more, because they are never all of one length.
            let all = usize::try_from(all).unwrap_or(usize::MAX);
            let expected = all.saturating_add(all / 16) / 3 * 4 + 4;
            // Not at once: the first items can be the shortest ones, as in a list of numbers.
            slots = expected.clamp(self.slots.len() / 2 * 3, self.slots.len() * 4);
        }
        #[cfg(test)]
        HELD.with(|held| held.set([held.get()[0] + 1, held.get()[1], held.get()[2].max(slots)]));
        let old = std::mem::replace(&mut self.slots, vec![[0; 2]; slots]);
        // From a free place on: so those with one hash keep their order, also where they
        // go on at the first place, and are always compared in the order of the array.
        let free = old.iter().position(|slot| slot[1] == 0).unwrap_or(0);
        let (end, begin) = old.split_at(free);
        for some in [begin, end]
            .iter()
            .flat_map(|part| part.chunks(MOVED_AT_ONCE))
        {
            if is_stopped(watch) {
                return None;
            }
            for slot in some.iter().filter(|slot| slot[1] != 0) {
                let mut at = self.home(slot[0]);
                while self.slots[at][1] != 0 {
                    at = self.after(at);
                }
                self.slots[at] = *slot;
            }
        }
        Some(())
    }
}

/// Whether a search shall end without an answer. It is no work, and counts none.
fn is_stopped(watch: &Watch<'_>) -> bool {
    watch.cancel().is_cancelled() || watch.is_spent()
}

/// It was the place in a text in memory.
fn to_place(place: u64) -> usize {
    usize::try_from(place).unwrap_or(usize::MAX)
}

/// The value that begins at a place of a valid JSON text.
fn value_at(text: &[u8], place: usize) -> &[u8] {
    let text = &text[place..];
    let (mut at, mut depth) = (0, 0_usize);
    while let Some(byte) = text.get(at) {
        match byte {
            b'"' => at += string_length(&text[at..]),
            b'[' | b'{' => {
                depth += 1;
                at += 1;
            }
            b']' | b'}' => {
                depth = depth.saturating_sub(1);
                at += 1;
            }
            _ if depth > 0 => {
                at += 1;
                continue;
            }
            _ => {
                let ends = |byte: &u8| b" \t\n\r,]}".contains(byte);
                at += text[at..].iter().position(ends).unwrap_or(text.len() - at);
            }
        }
        if depth == 0 {
            break;
        }
    }
    text.get(..at).unwrap_or(text)
}

/// Whether no two items of an array are equal. The answer is wrong when the signal is set
/// or the units are used up meanwhile, and it comes at once then.
pub(super) fn is_unique<O: Outside>(array: &Val<'_>, watch: &Watch<'_>) -> bool {
    let Some((ValueKind::Array, array)) = array.json() else {
        return false;
    };
    // Equal values have the same hash, so only items with the same hash are
    // compared.
    let mut seen = Seen::new(array);
    // An item with a double that can equal several large integers can be equal to
    // an item with another hash. Such items are compared by the rounded values.
    let mut doubles: Vec<(u64, usize)> = Vec::new();
    let rounded = |json| hash::<O>(json, watch, &mut Number::rounded_key);
    for item in O::children(array, watch) {
        let item = item.value.span.range();
        let (json, place) = (&array[item.clone()], item.start);
        let mut is_exact = true;
        let hash = hash::<O>(json, watch, &mut |number| {
            number.exact_key().unwrap_or_else(|| {
                is_exact = false;
                number.rounded_key()
            })
        });
        // The hash of an item that was not read to its end is that of many others.
        if is_stopped(watch) || seen.has_equal::<O>(hash, place, json, watch) != Some(false) {
            return false;
        }
        if !is_exact {
            // The hash comes when it is needed.
            doubles.push((0, place));
        }
    }
    drop(seen);
    if doubles.is_empty() {
        return true;
    }
    for (hash, place) in &mut doubles {
        if is_stopped(watch) {
            return false;
        }
        #[cfg(test)]
        AGAIN.set(AGAIN.get() + 1);
        *hash = rounded(value_at(array, *place));
    }
    doubles.sort_unstable();
    // To go through the array once more is no work of its own beside the hashes.
    let again = Watch::new(watch.cancel());
    O::children(array, &again).all(|item| {
        if is_stopped(watch) {
            return false;
        }
        #[cfg(test)]
        AGAIN.set(AGAIN.get() + 1);
        let item = item.value.span.range();
        let json = &array[item.clone()];
        let hash = rounded(json);
        let first = doubles.partition_point(|(other, _)| *other < hash);
        let alike = doubles[first..].iter();
        let alike = alike.take_while(|(other, _)| *other == hash && watch.go_on(1));
        let mut others = alike.filter(|(_, other)| *other != item.start);
        !others.any(|(_, other)| equal_json::<O>(json, value_at(array, *other), watch))
    })
}

/// A number that is the same for equal values, when `key` is the same for equal
/// numbers.
fn hash<O: Outside>(json: &[u8], watch: &Watch<'_>, key: &mut impl FnMut(Number) -> i128) -> u64 {
    /// An array or object that is not closed yet.
    enum Open<'a> {
        Array(DefaultHasher),
        Object(Vec<(Cow<'a, str>, u64)>),
    }
    let mut open = Vec::new();
    let mut keys = Vec::new();
    for piece in Pieces::new(json, watch) {
        let hash = match piece {
            Piece::Key(name) => {
                keys.push(O::decode(name));
                continue;
            }
            Piece::OpenArray => {
                open.push(Open::Array(DefaultHasher::new()));
                continue;
            }
            Piece::OpenObject => {
                open.push(Open::Object(Vec::new()));
                continue;
            }
            Piece::Scalar(json) => hash_scalar::<O>(json, key),
            Piece::Close => match open.pop() {
                Some(Open::Array(mut hasher)) => {
                    b'['.hash(&mut hasher);
                    hasher.finish()
                }
                Some(Open::Object(members)) => {
                    let mut hasher = DefaultHasher::new();
                    last_of_each(members.into_iter()).hash(&mut hasher);
                    b'{'.hash(&mut hasher);
                    hasher.finish()
                }
                None => 0,
            },
        };
        match open.last_mut() {
            Some(Open::Array(hasher)) => hash.hash(hasher),
            Some(Open::Object(members)) => members.push((keys.pop().unwrap_or_default(), hash)),
            None => return hash,
        }
    }
    0
}

fn hash_scalar<O: Outside>(json: &[u8], key: &mut impl FnMut(Number) -> i128) -> u64 {
    let mut hasher = DefaultHasher::new();
    match json[0] {
        b'"' => O::decode(json).hash(&mut hasher),
        b'-' | b'0'..=b'9' => key(number(json)).hash(&mut hasher),
        _ => json.hash(&mut hasher),
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::Cancel;
    use crate::cond::outside::Core;

    fn array(json: &str) -> Val<'_> {
        Val::Json(ValueKind::Array, json.as_bytes())
    }

    fn unique(json: &str) -> bool {
        is_unique::<Core>(&array(json), &Watch::new(&Cancel::new()))
    }

    fn numbers(count: usize) -> String {
        let numbers: Vec<_> = (0..count).map(|at| (at * 7).to_string()).collect();
        format!("[{}]", numbers.join(","))
    }

    /// [`is_unique`] as it was with a list for each hash.
    fn is_unique_before<O: Outside>(array: &Val<'_>, watch: &Watch<'_>) -> bool {
        let Some(items) = array.items::<O>(watch) else {
            return false;
        };
        // Equal values have the same hash, so only items with the same hash are
        // compared.
        let mut seen: HashMap<u64, Vec<&[u8]>> = HashMap::new();
        let mut rounded = Vec::new();
        let mut all = Vec::new();
        for item in items {
            let Val::Json(_, json) = item else {
                continue;
            };
            let mut is_exact = true;
            let hash = hash::<O>(json, watch, &mut |number| {
                number.exact_key().unwrap_or_else(|| {
                    is_exact = false;
                    number.rounded_key()
                })
            });
            let alike = seen.entry(hash).or_default();
            let mut others = alike.iter().take_while(|_| watch.go_on(1));
            if others.any(|other| equal_json::<O>(json, other, watch)) {
                return false;
            }
            alike.push(json);
            if !is_exact {
                rounded.push(all.len());
            }
            all.push(json);
        }
        // An item with a double that can equal several large integers can be equal to
        // an item with another hash. Such items are compared by the rounded values.
        let hash = |at: usize| hash::<O>(all[at], watch, &mut Number::rounded_key);
        let mut doubles: HashMap<u64, Vec<usize>> = HashMap::new();
        for &at in &rounded {
            doubles.entry(hash(at)).or_default().push(at);
        }
        doubles.is_empty()
            || (0..all.len()).all(|at| {
                let alike = doubles.get(&hash(at)).map_or(&[][..], Vec::as_slice);
                let others = alike.iter().take_while(|_| watch.go_on(1));
                let mut others = others.filter(|&&other| other != at);
                !others.any(|&other| equal_json::<O>(all[at], all[other], watch))
            })
    }

    fn json(json: &str) -> Val<'_> {
        Val::Json(
            kind_of(json.as_bytes()).expect("it is a value"),
            json.as_bytes(),
        )
    }

    /// A text without an escape gives a value inside of the record, any other one a value
    /// with a text of its own. Both are the same value.
    #[test]
    fn the_value_of_a_text() {
        let cancel = Cancel::new();
        let watch = Watch::new(&cancel);
        for (literal, value) in [
            (r#"" [1, [2 , 3], {} ] ""#, Some("[1, [2 , 3], {} ]")),
            (
                r#""\n[1,\"a,]\",[2],{\"b\":[]} ]\t""#,
                Some(r#"[1,"a,]",[2],{"b":[]} ]"#),
            ),
            (r#""\u0035""#, Some("5")),
            (r#""\"\\n\"""#, Some(r#""\n""#)),
            (r#""[1""#, None),
            (r#""{a:1}""#, None),
            (r#""1 2""#, None),
            (r#""""#, None),
            ("5", None),
        ] {
            let found = json(literal).parsed::<Core>(&watch);
            let bytes = found.json().map(|(_, json)| json);
            assert_eq!(bytes, value.map(str::as_bytes), "{literal}");
            let Some(value) = value.map(json) else {
                continue;
            };
            assert_eq!(found.kind(), value.kind());
            assert_eq!(matches!(found, Val::Made(..)), literal.contains('\\'));
            let read = |value: Val<'_>| format!("{:?}", value.read::<Core>(&watch));
            if value.items::<Core>(&watch).is_none() {
                assert_eq!(read(found), read(value));
                continue;
            }
            let items = |value: &Val<'_>| -> Vec<Vec<u8>> {
                let items = value.items::<Core>(&watch).expect("a list");
                items
                    .map(|item| item.json().expect("it has JSON").1.to_vec())
                    .collect()
            };
            assert_eq!(items(&found), items(&value), "{literal}");
        }
        // The items of a made list end with the signal.
        let list = format!(r#""\n[{}1]""#, "1,".repeat(9_999));
        let made = json(&list).parsed::<Core>(&watch);
        assert_eq!(made.items::<Core>(&watch).expect("a list").count(), 10_000);
        let watch = Watch::limited(&cancel, 100);
        assert_eq!(made.items::<Core>(&watch).expect("a list").count(), 100);
    }

    #[test]
    fn each_member_comes_once() {
        let cancel = Cancel::new();
        let watch = Watch::new(&cancel);
        let object = r#"{"a":1,"b":2,"\u0061":3,"c":4,"b":5,"a":6,"":7}"#;
        let found = members::<Core>(object.as_bytes(), &watch);
        let found: Vec<_> = found
            .map(|(name, value)| (name.into_owned(), &object[value.span.range()]))
            .collect();
        let expected = [("a", "6"), ("b", "5"), ("c", "4"), ("", "7")];
        assert_eq!(
            found,
            expected.map(|(name, value)| (name.to_owned(), value))
        );
        assert_eq!(members::<Core>(b"{ }", &watch).count(), 0);
    }

    #[test]
    fn unique_holds_little() {
        assert_eq!(size_of::<[u64; 2]>(), 16);
        let held = |json: &str, is_unique: bool| {
            HELD.set([0; 3]);
            assert_eq!(unique(json), is_unique);
            HELD.get()
        };
        let many = numbers(200_000);
        let [lists, entries, slots] = held(&many, true);
        assert_eq!(entries, 200_000);
        assert!(lists < 20, "{lists} lists");
        assert!((200_000..350_000).contains(&slots), "{slots} places");
        // Two that are equal at the beginning: nothing behind them is looked at.
        let twice = format!("[0,{}", &many[1..]);
        assert_eq!(held(&twice, false), [1, 1, SLOTS_FIRST]);
        // The last two.
        let end = format!("{},7]", &many[..many.len() - 1]);
        assert_eq!(held(&end, false)[1], 200_000);

        // The first ones are far longer than all others.
        let long = |at: usize| format!("\"{}{at}\"", "a".repeat(2_000));
        let long: Vec<_> = (0..2_000).map(long).collect();
        let mixed = format!("[{},{}", long.join(","), &many[1..]);
        let [lists, entries, slots] = held(&mixed, true);
        assert_eq!(entries, 202_000);
        assert!(lists < 25, "{lists} lists");
        assert!(slots < 450_000, "{slots} places");
    }

    #[test]
    fn unique_is_as_before() {
        // Many that are equal in another form, and those near 2^53, where a double can
        // equal several integers.
        const ITEMS: [&str; 34] = [
            "1",
            "1.0",
            "10e-1",
            "-0",
            "0",
            "1.5",
            "15e-1",
            "9007199254740992",
            "9007199254740993",
            "9007199254740992.0",
            "9007199254740993.5",
            "9007199254740994",
            "9.007199254740993e15",
            "1e400",
            "2e400",
            "-1e400",
            "18446744073709551615",
            "18446744073709551616",
            "18446744073709551614",
            "\"a\"",
            "\"\\u0061\"",
            "\"]\"",
            "\"\\\"\"",
            "\"\"",
            "null",
            "true",
            "false",
            "[]",
            "{}",
            "[1, [2]]",
            "[1,[2.0]]",
            "{\"a\":1,\"b\":[\"}\"]}",
            "{ \"b\": [\"}\"], \"a\": 1.0 }",
            "[9007199254740993.5]",
        ];
        let mut seed = 7_u64;
        let mut below = |count: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % count as u64).expect("it is small")
        };
        let mut found = [0, 0];
        for _ in 0..10_000 {
            let items: Vec<_> = (0..below(9)).map(|_| ITEMS[below(ITEMS.len())]).collect();
            let json = format!("[ {} ]", items.join([",", " , "][below(2)]));
            let watch = Cancel::new();
            let before = is_unique_before::<Core>(&array(&json), &Watch::new(&watch));
            assert_eq!(unique(&json), before, "{json}");
            found[usize::from(before)] += 1;
            // It costs the same, so no query reaches its limit that did not before.
            let units = units_of(&json, is_unique::<Core>);
            let units_before = units_of(&json, is_unique_before::<Core>);
            assert_eq!(units, units_before, "{json}");
        }
        assert!(found.iter().all(|count| *count > 2_000), "{found:?}");
        for other in ["{}", "1", "\"a\""] {
            let kind = [ValueKind::Object, ValueKind::Number, ValueKind::String];
            for kind in kind {
                let value = Val::Json(kind, other.as_bytes());
                assert!(!is_unique::<Core>(&value, &Watch::new(&Cancel::new())));
            }
        }
    }

    #[test]
    fn items_with_one_hash_are_compared() {
        let compared = |json: &str| {
            let cancel = Cancel::new();
            let watch = Watch::new(&cancel);
            let mut seen = Seen::new(json.as_bytes());
            Core::children(json.as_bytes(), &watch).any(|item| {
                let item = item.value.span.range();
                let equal = seen.has_equal::<Core>(5, item.start, &json.as_bytes()[item], &watch);
                equal.expect("nobody stops it")
            })
        };
        assert!(!compared("[1,2,3,\"1\",[1],{\"a\":1}]"));
        assert!(!compared(&numbers(100)));
        assert!(compared("[1,2,3,1.0]"));
        assert!(compared("[[1],2,3,[ 1 ]]"));
        assert!(compared("[{\"a\":[1,\"]\"]},2,{\"a\" : [1.0, \"]\"] }]"));
        assert!(compared("[\"a,\",2,\"\\u0061,\"]"));
    }

    /// The fewest units with which it comes to its end.
    fn units_of(json: &str, is_unique: fn(&Val<'_>, &Watch<'_>) -> bool) -> u64 {
        let cancel = Cancel::new();
        let is_enough = |units: u64| {
            let watch = Watch::limited(&cancel, units);
            is_unique(&array(json), &watch);
            !watch.is_spent()
        };
        let (mut few, mut enough) = (0, 1 << 16);
        assert!(is_enough(enough));
        while few + 1 < enough {
            let middle = u64::midpoint(few, enough);
            if is_enough(middle) {
                enough = middle;
            } else {
                few = middle;
            }
        }
        enough
    }

    #[test]
    fn unique_counts_each_item() {
        let units = |json: &str| units_of(json, is_unique::<Core>);
        for item in ["", ".5", "000000000000000.5"] {
            let list = |count: usize| {
                let items: Vec<_> = (1..=count).map(|at| format!("{at}{item}")).collect();
                format!("[{}]", items.join(","))
            };
            let (once, twice) = (units(&list(1_000)), units(&list(2_000)));
            assert!(once > 1_000, "{once}");
            // The first few of the last kind are exact, and cost less.
            assert!((2 * once).abs_diff(twice) < once / 50, "{once}, {twice}");
        }
        // The signal is asked meanwhile.
        super::super::watch::ASKED.set(0);
        let many = numbers(200_000);
        assert!(unique(&many));
        let asked = super::super::watch::ASKED.get();
        assert!(asked >= 200_000 / super::super::watch::UNITS, "{asked}");
    }

    /// What the search for equal items has gone over: entries, and places of the tables.
    fn work_of(search: impl FnOnce()) -> [usize; 2] {
        HELD.set([0; 3]);
        PASSED.set(0);
        search();
        [HELD.get()[1], PASSED.get()]
    }

    #[test]
    fn unique_ends_with_the_signal() {
        let units = super::super::watch::UNITS;
        let exact = numbers(50_000);
        let large: Vec<_> = (10..50_010)
            .map(|at| format!("{at}00000000000000.5"))
            .collect();
        let large = format!("[{}]", large.join(","));
        for json in [&exact, &large] {
            // It is set in the middle of the array, at the third question.
            let cancel = Cancel::new();
            super::super::watch::SET_AFTER.set(Some(3));
            let [entries, passed] = work_of(|| {
                is_unique::<Core>(&array(json), &Watch::new(&cancel));
            });
            super::super::watch::SET_AFTER.set(None);
            assert!(cancel.is_cancelled());
            assert!((1..4 * units).contains(&entries), "{entries} entries");
            assert!(passed < 20 * units, "{passed} places");

            // The same when the units are used up.
            let cancel = Cancel::new();
            let watch = Watch::limited(&cancel, 10_000);
            let [entries, passed] = work_of(|| {
                is_unique::<Core>(&array(json), &watch);
            });
            assert!(watch.is_spent());
            assert!((1..10_000).contains(&entries), "{entries} entries");
            assert!(passed < 50_000, "{passed} places");
        }
    }

    #[test]
    fn nothing_is_added_without_units() {
        let cancel = Cancel::new();
        // The units end within the first item, so its hash is no hash.
        let nested = format!("[{},1]", numbers(1_000));
        let watch = Watch::limited(&cancel, 100);
        let [entries, _] = work_of(|| {
            is_unique::<Core>(&array(&nested), &watch);
        });
        assert!(watch.is_spent() && is_stopped(&watch));
        assert_eq!(entries, 0);

        let watch = Watch::limited(&cancel, 0);
        assert!(!is_stopped(&watch), "nobody has asked for more yet");
        let mut seen = Seen::new(b"[1,2]");
        assert_eq!(seen.has_equal::<Core>(5, 1, b"1", &watch), Some(false));
        assert_eq!(seen.has_equal::<Core>(5, 3, b"2", &watch), None);
        assert_eq!(seen.count, 1);
    }

    /// The second time through an array with large doubles ends with the units, too.
    #[test]
    fn a_second_look_ends_with_the_units() {
        let items: Vec<_> = (100..3_100)
            .map(|at| format!("{at}00000000000000.5"))
            .collect();
        let json = format!("[{}]", items.join(","));
        let all = units_of(&json, is_unique::<Core>);
        let looked = |units: u64| {
            let cancel = Cancel::new();
            AGAIN.set(0);
            is_unique::<Core>(&array(&json), &Watch::limited(&cancel, units));
            AGAIN.get()
        };
        // Once for the hash of each, and once to compare it, for two units.
        assert_eq!(looked(all), 6_000);
        let part = looked(all - 2_000);
        assert!((4_900..5_100).contains(&part), "{part}");
        // In the middle of the hashes.
        let part = looked(all - 7_500);
        assert!((1_400..1_600).contains(&part), "{part}");
        assert_eq!(looked(all / 5), 0);
    }

    #[test]
    fn a_table_that_grows_can_be_stopped() {
        let json = numbers(1_000);
        let cancel = Cancel::new();
        let watch = Watch::new(&cancel);
        let mut seen = Seen::new(json.as_bytes());
        for place in scan_places(&json) {
            let item = value_at(json.as_bytes(), place);
            let hash = hash::<Core>(item, &watch, &mut Number::rounded_key);
            assert_eq!(
                seen.has_equal::<Core>(hash, place, item, &watch),
                Some(false)
            );
        }
        assert!(seen.grow(json.len(), &watch).is_some());
        assert_eq!(seen.slots.iter().filter(|slot| slot[1] != 0).count(), 1_000);
        cancel.cancel();
        assert!(seen.grow(json.len(), &watch).is_none());
    }

    /// Whoever writes a file knows how texts are hashed, and can choose them so that they
    /// are looked for at the same places.
    #[test]
    fn chosen_items_are_found_as_fast_as_others() {
        let cancel = Cancel::new();
        let watch = Watch::new(&cancel);
        let is_chosen = |text: &String| {
            hash::<Core>(text.as_bytes(), &watch, &mut Number::rounded_key) >> 59 == 0
        };
        let texts = (0..).map(|at| format!("\"{at}\"")).filter(is_chosen);
        let texts: Vec<_> = texts.take(4_000).collect();
        let json = format!("[{}]", texts.join(","));
        let [entries, passed] = work_of(|| assert!(unique(&json)));
        assert_eq!(entries, 4_000);
        // In five tables, one after the other.
        assert!(passed < 20 * entries, "{passed} places");
    }

    /// Items with one hash are compared in the order of the array, whatever the table does,
    /// so the steps are always the same ones.
    #[test]
    fn items_with_one_hash_keep_their_order() {
        let json = numbers(400);
        let places = scan_places(&json);
        for _ in 0..20 {
            let cancel = Cancel::new();
            let watch = Watch::new(&cancel);
            let mut seen = Seen::new(json.as_bytes());
            for place in &places {
                let item = value_at(json.as_bytes(), *place);
                assert_eq!(seen.has_equal::<Core>(5, *place, item, &watch), Some(false));
            }
            let free = seen.slots.iter().position(|slot| slot[1] == 0);
            let (end, begin) = seen.slots.split_at(free.expect("one is free"));
            let order: Vec<_> = begin
                .iter()
                .chain(end)
                .filter(|slot| slot[1] != 0)
                .collect();
            assert!(order.is_sorted_by_key(|slot| slot[1]));
        }
    }

    fn scan_places(json: &str) -> Vec<usize> {
        let cancel = Cancel::new();
        let watch = Watch::new(&cancel);
        let items = Core::children(json.as_bytes(), &watch);
        items.map(|item| item.value.span.range().start).collect()
    }
}
