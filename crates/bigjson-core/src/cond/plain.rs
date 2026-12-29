//! Generated conditions and records, and a slow evaluator for them.
//!
//! The evaluator works on whole values in memory, in the plainest way that the
//! Conditions reference allows. It uses nothing of this crate, so that it cannot
//! repeat a mistake of it, and so that a test outside the crate can include this
//! file.

use std::cell::Cell;
use std::iter::Peekable;
use std::str::Chars;

use proptest::prelude::*;
use proptest::sample::select;

/// A condition, a record, and whether the one is true for the other.
#[derive(Clone, Debug)]
pub struct Sample {
    pub condition: String,
    /// The text of the record. It is not valid JSON when `broken`.
    pub record: String,
    /// `None`: unknown, because the record is broken.
    pub expected: Option<bool>,
}

/// The number that every record has.
pub const LINE: u64 = 7;

/// The most pairs of values that are gone through for one sample. Calculations on
/// several fans can have millions.
const WORK_MAX: usize = 100_000;

pub fn samples() -> impl Strategy<Value = Sample> {
    let any = (conditions(), records());
    prop_oneof![2 => any, 1 => on_long_fans()]
        .prop_flat_map(|parts| (Just(parts), prop::bool::weighted(0.2)))
        .prop_filter_map(
            "too many pairs of values",
            |((mut condition, value), broken)| {
                // `$index` and `$name` were made everywhere.
                condition.settle(false);
                sample(&condition, &value, broken)
            },
        )
}

/// Conditions on fans that are longer than what the engine holds at once in its
/// tests. Most conditions are decided by the first values. These need all of
/// them, or a pair that can be anywhere.
fn on_long_fans() -> impl Strategy<Value = (Condition, Json)> {
    let list = || prop::collection::vec(scalars(), 0..9).prop_map(Json::Array);
    let record = NAMES.map(|_| list()).prop_map(|lists| {
        let members = NAMES.into_iter().zip(lists);
        Json::Object(members.collect())
    });
    let number = select(&NUMBERS[..]).prop_map(Operand::Number);
    let part = prop_oneof![3 => fans(), 2 => number.clone()];
    let side = prop_oneof![fans(), chains(part)].boxed();

    let item = Operand::Path(Vec::new());
    let comparison = || select(&["==", "!=", ">", ">=", "<", "<="][..]);
    let passes = prop_oneof![
        Just(Condition::Bare(Operand::Boolean(true))),
        Just(Condition::Bare(item.clone())),
        (comparison(), number).prop_map(move |(operator, number)| {
            Condition::Compare(operator, item.clone(), number)
        }),
    ];
    let count = (side.clone(), passes, record.clone()).prop_map(|(fan, passes, record)| {
        // Compared with the right number, so that each value matters.
        let count = Operand::Items("count", Box::new(fan), Box::new(passes));
        let found = count.values(&place(&record, "", true, &Cell::new(0))).list;
        let found = match found.first() {
            Some(Found::Exact(found)) => *found,
            // A calculation without a fan has no items.
            _ => 0,
        };
        (
            Condition::Compare("==", count, Operand::Exact(found)),
            record,
        )
    });
    let compare = (comparison(), side.clone(), side, record);
    let compare = compare.prop_map(|(operator, left, right, record)| {
        (Condition::Compare(operator, left, right), record)
    });
    prop_oneof![count, compare]
}

/// Cases that went wrong once.
pub fn fixed_samples() -> Vec<Sample> {
    // Small letters in a text that is a moment.
    let text = Operand::Text("2026-12-15T07:00:00+07:00");
    let lower = Operand::Call("lower", Box::new(text));
    let date = Operand::Date(DATES[0].0, DATES[0].1);
    let cases = [(
        Condition::In(lower, false, vec![date]),
        Json::Object(Vec::new()),
    )];
    let cases = cases.into_iter();
    cases
        .filter_map(|(condition, record)| sample(&condition, &record, false))
        .collect()
}

fn place<'a>(value: &Json, record: &'a str, valid: bool, work: &'a Cell<usize>) -> Place<'a> {
    Place {
        line: LINE,
        bytes: record.len(),
        valid,
        record,
        whole: value.clone(),
        value: Found::Value(value.clone()),
        nested: false,
        index: 0,
        name: None,
        work,
    }
}

/// `None` when the condition is too slow for this evaluator.
fn sample(condition: &Condition, value: &Json, broken: bool) -> Option<Sample> {
    let mut record = String::new();
    value.write(&mut record, true);
    if broken {
        record.push(']');
    }
    let work = Cell::new(0);
    let place = place(value, &record, !broken, &work);
    let expected = condition.test(&place);
    if place.work.get() > WORK_MAX {
        return None;
    }
    let mut text = String::new();
    condition.write(&mut text);
    Some(Sample {
        expected,
        condition: text,
        record,
    })
}

// --------------------------------------------------------------------- records

