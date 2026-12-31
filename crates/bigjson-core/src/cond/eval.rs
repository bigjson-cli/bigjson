//! Testing one record (Conditions reference, sections 5 to 11 and 14).

use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::cmp::Ordering;
use std::collections::HashSet;

use super::fan::{Change, Values, as_number, calculated, calculation, walk};
use super::lexer::{Arithmetic, Comparison, is_space};
use super::number::Number;
use super::outside::{Outside, PickedItems};
use super::program::{Each, Items, Logic, Operand, Program, Scope, Sought, Test, TestKind};
use super::search::Search;
use super::tree::{Function, ItemField, Kind, Literal, TextTest};
use super::value::{Shared, Val, compact, equal, is_unique, members, order};
use super::watch::Watch;
use super::{Content, MetaField, Subject, Tested};
use crate::cancel::Cancel;
use crate::error::Error;
use crate::formats::Format;
use crate::kind::ValueKind;
use crate::path::PathStep;
use crate::scan::Value;
use crate::truth::Truth;

/// Up to so many picked values are held on the stack.
const FEW: usize = 8;

/// Tests one record. `Cancelled` when the signal was set before the end.
pub(super) fn test<O: Outside>(
    program: &Program<O::Picker>,
    subject: &Subject<'_>,
    cancel: &Cancel,
) -> Result<Tested, Error> {
    let tested = test_with::<O>(program, *subject, &Watch::new(cancel));
    // What was left out because of the signal can have changed the result.
    if cancel.is_cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(tested)
    }
}

fn test_with<'a, O: Outside>(
    program: &'a Program<O::Picker>,
    subject: Subject<'a>,
    watch: &'a Watch<'a>,
) -> Tested {
    let Content::Text(text) = subject.content else {
        return finish::<O>(program, subject, &[], None, watch);
    };
    if program
        .sought
        .iter()
        .any(|one| lacks(one, subject.key, text, watch))
    {
        return Tested {
            truth: Truth::False,
            valid: None,
        };
    }
    let paths = program.scope.paths.len();
    if paths == 0 {
        let valid = program.checks.then(|| O::is_json(text, watch));
        return finish::<O>(program, subject, &[], valid, watch);
    }
    let mut few = [None; FEW];
    let mut many;
    let found = if paths <= FEW {
        &mut few[..paths]
    } else {
        many = vec![None; paths];
        &mut many[..]
    };
    let valid = O::pick(&program.scope.picker, text, found, watch);
    finish::<O>(program, subject, found, Some(valid), watch)
}

/// Whether a record surely has no match of a search in one value, found without reading it as
/// JSON: it is another member, or its text is nowhere.
fn lacks(sought: &Sought, key: Option<&str>, text: &[u8], watch: &Watch<'_>) -> bool {
    if is_other_member(sought.key.as_deref(), key) {
        return true;
    }
    // With an escape, it can be there and look different.
    memchr::memchr(b'\\', text).is_none()
        && watch.scans(text)
        && !sought
            .search
            .is_match(&String::from_utf8_lossy(text), watch)
}

/// Whether a search is for the members with another key than this one.
fn is_other_member(wanted: Option<&str>, key: Option<&str>) -> bool {
    wanted.is_some_and(|wanted| key != Some(wanted))
}

/// Tests a record whose text was read as far as the condition needs it.
fn finish<'a, O: Outside>(
    program: &'a Program<O::Picker>,
    subject: Subject<'a>,
    found: &[Option<Value>],
    valid: Option<bool>,
    watch: &'a Watch<'a>,
) -> Tested {
    let (text, bytes) = match subject.content {
        Content::TooLarge { bytes } => (None, bytes),
        Content::Text(text) => (Some(text), text.len() as u64),
    };
    let record = Record {
        subject,
        text,
        bytes,
        valid: valid.unwrap_or(false),
        held: &Held::default(),
        start: Start {
            paths: &program.scope.paths,
            found: Found::In(text.unwrap_or_default(), found),
            item: None,
        },
        names: &[],
        watch,
    };
    Tested {
        truth: record.place().logic::<O>(&program.logic),
        valid,
    }
}

/// A record of which only what one test reads is known.
pub(super) struct Known<'r, 'a> {
    /// Those of [`Scope::paths`](super::program::Scope::paths).
    pub(super) paths: &'a [Vec<PathStep>],
    /// What each of them leads to.
    pub(super) values: &'r [Val<'a>],
    pub(super) valid: bool,
    pub(super) bytes: u64,
    pub(super) number: Option<u64>,
    pub(super) held: &'r Held<'a>,
}

/// Tests one part of a condition on such a record. The caller sees to it that the
/// part reads neither the text of the record nor its key, as a search does, and no path when
/// the record is not valid. `None` when the signal was set.
pub(super) fn test_known<'a, O: Outside>(
    test: &'a Test<O::Picker>,
    known: &Known<'_, 'a>,
    watch: &'a Watch<'a>,
) -> Option<bool> {
    let record = Record {
        subject: Subject {
            content: Content::Text(&[]),
            number: known.number,
            key: None,
        },
        text: Some(&[]),
        bytes: known.bytes,
        valid: known.valid,
        held: known.held,
        start: Start {
            paths: known.paths,
            found: Found::Values(known.values),
            item: None,
        },
        names: &[],
        watch,
    };
    match record.place().test::<O>(test) {
        Truth::True => Some(true),
        Truth::False => Some(false),
        Truth::Unknown => None,
    }
}

fn picked(text: &[u8], value: Option<Value>) -> Val<'_> {
    value.map_or(Val::Missing, |value| {
        Val::Json(value.kind, &text[value.span.range()])
    })
}

/// What a condition of a query looks at, once for all the values that it is asked of.
pub(super) struct Surrounding<'r, 't, P> {
    pub(super) program: &'t Program<P>,
    /// It is a valid one.
    pub(super) subject: Subject<'t>,
    /// One value for each path of [`Program::scope`].
    pub(super) found: &'r [Val<'t>],
    /// The same for [`Program::names`].
    pub(super) names: &'r [Val<'t>],
    pub(super) watch: &'t Watch<'t>,
    pub(super) held: Held<'t>,
}

impl<'t, P> Surrounding<'_, 't, P> {
    /// Whether the condition is true. `value` is what its `.` is, and its place in a list.
    /// `None`: it is the record.
    pub(super) fn is_true<'a, O: Outside<Picker = P>>(
        &self,
        value: Option<(&'a Val<'a>, Option<u64>)>,
    ) -> bool
    where
        't: 'a,
    {
        let text = match self.subject.content {
            Content::Text(text) => text,
            Content::TooLarge { .. } => &[],
        };
        let record = Record {
            subject: self.subject,
            text: Some(text),
            bytes: text.len() as u64,
            valid: true,
            held: &self.held,
            start: Start {
                paths: &self.program.scope.paths,
                found: Found::Values(self.found),
                item: None,
            },
            names: self.names,
            watch: self.watch,
        };
        let logic = &self.program.logic;
        let (Some((value, index)), Some(scope)) = (value, &self.program.value) else {
            return record.place().logic::<O>(logic).is_true();
        };
        let mut picked = Vec::new();
        let start = Start {
            paths: &scope.paths,
            found: pick_in::<O>(scope, value, &mut picked, self.watch),
            item: Some(Item {
                value,
                index,
                name: None,
            }),
        };
        let place = Place {
            record: &record,
            start: &start,
        };
        place.logic::<O>(logic).is_true()
    }
}

/// What the paths of a scope lead to in an item. `picked` is where the places are kept.
fn pick_in<'r, 'a, O: Outside>(
    scope: &Scope<O::Picker>,
    item: &'a Val<'_>,
    picked: &'r mut Vec<Option<Value>>,
    watch: &Watch<'_>,
) -> Found<'r, 'a> {
    match item.json() {
        Some((ValueKind::Array | ValueKind::Object, json))
            if scope.paths.iter().any(|path| !path.is_empty()) =>
        {
            picked.clear();
            picked.resize(scope.paths.len(), None);
            O::pick(&scope.picker, json, picked, watch);
            Found::In(json, picked)
        }
        _ => Found::Item,
    }
}

/// The record that is tested. `'t` is as long as its text is there; what is made while it
/// is tested lives shorter.
struct Record<'r, 'a> {
    subject: Subject<'a>,
    /// `None` when it is too large.
    text: Option<&'a [u8]>,
    bytes: u64,
    /// False also when nothing asked for it.
    valid: bool,
    held: &'r Held<'a>,
    /// Where the paths begin that begin at the record.
    start: Start<'r, 'a>,
    /// What the paths of [`Program::names`] lead to.
    names: &'r [Val<'a>],
    watch: &'a Watch<'a>,
}

