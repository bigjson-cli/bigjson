//! Random conditions on random chunks: the columns never say what the full test does
//! not.
//!
//! A test file must have chunks with few different values. In well mixed ones hardly
//! any border is met, and one that is wrong goes unnoticed.

use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

use super::chunks::{Asked, TestChunk};
use super::field_path;
use crate::cond::compile;
use crate::limits::FIELD_VALUE_MAX_BYTES;
use crate::scan::children;

/// A chunk and a condition on it.
#[derive(Clone, Debug)]
pub(in crate::cond) struct Case {
    pub(in crate::cond) condition: String,
    pub(in crate::cond) records: Vec<String>,
    pub(in crate::cond) unread: Vec<usize>,
    /// Separated by spaces.
    pub(in crate::cond) fields: &'static str,
    /// The index of this field does not have the chunk.
    pub(in crate::cond) without: Option<usize>,
    pub(in crate::cond) knows_number: bool,
}

impl Case {
    pub(in crate::cond) fn chunk(&self) -> TestChunk {
        let records = self.records.iter().map(|text| text.as_bytes().to_vec());
        let fields = self.fields.split(' ').map(field_path);
        let fields = fields.map(|field| field.expect("it is a path")).collect();
        let mut chunk = TestChunk::new(records.collect(), &self.unread, fields);
        chunk.read_again();
        if let Some(column) = self.without.and_then(|field| chunk.columns.get_mut(field)) {
            *column = None;
        }
        chunk.knows_number = self.knows_number;
        chunk
    }
}

// ---------------------------------------------------------------------- values

const NUMBERS: [&str; 24] = [
    "1",
    "1.0",
    "1e0",
    "-0",
    "0",
    "2",
    "2.5",
    "-3",
    "10",
    "0.1",
    "7",
    "9007199254740992",
    "9007199254740993",
    "9007199254740992.0",
    "9007199254740994",
    "18446744073709551615",
    "18446744073709551616",
    "18446744073709551614",
    "1e400",
    "1e999",
    "-1e400",
    "-9223372036854775808",
    "5e-324",
    "1E2",
];

/// Numbers that differ, but in each list all are equal as doubles.
const CLOSE: [[&str; 4]; 2] = [
    [
        "9007199254740992",
        "9007199254740992.5",
        "9007199254740993",
        "9007199254740992.0",
    ],
    [
        "18446744073709551614",
        "18446744073709551615",
        "18446744073709551616",
        "18446744073709551617",
    ],
];

const DATES: [&str; 12] = [
    "\"2026-12-15\"",
    "\"2026-12-15T00:00Z\"",
    "\"2026-12-15T07:00:00+07:00\"",
    "\"2026-12-14T23:59\"",
    "\"2026-12-14T23:59:59.999Z\"",
    "\"2026-12-15T00:00:00.001\"",
    "\"2026-12-16\"",
    "\"2026-12-15t08:30\"",
    "\"\\u0032026-12-15\"",
    "\"2028-02-29\"",
    "\"1969-12-31T23:59\"",
    "\"2026-12-15T24:00\"",
];

const TEXTS: [&str; 19] = [
    "\"a\"",
    "\"\\u0061\"",
    "\"A\"",
    "\"ab\"",
    "\"b\"",
    "\"\"",
    "\"\\ud800\"",
    "\"\\ufffd\"",
    "\"\u{fffd}\"",
    "\"é\"",
    "\"\\u00e9\"",
    "\"x\\ny\"",
    "\"1\"",
    "\"true\"",
    "\"2026-02-30\"",
    "\"[1]\"",
    "\"a b\"",
    "\"{\\\"b\\\":1,\\\"b\\\":2}\"",
    "\" 12.50 \"",
];

fn owned(texts: &'static [&'static str]) -> BoxedStrategy<String> {
    select(texts).prop_map(str::to_owned).boxed()
}

