//! Values while a record is tested.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use super::moment::moment;
use super::number::Number;
use super::outside::Outside;
use super::tree::Literal;
use super::watch::Watch;
use crate::kind::ValueKind;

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
    Text(Cow<'a, str>),
    Number(Number),
    Boolean(bool),
    Null,
    /// A date literal, in milliseconds since 1970.
    Moment(i64),
}

impl<'a> Val<'a> {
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
    pub(super) fn read<O: Outside>(self, watch: &Watch<'_>) -> Self {
        match self {
            Self::Json(ValueKind::String | ValueKind::Number, json) if !watch.scans(json) => {
                Self::Missing
            }
            Self::Json(ValueKind::String, json) => Self::Text(O::decode(json)),
            Self::Json(ValueKind::Number, json) => Self::Number(number(json)),
            Self::Json(ValueKind::Boolean, json) => Self::Boolean(json.starts_with(b"t")),
            Self::Json(ValueKind::Null, _) => Self::Null,
            other => other,
        }
    }

    /// The type of the value. `None` for what is missing. A date literal is no
    /// value of its own (Conditions reference, section 14.6).
    pub(crate) fn kind(&self) -> Option<ValueKind> {
        Some(match self {
            Self::Missing | Self::NoNumber | Self::Moment(_) => return None,
            Self::Json(kind, _) => *kind,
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
            Self::Json(ValueKind::Null, _) => false,
            Self::Json(ValueKind::Boolean, json) => json.starts_with(b"t"),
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
                Some(items.map(|item| Self::Json(item.value.kind, &json[item.value.span.range()])))
            }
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
        (Val::Json(_, a), Val::Json(_, b)) => equal_json::<O>(a, b, watch),
        _ => false,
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

/// Whether no two items of an array are equal.
pub(super) fn is_unique<O: Outside>(array: &Val<'_>, watch: &Watch<'_>) -> bool {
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