#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Boolean(bool),
    Number(Number),
    Text(&'static str),
    Array(Vec<Json>),
    Object(Vec<(&'static str, Json)>),
}

/// A number as it is written, and its value when it is a 64-bit integer.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Number {
    text: &'static str,
    exact: Option<i128>,
    whole: bool,
}

const fn whole(text: &'static str, exact: i128) -> Number {
    Number {
        text,
        exact: Some(exact),
        whole: true,
    }
}

const fn double(text: &'static str, whole: bool) -> Number {
    Number {
        text,
        exact: None,
        whole,
    }
}

const NUMBERS: [Number; 16] = [
    whole("0", 0),
    whole("0.0", 0),
    whole("1", 1),
    whole("1.0", 1),
    whole("10e-1", 1),
    whole("2", 2),
    whole("3", 3),
    whole("10", 10),
    whole("1e1", 10),
    whole("9007199254740992", 9_007_199_254_740_992),
    whole("9007199254740993", 9_007_199_254_740_993),
    whole("18446744073709551615", 18_446_744_073_709_551_615),
    double("18446744073709551616", true),
    double("1e400", true),
    double("2.5", false),
    double("0.1", false),
];

/// Texts, with the moment that they name.
const TEXTS: [(&str, Option<i64>); 20] = [
    ("", None),
    ("a", None),
    ("ab", None),
    ("B", None),
    ("x\ny", None),
    ("\"", None),
    ("é😀", None),
    ("ΑΣ", None),
    ("2026-12-15", Some(1_797_292_800_000)),
    ("2026-12-15T07:00:00+07:00", Some(1_797_292_800_000)),
    ("2026-02-30", None),
    // Numbers, and what is close to one.
    ("12", None),
    (" 7.50\n", None),
    ("+3", None),
    ("1e400", None),
    ("9007199254740993", None),
    // JSON.
    (" [1, 2.50, \"a\"] ", None),
    ("{\"a\":{\"b\":2},\"b\":[3],\"a\":1.0}", None),
    ("[{\"a\":[1,2]},{\"a\":\"12\"}]", None),
    ("{\"a\":1", None),
];

/// Date literals, with their moments.
const DATES: [(&str, i64); 2] = [
    ("2026-12-15", 1_797_292_800_000),
    ("2026-12-14T23:59", 1_797_292_740_000),
];

const NAMES: [&str; 4] = ["a", "b", "c", "a b"];

fn scalars() -> impl Strategy<Value = Json> + Clone {
    prop_oneof![
        1 => Just(Json::Null),
        1 => any::<bool>().prop_map(Json::Boolean),
        3 => select(&NUMBERS[..]).prop_map(Json::Number),
        3 => select(&TEXTS[..]).prop_map(|(text, _)| Json::Text(text)),
    ]
}

fn records() -> impl Strategy<Value = Json> {
    let nested = scalars().prop_recursive(4, 40, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Json::Array),
            members(inner).prop_map(Json::Object),
        ]
    });
    // More items than the engine holds at once in its tests.
    let list = prop::collection::vec(scalars(), 0..9).prop_map(Json::Array);
    let value = prop_oneof![3 => nested.clone(), 2 => list];
    prop_oneof![
        9 => members(value).prop_map(Json::Object),
        1 => nested,
    ]
}

fn members(value: impl Strategy<Value = Json>) -> impl Strategy<Value = Vec<(&'static str, Json)>> {
    prop::collection::vec((select(&NAMES[..]), value), 0..5)
}

impl Json {
    fn write(&self, out: &mut String, spaces: bool) {
        let space = if spaces { " " } else { "" };
        match self {
            Self::Null => out.push_str("null"),
            Self::Boolean(value) => out.push_str(if *value { "true" } else { "false" }),
            Self::Number(number) => out.push_str(number.text),
            Self::Text(text) => write_text(text, out),
            Self::Array(items) => {
                out.push('[');
                for (at, item) in items.iter().enumerate() {
                    out.push_str(if at > 0 { "," } else { "" });
                    out.push_str(space);
                    item.write(out, spaces);
                }
                out.push(']');
            }
            Self::Object(members) => {
                out.push('{');
                for (at, (name, value)) in members.iter().enumerate() {
                    out.push_str(if at > 0 { "," } else { "" });
                    write_text(name, out);
                    out.push_str(space);
                    out.push(':');
                    out.push_str(space);
                    value.write(out, spaces);
                }
                out.push_str(space);
                out.push('}');
            }
        }
    }

    fn name_of_type(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Boolean(_) => "boolean",
            Self::Number(_) => "number",
            Self::Text(_) => "string",
            Self::Array(_) => "array",
            Self::Object(_) => "object",
        }
    }
}

/// The same in a record and in a condition.
fn write_text(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            'é' => out.push_str("\\u00e9"),
            other => out.push(other),
        }
    }
    out.push('"');
}

// ------------------------------------------------------------------ conditions