/// Escapes that make a text long which says little.
fn long_text(letters: usize) -> String {
    format!("\"{}\"", "\\u0061".repeat(letters))
}

fn texts() -> BoxedStrategy<String> {
    prop_oneof![
        8 => owned(&TEXTS),
        1 => Just(long_text(160)),
        1 => Just(format!("\"{}\"", "a".repeat(200))),
        1 => Just(format!("\"{}\"", "a".repeat(160))),
    ]
    .boxed()
}

fn numbers() -> BoxedStrategy<String> {
    prop_oneof![
        3 => owned(&NUMBERS),
        2 => (-5_i32..20).prop_map(|number| number.to_string()),
        1 => (-20_i32..80).prop_map(|number| format!("{}", f64::from(number) / 4.0)),
    ]
    .boxed()
}

fn mixed() -> BoxedStrategy<String> {
    prop_oneof![
        4 => numbers(),
        3 => owned(&DATES),
        3 => texts(),
        2 => owned(&["null", "true", "false", "[]", "{}"]),
    ]
    .boxed()
}

/// Lists and objects with the names that the conditions ask for.
fn nested() -> BoxedStrategy<String> {
    let inner = mixed().prop_recursive(2, 8, 3, |inner| {
        prop_oneof![list_of(inner.clone().boxed()), object_of(inner.boxed())]
    });
    let inner = inner.boxed();
    prop_oneof![
        3 => list_of(inner.clone()),
        3 => object_of(inner),
        1 => mixed(),
    ]
    .boxed()
}

fn list_of(inner: BoxedStrategy<String>) -> BoxedStrategy<String> {
    prop::collection::vec(inner, 0..4)
        .prop_map(|items| format!("[{}]", items.join(",")))
        .boxed()
}

fn object_of(inner: BoxedStrategy<String>) -> BoxedStrategy<String> {
    // A name can come twice, and "b" can be written with an escape.
    let name = select(&["b", "b", "b", "c", "\\u0062"][..]);
    let members = prop::collection::vec((name, inner), 0..4);
    members
        .prop_map(|members| {
            let member = |(name, value): (&str, String)| format!("\"{name}\": {value}");
            let members: Vec<_> = members.into_iter().map(member).collect();
            format!("{{{}}}", members.join(", "))
        })
        .boxed()
}

fn too_long() -> BoxedStrategy<String> {
    let zeros = "0".repeat(FIELD_VALUE_MAX_BYTES);
    select(vec![
        long_text(200),
        format!("1{zeros}"),
        format!("2.{zeros}"),
        format!("\"2026-12-15T00:00:00.{zeros}Z\""),
        format!("[1,\"a\",{zeros}1]").replace(&zeros, &"1".repeat(FIELD_VALUE_MAX_BYTES)),
        format!("{{\"b\":\"a\",\"c\":2.{zeros}}}"),
    ])
    .boxed()
}

/// The different values of a field in the chunk. Often all are of one kind, because
/// only then a summary can decide for all records.
fn pool(is_parent: bool, is_few: bool) -> BoxedStrategy<Vec<String>> {
    let count = if is_few { 1..4_usize } else { 4..40 };
    let some = move |values| prop::collection::vec(values, count.clone()).boxed();
    if is_parent {
        return prop_oneof![8 => some(nested()), 1 => some(mixed())].boxed();
    }
    // One text that is no date, among dates.
    let nearly_dates = some(owned(&DATES)).prop_map(|mut dates| {
        dates.push("\"2026-02-30\"".to_owned());
        dates
    });
    prop_oneof![
        3 => some(numbers()),
        // Every comparison with one of them is on the border.
        2 => some(owned(&CLOSE[0])),
        2 => some(owned(&CLOSE[1])),
        3 => some(owned(&DATES)),
        2 => nearly_dates,
        2 => some(texts()),
        2 => some(mixed()),
        1 => some(nested()),
    ]
    .boxed()
}

// --------------------------------------------------------------------- records

