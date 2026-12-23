//! Testing one record (Conditions reference, sections 5 to 11 and 14).

use std::borrow::Cow;
use std::cell::OnceCell;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::slice;

use super::lexer::{Arithmetic, Comparison};
use super::number::Number;
use super::outside::Outside;
use super::program::{Items, Logic, Operand, Program, Scope, Test, TestKind};
use super::tree::{Function, Kind, TextTest};
use super::value::{Val, compact, equal, is_unique, order};
use super::{Content, MetaField, Subject};
use crate::kind::ValueKind;
use crate::path::FieldStep;
use crate::scan::Value;
use crate::truth::Truth;

/// Tests one record.
pub(super) fn test<'a, O: Outside>(
    program: &'a Program<O::Picker>,
    subject: &Subject<'a>,
) -> Truth {
    let mut values = Vec::new();
    let (text, bytes, valid) = match subject.content {
        Content::TooLarge { bytes } => (None, bytes, false),
        Content::Text(text) => {
            let valid = if program.scope.paths.is_empty() {
                !program.checks || O::is_json(text)
            } else {
                let mut found = Vec::new();
                let valid = O::pick(&program.scope.picker, text, &mut found);
                values.extend(found.into_iter().map(|value| picked(text, value)));
                valid
            };
            (Some(text), text.len() as u64, valid)
        }
    };
    let record = Record {
        subject,
        text,
        bytes,
        valid,
        readable: OnceCell::new(),
    };
    let place = Place {
        record: &record,
        values: &values,
        item: None,
    };
    place.logic::<O>(&program.logic)
}

fn picked(text: &[u8], value: Option<Value>) -> Val<'_> {
    value.map_or(Val::Missing, |value| {
        Val::Json(value.kind, &text[value.span.range()])
    })
}

/// The record that is tested.
struct Record<'r, 'a> {
    subject: &'r Subject<'a>,
    /// `None` when it is too large.
    text: Option<&'a [u8]>,
    bytes: u64,
    valid: bool,
    /// The text, with U+FFFD for what is not UTF-8. Made when it is needed.
    readable: OnceCell<Cow<'a, str>>,
}

impl<'a> Record<'_, 'a> {
    fn readable(&self) -> &Cow<'a, str> {
        let text = || String::from_utf8_lossy(self.text.unwrap_or_default());
        self.readable.get_or_init(text)
    }

    fn meta(&self, field: MetaField) -> Val<'a> {
        let count = |count| Val::Number(Number::count(count));
        match field {
            MetaField::Line => self.subject.number.map_or(Val::Missing, count),
            MetaField::Bytes => count(self.bytes),
            MetaField::Valid => Val::Boolean(self.valid),
            MetaField::Raw => Val::Text(self.readable().clone()),
            MetaField::Key => {
                let key = self.subject.key.map(Cow::Borrowed);
                key.map_or(Val::Missing, Val::Text)
            }
        }
    }

    /// Whether the text holds `needle`. A text that is valid UTF-8 is found in
    /// the bytes as it is found in the readable text; only U+FFFD itself can be
    /// there without being in the bytes.
    fn contains(&self, needle: &memchr::memmem::Finder<'_>) -> bool {
        let found = |text: &[u8]| needle.find(text).is_some();
        let replaced = "\u{fffd}".as_bytes();
        found(self.text.unwrap_or_default())
            || (memchr::memmem::find(needle.needle(), replaced).is_some()
                && found(self.readable().as_bytes()))
    }
}