impl<'a> Record<'_, 'a> {
    /// Where the condition itself is tested.
    fn place(&self) -> Place<'_, 'a, 'a> {
        Place {
            record: self,
            start: &self.start,
        }
    }

    fn readable(&self) -> &Cow<'a, str> {
        let text = || String::from_utf8_lossy(self.text.unwrap_or_default());
        self.held.readable.get_or_init(text)
    }

    fn meta(&self, field: MetaField) -> Val<'a> {
        let count = |count| Val::Number(Number::count(count));
        match field {
            MetaField::Line => self.subject.number.map_or(Val::Missing, count),
            MetaField::Bytes => count(self.bytes),
            MetaField::Valid => Val::Boolean(self.valid),
            MetaField::Raw if self.is_worked_on() => Val::Text(self.readable().clone()),
            MetaField::Raw => Val::Missing,
            MetaField::Key => {
                let key = self.subject.key.map(Cow::Borrowed);
                key.map_or(Val::Missing, Val::Text)
            }
        }
    }

    /// The value of `json`. Calls inside of each other can ask for the same text of the
    /// record, up to the limit of nesting, so a copy that somebody still has is used again.
    fn parsed<'v, O: Outside>(&self, text: Val<'v>) -> Val<'v>
    where
        'a: 'v,
    {
        let place = match &text {
            // A text that was made can give its place to another one.
            Val::Json(_, json) => {
                let record = self.text.unwrap_or_default().as_ptr_range();
                let place = json.as_ptr();
                record.contains(&place).then_some(place)
            }
            _ => None,
        };
        let mut made = self.held.made.get_or_init(Box::default).borrow_mut();
        made.retain(|(_, value)| value.is_there());
        let mut known = made.iter();
        let known = known.find(|(other, _)| Some(*other) == place);
        if let Some(value) = known.and_then(|(_, value)| value.get()) {
            return value;
        }
        let value = text.parsed::<O>(self.watch);
        if let (Some(place), Some(shared)) = (place, value.shared()) {
            made.push((place, shared));
        }
        value
    }

    /// Notes that the whole text is about to be gone through, and says whether to
    /// do it.
    fn is_worked_on(&self) -> bool {
        self.watch.scans(self.text.unwrap_or_default())
    }

    /// Whether the text holds `needle`. A text that is valid UTF-8 is found in
    /// the bytes as it is found in the readable text; only U+FFFD itself can be
    /// there without being in the bytes.
    fn contains(&self, needle: &memchr::memmem::Finder<'_>) -> bool {
        let found = |text: &[u8]| needle.find(text).is_some();
        let replaced = "\u{fffd}".as_bytes();
        self.is_worked_on()
            && (found(self.text.unwrap_or_default())
                || (memchr::memmem::find(needle.needle(), replaced).is_some()
                    && found(self.readable().as_bytes())))
    }
}

/// What is made of the text of a record when it is needed, and then used again.
#[derive(Default)]
pub(super) struct Held<'a> {
    /// The text, with U+FFFD for what is not UTF-8.
    readable: OnceCell<Cow<'a, str>>,
    /// What `json` has made of texts inside of it, by the place of each.
    made: OnceCell<Box<MadeValues>>,
}

type MadeValues = RefCell<Vec<(*const u8, Shared)>>;

/// Where a part of a condition is tested. It is on the stack at each level of
/// nesting, so it is small.
#[derive(Clone, Copy)]
struct Place<'r, 't, 'a> {
    record: &'r Record<'r, 't>,
    start: &'r Start<'r, 'a>,
}

/// Where paths start: at the record, or at an item.
struct Start<'r, 'a> {
    /// Those of [`Scope::paths`](super::program::Scope::paths).
    paths: &'a [Vec<PathStep>],
    found: Found<'r, 'a>,
    /// The item, inside of a call that goes over items.
    item: Option<Item<'r, 'a>>,
}

/// An item, and what is known of it beside its value.
#[derive(Clone, Copy)]
struct Item<'r, 'a> {
    value: &'r Val<'a>,
    /// `$index`.
    index: Option<u64>,
    /// `$name`.
    name: Option<&'r str>,
}

/// What the paths lead to.
enum Found<'r, 'a> {
    /// The places in this text, one for each path.
    In(&'a [u8], &'r [Option<Value>]),
    /// The values themselves, one for each path.
    Values(&'r [Val<'a>]),
    /// The item holds no other values, or no path has a step. So a path leads to
    /// the item itself or to nothing.
    Item,
}

impl<'a> Start<'_, 'a> {
    /// What the path at this place leads to.
    #[inline]
    fn value(&self, path: usize) -> Val<'a> {
        match (&self.found, self.item) {
            (Found::In(text, found), _) => picked(text, found[path]),
            (Found::Values(values), _) => values[path].clone(),
            (Found::Item, Some(item))
                if self.paths[path].is_empty() || matches!(item.value, Val::NoNumber) =>
            {
                item.value.clone()
            }
            (Found::Item, _) => Val::Missing,
        }
    }
}

impl<'t: 'a, 'a> Place<'_, 't, 'a> {
    fn watch(self) -> &'a Watch<'a> {
        self.record.watch
    }

    fn logic<O: Outside>(self, logic: &'a Logic<O::Picker>) -> Truth {
        match logic {
            Logic::Test(test) => self.test::<O>(test),
            Logic::Not(inner) => !self.logic::<O>(inner),
            Logic::Rest(inner) => (!self.logic::<O>(inner).is_true()).into(),
            Logic::Any(parts) => self.join::<O>(parts, Truth::False, Truth::or),
            Logic::All(parts) => self.join::<O>(parts, Truth::True, Truth::and),
        }
    }

    /// Joins the results until one decides: true for `or`, false for `and`.
    fn join<O: Outside>(
        self,
        parts: &'a [Logic<O::Picker>],
        start: Truth,
        join: fn(Truth, Truth) -> Truth,
    ) -> Truth {
        let mut joined = start;
        for part in parts {
            joined = join(joined, self.logic::<O>(part));
            if joined == !start {
                break;
            }
        }
        joined
    }

    fn test<O: Outside>(self, test: &'a Test<O::Picker>) -> Truth {
        if !self.watch().go_on(1) {
            return Truth::Unknown;
        }
        // Of a record that is too large only its place and its size are known.
        let is_large = self.record.text.is_none();
        let unknown = test.uses.is_some_and(|uses| {
            uses.path && !self.record.valid || is_large && (uses.content || !uses.place)
        });
        if let TestKind::Seen(search) = &test.kind
            && self.sees_key(search)
        {
            // Whatever the value is, and also when it is not there.
            Truth::True
        } else if let TestKind::SeenIn { key, .. } = &test.kind
            && is_other_member(key.as_deref(), self.record.subject.key)
        {
            Truth::False
        } else if unknown {
            Truth::Unknown
        } else {
            self.known::<O>(&test.kind).into()
        }
    }

    /// Calls of `any`, `all` and `count` lead back here, up to the limit of
    /// nesting. So each kind has a function of its own: together their values
    /// would need much more of the stack for each level.
    fn known<O: Outside>(self, test: &'a TestKind<O::Picker>) -> bool {
        match test {
            TestKind::Compare(comparison, left, right) => {
                self.is_pair::<O>(left, right, |left, right| {
                    compare::<O>(*comparison, left, right, self.watch())
                })
            }
            TestKind::Text(test, left, right) => self.is_pair::<O>(left, right, |left, right| {
                test_text::<O>(*test, left, right, self.watch())
            }),
            TestKind::In {
                value,
                negated,
                list,
            } => self.is_in::<O>(value, *negated, list),
            TestKind::Matches(value, search) => {
                self.read::<O>(value).some::<O>(self.watch(), |value| {
                    matches!(value, Val::Text(text)
                        if self.watch().scans(text.as_bytes()) && search.is_match(text, self.watch()))
                })
            }
            TestKind::Is {
                value,
                negated,
                kind,
            } => self.operand::<O>(value).some::<O>(self.watch(), |value| {
                !matches!(value, Val::NoNumber)
                    && is_kind::<O>(value, *kind, self.watch()) != *negated
            }),
            TestKind::Search(needle) => self.finds::<O>(needle),
            TestKind::SearchPattern(search) => self.finds_pattern::<O>(search),
            TestKind::Seen(search) => self.sees(search),
            TestKind::SeenIn { value, search, .. } => self.sees_in::<O>(value, search),
            TestKind::Bare(value) => self
                .operand::<O>(value)
                .some::<O>(self.watch(), Val::is_true),
        }
    }

    fn is_pair<O: Outside>(
        self,
        left: &'a Operand<O::Picker>,
        right: &'a Operand<O::Picker>,
        test: impl Fn(&Val<'a>, &Val<'a>) -> bool,
    ) -> bool {
        // A side can hold further tests. The other one is only worked out after it, because
        // that can copy a text as large as the record.
        let (left, right) = if left.holds_a_test() {
            let left = self.operand::<O>(left);
            (left, self.operand::<O>(right))
        } else {
            let right = self.operand::<O>(right);
            (self.operand::<O>(left), right)
        };
        let read = |values: Values<'a>| values.map(self.watch(), read::<O>);
        let (left, right) = (read(left), read(right));
        left.some_pair::<O>(&right, self.watch(), test)
    }