#[derive(Clone, Debug)]
enum Condition {
    And(Vec<Condition>),
    Or(Vec<Condition>),
    Not(Box<Condition>),
    Compare(&'static str, Operand, Operand),
    In(Operand, bool, Vec<Operand>),
    Text(&'static str, Operand, Operand),
    Is(Operand, bool, &'static str),
    Search(&'static str),
    Bare(Operand),
}

#[derive(Clone, Debug)]
enum Operand {
    Null,
    Boolean(bool),
    Number(Number),
    /// A number that was counted.
    Exact(i128),
    Text(&'static str),
    Date(&'static str, i64),
    Line,
    Bytes,
    Valid,
    Index,
    Name,
    Path(Vec<Step>),
    /// `$record` and steps.
    Record(Vec<Step>),
    Call(&'static str, Box<Operand>),
    /// `json` of an operand, and steps behind it.
    Json(Box<Operand>, Vec<Step>),
    Items(&'static str, Box<Operand>, Box<Condition>),
    Sum(Box<Operand>, Box<Operand>),
    Calculate(Box<Operand>, char, Box<Operand>),
    /// The same value in parentheses.
    Group(Box<Operand>),
    Negative(Box<Operand>),
    Test(Box<Condition>),
}

/// How strongly an operator binds.
fn strength(operator: char) -> u8 {
    if matches!(operator, '+' | '-') { 1 } else { 2 }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Name(&'static str),
    Position(i64),
    Each,
}

const KINDS: [&str; 9] = [
    "string", "number", "integer", "boolean", "null", "array", "object", "empty", "unique",
];

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = prop_oneof![
        5 => select(&NAMES[..]).prop_map(Step::Name),
        1 => (-2_i64..3).prop_map(Step::Position),
        2 => Just(Step::Each),
    ];
    prop::collection::vec(step, 0..4)
}

fn paths() -> impl Strategy<Value = Operand> {
    prop_oneof![
        5 => steps().prop_map(Operand::Path),
        1 => steps().prop_map(Operand::Record),
    ]
}

fn literals() -> impl Strategy<Value = Operand> {
    prop_oneof![
        1 => Just(Operand::Null),
        1 => any::<bool>().prop_map(Operand::Boolean),
        3 => select(&NUMBERS[..]).prop_map(Operand::Number),
        3 => select(&TEXTS[..]).prop_map(|(text, _)| Operand::Text(text)),
        1 => select(&DATES[..]).prop_map(|(text, moment)| Operand::Date(text, moment)),
    ]
}

/// Operators of one strength, and all of them.
const OPERATORS: [&[char]; 3] = [&['+', '-'], &['*', '/', '%'], &['+', '-', '*', '/', '%']];

/// Calculations from left to right, often with a fan in several places.
fn chains(operand: impl Strategy<Value = Operand> + Clone) -> impl Strategy<Value = Operand> {
    let part = prop_oneof![2 => operand, 1 => fans()];
    let operators = select(&OPERATORS[..]);
    operators.prop_flat_map(move |operators| {
        let others = prop::collection::vec((select(operators), part.clone()), 1..4);
        (part.clone(), others).prop_map(|(first, others)| {
            let others = others.into_iter();
            others.fold(first, |left, (operator, right)| {
                Operand::Calculate(Box::new(left), operator, Box::new(right))
            })
        })
    })
}

/// Paths that are likely to be there in a record.
fn fans() -> impl Strategy<Value = Operand> {
    select(&NAMES[..]).prop_map(|name| Operand::Path(vec![Step::Name(name), Step::Each]))
}

fn operands(condition: BoxedStrategy<Condition>) -> impl Strategy<Value = Operand> {
    let simple = prop_oneof![
        5 => paths(),
        1 => fans(),
        4 => literals(),
        1 => prop_oneof![Just(Operand::Line), Just(Operand::Bytes), Just(Operand::Valid)],
        1 => prop_oneof![Just(Operand::Index), Just(Operand::Name)],
    ];
    simple.prop_recursive(2, 6, 2, move |inner| {
        let boxed = inner.clone().prop_map(Box::new);
        prop_oneof![
            3 => (
                select(&["len", "type", "lower", "upper", "number", "text", "json"][..]),
                boxed.clone(),
            )
                .prop_map(|(name, value)| Operand::Call(name, value)),
            1 => (boxed.clone(), steps()).prop_map(|(text, steps)| Operand::Json(text, steps)),
            1 => (boxed.clone(), boxed.clone())
                .prop_map(|(array, value)| Operand::Sum(array, value)),
            1 => (
                select(&["exists", "missing"][..]),
                prop_oneof![
                    3 => paths(),
                    1 => (boxed.clone(), steps())
                        .prop_map(|(text, steps)| Operand::Json(text, steps)),
                ],
            )
                .prop_map(|(name, path)| Operand::Call(name, Box::new(path))),
            3 => (select(&["any", "all", "count"][..]), boxed.clone(), condition.clone())
                .prop_map(|(name, array, test)| Operand::Items(name, array, Box::new(test))),
            3 => chains(inner.clone()),
            1 => chains(inner.clone()).prop_map(|chain| Operand::Group(Box::new(chain))),
            1 => boxed.prop_map(Operand::Negative),
            1 => condition.clone().prop_map(|test| {
                // A value alone in parentheses stays that value.
                let is_value = matches!(test, Condition::Bare(_) | Condition::Search(_));
                let test = Box::new(test);
                Operand::Test(if is_value { Box::new(Condition::Not(test)) } else { test })
            }),
        ]
    })
}

fn conditions() -> impl Strategy<Value = Condition> {
    let search = select(&TEXTS[1..]).prop_map(|(text, _)| Condition::Search(text));
    let bare = paths().prop_map(Condition::Bare);
    prop_oneof![search, bare].prop_recursive(3, 24, 3, |inner| {
        let operand = operands(inner.clone().boxed()).boxed();
        prop_oneof![
            1 => prop::collection::vec(inner.clone(), 2..4).prop_map(Condition::And),
            1 => prop::collection::vec(inner.clone(), 2..4).prop_map(Condition::Or),
            1 => inner.prop_map(|inner| Condition::Not(Box::new(inner))),
            4 => (select(&["==", "!=", ">", ">=", "<", "<="][..]), operand.clone(), operand.clone())
                .prop_map(|(operator, left, right)| Condition::Compare(operator, left, right)),
            2 => (operand.clone(), any::<bool>(), prop::collection::vec(literals(), 0..4))
                .prop_map(|(value, negated, list)| Condition::In(value, negated, list)),
            2 => (
                select(&["contains", "icontains", "startswith", "endswith"][..]),
                operand.clone(),
                operand.clone(),
            )
                .prop_map(|(operator, left, right)| Condition::Text(operator, left, right)),
            2 => (operand.clone(), any::<bool>(), select(&KINDS[..]))
                .prop_map(|(value, negated, kind)| Condition::Is(value, negated, kind)),
            1 => operand.prop_map(|operand| match operand {
                Operand::Text("") => Condition::Search("a"),
                Operand::Text(text) => Condition::Search(text),
                Operand::Test(test) => *test,
                other => Condition::Bare(other),
            }),
        ]
    })
}

impl Condition {
    /// Puts something else in place of `$index` and `$name` where they cannot stand.
    fn settle(&mut self, is_inside: bool) {
        match self {
            Self::And(parts) | Self::Or(parts) => {
                parts.iter_mut().for_each(|part| part.settle(is_inside));
            }
            Self::Not(inner) => inner.settle(is_inside),
            Self::Compare(_, left, right) | Self::Text(_, left, right) => {
                left.settle(is_inside);
                right.settle(is_inside);
            }
            Self::In(value, ..) | Self::Is(value, ..) | Self::Bare(value) => {
                value.settle(is_inside);
            }
            Self::Search(_) => {}
        }
    }

    fn write(&self, out: &mut String) {
        let mut join = |parts: &[Self], between: &str| {
            for (at, part) in parts.iter().enumerate() {
                out.push_str(if at > 0 { between } else { "(" });
                part.write(out);
            }
            out.push(')');
        };
        match self {
            Self::And(parts) => join(parts, " and "),
            Self::Or(parts) => join(parts, " or "),
            Self::Not(inner) => {
                out.push_str("not ");
                inner.write(out);
            }
            Self::Compare(operator, left, right) | Self::Text(operator, left, right) => {
                left.write(out);
                *out += &format!(" {operator} ");
                right.write(out);
            }
            Self::In(value, negated, list) => {
                value.write(out);
                out.push_str(if *negated { " not in [" } else { " in [" });
                for (at, item) in list.iter().enumerate() {
                    out.push_str(if at > 0 { ", " } else { "" });
                    item.write(out);
                }
                out.push(']');
            }
            Self::Is(value, negated, kind) => {
                value.write(out);
                out.push_str(if *negated { " is not " } else { " is " });
                out.push_str(kind);
            }
            Self::Search(text) => write_text(text, out),
            Self::Bare(value) => value.write(out),
        }
    }

    fn has_path(&self) -> bool {
        match self {
            Self::And(parts) | Self::Or(parts) => parts.iter().any(Self::has_path),
            Self::Not(inner) => inner.has_path(),
            Self::Compare(_, left, right) | Self::Text(_, left, right) => {
                left.has_path() || right.has_path()
            }
            Self::In(value, ..) | Self::Is(value, ..) | Self::Bare(value) => value.has_path(),
            Self::Search(_) => false,
        }
    }

    fn test(&self, place: &Place<'_>) -> Option<bool> {
        match self {
            Self::And(parts) => {
                let results: Vec<_> = parts.iter().map(|part| part.test(place)).collect();
                if results.contains(&Some(false)) {
                    Some(false)
                } else if results.contains(&None) {
                    None
                } else {
                    Some(true)
                }
            }
            Self::Or(parts) => {
                let results: Vec<_> = parts.iter().map(|part| part.test(place)).collect();
                if results.contains(&Some(true)) {
                    Some(true)
                } else if results.contains(&None) {
                    None
                } else {
                    Some(false)
                }
            }
            Self::Not(inner) => inner.test(place).map(|result| !result),
            test if !place.valid && test.has_path() => None,
            test => Some(test.passes(place)),
        }
    }

    fn passes(&self, place: &Place<'_>) -> bool {
        match self {
            Self::Compare(operator, left, right) => {
                pairs(place, left, right, |a, b| compare(operator, a, b))
            }
            Self::Text(operator, left, right) => {
                pairs(place, left, right, |a, b| test_text(operator, a, b))
            }
            Self::In(value, negated, list) => {
                let is_listed = |value: &Found| {
                    list.iter()
                        .any(|item| equal(value, &item.values(place).list[0]))
                };
                let values = value.values(place).list;
                if *negated {
                    !values
                        .iter()
                        .any(|value| matches!(value, Found::NoNumber) || is_listed(value))
                } else {
                    values.iter().any(is_listed)
                }
            }
            Self::Is(value, negated, kind) => {
                value.values(place).list.iter().any(|value| {
                    !matches!(value, Found::NoNumber) && is_kind(value, kind) != *negated
                })
            }
            Self::Search(text) => {
                if !place.nested {
                    return place.record.contains(text);
                }
                match &place.value {
                    Found::Value(Json::Text(item)) => item.contains(text),
                    Found::Value(item) => {
                        let mut json = String::new();
                        item.write(&mut json, false);
                        json.contains(text)
                    }
                    Found::Owned(item) => item.contains(text),
                    Found::Exact(_) | Found::Double(_) => {
                        written(&place.value).is_some_and(|number| number.contains(text))
                    }
                    _ => false,
                }
            }
            Self::Bare(value) => value.values(place).list.iter().any(|value| {
                !matches!(
                    value,
                    Found::Missing
                        | Found::NoNumber
                        | Found::Value(Json::Null | Json::Boolean(false))
                )
            }),
            Self::And(_) | Self::Or(_) | Self::Not(_) => self.test(place) == Some(true),
        }
    }
}

// ------------------------------------------------------------------ evaluation

/// Where a condition is tested.
struct Place<'a> {
    line: u64,
    bytes: usize,
    valid: bool,
    record: &'a str,
    /// The record.
    whole: Json,
    /// The record, or the item.
    value: Found,
    nested: bool,
    /// Those of the item.
    index: usize,
    name: Option<&'static str>,
    /// How many pairs of values were gone through.
    work: &'a Cell<usize>,
}

impl Place<'_> {
    /// Whether there is time for all pairs of these values.
    fn has_time_for(&self, left: &Values, right: &Values) -> bool {
        let pairs = left.list.len() * right.list.len();
        self.work.set(self.work.get() + pairs);
        self.work.get() <= WORK_MAX
    }
}

#[derive(Clone, Debug)]
enum Found {
    Missing,
    NoNumber,
    Value(Json),
    /// A text that no record holds.
    Owned(String),
    /// A number that was calculated or counted.
    Exact(i128),
    Double(f64),
    Moment(i64),
}

struct Values {
    fan: bool,
    list: Vec<Found>,
}

fn one(value: Found) -> Values {
    Values {
        fan: false,
        list: vec![value],
    }
}

fn pairs(
    place: &Place<'_>,
    left: &Operand,
    right: &Operand,
    test: impl Fn(&Found, &Found) -> bool,
) -> bool {
    let (left, right) = (left.values(place), right.values(place));
    let mut left_values = left.list.iter();
    place.has_time_for(&left, &right) && left_values.any(|a| right.list.iter().any(|b| test(a, b)))
}

/// The steps of a path that has begun.
fn write_steps(steps: &[Step], out: &mut String) {
    for step in steps {
        match step {
            Step::Name(name) => {
                out.push('.');
                if name.contains(' ') {
                    write_text(name, out);
                } else {
                    out.push_str(name);
                }
            }
            Step::Position(at) => *out += &format!("[{at}]"),
            Step::Each => out.push_str("[*]"),
        }
    }
}

impl Operand {
    fn settle(&mut self, is_inside: bool) {
        match self {
            Self::Index if !is_inside => *self = Self::Line,
            Self::Name if !is_inside => *self = Self::Bytes,
            Self::Call(_, value)
            | Self::Json(value, _)
            | Self::Group(value)
            | Self::Negative(value) => value.settle(is_inside),
            Self::Items(_, array, condition) => {
                array.settle(is_inside);
                condition.settle(true);
            }
            Self::Sum(array, value) => {
                array.settle(is_inside);
                value.settle(true);
            }
            Self::Calculate(left, _, right) => {
                left.settle(is_inside);
                right.settle(is_inside);
            }
            Self::Test(test) => test.settle(is_inside),
            _ => {}
        }
    }

    fn write(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Boolean(value) => out.push_str(if *value { "true" } else { "false" }),
            Self::Number(number) => out.push_str(number.text),
            Self::Exact(number) => *out += &number.to_string(),
            Self::Text(text) => write_text(text, out),
            Self::Date(text, _) => out.push_str(text),
            Self::Line => out.push_str("$line"),
            Self::Bytes => out.push_str("$bytes"),
            Self::Valid => out.push_str("$valid"),
            Self::Index => out.push_str("$index"),
            Self::Name => out.push_str("$name"),
            Self::Path(steps) => {
                if !matches!(steps.first(), Some(Step::Name(_))) {
                    out.push('.');
                }
                write_steps(steps, out);
            }
            Self::Record(steps) => {
                out.push_str("$record");
                write_steps(steps, out);
            }
            Self::Json(value, steps) => {
                out.push_str("json(");
                value.write(out);
                out.push(')');
                write_steps(steps, out);
            }
            Self::Sum(array, value) => {
                out.push_str("sum(");
                array.write(out);
                out.push_str(", ");
                value.write(out);
                out.push(')');
            }
            Self::Call(name, value) => {
                *out += &format!("{name}(");
                value.write(out);
                out.push(')');
            }
            Self::Items(name, array, condition) => {
                *out += &format!("{name}(");
                array.write(out);
                out.push_str(", ");
                condition.write(out);
                out.push(')');
            }
            Self::Calculate(left, operator, right) => {
                let strength = strength(*operator);
                left.write_part(out, strength);
                *out += &format!(" {operator} ");
                right.write_part(out, strength + 1);
            }
            Self::Group(value) => {
                out.push('(');
                value.write(out);
                out.push(')');
            }
            Self::Negative(value) => {
                out.push_str("- (");
                value.write(out);
                out.push(')');
            }
            Self::Test(test) => {
                out.push('(');
                test.write(out);
                out.push(')');
            }
        }
    }

    /// Writes a side of a calculation, in parentheses only when its own operator
    /// is weaker than `limit`.
    fn write_part(&self, out: &mut String, limit: u8) {
        let is_weak =
            matches!(self, Self::Calculate(_, operator, _) if strength(*operator) < limit);
        if is_weak {
            out.push('(');
        }
        self.write(out);
        if is_weak {
            out.push(')');
        }
    }

    fn has_path(&self) -> bool {
        match self {
            Self::Path(_) | Self::Record(_) => true,
            Self::Call(_, value)
            | Self::Json(value, _)
            | Self::Negative(value)
            | Self::Group(value) => value.has_path(),
            Self::Sum(array, value) => array.has_path() || value.has_path(),
            Self::Items(_, array, condition) => array.has_path() || condition.has_path(),
            Self::Calculate(left, _, right) => left.has_path() || right.has_path(),
            Self::Test(test) => test.has_path(),
            _ => false,
        }
    }

    fn values(&self, place: &Place<'_>) -> Values {
        one(match self {
            Self::Null => Found::Value(Json::Null),
            Self::Boolean(value) => Found::Value(Json::Boolean(*value)),
            // It counts as calculated, and is not written as it stands there.
            Self::Number(number) => match number.exact {
                Some(exact) => Found::Exact(exact),
                None => Found::Double(number.text.parse().expect("it is a number")),
            },
            Self::Exact(number) => Found::Exact(*number),
            Self::Text(text) => Found::Value(Json::Text(text)),
            Self::Date(_, moment) => Found::Moment(*moment),
            Self::Line => Found::Exact(i128::from(place.line)),
            Self::Bytes => Found::Exact(place.bytes as i128),
            Self::Valid => Found::Value(Json::Boolean(place.valid)),
            Self::Test(test) => Found::Value(Json::Boolean(test.passes(place))),
            Self::Index => Found::Exact(place.index as i128),
            Self::Name => {
                let text = |name| Found::Value(Json::Text(name));
                place.name.map_or(Found::Missing, text)
            }
            Self::Path(steps) => return walk(&place.value, steps),
            Self::Record(steps) => return walk(&Found::Value(place.whole.clone()), steps),
            Self::Json(value, steps) => {
                let values = value.values(place);
                let mut fan = values.fan;
                let mut list = Vec::new();
                for value in &values.list {
                    let inside = walk(&call("json", value), steps);
                    fan |= inside.fan;
                    list.extend(inside.list);
                }
                return Values { fan, list };
            }
            Self::Group(value) => return value.values(place),
            Self::Call("exists", path) => {
                let is_there = |value: &Found| !matches!(value, Found::Missing | Found::NoNumber);
                let found = path.values(place).list.iter().any(is_there);
                Found::Value(Json::Boolean(found))
            }
            Self::Call("missing", path) => {
                let values = path.values(place).list;
                let missing = values.iter().all(|value| matches!(value, Found::Missing));
                Found::Value(Json::Boolean(missing))
            }
            Self::Call(name, value) => {
                let values = value.values(place);
                return Values {
                    fan: values.fan,
                    list: values.list.iter().map(|value| call(name, value)).collect(),
                };
            }
            Self::Sum(array, value) => {
                let items = match items(&array.values(place), place) {
                    Ok(items) => items,
                    Err(instead) => return one(instead.unwrap_or(Found::Missing)),
                };
                let values = items.iter().flat_map(|item| value.values(item).list);
                values.fold(Found::Exact(0), |sum, value| calculate(&sum, '+', &value))
            }
            Self::Items(name, array, condition) => {
                let items = match items(&array.values(place), place) {
                    Ok(items) => items,
                    Err(Some(instead)) => return one(instead),
                    Err(None) if *name == "count" => return one(Found::Missing),
                    Err(None) => return one(Found::Value(Json::Boolean(false))),
                };
                let total = items.len();
                let passed = items.iter();
                let passed = passed.filter(|item| condition.test(item) == Some(true));
                let passed = passed.count();
                match *name {
                    "count" => Found::Exact(passed as i128),
                    "any" => Found::Value(Json::Boolean(passed > 0)),
                    _ => Found::Value(Json::Boolean(passed == total)),
                }
            }
            Self::Negative(value) => {
                let values = value.values(place);
                let zero = Found::Exact(0);
                let list = values.list.iter();
                return Values {
                    fan: values.fan,
                    list: list.map(|value| calculate(&zero, '-', value)).collect(),
                };
            }
            Self::Calculate(left, operator, right) => {
                let (left, right) = (left.values(place), right.values(place));
                let mut list = Vec::new();
                let left_values = if place.has_time_for(&left, &right) {
                    &left.list[..]
                } else {
                    &[]
                };
                for a in left_values {
                    for b in &right.list {
                        list.push(calculate(a, *operator, b));
                    }
                }
                return Values {
                    fan: left.fan || right.fan,
                    list,
                };
            }
        })
    }
}

/// The places of the items that a call goes over. When there are none: "no number" as it
/// is, or nothing.
fn items<'a>(array: &Values, around: &Place<'a>) -> Result<Vec<Place<'a>>, Option<Found>> {
    let nameless = |values: Vec<Found>| values.into_iter().map(|value| (None, value)).collect();
    let items: Vec<(Option<&'static str>, Found)> = if array.fan {
        nameless(array.list.clone())
    } else {
        match &array.list[0] {
            Found::Value(Json::Array(items)) => {
                nameless(items.iter().cloned().map(Found::Value).collect())
            }
            Found::Value(Json::Object(members)) => {
                let mut items: Vec<(Option<&'static str>, Found)> = Vec::new();
                for (name, value) in members {
                    let value = Found::Value(value.clone());
                    match items.iter_mut().find(|(other, _)| *other == Some(*name)) {
                        Some(item) => item.1 = value,
                        None => items.push((Some(*name), value)),
                    }
                }
                items
            }
            Found::NoNumber => return Err(Some(Found::NoNumber)),
            _ => return Err(None),
        }
    };
    let items = items.into_iter().enumerate();
    let items = items.map(|(index, (name, value))| Place {
        whole: around.whole.clone(),
        value,
        nested: true,
        index,
        name,
        ..*around
    });
    Ok(items.collect())
}

fn walk(value: &Found, steps: &[Step]) -> Values {
    let Some((step, rest)) = steps.split_first() else {
        return one(value.clone());
    };
    let next = match (step, value) {
        (_, Found::NoNumber) => return one(Found::NoNumber),
        (Step::Name(name), Found::Value(Json::Object(members))) => {
            let member = members.iter().rev().find(|(other, _)| other == name);
            member.map(|(_, value)| value)
        }
        (Step::Position(at), Found::Value(Json::Array(items))) => {
            let at = if *at < 0 {
                items.len() as i64 + at
            } else {
                *at
            };
            usize::try_from(at).ok().and_then(|at| items.get(at))
        }
        (Step::Each, Found::Value(Json::Array(items))) => {
            let values = items
                .iter()
                .map(|item| walk(&Found::Value(item.clone()), rest));
            return Values {
                fan: true,
                list: values.flat_map(|values| values.list).collect(),
            };
        }
        _ => None,
    };
    match next {
        Some(next) => walk(&Found::Value(next.clone()), rest),
        None => one(Found::Missing),
    }
}

fn text_of(value: &Found) -> Option<&str> {
    match value {
        Found::Value(Json::Text(text)) => Some(text),
        Found::Owned(text) => Some(text),
        _ => None,
    }
}

/// The value as a 64-bit integer, if it is one, and as a double.
fn number_of(value: &Found) -> Option<(Option<i128>, f64)> {
    match value {
        Found::Value(Json::Number(number)) => {
            Some((number.exact, number.text.parse().expect("it is a number")))
        }
        Found::Exact(value) => Some((Some(*value), *value as f64)),
        Found::Double(value) => Some((None, *value)),
        _ => None,
    }
}

fn moment_of(value: &Found) -> Option<i64> {
    if let Found::Moment(moment) = value {
        return Some(*moment);
    }
    let text = text_of(value)?;
    let named = TEXTS
        .iter()
        .find(|(other, _)| other.eq_ignore_ascii_case(text));
    named?.1
}

fn call(name: &str, value: &Found) -> Found {
    if matches!(value, Found::NoNumber) {
        return Found::NoNumber;
    }
    match name {
        "type" => Found::Owned(
            match value {
                Found::Value(value) => value.name_of_type(),
                Found::Owned(_) => "string",
                Found::Exact(_) | Found::Double(_) => "number",
                _ => "missing",
            }
            .to_owned(),
        ),
        "len" => {
            let length = match value {
                Found::Value(Json::Array(items)) => Some(items.len()),
                Found::Value(Json::Object(members)) => {
                    let has = |name: &&&str| members.iter().any(|(other, _)| other == *name);
                    Some(NAMES.iter().filter(has).count())
                }
                other => text_of(other).map(|text| text.chars().count()),
            };
            length.map_or(Found::Missing, |length| Found::Exact(length as i128))
        }
        "number" => match value {
            Found::Value(Json::Boolean(value)) => Found::Exact(i128::from(*value)),
            other if number_of(other).is_some() => other.clone(),
            other => {
                let text = text_of(other).map(str::trim);
                let number = text.filter(|text| is_numeric(text)).map(read_number);
                match number {
                    Some((Some(exact), _)) => Found::Exact(exact),
                    Some((None, double)) if double.is_finite() => Found::Double(double),
                    _ => Found::Missing,
                }
            }
        },
        "text" => written(value).map_or(Found::Missing, Found::Owned),
        "json" => {
            let json = text_of(value).and_then(read_json);
            json.map_or(Found::Missing, Found::Value)
        }
        "lower" => text_of(value).map_or(Found::Missing, |text| Found::Owned(text.to_lowercase())),
        _ => text_of(value).map_or(Found::Missing, |text| Found::Owned(text.to_uppercase())),
    }
}

/// A value as `text` gives it.
fn written(value: &Found) -> Option<String> {
    match value {
        Found::Value(Json::Text(text)) => Some((*text).to_owned()),
        Found::Value(value) => {
            let mut json = String::new();
            value.write(&mut json, false);
            Some(json)
        }
        Found::Owned(text) => Some(text.clone()),
        Found::Exact(number) => Some(number.to_string()),
        // None of these is too large, except for one in the condition.
        Found::Double(number) if number.is_infinite() => None,
        // As JavaScript writes it.
        Found::Double(number) if !(1e-6..1e21).contains(&number.abs()) => {
            let text = format!("{number:e}");
            Some(if text.contains("e-") {
                text
            } else {
                text.replace('e', "e+")
            })
        }
        Found::Double(number) => Some(number.to_string()),
        Found::Missing | Found::NoNumber | Found::Moment(_) => None,
    }
}

/// `[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?`
fn is_numeric(text: &str) -> bool {
    let unsigned = |text: &str| text.strip_prefix(['+', '-']).unwrap_or(text).to_owned();
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (unsigned(mantissa), unsigned(exponent)),
        None => (unsigned(text), "0".to_owned()),
    };
    let digits = mantissa.replacen('.', "", 1);
    let are_digits = |text: &str| !text.is_empty() && text.bytes().all(|it| it.is_ascii_digit());
    are_digits(&digits) && are_digits(&exponent)
}

/// The value of a numeric text, as [`number_of`] gives it.
fn read_number(text: &str) -> (Option<i128>, f64) {
    let double = text.parse().expect("it is a number");
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let mut power: i64 = exponent.parse().expect("it is a number");
    let (before, after) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    power -= after.len() as i64;
    let Ok(mut digits) = format!("{before}{after}").parse::<i128>() else {
        return (None, double);
    };
    while power < 0 && digits % 10 == 0 {
        digits /= 10;
        power = if digits == 0 { 0 } else { power + 1 };
    }
    let range = -(1_i128 << 63)..(1_i128 << 64);
    let factor = u32::try_from(power).ok().filter(|power| *power < 30);
    let exact = factor.and_then(|power| digits.checked_mul(10_i128.pow(power)));
    (exact.filter(|exact| range.contains(exact)), double)
}

fn read_json(text: &str) -> Option<Json> {
    let mut signs = text.chars().peekable();
    let value = read_value(&mut signs)?;
    skip_spaces(&mut signs);
    signs.next().is_none().then_some(value)
}

/// The tests are short, so what they read stays in memory.
fn keep(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn skip_spaces(signs: &mut Peekable<Chars<'_>>) {
    while signs.next_if(|sign| " \t\n\r".contains(*sign)).is_some() {}
}

fn read_value(signs: &mut Peekable<Chars<'_>>) -> Option<Json> {
    skip_spaces(signs);
    match signs.peek()? {
        '"' => read_string(signs).map(Json::Text),
        '[' => {
            let items = read_parts(signs, ']', read_value)?;
            Some(Json::Array(items))
        }
        '{' => {
            let members = read_parts(signs, '}', |signs| {
                skip_spaces(signs);
                let name = read_string(signs)?;
                skip_spaces(signs);
                signs.next_if_eq(&':')?;
                Some((name, read_value(signs)?))
            })?;
            Some(Json::Object(members))
        }
        _ => {
            let mut word = String::new();
            while let Some(sign) =
                signs.next_if(|sign| sign.is_ascii_alphanumeric() || "+-.".contains(*sign))
            {
                word.push(sign);
            }
            match word.as_str() {
                "null" => Some(Json::Null),
                "true" => Some(Json::Boolean(true)),
                "false" => Some(Json::Boolean(false)),
                // Nothing that is made here is written with a zero in front.
                word if is_numeric(word)
                    && word.starts_with(|sign: char| sign.is_ascii_digit() || sign == '-')
                    && word.ends_with(|sign: char| sign.is_ascii_digit()) =>
                {
                    let (exact, double) = read_number(word);
                    Some(Json::Number(Number {
                        text: keep(word.to_owned()),
                        exact,
                        whole: exact.is_some() || double.fract() == 0.0 || double.is_infinite(),
                    }))
                }
                _ => None,
            }
        }
    }
}

/// What stands between two brackets, with commas between the parts.
fn read_parts<T>(
    signs: &mut Peekable<Chars<'_>>,
    end: char,
    part: impl Fn(&mut Peekable<Chars<'_>>) -> Option<T>,
) -> Option<Vec<T>> {
    signs.next();
    skip_spaces(signs);
    let mut parts = Vec::new();
    if signs.next_if_eq(&end).is_some() {
        return Some(parts);
    }
    loop {
        parts.push(part(signs)?);
        skip_spaces(signs);
        match signs.next()? {
            ',' => {}
            sign if sign == end => return Some(parts),
            _ => return None,
        }
    }
}

/// With the escapes that [`write_text`] writes.
fn read_string(signs: &mut Peekable<Chars<'_>>) -> Option<&'static str> {
    signs.next_if_eq(&'"')?;
    let mut text = String::new();
    loop {
        match signs.next()? {
            '"' => return Some(keep(text)),
            '\\' => match signs.next()? {
                'n' => text.push('\n'),
                'u' => {
                    let code: String = signs.by_ref().take(4).collect();
                    text.push(char::from_u32(u32::from_str_radix(&code, 16).ok()?)?);
                }
                sign @ ('"' | '\\') => text.push(sign),
                _ => return None,
            },
            '\n' => return None,
            sign => text.push(sign),
        }
    }
}

fn calculate(a: &Found, operator: char, b: &Found) -> Found {
    let (Some((exact_a, a)), Some((exact_b, b))) = (number_of(a), number_of(b)) else {
        return Found::NoNumber;
    };
    if b == 0.0 && matches!(operator, '/' | '%') {
        return Found::NoNumber;
    }
    let range = -(1_i128 << 63)..(1_i128 << 64);
    if let (Some(a), Some(b)) = (exact_a, exact_b) {
        let exact = match operator {
            '+' => Some(a + b),
            '-' => Some(a - b),
            '*' => a.checked_mul(b),
            '/' if a % b != 0 => None,
            '/' => Some(a / b),
            _ => Some(a % b),
        };
        if let Some(exact) = exact.filter(|exact| range.contains(exact)) {
            return Found::Exact(exact);
        }
    }
    let result = match operator {
        '+' => a + b,
        '-' => a - b,
        '*' => a * b,
        '/' => a / b,
        _ => a % b,
    };
    if !result.is_finite() {
        Found::NoNumber
    } else if result.fract() == 0.0 && range.contains(&(result as i128)) {
        Found::Exact(result as i128)
    } else {
        Found::Double(result)
    }
}

fn equal(a: &Found, b: &Found) -> bool {
    if matches!(a, Found::Moment(_)) || matches!(b, Found::Moment(_)) {
        return moment_of(a).is_some() && moment_of(a) == moment_of(b);
    }
    if let (Some(a), Some(b)) = (text_of(a), text_of(b)) {
        return a == b;
    }
    if let (Some((exact_a, a)), Some((exact_b, b))) = (number_of(a), number_of(b)) {
        return match (exact_a, exact_b) {
            (Some(a), Some(b)) => a == b,
            _ => a == b,
        };
    }
    match (a, b) {
        (Found::Value(a), Found::Value(b)) => equal_json(a, b),
        _ => false,
    }
}

fn equal_json(a: &Json, b: &Json) -> bool {
    let equal = |a: &Json, b: &Json| equal(&Found::Value(a.clone()), &Found::Value(b.clone()));
    match (a, b) {
        (Json::Null, Json::Null) => true,
        (Json::Boolean(a), Json::Boolean(b)) => a == b,
        (Json::Array(a), Json::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b))
        }
        (Json::Object(a), Json::Object(b)) => NAMES.iter().all(|name| {
            let last = |members: &[(&str, Json)]| {
                let member = members.iter().rev().find(|(other, _)| other == name);
                member.map(|(_, value)| value.clone())
            };
            match (last(a), last(b)) {
                (Some(a), Some(b)) => equal(&a, &b),
                (None, None) => true,
                _ => false,
            }
        }),
        _ => false,
    }
}

fn compare(operator: &str, a: &Found, b: &Found) -> bool {
    if matches!(a, Found::NoNumber) || matches!(b, Found::NoNumber) {
        return false;
    }
    match operator {
        "==" => return equal(a, b),
        "!=" => return !equal(a, b),
        _ => {}
    }
    let order = if matches!(a, Found::Moment(_)) || matches!(b, Found::Moment(_)) {
        match (moment_of(a), moment_of(b)) {
            (Some(a), Some(b)) => a.partial_cmp(&b),
            _ => None,
        }
    } else if let (Some(a), Some(b)) = (text_of(a), text_of(b)) {
        a.chars().partial_cmp(b.chars())
    } else if let (Some((exact_a, a)), Some((exact_b, b))) = (number_of(a), number_of(b)) {
        match (exact_a, exact_b) {
            (Some(a), Some(b)) => a.partial_cmp(&b),
            _ => a.partial_cmp(&b),
        }
    } else {
        None
    };
    order.is_some_and(|order| match operator {
        ">" => order.is_gt(),
        ">=" => order.is_ge(),
        "<" => order.is_lt(),
        _ => order.is_le(),
    })
}

fn test_text(operator: &str, a: &Found, b: &Found) -> bool {
    if let ("contains", Found::Value(Json::Array(items))) = (operator, a) {
        return items
            .iter()
            .any(|item| equal(&Found::Value(item.clone()), b));
    }
    let (Some(a), Some(b)) = (text_of(a), text_of(b)) else {
        return false;
    };
    match operator {
        "contains" => a.contains(b),
        "icontains" => a.to_lowercase().contains(&b.to_lowercase()),
        "startswith" => a.starts_with(b),
        _ => a.ends_with(b),
    }
}

fn is_kind(value: &Found, kind: &str) -> bool {
    match (kind, value) {
        ("integer", Found::Value(Json::Number(number))) => number.whole,
        ("integer", Found::Exact(_)) => true,
        // One that is too large has been written without a fraction here.
        ("integer", Found::Double(value)) => value.fract() == 0.0 || value.is_infinite(),
        ("empty", Found::Value(Json::Array(items))) => items.is_empty(),
        ("empty", Found::Value(Json::Object(members))) => members.is_empty(),
        ("empty", other) => text_of(other) == Some(""),
        ("unique", Found::Value(Json::Array(items))) => (0..items.len()).all(|at| {
            !items[..at]
                .iter()
                .any(|other| equal_json_or_scalar(other, &items[at]))
        }),
        (_, Found::Value(value)) => value.name_of_type() == kind,
        (_, Found::Owned(_)) => kind == "string",
        (_, Found::Exact(_) | Found::Double(_)) => kind == "number",
        _ => false,
    }
}

fn equal_json_or_scalar(a: &Json, b: &Json) -> bool {
    equal(&Found::Value(a.clone()), &Found::Value(b.clone()))
}