/// The value of an operand: one value, or the values of a path with `[*]`.
enum Values<'a> {
    One(Val<'a>),
    Fan(Vec<Val<'a>>),
}

impl<'a> Values<'a> {
    fn as_slice(&self) -> &[Val<'a>] {
        match self {
            Self::One(value) => slice::from_ref(value),
            Self::Fan(values) => values,
        }
    }

    fn map(self, change: impl Fn(Val<'a>) -> Val<'a>) -> Self {
        match self {
            Self::One(value) => Self::One(change(value)),
            Self::Fan(values) => Self::Fan(values.into_iter().map(change).collect()),
        }
    }

    fn some(&self, test: impl Fn(&Val<'a>) -> bool) -> bool {
        self.as_slice().iter().any(test)
    }
}

/// Where a part of a condition is tested: at the record, or at an item.
#[derive(Clone, Copy)]
struct Place<'r, 'a> {
    record: &'r Record<'r, 'a>,
    /// What was found for [`Scope::paths`].
    values: &'r [Val<'a>],
    /// The item, inside `any`, `all` and `count`.
    item: Option<&'r Val<'a>>,
}

impl<'a> Place<'_, 'a> {
    fn logic<O: Outside>(self, logic: &'a Logic<O::Picker>) -> Truth {
        match logic {
            Logic::Test(test) => self.test::<O>(test),
            Logic::Not(inner) => !self.logic::<O>(inner),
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
        let unknown = (test.uses.path && !self.record.valid)
            || (test.uses.content && self.record.text.is_none());
        if unknown {
            Truth::Unknown
        } else {
            self.known::<O>(&test.kind).into()
        }
    }

    fn known<O: Outside>(self, test: &'a TestKind<O::Picker>) -> bool {
        match test {
            TestKind::Compare(comparison, left, right) => {
                let (left, right) = (self.read::<O>(left), self.read::<O>(right));
                left.some(|left| right.some(|right| compare::<O>(*comparison, left, right)))
            }
            TestKind::In {
                value,
                negated,
                list,
            } => {
                let value = self.read::<O>(value);
                let listed = |value: &Val<'a>| {
                    list.iter()
                        .any(|literal| equal::<O>(value, &Val::literal(literal)))
                };
                if *negated {
                    // No value may be in the list, and a test on "no number" is
                    // false.
                    let passes = |value| !matches!(value, &Val::NoNumber) && !listed(value);
                    value.as_slice().iter().all(passes)
                } else {
                    value.some(listed)
                }
            }
            TestKind::Text(test, left, right) => {
                let (left, right) = (self.read::<O>(left), self.read::<O>(right));
                left.some(|left| right.some(|right| test_text::<O>(*test, left, right)))
            }
            TestKind::Matches(value, regex) => self
                .read::<O>(value)
                .some(|value| matches!(value, Val::Text(text) if regex.is_match(text))),
            TestKind::Is {
                value,
                negated,
                kind,
            } => self.operand::<O>(value).some(|value| {
                !matches!(value, Val::NoNumber) && is_kind::<O>(value, *kind) != *negated
            }),
            TestKind::Search(needle) => match self.item {
                None => self.record.contains(needle),
                Some(item) => {
                    item_text::<O>(item).is_some_and(|text| needle.find(text.as_bytes()).is_some())
                }
            },
            TestKind::SearchPattern(regex) => match self.item {
                None => regex.is_match(self.record.readable()),
                Some(item) => item_text::<O>(item).is_some_and(|text| regex.is_match(&text)),
            },
            TestKind::Bare(value) => self.operand::<O>(value).some(Val::is_true),
        }
    }

    /// The value of an operand, read from its JSON.
    fn read<O: Outside>(self, operand: &'a Operand<O::Picker>) -> Values<'a> {
        self.operand::<O>(operand).map(Val::read::<O>)
    }

    fn operand<O: Outside>(self, operand: &'a Operand<O::Picker>) -> Values<'a> {
        Values::One(match operand {
            Operand::Literal(literal) => Val::literal(literal),
            Operand::Missing => Val::Missing,
            Operand::Meta(field) => self.record.meta(*field),
            Operand::Path { start, rest } => return walk::<O>(self.values[*start].clone(), rest),
            Operand::Call(function, value) => return self.call::<O>(*function, value),
            Operand::Items(items) => self.items::<O>(items),
            Operand::Calculation(first, others) => return self.calculation::<O>(first, others),
            Operand::Negative(value) => {
                let negative = |value: Number| value.negative();
                return self
                    .read::<O>(value)
                    .map(|value| calculated(as_number(&value).and_then(negative)));
            }
            Operand::Logic(logic) => Val::Boolean(self.logic::<O>(logic).is_true()),
        })
    }

    fn call<O: Outside>(self, function: Function, value: &'a Operand<O::Picker>) -> Values<'a> {
        let values = self.operand::<O>(value);
        let is_present = |value: &Val<'a>| !matches!(value, Val::Missing | Val::NoNumber);
        let is_missing = |value: &Val<'a>| matches!(value, Val::Missing);
        let result: fn(Val<'a>) -> Val<'a> = match function {
            Function::Exists => return Values::One(Val::Boolean(values.some(is_present))),
            Function::Missing => {
                let missing = values.as_slice().iter().all(is_missing);
                return Values::One(Val::Boolean(missing));
            }
            Function::Len => |value| length::<O>(value),
            Function::Type => |value| {
                let name = value.kind().map_or("missing", ValueKind::name);
                Val::Text(Cow::Borrowed(name))
            },
            Function::Lower => |value| match value.read::<O>() {
                Val::Text(text) => Val::Text(Cow::Owned(text.to_lowercase())),
                _ => Val::Missing,
            },
            Function::Upper => |value| match value.read::<O>() {
                Val::Text(text) => Val::Text(Cow::Owned(text.to_uppercase())),
                _ => Val::Missing,
            },
            Function::Any | Function::All | Function::Count => |_| Val::Missing,
        };
        // "No number" goes through every function.
        values.map(|value| match value {
            Val::NoNumber => Val::NoNumber,
            value => result(value),
        })
    }

    /// `any`, `all` and `count`.
    fn items<O: Outside>(self, items: &'a Items<O::Picker>) -> Val<'a> {
        match self.operand::<O>(&items.array) {
            Values::Fan(values) => self.test_items::<O>(items, values.into_iter()),
            Values::One(Val::NoNumber) => Val::NoNumber,
            Values::One(array) => match (array.items::<O>(), items.function) {
                (Some(values), _) => self.test_items::<O>(items, values),
                (None, Function::Count) => Val::Missing,
                (None, _) => Val::Boolean(false),
            },
        }
    }

    fn test_items<O: Outside>(
        self,
        items: &'a Items<O::Picker>,
        mut values: impl Iterator<Item = Val<'a>>,
    ) -> Val<'a> {
        let mut inner = Inner::default();
        let mut passes = |item: Val<'a>| {
            inner.fill::<O>(&items.scope, &item);
            let place = Place {
                record: self.record,
                values: &inner.values,
                item: Some(&item),
            };
            place.logic::<O>(&items.condition).is_true()
        };
        match items.function {
            Function::All => Val::Boolean(values.all(passes)),
            Function::Count => {
                let count = values.fold(0, |count, item| count + u64::from(passes(item)));
                Val::Number(Number::count(count))
            }
            _ => Val::Boolean(values.any(passes)),
        }
    }

    /// Calculates from left to right. A fan on one side gives a fan, and fans on
    /// both sides give one value for each pair.
    fn calculation<O: Outside>(
        self,
        first: &'a Operand<O::Picker>,
        others: &'a [(Arithmetic, Operand<O::Picker>)],
    ) -> Values<'a> {
        let numbers = |values: &Values<'a>| -> Vec<Option<Number>> {
            values.as_slice().iter().map(as_number).collect()
        };
        let first = self.read::<O>(first);
        let mut is_fan = matches!(first, Values::Fan(_));
        let mut results = numbers(&first);
        for (operator, other) in others {
            let other = self.read::<O>(other);
            is_fan |= matches!(other, Values::Fan(_));
            let other = numbers(&other);
            let pairs = results
                .iter()
                .flat_map(|&left| other.iter().map(move |&right| (left, right)));
            results = pairs
                .map(|(left, right)| left?.calculate(*operator, right?))
                .collect();
        }
        let mut results = results.into_iter().map(calculated);
        if is_fan {
            Values::Fan(results.collect())
        } else {
            Values::One(results.next().unwrap_or(Val::NoNumber))
        }
    }
}

/// The values of a scope at one item. One is used for all items of an array.
#[derive(Default)]
struct Inner<'a> {
    found: Vec<Option<Value>>,
    values: Vec<Val<'a>>,
}

impl<'a> Inner<'a> {
    fn fill<O: Outside>(&mut self, scope: &Scope<O::Picker>, item: &Val<'a>) {
        self.values.clear();
        let is_deep = scope.paths.iter().any(|path| !path.is_empty());
        match item {
            Val::Json(ValueKind::Array | ValueKind::Object, json) if is_deep => {
                O::pick(&scope.picker, json, &mut self.found);
                let found = self.found.drain(..);
                self.values.extend(found.map(|value| picked(json, value)));
            }
            _ => self.values.extend(scope.paths.iter().map(|path| {
                if path.is_empty() || matches!(item, Val::NoNumber) {
                    item.clone()
                } else {
                    Val::Missing
                }
            })),
        }
    }
}

/// Follows the steps that the picker does not know.
fn walk<'a, O: Outside>(start: Val<'a>, steps: &[FieldStep]) -> Values<'a> {
    let mut values = Values::One(start);
    for step in steps {
        values = match (step, values) {
            (FieldStep::Each, Values::One(value)) => match value.items::<O>() {
                Some(items) => Values::Fan(items.collect()),
                None => Values::One(nothing(&value)),
            },
            (FieldStep::Each, Values::Fan(values)) => {
                let mut fan = Vec::with_capacity(values.len());
                for value in values {
                    match value.items::<O>() {
                        Some(items) => fan.extend(items),
                        None => fan.push(nothing(&value)),
                    }
                }
                Values::Fan(fan)
            }
            (step, values) => values.map(|value| step_into::<O>(&value, step)),
        };
    }
    values
}