    fn is_in<O: Outside>(
        self,
        value: &'a Operand<O::Picker>,
        negated: bool,
        list: &'a [Literal],
    ) -> bool {
        let (value, watch) = (self.read::<O>(value), self.watch());
        let listed = |value: &Val<'a>| {
            let mut list = list.iter().map(Val::literal);
            watch.go_on(list.len()) && list.any(|literal| equal::<O>(value, &literal, watch))
        };
        if negated {
            // No value may be in the list, and a test on "no number" is false.
            !value.some::<O>(watch, |value| {
                matches!(value, Val::NoNumber) || listed(value)
            })
        } else {
            value.some::<O>(watch, listed)
        }
    }

    fn finds<O: Outside>(self, needle: &memchr::memmem::Finder<'_>) -> bool {
        match self.start.item {
            None => self.record.contains(needle),
            Some(item) => item_text::<O>(item.value, self.watch())
                .is_some_and(|text| needle.find(text.as_bytes()).is_some()),
        }
    }

    fn finds_pattern<O: Outside>(self, search: &Search) -> bool {
        match self.start.item {
            None => {
                self.record.is_worked_on() && search.is_match(self.record.readable(), self.watch())
            }
            Some(item) => item_text::<O>(item.value, self.watch())
                .is_some_and(|text| search.is_match(&text, self.watch())),
        }
    }

    /// The search of the page in the key of a member, as `$key` has it.
    fn sees_key(self, search: &Search) -> bool {
        self.record.subject.key.is_some_and(|key| {
            self.watch().scans(key.as_bytes()) && search.is_match(key, self.watch())
        })
    }

    /// The search of the page: in the text as it is written, and with its escapes read. The
    /// key was looked at [before](Self::sees_key).
    fn sees(self, search: &Search) -> bool {
        if !self.record.is_worked_on() {
            return false;
        }
        is_seen(search, self.record.readable(), self.watch())
    }

    /// The search of the page in what a path leads to: in one of the values, by itself.
    #[inline(never)]
    fn sees_in<O: Outside>(self, value: &'a Operand<O::Picker>, search: &Search) -> bool {
        let (values, watch) = (self.operand::<O>(value), self.watch());
        values.some::<O>(watch, |value| {
            // What a path leads to is JSON, or nothing.
            value.json().is_some_and(|(_, json)| {
                watch.scans(json) && is_seen(search, &String::from_utf8_lossy(json), watch)
            })
        })
    }

    /// The value of an operand, read from its JSON.
    fn read<O: Outside>(self, operand: &'a Operand<O::Picker>) -> Values<'a> {
        self.operand::<O>(operand).map(self.watch(), read::<O>)
    }

    fn operand<O: Outside>(self, operand: &'a Operand<O::Picker>) -> Values<'a> {
        Values::One(match operand {
            Operand::Literal(literal) => Val::literal(literal),
            Operand::Missing => Val::Missing,
            Operand::Meta(field) => self.record.meta(*field),
            Operand::Path { start, rest } => {
                return walk::<O>(self.start.value(*start), rest, self.watch());
            }
            Operand::Item(field) => self.item_field(*field),
            Operand::OfRecord { start, rest } => {
                return walk::<O>(self.record.start.value(*start), rest, self.watch());
            }
            Operand::OfName { start, rest } => {
                let value = self.record.names.get(*start);
                let value = value.cloned().unwrap_or(Val::Missing);
                return walk::<O>(value, rest, self.watch());
            }
            Operand::Inside(value, steps) => {
                return self.operand::<O>(value).walk::<O>(steps, self.watch());
            }
            Operand::Call(function, value) => return self.call::<O>(*function, value),
            Operand::Items(items) => self.items::<O>(items),
            Operand::Calculation(first, others) => return self.calculate::<O>(first, others),
            Operand::Negative(value) => {
                return self.read::<O>(value).map(self.watch(), |value, _| {
                    calculated(as_number(&value).and_then(Number::negative))
                });
            }
            Operand::Logic(logic) => Val::Boolean(self.logic::<O>(logic).is_true()),
        })
    }

    fn item_field(self, field: ItemField) -> Val<'a> {
        let Some(item) = self.start.item else {
            return Val::Missing;
        };
        match field {
            ItemField::Index => {
                let count = |index| Val::Number(Number::count(index));
                item.index.map_or(Val::Missing, count)
            }
            ItemField::Name => {
                let text = |name: &str| Val::Text(Cow::Owned(name.to_owned()));
                item.name.map_or(Val::Missing, text)
            }
        }
    }

    /// The operands are read before anything is calculated, so that less is on
    /// the stack while they are. Only the number of each is kept: a text can be a
    /// copy as large as the record.
    fn calculate<O: Outside>(
        self,
        first: &'a Operand<O::Picker>,
        others: &'a [(Arithmetic, Operand<O::Picker>)],
    ) -> Values<'a> {
        let number = |operand| match self.read::<O>(operand) {
            Values::One(value) => Values::One(calculated(as_number(&value))),
            // A fan makes its values when they are asked for.
            fan => fan,
        };
        let first = number(first);
        let mut values = Vec::with_capacity(others.len());
        for (operator, other) in others {
            values.push((*operator, number(other)));
        }
        calculation(first, values.into_iter())
    }

    fn call<O: Outside>(self, function: Function, value: &'a Operand<O::Picker>) -> Values<'a> {
        let (values, watch) = (self.operand::<O>(value), self.watch());
        let values = match values {
            Values::One(text) if function == Function::Json => {
                return Values::One(self.record.parsed::<O>(text));
            }
            values => values,
        };
        let is_present = |value: &Val<'a>| !matches!(value, Val::Missing | Val::NoNumber);
        let is_there = |value: &Val<'a>| !matches!(value, Val::Missing);
        // "No number" goes through every function.
        let change: Change<'a> = match function {
            Function::Exists => {
                return Values::One(Val::Boolean(values.some::<O>(watch, is_present)));
            }
            Function::Missing => {
                return Values::One(Val::Boolean(!values.some::<O>(watch, is_there)));
            }
            Function::Len => |value, watch| length::<O>(value, watch),
            Function::Type => |value, _| match value {
                Val::NoNumber => value,
                value => Val::Text(Cow::Borrowed(
                    value.kind().map_or("missing", ValueKind::name),
                )),
            },
            Function::Lower => |value, watch| change_text::<O>(value, watch, str::to_lowercase),
            Function::Upper => |value, watch| change_text::<O>(value, watch, str::to_uppercase),
            Function::Number => |value, watch| to_number::<O>(value, watch),
            Function::Text => |value, watch| to_text::<O>(value, watch),
            Function::Json => |value, watch| value.parsed::<O>(watch),
            Function::Any | Function::All | Function::Count | Function::Sum => |_, _| Val::Missing,
        };
        values.map(watch, change)
    }

    /// `any`, `all`, `count` and `sum`.
    fn items<O: Outside>(self, items: &'a Items<O::Picker>) -> Val<'a> {
        let values = self.operand::<O>(&items.array);
        let single = match &values {
            Values::One(value) => value,
            // The values of `path[*]` are the items of the array.
            Values::Items { array, rest: [] } => array,
            fan => return self.go_over_fan::<O>(items, fan),
        };
        match single {
            Val::Json(ValueKind::Array, json) => self.go_over_array::<O>(items, json),
            Val::Json(ValueKind::Object, json) => self.go_over_object::<O>(items, json),
            // Its text is there until the end of this function, and no result holds it.
            Val::Made(ValueKind::Array, made) => self.go_over_array::<O>(items, made.bytes()),
            Val::Made(ValueKind::Object, made) => self.go_over_object::<O>(items, made.bytes()),
            Val::NoNumber => Val::NoNumber,
            _ => match items.function {
                Function::Count | Function::Sum => Val::Missing,
                _ => Val::Boolean(false),
            },
        }
    }

    /// Tests the items of an array while it is read, which happens once.
    fn go_over_array<O: Outside>(
        self,
        items: &'a Items<O::Picker>,
        array: &'a [u8],
    ) -> Val<'static> {
        let mut found = Vec::new();
        let mut values = O::items(&items.scope.picker, array, self.watch());
        let mut tally = Tally::new(items.function);
        // Each item, and the places for its fields.
        let work = 1 + items.scope.paths.len();
        let mut index = 0;
        while let Some(value) = values.next(&mut found) {
            let value = picked(array, Some(value));
            let item = Item {
                value: &value,
                index: Some(index),
                name: None,
            };
            self.item::<O>(items, item, Found::In(array, &found), &mut tally);
            if tally.is_decided() || !self.watch().go_on(work) {
                break;
            }
            index += 1;
        }
        tally.result()
    }

    /// The same with the values of an object.
    fn go_over_object<O: Outside>(
        self,
        items: &'a Items<O::Picker>,
        object: &'a [u8],
    ) -> Val<'static> {
        let mut found = Vec::new();
        let mut tally = Tally::new(items.function);
        let work = 1 + items.scope.paths.len();
        for ((name, value), index) in members::<O>(object, self.watch()).zip(0..) {
            let value = picked(object, Some(value));
            let item = Item {
                value: &value,
                index: Some(index),
                name: Some(&name),
            };
            let places = pick_in::<O>(&items.scope, &value, &mut found, self.watch());
            self.item::<O>(items, item, places, &mut tally);
            if tally.is_decided() || !self.watch().go_on(work) {
                break;
            }
        }
        tally.result()
    }

    /// The same with the values of any other fan.
    fn go_over_fan<O: Outside>(
        self,
        items: &'a Items<O::Picker>,
        fan: &Values<'a>,
    ) -> Val<'static> {
        let mut found = Vec::new();
        let mut tally = Tally::new(items.function);
        let work = 1 + items.scope.paths.len();
        for (value, index) in fan.iter::<O>(self.watch()).zip(0..) {
            let item = Item {
                value: &value,
                index: Some(index),
                name: None,
            };
            let places = pick_in::<O>(&items.scope, &value, &mut found, self.watch());
            self.item::<O>(items, item, places, &mut tally);
            if tally.is_decided() || !self.watch().go_on(work) {
                break;
            }
        }
        tally.result()
    }

    fn item<O: Outside>(
        self,
        items: &'a Items<O::Picker>,
        item: Item<'_, 'a>,
        found: Found<'_, 'a>,
        tally: &mut Tally,
    ) {
        let start = Start {
            paths: &items.scope.paths,
            found,
            item: Some(item),
        };
        let place = Place {
            record: self.record,
            start: &start,
        };
        match &items.each {
            Each::Test(logic) => tally.count(place.logic::<O>(logic).is_true()),
            Each::Add(value) => place.add::<O>(value, tally),
        }
    }

    fn add<O: Outside>(self, value: &'a Operand<O::Picker>, tally: &mut Tally) {
        // One that is no number decides, and the values behind it are not needed.
        self.read::<O>(value).some::<O>(self.watch(), |value| {
            tally.add(as_number(value));
            tally.is_decided()
        });
    }
}