/// How a record differs from those that have each field once.
#[derive(Clone, Copy, Debug)]
enum Odd {
    No,
    Twice,
    TwiceAndMissing,
    Broken(u8),
}

/// The members `a`, `b` and `c` of a record.
fn record(pools: &[Vec<String>; 3], missing: f64, long: f64) -> BoxedStrategy<String> {
    let member = |pool: &Vec<String>| {
        let value = prop_oneof![
            99 => select(pool.clone()),
            1 => if long > 0.0 { too_long() } else { select(pool.clone()).boxed() },
        ];
        if missing > 0.0 {
            prop::option::weighted(1.0 - missing, value).boxed()
        } else {
            value.prop_map(Some).boxed()
        }
    };
    let odd = prop_oneof![
        90 => Just(Odd::No),
        3 => Just(Odd::Twice),
        2 => Just(Odd::TwiceAndMissing),
        3 => (0_u8..5).prop_map(Odd::Broken),
    ];
    let values = (member(&pools[0]), member(&pools[1]), member(&pools[2]));
    (values, odd, select(pools[0].clone()))
        .prop_map(|((a, b, c), odd, other)| {
            let mut members = Vec::new();
            match odd {
                Odd::Twice => members.push(format!("\"a\":{other}")),
                // The last one counts, also when the path leads to nothing in it.
                Odd::TwiceAndMissing => {
                    members.push(format!("\"a\":{{\"b\":{other}}}"));
                    members.push("\"a\":{\"c\":2}".to_owned());
                }
                Odd::No | Odd::Broken(_) => {}
            }
            let both = [("a", a), ("b", b), ("c", c)];
            let both = both
                .into_iter()
                .filter_map(|(name, value)| Some((name, value?)));
            if !matches!(odd, Odd::TwiceAndMissing) {
                members.extend(both.map(|(name, value)| format!("\"{name}\":{value}")));
            }
            let text = format!("{{{}}}", members.join(","));
            match odd {
                Odd::Broken(0) => String::new(),
                Odd::Broken(1) => text[..text.len() - 1].to_owned(),
                Odd::Broken(2) => format!("{text}]"),
                Odd::Broken(3) => "a 1 \"x\" ppp".to_owned(),
                Odd::Broken(_) => format!("[{text}"),
                _ => text,
            }
        })
        .boxed()
}

// ------------------------------------------------------------------ conditions

/// The values in a JSON text that a condition can have as literals, as it writes
/// them.
fn literals_in(json: &str, literals: &mut Vec<String>) {
    match json.as_bytes()[0] {
        b'[' | b'{' => {
            for child in children(json.as_bytes()) {
                let child = child.expect("it is valid");
                literals_in(&json[child.value.span.range()], literals);
            }
        }
        b'"' => {
            literals.push(json.to_owned());
            // The date as a date literal too, and more often.
            let date = &json[1..json.len() - 1];
            if DATES.contains(&json) && !date.contains('\\') {
                literals.extend([date.to_owned(), date.to_owned(), date.to_owned()]);
            }
        }
        _ => literals.push(json.to_owned()),
    }
}

/// What conditions are made of: the paths, and the values of the chunk.
#[derive(Clone)]
struct Words {
    paths: Vec<&'static str>,
    /// For each path, in the same order.
    literals: Vec<Vec<String>>,
    /// Whether a function or a calculation often stands around a field.
    is_changed: bool,
    /// Whether most tests compare a field with a literal and do nothing else. These
    /// are the ones that a summary can answer.
    is_plain: bool,
}

const KINDS: [&str; 18] = [
    "string",
    "number",
    "integer",
    "boolean",
    "null",
    "array",
    "object",
    "email",
    "uuid",
    "date-time",
    "date",
    "ipv4",
    "url",
    "json",
    "int",
    "numeric",
    "empty",
    "unique",
];