/// What a step leads to that does not fit the value.
fn nothing<'a>(value: &Val<'a>) -> Val<'a> {
    match value {
        Val::NoNumber => Val::NoNumber,
        _ => Val::Missing,
    }
}

fn step_into<'a, O: Outside>(value: &Val<'a>, step: &FieldStep) -> Val<'a> {
    let found = match (step, value) {
        (FieldStep::Key(name), Val::Json(ValueKind::Object, json)) => {
            let is_named = |key: &[u8]| {
                // Most names have no escape, so they need not be decoded.
                let inner = &key[1..key.len() - 1];
                inner == name.as_bytes() && !inner.contains(&b'\\')
                    || inner.contains(&b'\\') && O::decode(key) == *name
            };
            O::children(json)
                .filter(|child| child.key.is_some_and(|key| is_named(&json[key.range()])))
                .last()
                .map(|child| picked(json, Some(child.value)))
        }
        (FieldStep::Position(at), array) => array.items::<O>().and_then(|mut items| {
            if let Ok(at) = usize::try_from(*at) {
                return items.nth(at);
            }
            let from_end = usize::try_from(at.unsigned_abs()).ok()?;
            let items: Vec<_> = items.collect();
            let at = items.len().checked_sub(from_end)?;
            items.into_iter().nth(at)
        }),
        _ => None,
    };
    found.unwrap_or_else(|| nothing(value))
}