/// What is known of the result of `any`, `all`, `count` or `sum` so far.
struct Tally {
    function: Function,
    passed: u64,
    failed: bool,
    /// `None` when one of the values was no number, or their sum is none.
    sum: Option<Number>,
}

impl Tally {
    fn new(function: Function) -> Self {
        Self {
            function,
            passed: 0,
            failed: false,
            sum: Some(Number::count(0)),
        }
    }

    /// Adds the result of an item.
    fn count(&mut self, passes: bool) {
        self.passed += u64::from(passes);
        self.failed |= !passes;
    }

    fn add(&mut self, number: Option<Number>) {
        let add = |sum: Number| sum.calculate(Arithmetic::Add, number?);
        self.sum = self.sum.and_then(add);
    }

    /// Whether the other items matter no more.
    fn is_decided(&self) -> bool {
        match self.function {
            Function::Any => self.passed > 0,
            Function::All => self.failed,
            Function::Sum => self.sum.is_none(),
            _ => false,
        }
    }

    fn result(&self) -> Val<'static> {
        match self.function {
            Function::Any => Val::Boolean(self.passed > 0),
            Function::All => Val::Boolean(!self.failed),
            Function::Sum => calculated(self.sum),
            _ => Val::Number(Number::count(self.passed)),
        }
    }
}

// ------------------------------------------------------- tests on single values

fn read<'a, O: Outside>(value: Val<'a>, watch: &'a Watch<'a>) -> Val<'a> {
    value.read::<O>(watch)
}

/// Both values have been read.
fn compare<O: Outside>(
    comparison: Comparison,
    a: &Val<'_>,
    b: &Val<'_>,
    watch: &Watch<'_>,
) -> bool {
    if matches!(a, Val::NoNumber) || matches!(b, Val::NoNumber) {
        return false;
    }
    let order = || order::<O>(a, b, watch);
    match comparison {
        Comparison::Equal => equal::<O>(a, b, watch),
        Comparison::NotEqual => !equal::<O>(a, b, watch),
        Comparison::Greater => order().is_some_and(Ordering::is_gt),
        Comparison::GreaterOrEqual => order().is_some_and(Ordering::is_ge),
        Comparison::Less => order().is_some_and(Ordering::is_lt),
        Comparison::LessOrEqual => order().is_some_and(Ordering::is_le),
    }
}

/// The search of the page in a text: as it is written, and with its escapes read.
fn is_seen(search: &Search, text: &str, watch: &Watch<'_>) -> bool {
    search.is_match(text, watch)
        || (memchr::memchr(b'\\', text.as_bytes()).is_some()
            && watch.scans(text.as_bytes())
            && search.is_match(&with_escapes_read(text), watch))
}

/// A text with every escape of JSON read, inside of strings or not, because the text need not
/// be JSON. Half of a surrogate pair is U+FFFD. Of a `\` before another character only that
/// character is left, and a `\u` without four digits stays as it is.
fn with_escapes_read(text: &str) -> String {
    let mut read = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = memchr::memchr(b'\\', rest.as_bytes()) {
        read.push_str(&rest[..at]);
        rest = &rest[at..];
        if unit(rest).is_some() {
            // All that touch, because two can be one character.
            let units = std::iter::from_fn(|| {
                let unit = unit(rest)?;
                rest = &rest[UNIT_BYTES..];
                Some(unit)
            });
            let characters = char::decode_utf16(units);
            read.extend(characters.map(|one| one.unwrap_or(char::REPLACEMENT_CHARACTER)));
            continue;
        }
        rest = &rest[1..];
        let character = match rest.chars().next() {
            None | Some('u') => {
                read.push('\\');
                continue;
            }
            Some(character) => character,
        };
        read.push(match character {
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            other => other,
        });
        rest = &rest[character.len_utf8()..];
    }
    read.push_str(rest);
    read
}

/// The length of `\u00e9`.
const UNIT_BYTES: usize = 6;

/// The code unit of the escape at the start of a text.
fn unit(text: &str) -> Option<u16> {
    let digits = text.strip_prefix("\\u")?.get(..4)?;
    let are_digits = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    are_digits.then(|| u16::from_str_radix(digits, 16).ok())?
}

/// Both values have been read.
fn test_text<'a, O: Outside>(
    test: TextTest,
    a: &Val<'a>,
    b: &Val<'a>,
    watch: &'a Watch<'a>,
) -> bool {
    if test == TextTest::Contains
        && let Some(mut items) = a.items::<O>(watch)
    {
        return items.any(|item| equal::<O>(&item.read::<O>(watch), b, watch));
    }
    let (Val::Text(a), Val::Text(b)) = (a, b) else {
        return false;
    };
    // The other text is only gone through when it is changed, but it can be the
    // longer one then.
    let changed = test == TextTest::Icontains;
    if !watch.scans(a.as_bytes()) || (changed && !watch.scans(b.as_bytes())) {
        return false;
    }
    match test {
        TextTest::Contains => a.contains(&**b),
        TextTest::Icontains => a.to_lowercase().contains(&b.to_lowercase()),
        TextTest::Startswith => a.starts_with(&**b),
        TextTest::Endswith => a.ends_with(&**b),
    }
}

/// Whether a value is of a kind, as `is` tests it.
pub(super) fn is_kind<O: Outside>(value: &Val<'_>, kind: Kind, watch: &Watch<'_>) -> bool {
    let text = |test: &dyn Fn(&str) -> bool| match value.kind() {
        Some(ValueKind::String) => {
            matches!(value.clone().read::<O>(watch), Val::Text(text)
                if watch.scans(text.as_bytes()) && test(&text))
        }
        _ => false,
    };
    match kind {
        Kind::Type(kind) => value.kind() == Some(kind),
        Kind::Integer => {
            value.kind() == Some(ValueKind::Number)
                && matches!(value.clone().read::<O>(watch), Val::Number(number) if number.is_whole())
        }
        Kind::Format(format) => text(&|text| O::has_format(format, text)),
        Kind::Json => text(&|text| O::is_json(text.as_bytes(), watch)),
        Kind::Empty => match value.json() {
            Some((ValueKind::Array | ValueKind::Object, json)) => {
                O::children(json, watch).next().is_none()
            }
            _ => text(&str::is_empty),
        },
        Kind::Unique => is_unique::<O>(value, watch),
    }
}

fn change_text<'a, O: Outside>(
    value: Val<'a>,
    watch: &'a Watch<'a>,
    change: fn(&str) -> String,
) -> Val<'a> {
    match value.read::<O>(watch) {
        Val::Text(text) if watch.scans(text.as_bytes()) => Val::Text(Cow::Owned(change(&text))),
        Val::NoNumber => Val::NoNumber,
        _ => Val::Missing,
    }
}

/// `number`: as `Number` of a query (Queries reference, section 9).
fn to_number<'a, O: Outside>(value: Val<'a>, watch: &'a Watch<'a>) -> Val<'a> {
    if value.kind() == Some(ValueKind::Number) {
        // As it is written, for `text` around it.
        return value;
    }
    match value.read::<O>(watch) {
        Val::Boolean(value) => Val::Number(Number::count(value.into())),
        Val::Text(text) if watch.scans(text.as_bytes()) => {
            let text = text.trim_matches(is_space);
            if !O::has_format(Format::Numeric, text) {
                return Val::Missing;
            }
            // JSON has no such sign.
            let number = Number::written(text.strip_prefix('+').unwrap_or(text));
            if number.as_double().is_finite() {
                Val::Number(number)
            } else {
                Val::Missing
            }
        }
        Val::NoNumber => Val::NoNumber,
        _ => Val::Missing,
    }
}