const COMPARISONS: [&str; 10] = ["==", "!=", ">", ">=", "<", "<=", ">", ">=", "<", "<="];

const PATTERNS: [&str; 7] = [
    "/a/",
    "/^2026/",
    "/B$/i",
    "/^\\d+$/",
    "/^$/",
    "/./",
    "/(a|x\\ny)/",
];

/// Tests that read no field.
fn on_record() -> BoxedStrategy<String> {
    owned(&[
        "$valid",
        "$valid == false",
        "$line % 2 == 1",
        "$line > 120",
        "$bytes > 30",
        "$bytes < 12 and $valid",
        "\"a\"",
        "\"ppp\"",
        "/2026/",
        "$raw contains \"1\"",
        "$key == \"a\"",
        "1 == 1",
        "true",
        "1 == 2",
        "$line in [101, 105]",
        "any(5, b)",
        "missing(json($raw).a)",
        "sum(json($raw), 1) > 1",
        "any(5, $index == 1)",
        "any($record.a, $raw contains \"1\")",
    ])
}

impl Words {
    /// In 8 of 10 cases a value of the chunk.
    fn literal(&self, path: usize) -> BoxedStrategy<String> {
        let any = prop_oneof![
            numbers(),
            owned(&TEXTS),
            owned(&["2026-12-15", "2026-12-14T23:59", "2026-12-16", "2028-02-29"]),
            owned(&["null", "true", "false"]),
        ];
        if self.literals[path].is_empty() {
            return any.boxed();
        }
        // The neighbour of a large integer is not always in the chunk.
        let is_close = |list: &&[&'static str; 4]| {
            let mut literals = self.literals[path].iter();
            literals.any(|literal| list.contains(&&literal[..]))
        };
        let any = match CLOSE.iter().find(is_close) {
            Some(list) => owned(list),
            None => any.boxed(),
        };
        prop_oneof![8 => select(self.literals[path].clone()), 2 => any].boxed()
    }

    /// A path, or a function or a calculation of it.
    fn value(&self, path: usize) -> BoxedStrategy<String> {
        let name = self.paths[path];
        let literal = self.literal(path);
        let changed = prop_oneof![
            select(&["lower", "upper", "len", "type", "number", "text", "json"][..])
                .prop_map(move |function| format!("{function}({name})")),
            (
                select(&["+", "-", "*", "/", "%"][..]),
                prop_oneof![numbers(), literal]
            )
                .prop_map(move |(operator, number)| format!("({name} {operator} {number})")),
            Just(format!("(- {name})")),
            Just(format!("({name} + $line)")),
            Just(format!("({name} == 1)")),
            Just(format!("lower(upper({name}))")),
            Just(format!("json({name}).b")),
            Just(format!("json(text({name}))[*]")),
            Just(format!("sum({name}, .)")),
            Just(format!("sum({name}, . + $record.a)")),
        ];
        if self.is_changed {
            prop_oneof![1 => Just(name.to_owned()), 4 => changed].boxed()
        } else {
            Just(name.to_owned()).boxed()
        }
    }

    /// A test on an item, or on a member of it.
    fn on_item(&self, path: usize) -> BoxedStrategy<String> {
        let literal = self.literal(path);
        let item = select(&[".", ".", ".", "b", "c", "b[*]", "len(.)"][..]);
        prop_oneof![
            6 => (item.clone(), select(&COMPARISONS[..]), literal.clone())
                .prop_map(|(item, operator, literal)| format!("{item} {operator} {literal}")),
            1 => owned(&["\"a\"", "\"2026\"", "/a/i", "/^[1-9]/"]),
            1 => (item, select(&KINDS[..])).prop_map(|(item, kind)| format!("{item} is {kind}")),
            1 => owned(&[
                ".", "missing(b)", "$valid", "$raw contains \"a\"", "$line % 2 == 0",
                "$bytes > 30", "true", "any(., . == 1)", "not (. == \"a\")", "$key == \"a\"",
            ]),
            1 => literal.prop_map(|literal| format!(". in [{literal}, 5]")),
            3 => owned(&[
                ". == $record.a", "b == $record.b", "$record.c != .", "exists($record.a.b)",
                "any($record.b, . == 1) or any(., . == $record.a)", "$record.a[*] == .",
                "$index > 0", "$name == \"b\"", "$index == $record.b", "json(.) == 1",
                "text(.) == text($record.b)", "sum($record.a, .) > 1", "len($record) > 2",
            ]),
        ]
        .boxed()
    }