// ------------------------------------------------------- tests on single values

/// Both values have been read.
fn compare<O: Outside>(comparison: Comparison, a: &Val<'_>, b: &Val<'_>) -> bool {
    if matches!(a, Val::NoNumber) || matches!(b, Val::NoNumber) {
        return false;
    }
    let order = || order::<O>(a, b);
    match comparison {
        Comparison::Equal => equal::<O>(a, b),
        Comparison::NotEqual => !equal::<O>(a, b),
        Comparison::Greater => order().is_some_and(Ordering::is_gt),
        Comparison::GreaterOrEqual => order().is_some_and(Ordering::is_ge),
        Comparison::Less => order().is_some_and(Ordering::is_lt),
        Comparison::LessOrEqual => order().is_some_and(Ordering::is_le),
    }
}

/// Both values have been read.
fn test_text<O: Outside>(test: TextTest, a: &Val<'_>, b: &Val<'_>) -> bool {
    if test == TextTest::Contains
        && let Some(mut items) = a.items::<O>()
    {
        return items.any(|item| equal::<O>(&item.read::<O>(), b));
    }
    let (Val::Text(a), Val::Text(b)) = (a, b) else {
        return false;
    };
    match test {
        TextTest::Contains => a.contains(&**b),
        TextTest::Icontains => a.to_lowercase().contains(&b.to_lowercase()),
        TextTest::Startswith => a.starts_with(&**b),
        TextTest::Endswith => a.ends_with(&**b),
    }
}