/// `text`: as `String` of a query. The value is as it is written, not read.
fn to_text<'a, O: Outside>(value: Val<'a>, watch: &'a Watch<'a>) -> Val<'a> {
    let text = match &value {
        Val::Text(_) | Val::NoNumber => return value,
        Val::Json(ValueKind::String, _) | Val::Made(ValueKind::String, _) => {
            return value.read::<O>(watch);
        }
        Val::Missing | Val::Moment(_) => return Val::Missing,
        // One in the condition that is too large for a double. A calculation has none.
        Val::Number(number) if !number.as_double().is_finite() => return Val::Missing,
        Val::Number(number) => number.to_json(),
        Val::Boolean(value) => value.to_string(),
        Val::Null => ValueKind::Null.name().to_owned(),
        Val::Json(_, json) if watch.scans(json) => compact(json),
        Val::Made(_, made) if watch.scans(made.bytes()) => compact(made.bytes()),
        Val::Json(..) | Val::Made(..) => return Val::Missing,
    };
    Val::Text(Cow::Owned(text))
}

fn length<'a, O: Outside>(value: Val<'a>, watch: &'a Watch<'a>) -> Val<'a> {
    let value = value.read::<O>(watch);
    let length = match (&value, value.json()) {
        (Val::Text(text), _) if watch.scans(text.as_bytes()) => text.chars().count(),
        (_, Some((ValueKind::Array, json))) => O::children(json, watch).count(),
        (_, Some((_, json))) => {
            let names = O::children(json, watch).filter_map(|child| child.key);
            // A name that occurs twice counts once.
            let names: HashSet<_> = names.map(|key| O::decode(&json[key.range()])).collect();
            names.len()
        }
        (Val::NoNumber, _) => return Val::NoNumber,
        _ => return Val::Missing,
    };
    Val::Number(Number::count(length as u64))
}