    /// A field itself against literals.
    fn comparison(&self) -> BoxedStrategy<String> {
        let words = self.clone();
        let paths = 0..self.paths.len();
        let test = paths.prop_flat_map(move |path| {
            let (name, literal) = (words.paths[path], words.literal(path));
            let list = prop::collection::vec(literal.clone(), 0..4);
            prop_oneof![
                6 => (select(&COMPARISONS[..]), literal.clone())
                    .prop_map(move |(operator, literal)| format!("{name} {operator} {literal}")),
                2 => (literal, select(&COMPARISONS[..]))
                    .prop_map(move |(literal, operator)| format!("{literal} {operator} {name}")),
                2 => (select(&["in", "not in"][..]), list).prop_map(move |(operator, list)| {
                    format!("{name} {operator} [{}]", list.join(", "))
                }),
            ]
        });
        test.boxed()
    }

    /// The smallest part between `and`, `or` and `not`.
    fn test(&self) -> BoxedStrategy<String> {
        if self.is_plain {
            let other = Self {
                is_plain: false,
                ..self.clone()
            };
            return prop_oneof![9 => self.comparison(), 1 => other.test()].boxed();
        }
        let words = self.clone();
        let on_field = (0..self.paths.len()).prop_flat_map(move |path| {
            let (value, literal) = (words.value(path), words.literal(path));
            let name = words.paths[path];
            let comparison = || select(&COMPARISONS[..]);
            let other = words.paths.clone();
            let list = prop::collection::vec(literal.clone(), 0..4);
            let words = &words;
            prop_oneof![
                12 => (value.clone(), comparison(), literal.clone())
                    .prop_map(|(value, operator, literal)| format!("{value} {operator} {literal}")),
                4 => (literal.clone(), comparison(), value.clone())
                    .prop_map(|(literal, operator, value)| format!("{literal} {operator} {value}")),
                5 => (value.clone(), select(&["in", "not in"][..]), list)
                    .prop_map(|(value, operator, list)| {
                        format!("{value} {operator} [{}]", list.join(", "))
                    }),
                3 => (
                    value.clone(),
                    select(&["contains", "icontains", "startswith", "endswith"][..]),
                    literal,
                )
                    .prop_map(|(value, operator, literal)| format!("{value} {operator} {literal}")),
                2 => (value.clone(), select(&PATTERNS[..]))
                    .prop_map(|(value, pattern)| format!("{value} matches {pattern}")),
                3 => (value.clone(), select(&["is", "is not"][..]), select(&KINDS[..]))
                    .prop_map(|(value, operator, kind)| format!("{value} {operator} {kind}")),
                2 => select(&["exists", "missing"][..])
                    .prop_map(move |function| format!("{function}({name})")),
                1 => value.clone(),
                4 => (select(&["any", "all"][..]), words.on_item(path))
                    .prop_map(move |(function, test)| format!("{function}({name}, {test})")),
                2 => (words.on_item(path), comparison(), 0..3)
                    .prop_map(move |(test, operator, count)| {
                        format!("count({name}, {test}) {operator} {count}")
                    }),
                2 => (value.clone(), comparison(), select(other))
                    .prop_map(|(value, operator, other)| format!("{value} {operator} {other}")),
                1 => (value, comparison(), owned(&["$line", "$bytes", "$valid", "$raw", "$key"]))
                    .prop_map(|(value, operator, meta)| format!("{value} {operator} {meta}")),
            ]
        });
        prop_oneof![
            8 => on_field,
            1 => on_record(),
        ]
        .boxed()
    }