fn is_kind<O: Outside>(value: &Val<'_>, kind: Kind) -> bool {
    let text = |test: &dyn Fn(&str) -> bool| match value.kind() {
        Some(ValueKind::String) => {
            matches!(value.clone().read::<O>(), Val::Text(text) if test(&text))
        }
        _ => false,
    };
    match kind {
        Kind::Type(kind) => value.kind() == Some(kind),
        Kind::Integer => {
            value.kind() == Some(ValueKind::Number)
                && matches!(value.clone().read::<O>(), Val::Number(number) if number.is_whole())
        }
        Kind::Format(format) => text(&|text| O::has_format(format, text)),
        Kind::Json => text(&|text| O::is_json(text.as_bytes())),
        Kind::Empty => match value {
            Val::Json(ValueKind::Array | ValueKind::Object, json) => {
                O::children(json).next().is_none()
            }
            _ => text(&str::is_empty),
        },
        Kind::Unique => is_unique::<O>(value),
    }
}

fn length<O: Outside>(value: Val<'_>) -> Val<'_> {
    let length = match value.read::<O>() {
        Val::Text(text) => text.chars().count(),
        Val::Json(ValueKind::Array, json) => O::children(json).count(),
        Val::Json(_, json) => {
            let names = O::children(json).filter_map(|child| child.key);
            // A name that occurs twice counts once.
            let names: HashSet<_> = names.map(|key| O::decode(&json[key.range()])).collect();
            names.len()
        }
        _ => return Val::Missing,
    };
    Val::Number(Number::count(length as u64))
}

fn as_number(value: &Val<'_>) -> Option<Number> {
    match value {
        Val::Number(number) => Some(*number),
        _ => None,
    }
}

fn calculated<'a>(number: Option<Number>) -> Val<'a> {
    number.map_or(Val::NoNumber, Val::Number)
}

/// The text that a search inside `any`, `all` and `count` looks at (Conditions
/// reference, section 9). `None` when the item is missing.
fn item_text<'t, O: Outside>(item: &'t Val<'_>) -> Option<Cow<'t, str>> {
    Some(match item {
        Val::Missing | Val::NoNumber | Val::Moment(_) => return None,
        Val::Text(text) => Cow::Borrowed(text),
        Val::Json(ValueKind::String, json) => O::decode(json),
        Val::Json(_, json) => Cow::Owned(compact(json)),
        Val::Number(number) => Cow::Owned(number.to_json()),
        Val::Boolean(true) => Cow::Borrowed("true"),
        Val::Boolean(false) => Cow::Borrowed("false"),
        Val::Null => Cow::Borrowed("null"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cond::parse;
    use crate::cond::program::program;
    use crate::cond::stand_in::StandIn;

    fn test_subject(condition: &str, subject: &Subject<'_>) -> Truth {
        let tree =
            parse::<StandIn>(condition).unwrap_or_else(|error| panic!("{condition}: {error}"));
        test::<StandIn>(&program::<StandIn>(&tree), subject)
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
            ("1 == 1", Truth::True),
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
        assert_eq!(cases.len(), 319);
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
}