/// The text that a search inside `any`, `all` and `count` looks at (Conditions
/// reference, section 9). `None` when the item is missing.
fn item_text<'t, O: Outside>(item: &'t Val<'_>, watch: &Watch<'_>) -> Option<Cow<'t, str>> {
    // Once to read the text, and once for what is done with it.
    let bytes = match item {
        Val::Text(text) => text.as_bytes(),
        _ => item.json().map_or(&[][..], |(_, json)| json),
    };
    if !(watch.scans(bytes) && watch.scans(bytes)) {
        return None;
    }
    Some(match item {
        Val::Missing | Val::NoNumber | Val::Moment(_) => return None,
        Val::Text(text) => Cow::Borrowed(text),
        Val::Json(ValueKind::String, _) | Val::Made(ValueKind::String, _) => O::decode(bytes),
        Val::Json(..) | Val::Made(..) => Cow::Owned(compact(bytes)),
        Val::Number(number) => Cow::Owned(number.to_json()),
        Val::Boolean(true) => Cow::Borrowed("true"),
        Val::Boolean(false) => Cow::Borrowed("false"),
        Val::Null => Cow::Borrowed("null"),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering as Memory};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::cond::moment::DayExists;
    use crate::cond::outside::Core;
    use crate::cond::program::program;
    use crate::cond::stand_in::StandIn;
    use crate::cond::tree::Tree;
    use crate::cond::watch::ASKED;
    use crate::cond::{Link, compile, compile_chain, parse};
    use crate::formats::Format;
    use crate::limits::CHUNK_BYTES;
    use crate::scan::Child;

    /// The result with the real modules, which is that with the stand-in.
    fn test_subject(condition: &str, subject: &Subject<'_>) -> Truth {
        let tree = parse::<Core>(condition).unwrap_or_else(|error| panic!("{condition}: {error}"));
        let going = Cancel::new();
        let found = test::<Core>(&program::<Core>(&tree), subject, &going).expect("it goes on");
        let expected = test::<StandIn>(&program::<StandIn>(&tree), subject, &going);
        let expected = expected.expect("it goes on");
        assert_eq!(found, expected, "{condition}: the stand-in differs");
        found.truth
    }

    fn subject(text: &[u8]) -> Subject<'_> {
        Subject {
            content: Content::Text(text),
            number: Some(1),
            key: None,
        }
    }

    fn result(condition: &str, record: &str) -> Truth {
        test_subject(condition, &subject(record.as_bytes()))
    }

    fn check(record: &str, cases: &[(&str, bool)]) {
        for (condition, expected) in cases {
            let found = result(condition, record);
            assert_eq!(found, Truth::from(*expected), "{condition} on {record}");
        }
    }

    /// Only the text of the record stays where it is as long as the record is tested.
    #[test]
    fn a_made_text_is_not_found_by_its_place() {
        fn kept<'a>(value: Val<'_>) -> Val<'a> {
            match value {
                Val::Made(kind, made) => Val::Made(kind, made),
                other => panic!("{other:?} has no text of its own"),
            }
        }
        let cancel = Cancel::new();
        let (watch, held) = (Watch::new(&cancel), Held::default());
        let whole = br#"["\n1", "\n1"]"#;
        let record = Record {
            subject: subject(whole),
            text: Some(whole),
            bytes: whole.len() as u64,
            valid: true,
            held: &held,
            start: Start {
                paths: &[],
                found: Found::Item,
                item: None,
            },
            names: &[],
            watch: &watch,
        };
        fn text(json: &[u8]) -> Val<'_> {
            Val::Json(ValueKind::String, json)
        }
        let count = || held.made.get().map_or(0, |made| made.borrow().len());

        let first = kept(record.parsed::<Core>(text(&whole[1..6])));
        let again = kept(record.parsed::<Core>(text(&whole[1..6])));
        assert_eq!(count(), 1, "the same one");
        let other = kept(record.parsed::<Core>(text(&whole[8..13])));
        assert_eq!(count(), 2, "one at another place");
        drop((first, again, other));

        let mut elsewhere = br#""\n1""#.to_vec();
        let first = kept(record.parsed::<Core>(text(&elsewhere)));
        elsewhere[3] = b'2';
        let second = kept(record.parsed::<Core>(text(&elsewhere)));
        let json = |value: &Val<'_>| value.json().expect("it has JSON").1.to_vec();
        assert_eq!((json(&first), json(&second)), (b"1".into(), b"2".into()));
        assert_eq!(count(), 0, "what nobody has is forgotten");
    }

    #[test]
    fn a_text_as_a_number() {
        check(
            r#"{"s":["12.50"," +3\n",".5","-0","1e400","0x1","1 2",""],"n":1e400,"w":10e-1}"#,
            &[
                ("count(s, exists(number)) == 0", true),
                ("count(s, number(.) is number) == 4", true),
                ("sum(s[*], number(.)) != 0", false),
                ("number(s[0]) + number(s[1]) + number(s[2]) == 16", true),
                // Too large as a text, but not as a number.
                ("type(number(s[4])) == \"missing\"", true),
                ("number(n) == n and number(n) is integer", true),
                (
                    "type(text(1e400)) == \"missing\" and text(n) == \"1e400\"",
                    true,
                ),
                // As it is written, also through both.
                (
                    "text(number(w)) == \"10e-1\" and text(number(s[0])) == \"12.5\"",
                    true,
                ),
            ],
        );
    }

    #[test]
    fn three_values() {
        use Truth::{False, True, Unknown};
        // On a broken record: true, false and unknown.
        let parts = [("$valid == false", True), ("$valid", False), ("a", Unknown)];
        let and = [
            [True, False, Unknown],
            [False, False, False],
            [Unknown, False, Unknown],
        ];
        let or = [
            [True, True, True],
            [True, False, Unknown],
            [True, Unknown, Unknown],
        ];
        for (line, (left, _)) in parts.iter().enumerate() {
            for (column, (right, _)) in parts.iter().enumerate() {
                let test = |operator: &str| result(&format!("{left} {operator} {right}"), "{");
                assert_eq!(test("and"), and[line][column], "{left} and {right}");
                assert_eq!(test("or"), or[line][column], "{left} or {right}");
            }
        }
        for (part, value) in parts {
            assert_eq!(result(part, "{"), value, "{part}");
            assert_eq!(result(&format!("not {part}"), "{"), !value, "not {part}");
        }
    }

    /// Design spec, section 8b: a stage and its rest are all of the parent, and no record
    /// is in both. That is not `not (…)`.
    #[test]
    fn a_rest_is_true_where_the_condition_is_not() {
        use Truth::{False, True, Unknown};
        let too_large = Subject {
            content: Content::TooLarge {
                bytes: crate::limits::TESTED_RECORD_MAX_BYTES + 1,
            },
            number: Some(1),
            key: None,
        };
        let field = r#"level == "error""#;
        for (condition, subject, truth, negated, rest) in [
            (field, subject(br#"{"level":"error"}"#), True, False, False),
            (field, subject(br#"{"level":"info"}"#), False, True, True),
            (field, subject(b"{"), Unknown, Unknown, True),
            (r#""panic""#, subject(b"{ panic"), True, False, False),
            (field, too_large, Unknown, Unknown, True),
            (r#""panic""#, too_large, Unknown, Unknown, True),
        ] {
            assert_eq!(test_subject(condition, &subject), truth, "{condition}");
            let not = format!("not ({condition})");
            assert_eq!(test_subject(&not, &subject), negated, "{condition}");
            let tree = parse::<Core>(condition).expect("it compiles");
            let tree = Tree::Rest(Box::new(tree));
            let found = test::<Core>(&program::<Core>(&tree), &subject, &Cancel::new());
            assert_eq!(found.expect("it goes on").truth, rest, "{condition}");
        }
    }

    /// A signal makes tests unknown, and that must not make a rest true.
    #[test]
    fn a_rest_that_is_stopped_has_no_result() {
        let tree = parse::<Core>("a == 1").expect("it compiles");
        let tree = Tree::Rest(Box::new(tree));
        let cancel = Cancel::new();
        cancel.cancel();
        let long = format!("{{\"a\":\"{}\"}}", "x".repeat(4 * CHUNK_BYTES as usize));
        let found = test::<Core>(&program::<Core>(&tree), &subject(long.as_bytes()), &cancel);
        assert!(matches!(found, Err(Error::Cancelled)));
    }

    #[test]
    fn a_path_anywhere_makes_a_test_unknown() {
        for condition in [
            "missing(a)",
            "$line == a",
            "a == 1 and $valid == false",
            "(a or $valid == false) == true",
            "any(5, b)",
            "count($raw, .) == 0",
            "1 in [1] and -a in [1]",
        ] {
            assert_eq!(result(condition, "{\"a\":"), Truth::Unknown, "{condition}");
        }
        check(
            "{\"a\":",
            &[
                ("$bytes == 5 and $line == 1 and $key is not string", true),
                ("$raw is not json", true),
                ("len($raw) == 5 and \"a\"", true),
                ("not \"timeout\"", true),
                ("1 == 1", true),
                ("any($raw, \"a\")", false),
            ],
        );
    }

    #[test]
    fn a_record_that_is_too_large_has_no_content() {
        let large = Subject {
            content: Content::TooLarge { bytes: 70_000_000 },
            number: Some(7),
            key: Some("k"),
        };
        for (condition, expected) in [
            (
                "$bytes == 70000000 and $line == 7 and $key == \"k\"",
                Truth::True,
            ),
            ("$line == 8", Truth::False),
            ("$valid", Truth::Unknown),
            ("not $valid", Truth::Unknown),
            ("$raw contains \"a\"", Truth::Unknown),
            ("\"a\" or /a/", Truth::Unknown),
            ("a == 1", Truth::Unknown),
            ("$line == 7 or $valid", Truth::True),
            ("$line == len($raw)", Truth::Unknown),
            ("a and $line == 8", Truth::False),
            // A test on literals only has none of the three names.
            ("1 == 1", Truth::Unknown),
            ("1 == 2 or true", Truth::Unknown),
            ("not (1 == 2)", Truth::Unknown),
            ("count(5, 1 == 1) == 0", Truth::Unknown),
            ("1 == 1 and $line == 8", Truth::False),
            ("$line in [7]", Truth::True),
            ("$key is string", Truth::True),
            // Inside a test on one of the names, literals are values.
            ("($line == 7) == (1 == 1)", Truth::True),
            ("($line == 7) == true", Truth::True),
        ] {
            assert_eq!(test_subject(condition, &large), expected, "{condition}");
        }
    }

    #[test]
    fn a_member_has_a_key_and_an_inserted_record_no_number() {
        let member = Subject {
            key: Some("user_7"),
            number: None,
            ..subject(br#"{"items":[1]}"#)
        };
        for (condition, expected) in [
            ("$key startswith \"user_\"", true),
            ("any(items, $key == \"user_7\")", true),
            ("$line > 0", false),
            ("$line != 5", true),
            ("$line + 1 != 5", false),
        ] {
            let found = test_subject(condition, &member);
            assert_eq!(found, Truth::from(expected), "{condition}");
        }
        check("{}", &[("$key != \"a\"", true), ("$key == \"a\"", false)]);
    }

    #[test]
    fn every_operator_with_a_fan() {
        // On no item, on one that passes, on one that does not, and on two of
        // which one passes.
        let records = [
            r#"{"v":[],"w":[]}"#,
            r#"{"v":["ab"],"w":["ab"]}"#,
            r#"{"v":[7],"w":["x"]}"#,
            r#"{"v":["ab",7],"w":["x","ab"]}"#,
        ];
        for (condition, expected) in [
            ("v[*] == \"ab\"", [false, true, false, true]),
            ("v[*] != 7", [false, true, false, true]),
            ("v[*] > \"aa\"", [false, true, false, true]),
            ("v[*] >= \"ab\"", [false, true, false, true]),
            ("v[*] < \"b\"", [false, true, false, true]),
            ("v[*] <= \"ab\"", [false, true, false, true]),
            ("v[*] == w[*]", [false, true, false, true]),
            ("v[*] contains \"b\"", [false, true, false, true]),
            ("v[*] icontains \"B\"", [false, true, false, true]),
            ("v[*] startswith \"a\"", [false, true, false, true]),
            ("v[*] endswith \"b\"", [false, true, false, true]),
            ("v[*] contains w[*]", [false, true, false, true]),
            ("v[*] matches /^ab$/", [false, true, false, true]),
            ("v[*] in [\"ab\"]", [false, true, false, true]),
            ("v[*] not in [\"ab\"]", [true, false, true, false]),
            ("v[*] is string", [false, true, false, true]),
            ("v[*] is not number", [false, true, false, true]),
            ("exists(v[*])", [false, true, true, true]),
            ("missing(v[*])", [true, false, false, false]),
            ("exists(v[*].x)", [false, false, false, false]),
            ("missing(v[*].x)", [true, true, true, true]),
            ("len(v[*]) == 2", [false, true, false, true]),
            ("type(v[*]) == \"string\"", [false, true, false, true]),
            ("lower(v[*]) == \"ab\"", [false, true, false, true]),
            ("upper(v[*]) == \"AB\"", [false, true, false, true]),
            ("any(v[*], . == \"ab\")", [false, true, false, true]),
            ("all(v[*], . == \"ab\")", [true, true, false, false]),
            ("count(v[*], . == \"ab\") == 1", [false, true, false, true]),
            ("v[*]", [false, true, true, true]),
            ("not v[*]", [true, false, false, false]),
            ("v[*] + 1 == 8", [false, false, true, true]),
            ("v[*] + 1 != 9", [false, false, true, true]),
            ("-v[*] == -7", [false, false, true, true]),
        ] {
            let found = records.map(|record| result(condition, record));
            assert_eq!(found, expected.map(Truth::from), "{condition}");
        }
        // What is no array gives one missing value.
        check(
            r#"{"v":5}"#,
            &[
                ("v[*] != 1", true),
                ("missing(v[*])", true),
                ("v[*] not in [5]", true),
                ("any(v[*], missing(.))", false),
            ],
        );
        check(
            r#"{"v":[{"n":1},{}],"m":[[1,2],[3],4]}"#,
            &[
                ("any(v[*].n, missing(.))", true),
                ("count(v[*].n, exists(.)) == 1", true),
                ("m[*][*] == 3", true),
                ("missing(m[*][*])", false),
                ("count(m[*][*], .) == 3", true),
                ("m[*][-1] == 2", true),
                ("m[-3][-1] == 2", true),
                ("m[*][-9] == 2", false),
            ],
        );
    }

    /// Every pair is tested, but no list of all pairs is made: with three fans
    /// it would need gigabytes here.
    #[test]
    fn fans_on_both_sides_are_not_held_in_memory() {
        let list = |last: &str| format!("[{}{last}]", "1,".repeat(599));
        let record = format!("{{\"a\":{},\"b\":{}}}", list("2"), list("7"));
        check(
            &record,
            &[
                ("a[*] + a[*] + a[*] + a[*] == 4", true),
                ("any(a[*] * a[*] - a[*], . == 0)", true),
                ("a[*] + a[*] + a[*] in [3]", true),
                ("-(a[*] + a[*]) == (a[*] + a[*]) * -1", true),
                ("a[*] + b[*] == 9", true),
                ("a[*] + b[*] > 9", false),
                ("a[*] + 5 == b[*]", true),
                ("a[*] == b[*] + 1", true),
                ("a[*] == b[*] + 2", false),
            ],
        );
        let short = r#"{"a":[1,2,"x"],"b":[10,20],"none":[]}"#;
        check(
            short,
            &[
                ("count(a[*] + b[*], true) == 6", true),
                ("count(a[*] + b[*], exists(.)) == 4", true),
                ("count(a[*] - 1 + b[*] * 2 - b[*], true) == 12", true),
                ("a[*] - b[*] - 1 == -9", true),
                ("a[*] - b[*] - 1 == -10", true),
                ("count(a[*] + none[*] + b[*], true) == 0", true),
                ("count(none[*] + b[*], true) == 0", true),
                ("100 - b[*] - a[*] == 78", true),
            ],
        );
    }

    #[test]
    fn unique_tells_large_integers_apart() {
        check(
            r#"{"a":[9007199254740992,9007199254740993],"b":[9007199254740993,1,9007199254740992.5],"c":[[18446744073709551616],[18446744073709551615]],"d":[{"x":-9223372036854775808},{"x":-9223372036854775807}],"e":[-0.0,1e400,0],"f":[1e400,-1e400,1e300,2.5],"g":[1,2,1.00000000000000000001],"h":[[1,9007199254740992.5],[2,9007199254740993]],"i":[9007199254740992.5,9007199254740992.25]}"#,
            &[
                ("a is unique", true),
                ("b is unique", false),
                ("c is unique", false),
                ("d is unique", true),
                ("e is unique", false),
                ("f is unique", true),
                ("g is unique", false),
                ("h is unique", true),
                ("i is unique", false),
            ],
        );
    }

    /// These all have the same doubles, so an engine that tells them apart only
    /// by comparing each with each needs minutes.
    #[test]
    fn many_integers_with_one_double_are_unique_quickly() {
        let start = std::time::Instant::now();
        let pair = |at: u64| {
            let large = u64::MAX - 1_023;
            format!("[{},{}]", large + at % 1_000, large + at / 1_000)
        };
        let pairs: Vec<_> = (0..40_000).map(pair).collect();
        let list = pairs.join(",");
        let twice = format!("[{list},{}]", pair(7));
        check(&format!("[{list}]"), &[(". is unique", true)]);
        check(&twice, &[(". is unique", false)]);
        // 2^64 is no 64-bit integer, so it equals every one that rounds to it.
        let double = format!("[{list},[18446744073709551616,18446744073709550595]]");
        check(&double, &[(". is unique", false)]);
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn integers_are_exact() {
        check(
            r#"{"id":9007199254740993,"top":18446744073709551615,"low":-9223372036854775808,"h":9007199254740992.5,"big":1e400,"list":[9007199254740993]}"#,
            &[
                ("9007199254740993 == 9007199254740992", false),
                ("id == 9007199254740992", false),
                ("id > 9007199254740992", true),
                ("id == 9007199254740993.0", true),
                ("id in [9007199254740992]", false),
                ("list contains 9007199254740992", false),
                ("list contains id", true),
                ("top == 18446744073709551614", false),
                ("low == -9223372036854775808", true),
                ("low < -9223372036854775807", true),
                ("id + 1 == 9007199254740994", true),
                ("id - 1 == 9007199254740993", false),
                ("h is integer", false),
                ("big is integer", true),
                ("big > top", true),
                ("big == 2e400", true),
                ("big - big == 0", false),
                ("id / 2 * 2 is integer", true),
                ("2.5 * 2 is integer", true),
            ],
        );
    }

    #[test]
    fn arithmetic_without_a_number() {
        check(
            r#"{"a":1,"t":"5","n":null,"l":[1,"x",3]}"#,
            &[
                ("a / 0 != 1", false),
                ("not (a / 0 == 1)", true),
                ("a % 0 != 1", false),
                ("x + 1 != 5", false),
                ("x + 1 not in [1]", false),
                ("x + 1 is not number", false),
                ("x + 1", false),
                ("t + 1 > 0", false),
                ("n + 1 != 0", false),
                ("true + 1 != 0", false),
                ("2026-12-15 + 1 != 0", false),
                ("/x/ + 1 != 0", false),
                ("1e308 * 10 != 0", false),
                ("-t != 0", false),
                ("(a / 0) * 0 != 1", false),
                ("type(x + 1) == \"missing\"", false),
                ("type(x + 1) != \"missing\"", false),
                ("len(x + 1) != 1", false),
                ("any(x + 1, .) == false", false),
                ("count(x + 1, .) != 1", false),
                ("(x + 1 == 2) == false", true),
                ("a - 1", true),
                ("l[*] + 1 == 4", true),
                ("l[*] + 1 == 2 and l[*] * 2 == 6", true),
                ("l[*] + 1 not in [9]", false),
                ("l[*] + l[*] == 4", true),
                ("any(l[*] + 1, . != 2)", true),
                ("count(l[*] + 1, . != 99) == 2", true),
                ("any(l[*] + 1, \"4\")", true),
            ],
        );
    }

    #[test]
    fn a_literal_that_is_no_value_counts_as_missing() {
        check(
            r#"{"a":{},"d":"2026-12-15","l":["2026-12-15T07:00+07:00"]}"#,
            &[
                ("a == /x/", false),
                ("a != /x/", true),
                ("len((/x/)) != 1", true),
                ("any(/x/, .)", false),
                ("/x/ is not object", true),
                ("2026-12-15 is object", false),
                ("type(2026-12-15) == \"missing\"", true),
                ("2026-12-15", true),
                ("d == 2026-12-15 and (2026-12-15) == d", true),
                ("2026-12-15 == 2026-12-15T00:00Z", true),
                ("l contains 2026-12-15", true),
                ("2026-12-15 in [\"2026-12-15\", 5]", true),
                ("a != 2026-12-15", true),
                ("a <= 2026-12-15", false),
            ],
        );
    }

    #[test]
    fn a_text_alone_is_a_search_and_elsewhere_a_value() {
        check(
            r#"{"l": [{"q" : 2, "p": "a b"}, "say \"x\"", 1.0], "s": "a"}"#,
            &[
                ("\"\\\"l\\\": [\"", true),
                ("(\"q\") and not (\"zz\")", true),
                ("any(l, \"\\\"q\\\":2,\\\"p\\\":\\\"a b\\\"\")", true),
                ("any(l, \"say \\\"x\\\"\")", true),
                ("any(l, /^1\\.0$/)", true),
                ("any(l[*].q, \"zzz\")", false),
                ("any(upper(l[*]), \"SAY\")", true),
                ("s == \"a\" and (\"a\") == s", true),
                ("type(\"a\" or s) == \"boolean\"", true),
                ("type(\"a\") == \"string\"", true),
            ],
        );
    }

    #[test]
    fn bytes_that_are_not_utf8_are_read_as_a_sign() {
        let broken = subject(b"{\"a\":\"x\xff\xfey\"");
        for (condition, expected) in [
            ("$bytes == 11", true),
            ("\"x\u{fffd}\u{fffd}y\"", true),
            ("\"y\" and \"x\"", true),
            ("/x..y/", true),
            ("$raw contains \"\u{fffd}y\"", true),
            ("len($raw) == 11", true),
            ("\"\u{fffd}x\"", false),
        ] {
            let found = test_subject(condition, &broken);
            assert_eq!(found, Truth::from(expected), "{condition}");
        }
        check(
            r#"{"a":"\ud800"}"#,
            &[("a == \"\u{fffd}\"", true), ("len(a) == 1", true)],
        );
    }

    #[test]
    fn the_last_of_two_equal_names_counts() {
        check(
            r#"{"d":{"x":1,"\u0078":2},"l":[{"x":1,"x":2}],"e":{"x":2}}"#,
            &[
                ("d.x == 2", true),
                ("l[*].x == 1", false),
                ("l[*].x == 2", true),
                ("d == e", true),
                ("l contains e", true),
                ("len(d) == 1", true),
                ("l[-1] == d", true),
            ],
        );
        check(
            r#"[{"x":1,"y":2},{"y":2.0,"x":3,"\u0078":1}]"#,
            &[(". is unique", false), (".  is array", true)],
        );
    }

    #[test]
    fn whole_values_are_compared() {
        check(
            r#"{"a":[1,{"p":[true,null],"q":{}}],"b":[ 1.0, {"q":{ },"p":[ true , null]} ],"c":[1,{"p":[true],"q":{}}],"n":[[1],[[1]],{"a":1},{"a":[1]},"1",1,true,"true"]}"#,
            &[
                ("a == b", true),
                ("a == c or b == c", false),
                ("a != c", true),
                ("n is unique", true),
                ("a[1].q == n", false),
                ("n[0] == n[1]", false),
            ],
        );
    }

    #[test]
    fn nesting_in_a_record_has_no_limit() {
        let deep = |inner: &str| {
            let levels = 100_000;
            format!(
                "{}{inner}{}",
                "[{\"a\":".repeat(levels),
                "}]".repeat(levels)
            )
        };
        let record = format!("[{},{},{}]", deep("1"), deep(" 1.0"), deep("2"));
        check(
            &record,
            &[
                (".  is unique", false),
                ("any(., \"1.0\")", true),
                ("len(.) == 3", true),
            ],
        );
        let pair = format!(
            "{{\"x\":{},\"y\":{},\"z\":{}}}",
            deep("1"),
            deep(" 1.0"),
            deep("2")
        );
        check(&pair, &[("x == y", true), ("x == z", false)]);
    }

    #[test]
    fn a_condition_can_be_as_deep_as_the_limit() {
        let nested =
            |open: &str, close: &str| format!("{}a{} == 1", open.repeat(200), close.repeat(200));
        check(
            "{\"a\":1}",
            &[(&nested("(", ")"), true), (&nested("-", ""), true)],
        );
        let fans = [
            format!("{}l[*] == 2", "-".repeat(200)),
            format!("{}l[*]{} == 202", "(".repeat(200), " + 1)".repeat(200)),
            format!(
                "{}l[*]{} == \"string\"",
                "type(".repeat(200),
                ")".repeat(200)
            ),
        ];
        check(
            "{\"l\":[1,2]}",
            &fans.each_ref().map(|text| (&text[..], true)),
        );
        let tests = format!("{}a == 1{}", "(true == (".repeat(100), "))".repeat(100));
        check("{\"a\":1}", &[(&tests, true)]);
        let calls = format!("{}. == 1{}", "any(., ".repeat(200), ")".repeat(200));
        let record = format!("{}1{}", "[".repeat(200), "]".repeat(200));
        check(&record, &[(&calls, true)]);
    }

    /// Every case that gives true or false. The stand-in knows the formats of
    /// the texts in them.
    #[test]
    fn the_cases_of_the_reference() {
        let cases = include_str!("../../tests/conditions/cases.json");
        let cases: Vec<serde_json::Value> = serde_json::from_str(cases).expect("it is JSON");
        assert_eq!(cases.len(), 506);
        for case in cases {
            let text = |name: &str| case[name].as_str().expect("a text");
            let (condition, record) = (text("condition"), text("record"));
            match case["expect"].as_bool() {
                Some(expected) => assert_eq!(
                    result(condition, record).is_true(),
                    expected,
                    "{condition} on {record}"
                ),
                None => assert!(parse::<StandIn>(condition).is_err(), "{condition}"),
            }
        }
    }

    /// How long a test waits for a thread.
    const PATIENCE: Duration = Duration::from_secs(60);

    static VALUES_READ: AtomicUsize = AtomicUsize::new(0);

    /// The real modules, and a count of the texts and of the items that they
    /// were asked for.
    struct Counting;

    impl Outside for Counting {
        const DAY_EXISTS: DayExists = Core::DAY_EXISTS;

        type Picker = <Core as Outside>::Picker;

        fn picker(paths: &[Vec<PathStep>]) -> Self::Picker {
            Core::picker(paths)
        }

        fn pick(
            picker: &Self::Picker,
            text: &[u8],
            found: &mut [Option<Value>],
            watch: &Watch<'_>,
        ) -> bool {
            Core::pick(picker, text, found, watch)
        }

        fn items<'a>(
            picker: &'a Self::Picker,
            array: &'a [u8],
            watch: &'a Watch<'a>,
        ) -> impl PickedItems + 'a {
            Core::items(picker, array, watch)
        }

        fn is_json(text: &[u8], watch: &Watch<'_>) -> bool {
            Core::is_json(text, watch)
        }

        fn children<'a>(text: &'a [u8], watch: &'a Watch<'a>) -> impl Iterator<Item = Child> + 'a {
            Core::children(text, watch).inspect(|_| {
                VALUES_READ.fetch_add(1, Memory::Relaxed);
            })
        }

        fn decode(literal: &[u8]) -> Cow<'_, str> {
            Core::decode(literal)
        }

        fn has_format(format: Format, text: &str) -> bool {
            Core::has_format(format, text)
        }
    }

    /// Each of these needs many minutes. The test sets the signal when more
    /// values were read than one pass over the record gives, so the pairs are
    /// being compared by then.
    #[test]
    fn a_test_can_be_stopped() {
        const NUMBERS: usize = 200_000;
        let list = |odd: usize| {
            let numbers: Vec<_> = (0..NUMBERS).map(|at| (2 * at + odd).to_string()).collect();
            format!("[{}]", numbers.join(","))
        };
        let record = format!(r#"{{"a":{},"b":{}}}"#, list(0), list(1));
        for (condition, reads) in [
            ("a[*] == b[*]", 3 * NUMBERS),
            ("a[*] + b[*] == 0.5", 3 * NUMBERS),
            ("any(a[*] + b[*], . == 0.5)", 3 * NUMBERS),
            ("count(a[*] - b[*] - a[*], true) == 1", 3 * NUMBERS),
            ("all(a[*] + b[*], . not in [0.5, \"x\"])", 3 * NUMBERS),
        ] {
            let tree = parse::<Core>(condition).expect("it compiles");
            let (cancel, record) = (Cancel::new(), record.clone());
            let (sender, receiver) = mpsc::channel();
            VALUES_READ.store(0, Memory::Relaxed);
            let signal = cancel.clone();
            std::thread::spawn(move || {
                let program = program::<Counting>(&tree);
                let found = test::<Counting>(&program, &subject(record.as_bytes()), &cancel);
                // Nobody listens any more when the test has failed.
                let _ = sender.send(found);
            });
            let start = Instant::now();
            while VALUES_READ.load(Memory::Relaxed) <= reads {
                assert!(
                    start.elapsed() < PATIENCE,
                    "{condition}: no pairs are compared"
                );
                std::thread::yield_now();
            }
            assert!(receiver.try_recv().is_err(), "{condition}: it ended");
            signal.cancel();
            let found = receiver.recv_timeout(PATIENCE);
            let found = found.unwrap_or_else(|_| panic!("{condition}: it does not stop"));
            assert!(
                matches!(found, Err(Error::Cancelled)),
                "{condition}: {found:?}"
            );
        }
    }

    /// Each operation on a text of a chunk asks the signal, however few tests
    /// there are. The numbers say how many operations a test has.
    #[test]
    fn work_on_long_texts_asks_the_signal() {
        const TIMES: usize = 3;
        let long = "x".repeat(usize::try_from(CHUNK_BYTES).expect("it is small"));
        let record = format!(r#"{{"a":"{long}y","b":"{long}z","c":["{long}y"],"d":["{long}z"]}}"#);
        for (condition, operations) in [
            ("a icontains \"q\"", 2),
            ("a contains \"q\"", 2),
            ("a startswith \"q\"", 1),
            ("a == b", 3),
            ("a > b", 3),
            ("a matches /q/", 2),
            ("\"q\"", 1),
            ("/q/", 1),
            ("$raw contains \"q\"", 2),
            ("$raw matches /q/", 2),
            ("lower($raw) contains \"q\"", 3),
            ("lower(upper(a)) == \"q\"", 3),
            ("len(a) == 1", 2),
            ("len($raw) == 1", 2),
            ("a is email", 2),
            ("a is empty", 1),
            ("number(a) == 1", 2),
            ("text(a) == \"q\"", 1),
            ("text(c) == \"q\"", 1),
            ("json(a) == 1", 2),
            ("sum(c, .) == 1", 2),
            ("any(c, \"q\")", 2),
            ("any(c, /q/)", 2),
            ("c contains \"q\"", 2),
            ("c == d", 2),
        ] {
            let text = [condition; TIMES].join(" or ");
            let program = program::<Core>(&parse::<Core>(&text).expect("it compiles"));
            let before = ASKED.get();
            let found = test::<Core>(&program, &subject(record.as_bytes()), &Cancel::new());
            assert_eq!(
                found.expect("it goes on").truth,
                Truth::False,
                "{condition}"
            );
            let asked = ASKED.get() - before;
            assert!(
                asked >= TIMES * operations,
                "{condition}: asked {asked} times"
            );
        }
    }

    /// The search goes through the text and, when it has an escape, reads it and goes through
    /// what comes of it. Each of these asks by itself, beside what the expression asks.
    #[test]
    fn a_search_of_long_texts_asks_the_signal() {
        let long = "x".repeat(usize::try_from(CHUNK_BYTES).expect("it is small"));
        let link = Link {
            text: "q",
            is_rest: false,
            is_search: true,
            search_in: None,
        };
        let condition = compile_chain(&[link]).expect("it compiles");
        let asked = |record: &str| {
            let before = ASKED.get();
            let truth = condition.test(&subject(record.as_bytes()));
            assert_eq!(truth, Truth::False);
            ASKED.get() - before
        };
        // The first search makes its automaton, which asks too.
        asked("x");
        let pattern = compile("/q/i").expect("it compiles");
        let mut alone = 0;
        for record in ["x", &long] {
            let before = ASKED.get();
            let truth = pattern.test(&subject(record.as_bytes()));
            assert_eq!(truth, Truth::False);
            alone = ASKED.get() - before;
        }
        assert_eq!(asked(&long), alone, "a scan, and the expression");
        assert_eq!(asked(&format!("{long}\\n")), 2 * alone, "the same twice");
        let member = |key| {
            let before = ASKED.get();
            let mut member = subject(b"x");
            member.key = Some(key);
            assert_eq!(condition.test(&member), Truth::False);
            ASKED.get() - before
        };
        // The short text of the record asks nothing of its own.
        assert_eq!(member(&long) - member("x"), alone - asked("x"), "the key");
    }

    /// The fields of each item are cleared before it is read, which is work too.
    #[test]
    fn many_fields_of_small_items_ask_the_signal() {
        const FIELDS: usize = 4_096;
        let fields: Vec<_> = (0..FIELDS).map(|at| format!("f{at}")).collect();
        let items = format!("[{}{{}}]", "{},".repeat(99));
        for (array, record) in [
            ("a", format!(r#"{{"a":{items}}}"#)),
            ("a[*][*]", format!(r#"{{"a":[{items}]}}"#)),
        ] {
            // The first field decides.
            let text = format!("any({array}, {})", fields.join(" and "));
            let program = program::<Core>(&parse::<Core>(&text).expect("it compiles"));
            let before = ASKED.get();
            let found = test::<Core>(&program, &subject(record.as_bytes()), &Cancel::new());
            assert_eq!(found.expect("it goes on").truth, Truth::False);
            assert!(ASKED.get() - before >= 100, "{array}");
        }
    }
}