    /// Up to three levels of `and`, `or` and `not` around the tests.
    fn condition(&self) -> BoxedStrategy<String> {
        let test = self.test();
        let nested = test
            .clone()
            .prop_recursive(3, 12, 3, |inner| {
                let parts = |least| prop::collection::vec(inner.clone(), least..4);
                prop_oneof![
                    3 => parts(2).prop_map(|parts| format!("({})", parts.join(" and "))),
                    3 => parts(2).prop_map(|parts| format!("({})", parts.join(" or "))),
                    2 => inner.clone().prop_map(|inner| format!("not ({inner})")),
                ]
            })
            .boxed();
        // Alone, a wrong answer is not hidden by another part.
        let join = select(&[" and ", " or "][..]);
        // A broken record is unknown on the left, and can be anything on the right.
        let pair = (any::<bool>(), test.clone(), join, on_record());
        let pair = pair.prop_map(|(is_negated, left, join, right)| {
            let not = if is_negated { "not " } else { "" };
            format!("{not}({left}{join}{right})")
        });
        prop_oneof![3 => test, 1 => pair, 3 => nested].boxed()
    }
}

/// The indexed fields, and the paths that conditions read.
fn layouts(is_parent: bool) -> impl Strategy<Value = (&'static str, Vec<&'static str>)> {
    let inside = vec![
        "a[*]", "a.b", "a[0]", "a[-1]", "a.b.c", "a[*].b", "a.b[*]", "a.b[1]",
    ];
    let layouts = if is_parent {
        vec![
            ("a", inside.clone()),
            ("a b", [&inside[..], &["b"]].concat()),
            ("a a.b", [&inside[..], &["a"]].concat()),
        ]
    } else {
        vec![
            ("a", vec!["a"]),
            ("a b", vec!["a", "a", "b"]),
            ("a", vec!["a", "a", "a", "c"]),
            ("b a", vec!["a", "a", "b", "c", "."]),
            ("a.b", vec!["a.b", "a.b", "a.b[*]", "a.b.c", "a"]),
        ]
    };
    select(layouts)
}

pub(in crate::cond) fn cases() -> impl Strategy<Value = Case> {
    let shape = (
        any::<bool>(),
        prop::bool::weighted(0.35),
        prop_oneof![5 => Just((true, false)), 4 => Just((false, true)), 1 => Just((false, false))],
    );
    let shape = shape.prop_flat_map(|(is_few, is_parent, (is_changed, is_plain))| {
        let layout = layouts(is_parent);
        (layout, Just((is_few, is_parent, is_changed, is_plain)))
    });
    let pools = shape.prop_flat_map(
        |((fields, paths), (is_few, is_parent, is_changed, is_plain))| {
            let is_inside = is_parent || fields == "a.b";
            (
                Just((fields, paths, is_changed, is_plain)),
                [
                    pool(is_inside, is_few),
                    pool(false, is_few),
                    pool(false, is_few),
                ],
                prop_oneof![2 => Just(0.0), 1 => Just(0.05), 1 => Just(0.4)],
                prop_oneof![1 => Just(0.0), 1 => Just(1.0)],
            )
        },
    );
    pools
        .prop_flat_map(
            |((fields, paths, is_changed, is_plain), pools, missing, long)| {
                let literals = paths.iter().map(|path| {
                    let field = match path.as_bytes()[0] {
                        b'b' => 1,
                        b'c' => 2,
                        _ => 0,
                    };
                    let mut literals = Vec::new();
                    for value in &pools[field] {
                        literals_in(value, &mut literals);
                    }
                    literals
                });
                let words = Words {
                    literals: literals.collect(),
                    paths,
                    is_changed,
                    is_plain,
                };
                let records = prop::collection::vec(record(&pools, missing, long), 1..90);
                (
                    words.condition(),
                    records,
                    Just(fields),
                    prop::option::weighted(0.2, any::<prop::sample::Index>()),
                    prop::option::weighted(0.1, 0..2_usize),
                    prop::bool::weighted(0.8),
                )
            },
        )
        .prop_map(
            |(condition, records, fields, unread, without, knows_number)| Case {
                unread: unread
                    .map(|at| at.index(records.len()))
                    .into_iter()
                    .collect(),
                condition,
                records,
                fields,
                without,
                knows_number,
            },
        )
}

/// `BIGJSON_COLUMN_CASES` sets another number.
fn number_of_cases() -> u32 {
    let number = std::env::var("BIGJSON_COLUMN_CASES").ok();
    number.map_or(2_000, |number| number.parse().expect("it is a number"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(number_of_cases()))]

    #[test]
    fn columns_never_change_a_result(case in cases()) {
        let condition = compile(&case.condition);
        prop_assert!(condition.is_ok(), "{}: {:?}", case.condition, condition.err());
        let condition = condition.expect("it compiles");
        let chunk = case.chunk();
        if let Some(decided) = chunk.decide(&condition) {
            let decided = decided.expect("nothing fails here");
            let mistake = chunk.first_mistake(&condition, &decided);
            prop_assert!(mistake.is_none(), "{}: {}", case.condition, mistake.unwrap_or_default());
        }
    }
}

/// The generator keeps what makes the test above able to fail.
#[test]
fn the_cases_are_hard_enough() {
    const CASES: usize = 1_000;
    let mut runner = TestRunner::deterministic();
    let strategy = cases();
    let (mut few, mut parent, mut changed, mut served) = (0, 0, 0, 0);
    let (mut by_summary, mut some_match, mut nothing_open, mut some_open) = (0, 0, 0, 0);
    let mut of_record = 0;
    for _ in 0..CASES {
        let case = strategy.new_tree(&mut runner).expect("a case").current();
        let chunk = case.chunk();
        let is_parent = case.fields.starts_with('a')
            && !case.fields.starts_with("a.b")
            && (case.condition.contains("a.b") || case.condition.contains("a["));
        parent += usize::from(is_parent);
        let around = [
            "len(", "type(", "lower(", "upper(", "number(", "text(", "json(", "sum(", " + ", " - ",
            " * ", "(- ",
        ];
        changed += usize::from(around.iter().any(|sign| case.condition.contains(sign)));
        let mut values = chunk.different_values();
        values.sort_unstable();
        few += usize::from(values.first().is_some_and(|&count| count <= 3));
        let condition = compile(&case.condition).expect("it compiles");
        let Some(decided) = chunk.decide(&condition) else {
            continue;
        };
        served += 1;
        of_record += usize::from(case.condition.contains("$record"));
        let decided = decided.expect("nothing fails here");
        let asked = chunk.asked();
        let is_read = asked.iter().any(|asked| matches!(asked, Asked::Column(_)));
        by_summary += usize::from(!is_read && !asked.is_empty());
        some_match += usize::from(decided.matches.iter().any(|&word| word != 0));
        let is_open = decided.open.iter().any(|&word| word != 0);
        some_open += usize::from(is_open);
        nothing_open += usize::from(!is_open);
    }
    let shares = [
        ("few values", few, 450),
        ("the parent is indexed", parent, 250),
        ("something around the field", changed, 250),
        ("an index serves", served, 700),
        ("the summary is enough", by_summary, 50),
        ("some match", some_match, 300),
        ("nothing is open", nothing_open, 300),
        ("some are open", some_open, 100),
        ("a call reads the record", of_record, 40),
    ];
    for (what, found, least) in shares {
        println!("{what}: {found} of {CASES}");
        assert!(found >= least, "{what}: {found} of {CASES}");
    }
}
