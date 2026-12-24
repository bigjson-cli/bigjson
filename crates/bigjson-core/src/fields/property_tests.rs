//! Random files, fields, conditions and accidents: a filter with the indexes says what
//! one without them says.
//!
//! As in the property test of the columns, a chunk must often have few different
//! values, or hardly any border of a summary is met.

use std::sync::Arc;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

use super::part::Step;
use super::test_support::*;
use crate::cancel::Cancel;
use crate::container::Container;
use crate::error::Error;
use crate::jsonl::Lines;

/// What happens to the file or its indexes after the first build.
#[derive(Clone, Debug)]
enum Accident {
    Nothing,
    /// The file grows. `saves`: its state is saved then.
    Growth {
        saves: bool,
    },
    /// A byte of one of the files of the indexes is another one.
    Damage(Index, Index, u8),
    /// Several bytes, in any of the files.
    Damages(Vec<(Index, Index, u8)>),
    /// Two of them have changed places.
    Exchange(Index, Index),
    /// Older copies of some are put back after more was built.
    OldCopies(Vec<bool>),
    /// One of them is cut.
    Cut(Index, Index),
    /// The file grew, was indexed, and bigjson was killed. It is cut back then, and
    /// grows in another way to the same size.
    LostGrowth,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Lines,
    List,
    Object,
}

#[derive(Clone, Debug)]
struct Case {
    shape: Shape,
    /// The records, and those of a second growth, which take the place of the last
    /// ones.
    records: Vec<String>,
    others: Vec<String>,
    ends_with_newline: bool,
    returns: bool,
    /// How much of the file is there at first.
    first: Index,
    chunk_bytes: u64,
    fields: &'static [&'static str],
    /// The paths in the conditions lead into the indexed field.
    is_parent: bool,
    /// Which chunks are built at first.
    built: Vec<bool>,
    saves_lists: bool,
    accident: Accident,
    starts_again: bool,
    threads: usize,
    conditions: Vec<String>,
}

// ---------------------------------------------------------------------- values

/// Two numbers of these are equal as doubles, and yet differ.
const NUMBERS: [&str; 14] = [
    "1",
    "1.0",
    "-0",
    "0",
    "2",
    "2.5",
    "-3",
    "10",
    "9007199254740992",
    "9007199254740993",
    "18446744073709551615",
    "18446744073709551616",
    "1e400",
    "1E2",
];

const TEXTS: [&str; 13] = [
    "\"2026-12-15\"",
    "\"2026-12-15T00:00Z\"",
    "\"2026-12-15T07:00:00+07:00\"",
    "\"2026-12-14T23:59:59.999Z\"",
    "\"2026-02-30\"",
    "\"a\"",
    "\"\\u0061\"",
    "\"ab\"",
    "\"\"",
    "\"\\ud800\"",
    "\"é\"",
    "\"1\"",
    "\"x\\ny\"",
];

const DATES: [&str; 3] = ["2026-12-15", "2026-12-14T23:59", "2026-12-16"];

fn owned(texts: &'static [&'static str]) -> BoxedStrategy<String> {
    select(texts).prop_map(str::to_owned).boxed()
}

fn scalar() -> BoxedStrategy<String> {
    prop_oneof![
        4 => owned(&NUMBERS),
        2 => (-5_i32..20).prop_map(|number| number.to_string()),
        4 => owned(&TEXTS),
        1 => owned(&["null", "true", "false", "[]", "{}"]),
    ]
    .boxed()
}

fn nested() -> BoxedStrategy<String> {
    let list = |inner| {
        prop::collection::vec(inner, 0..4)
            .prop_map(|items: Vec<String>| format!("[{}]", items.join(",")))
            .boxed()
    };
    let object = |inner| {
        let member = (select(&["b", "b", "c", "\\u0062"][..]), inner);
        prop::collection::vec(member, 0..3)
            .prop_map(|members: Vec<(&str, String)>| {
                let member = |(name, value)| format!("\"{name}\":{value}");
                let members: Vec<_> = members.into_iter().map(member).collect();
                format!("{{{}}}", members.join(","))
            })
            .boxed()
    };
    let inner = prop_oneof![3 => scalar(), 1 => list(scalar()), 1 => object(scalar())].boxed();
    prop_oneof![3 => list(inner.clone()), 3 => object(inner), 1 => scalar()].boxed()
}

/// The values of a field in one part of the file, often one to three.
fn pool(is_parent: bool) -> BoxedStrategy<Vec<String>> {
    let count = prop_oneof![3 => 1..4_usize, 1 => 4..20_usize];
    count
        .prop_flat_map(move |count| {
            let some = move |values| prop::collection::vec(values, count);
            if is_parent {
                return some(nested()).boxed();
            }
            prop_oneof![
                // All of one kind, because only then a summary decides for all.
                3 => some(owned(&NUMBERS)),
                2 => some(owned(&TEXTS[..4])),
                1 => some(owned(&TEXTS)),
                2 => some(scalar()),
            ]
            .boxed()
        })
        .boxed()
}

/// So many records whose values come from the same few.
fn part(is_parent: bool) -> impl Strategy<Value = Vec<String>> {
    let pools = (
        pool(is_parent),
        pool(false),
        select(vec![0.001, 0.001, 0.05, 0.4]),
    );
    pools.prop_flat_map(|(a, b, missing)| {
        let member = |pool: Vec<String>| {
            let value = prop_oneof![
                60 => select(pool),
                1 => Just(format!("\"{}\"", "\\u0061".repeat(200))),
            ];
            prop::option::weighted(1.0 - missing, value)
        };
        let odd = prop_oneof![30 => Just(0_u8), 5 => 1..6_u8];
        let record = (member(a), member(b), odd, 0..12_usize).prop_map(record);
        prop::collection::vec(record, 1..30)
    })
}

fn record((a, b, odd, spaces): (Option<String>, Option<String>, u8, usize)) -> String {
    let mut members = Vec::new();
    if odd == 1 {
        members.push("\"a\":{\"b\":1}".to_owned());
    }
    members.extend(b.map(|b| format!("\"b\":{b}")));
    members.extend(a.map(|a| format!("\"a\":{a}")));
    let text = format!("{{{}{}}}", members.join(","), " ".repeat(spaces));
    match odd {
        2 => String::new(),
        3 => text[..text.len() - 1].to_owned(),
        4 => format!("{text}]"),
        5 => "2026".to_owned(),
        _ => text,
    }
}

// ------------------------------------------------------------------ conditions

/// The scalars in the values of the records, as a condition writes them.
fn literals_of(records: &[String]) -> Vec<String> {
    let mut literals: Vec<String> = Vec::new();
    for word in NUMBERS.iter().chain(&TEXTS) {
        // Good enough: it stands somewhere in the file.
        let is_there = |record: &String| record.contains(&format!(":{word}"));
        if records.iter().any(is_there) {
            literals.push((*word).to_owned());
        }
    }
    literals.push("7".to_owned());
    literals
}

fn test(is_parent: bool, literals: Vec<String>) -> BoxedStrategy<String> {
    let paths: &[&str] = if is_parent {
        &["a[*]", "a.b", "a[0]", "a[-1]", "a[*].b", "a.b[*]", "a", "b"]
    } else {
        &["a", "a", "a", "b", "b", "c"]
    };
    let path = || select(paths);
    let literal = move || {
        prop_oneof![
            7 => select(literals.clone()),
            2 => owned(&DATES),
            1 => scalar().prop_filter("a literal", |text| !text.starts_with(['[', '{'])),
        ]
    };
    let compare = || select(&["==", "!=", "<", "<=", ">", ">="][..]);
    prop_oneof![
        8 => (path(), compare(), literal())
            .prop_map(|(path, sign, literal)| format!("{path} {sign} {literal}")),
        2 => (literal(), compare(), path())
            .prop_map(|(literal, sign, path)| format!("{literal} {sign} {path}")),
        3 => (path(), select(&["in", "not in"][..]), literal(), literal())
            .prop_map(|(path, sign, one, other)| format!("{path} {sign} [{one}, {other}]")),
        2 => (path(), select(&["contains", "startswith", "icontains"][..]), literal())
            .prop_map(|(path, sign, literal)| format!("{path} {sign} {literal}")),
        2 => (path(), select(&["is", "is not"][..]),
              select(&["string", "number", "date", "array", "null", "integer"][..]))
            .prop_map(|(path, sign, kind)| format!("{path} {sign} {kind}")),
        2 => (select(&["exists", "missing"][..]), path())
            .prop_map(|(function, path)| format!("{function}({path})")),
        3 => (select(&["len", "type", "lower"][..]), path(), compare(), literal())
            .prop_map(|(function, path, sign, literal)| {
                format!("{function}({path}) {sign} {literal}")
            }),
        2 => (path(), select(&["+", "-", "*"][..]), compare(), literal())
            .prop_map(|(path, sign, compare, literal)| {
                format!("{path} {sign} $line {compare} {literal}")
            }),
        2 => (select(&["any", "all"][..]), compare(), literal())
            .prop_map(|(function, sign, literal)| format!("{function}(a, . {sign} {literal})")),
        1 => (path(), compare(), path())
            .prop_map(|(one, sign, other)| format!("{one} {sign} {other}")),
        2 => owned(&[
            "$valid", "not $valid", "$line % 2 == 1", "$line > 20", "$bytes > 14", "\"a\"",
            "$raw contains \"1\"", "1 == 1", "$key contains \"1\"",
        ]),
    ]
    .boxed()
}

fn condition(is_parent: bool, literals: Vec<String>) -> BoxedStrategy<String> {
    let test = test(is_parent, literals);
    let nested = test.clone().prop_recursive(2, 6, 3, |inner| {
        let parts = || prop::collection::vec(inner.clone(), 2..4);
        prop_oneof![
            2 => parts().prop_map(|parts| format!("({})", parts.join(" and "))),
            2 => parts().prop_map(|parts| format!("({})", parts.join(" or "))),
            1 => inner.clone().prop_map(|inner| format!("not ({inner})")),
        ]
    });
    prop_oneof![1 => test, 1 => nested].boxed()
}

// ----------------------------------------------------------------------- cases

fn accident() -> impl Strategy<Value = Accident> {
    prop_oneof![
        1 => Just(Accident::Nothing),
        2 => any::<bool>().prop_map(|saves| Accident::Growth { saves }),
        2 => (any::<Index>(), any::<Index>(), 1..=255_u8)
            .prop_map(|(file, at, byte)| Accident::Damage(file, at, byte)),
        2 => prop::collection::vec((any::<Index>(), any::<Index>(), 1..=255_u8), 2..8)
            .prop_map(Accident::Damages),
        2 => (any::<Index>(), any::<Index>())
            .prop_map(|(one, other)| Accident::Exchange(one, other)),
        2 => prop::collection::vec(any::<bool>(), 6).prop_map(Accident::OldCopies),
        2 => (any::<Index>(), any::<Index>()).prop_map(|(file, at)| Accident::Cut(file, at)),
        2 => Just(Accident::LostGrowth),
    ]
}

fn cases() -> impl Strategy<Value = Case> {
    let shape =
        prop_oneof![6 => Just(Shape::Lines), 1 => Just(Shape::List), 1 => Just(Shape::Object)];
    let start = (shape, prop::bool::weighted(0.25), accident());
    let parts = start.prop_flat_map(|(shape, is_parent, accident)| {
        // A document does not grow.
        let can_happen = shape == Shape::Lines
            || !matches!(accident, Accident::Growth { .. } | Accident::LostGrowth);
        let accident = if can_happen {
            accident
        } else {
            Accident::Nothing
        };
        let records = prop::collection::vec(part(is_parent), 1..7);
        let others = part(is_parent);
        (Just((shape, is_parent, accident)), records, others)
    });
    parts
        .prop_flat_map(|(start, records, others)| {
            let (_, is_parent, _) = start;
            let records: Vec<String> = records.concat();
            let mut all = records.clone();
            all.extend(others.clone());
            let conditions = condition(is_parent, literals_of(&all));
            let fields: Vec<&'static [&'static str]> = if is_parent {
                vec![&["a"], &["a", "b"], &["a", "a.b"]]
            } else {
                vec![&["a"], &["a", "b"], &["b", "a"], &["a.b", "a"]]
            };
            (
                (Just(start), Just(records), Just(others), select(fields)),
                prop::collection::vec(conditions, 1..4),
                (any::<bool>(), any::<bool>(), any::<Index>()),
                prop_oneof![1 => 1..200_u64, 3 => 200..2_500_u64],
                prop_oneof![
                    1 => prop::collection::vec(Just(true), 1),
                    1 => prop::collection::vec(any::<bool>(), 1..12)
                ],
                (any::<bool>(), any::<bool>(), 1..=3_usize),
            )
        })
        .prop_map(
            |(
                ((shape, is_parent, accident), records, others, fields),
                conditions,
                (ends_with_newline, returns, first),
                chunk_bytes,
                built,
                (saves_lists, starts_again, threads),
            )| Case {
                // With more chunks an index is given up, because it is larger than the
                // small file. That happens in one case of eight.
                chunk_bytes: if chunk_bytes % 8 == 0 {
                    chunk_bytes
                } else {
                    let bytes: usize = records.iter().map(|record| record.len() + 12).sum();
                    chunk_bytes.max(bytes as u64 / 60 + 1)
                },
                shape,
                records,
                others,
                ends_with_newline,
                returns,
                first,
                fields,
                is_parent,
                built,
                saves_lists,
                accident,
                starts_again,
                threads,
                conditions,
            },
        )
}

/// What a case has met, so that a test can see that the cases are hard.
#[derive(Debug, Default)]
struct Met {
    answered: bool,
    answered_after_accident: bool,
    by_summary: bool,
    some_match: bool,
    was_refused: bool,
    lost_pieces: bool,
}

/// Bigjson ends: nobody writes the files any more. A build that has failed can still
/// have a thread at work, and the result of a filter holds its reader.
fn end(workers: &Workers, container: &Arc<dyn Container>, indexes: Arc<super::FieldIndexes>) {
    workers.passes.forget(container);
    let left = Arc::downgrade(&indexes);
    drop(indexes);
    let started = Instant::now();
    while left.strong_count() > 0 {
        assert!(started.elapsed() < PATIENCE, "somebody still has them");
        std::thread::sleep(Duration::from_micros(200));
    }
}

impl Case {
    fn text(&self, records: &[String]) -> Vec<u8> {
        match self.shape {
            Shape::Lines => {
                let end = if self.returns { "\r\n" } else { "\n" };
                let mut text = records.join(end);
                if self.ends_with_newline {
                    text.push_str(end);
                }
                text.into_bytes()
            }
            Shape::List | Shape::Object => {
                // A broken record would end the document.
                let is_valid = |record: &&String| crate::scan::validate(record.as_bytes()).is_ok();
                let valid = records.iter().filter(is_valid);
                let is_list = self.shape == Shape::List;
                let item = |(at, record): (usize, &String)| {
                    if is_list {
                        record.clone()
                    } else {
                        format!("\"k{at}\": {record}")
                    }
                };
                let items: Vec<String> = valid.enumerate().map(item).collect();
                let items = items.join(if self.returns { " ,\n" } else { "," });
                if is_list {
                    format!("[{items}]").into_bytes()
                } else {
                    format!("{{{items}}}\n").into_bytes()
                }
            }
        }
    }

    fn container(&self, text: &[u8]) -> (Option<Arc<Lines>>, Arc<dyn Container>) {
        if self.shape == Shape::Lines {
            let lines = lines(text, self.chunk_bytes);
            (Some(Arc::clone(&lines)), dynamic(&lines))
        } else {
            (None, document(text, self.chunk_bytes).1)
        }
    }

    /// Does the whole case. An `Err` says what went wrong.
    fn run(&self) -> Result<Met, TestCaseError> {
        let mut met = Met::default();
        let workers = workers(self.threads);
        let whole = self.text(&self.records);
        let grows = matches!(
            self.accident,
            Accident::Growth { .. } | Accident::LostGrowth
        );
        let first = if grows {
            self.first.index(whole.len() + 1)
        } else {
            whole.len()
        };
        let mut site = Site::new();
        site.save_state(first);
        let (lines_then, mut container) = self.container(&whole[..first]);
        let mut indexes = site.open();

        // The first build, or a part of it.
        self.build_some(&indexes, &*container, &mut met)?;
        if self.saves_lists {
            indexes.save().expect("it writes");
        }
        self.compare(&workers, &container, &indexes, &mut met, false)?;

        match &self.accident {
            Accident::Nothing => {}
            // The only index was given up, because it was too large.
            Accident::Damage(..)
            | Accident::Damages(_)
            | Accident::Exchange(..)
            | Accident::Cut(..)
                if site.files().is_empty() => {}
            Accident::Damages(damages) => {
                for (file, at, byte) in damages {
                    let files = site.files();
                    let (name, bytes) = files.iter().nth(file.index(files.len())).expect("a file");
                    let mut bytes = bytes.clone();
                    if !bytes.is_empty() {
                        let at = at.index(bytes.len());
                        bytes[at] ^= byte;
                    }
                    std::fs::write(site.files_path().join(name), bytes).expect("it writes");
                }
            }
            Accident::Exchange(one, other) => {
                let files = site.files();
                let file = |at: &Index| files.iter().nth(at.index(files.len())).expect("a file");
                let (one, other) = (file(one), file(other));
                std::fs::write(site.files_path().join(one.0), other.1).expect("it writes");
                std::fs::write(site.files_path().join(other.0), one.1).expect("it writes");
            }
            Accident::OldCopies(put_back) => {
                let old = site.files();
                match workers.build(&indexes, &container, self.fields) {
                    Ok(_) => {}
                    Err(error) => {
                        prop_assert!(matches!(error, Error::IndexRefused { .. }), "{error}");
                        met.was_refused = true;
                    }
                }
                indexes.save().expect("it writes");
                if !old.is_empty() {
                    std::fs::create_dir_all(site.files_path()).expect("it is made");
                }
                for ((name, bytes), _) in old.iter().zip(put_back).filter(|(_, back)| **back) {
                    std::fs::write(site.files_path().join(name), bytes).expect("it writes");
                }
            }
            Accident::Growth { saves } => {
                let lines = lines_then.expect("only lines grow");
                grow(&lines, whole.clone());
                self.build_some(&indexes, &*container, &mut met)?;
                if *saves {
                    site.save_state(whole.len());
                }
            }
            Accident::Damage(file, at, byte) => {
                let files = site.files();
                let (name, bytes) = files.iter().nth(file.index(files.len())).expect("a file");
                let mut bytes = bytes.clone();
                if !bytes.is_empty() {
                    let at = at.index(bytes.len());
                    bytes[at] ^= byte;
                }
                std::fs::write(site.files_path().join(name), bytes).expect("it writes");
            }
            Accident::Cut(file, at) => {
                let files = site.files();
                let (name, bytes) = files.iter().nth(file.index(files.len())).expect("a file");
                let bytes = &bytes[..at.index(bytes.len() + 1)];
                std::fs::write(site.files_path().join(name), bytes).expect("it writes");
            }
            Accident::LostGrowth => {
                let lines = lines_then.expect("only lines grow");
                grow(&lines, whole.clone());
                let before: u64 = indexes.list().iter().map(|index| index.bytes).sum();
                self.build_some(&indexes, &*container, &mut met)?;
                if self.saves_lists {
                    indexes.save().expect("it writes");
                }
                let after: u64 = indexes.list().iter().map(|index| index.bytes).sum();
                met.lost_pieces = after > before;
                // The old bytes, and others up to the same size.
                let mut other = whole[..first].to_vec();
                other.extend(self.text(&self.others));
                other.resize(whole.len(), b'\n');
                end(&workers, &container, indexes);
                site.start_again();
                site.save_state(other.len());
                container = self.container(&other).1;
                indexes = site.open();
            }
        }
        let has_other_sizes = matches!(
            self.accident,
            Accident::Cut(..) | Accident::Exchange(..) | Accident::OldCopies(_)
        );
        if self.starts_again || has_other_sizes {
            end(&workers, &container, indexes);
            site.start_again();
            indexes = site.open();
        }
        self.compare(&workers, &container, &indexes, &mut met, true)?;

        // A whole build mends everything.
        let size = usize::try_from(container.bytes().size()).expect("it is small");
        site.save_state(size);
        match workers.build(&indexes, &container, self.fields) {
            Ok(_) => {
                self.compare(&workers, &container, &indexes, &mut met, true)?;
                // A damaged part is noticed only when it is read, and mended then.
                workers
                    .build(&indexes, &container, self.fields)
                    .expect("it was not too large before");
                let last = container.chunks().known;
                for index in indexes.list() {
                    // Without a chunk nobody asks a build for anything.
                    prop_assert_eq!(index.built.is_some(), last > 0);
                    prop_assert!(index.chunks <= last);
                    prop_assert!(index.chunks + 2 >= last, "{} of {last}", index.chunks);
                }
            }
            Err(error) => {
                prop_assert!(matches!(error, Error::IndexRefused { .. }), "{error}");
                met.was_refused = true;
            }
        }
        self.compare(&workers, &container, &indexes, &mut met, true)?;
        // A build that was refused can still have a thread that deletes files.
        end(&workers, &container, indexes);
        prop_assert_eq!(site.room.used(), site.on_disk());
        Ok(met)
    }

    fn build_some(
        &self,
        indexes: &Arc<super::FieldIndexes>,
        container: &dyn Container,
        met: &mut Met,
    ) -> Result<(), TestCaseError> {
        let test = indexes.build(&paths(self.fields)).expect("it is made");
        for chunk in 0..container.chunks().known {
            let place = usize::try_from(chunk).expect("it is small") % self.built.len();
            if !self.built[place] {
                continue;
            }
            match do_chunk(&*test, container, chunk, &Cancel::new()) {
                Ok(_) => {}
                Err(Error::IndexRefused { .. }) => met.was_refused = true,
                Err(error) => prop_assert!(false, "{error}"),
            }
        }
        Ok(())
    }

    fn compare(
        &self,
        workers: &Workers,
        container: &Arc<dyn Container>,
        indexes: &Arc<super::FieldIndexes>,
        met: &mut Met,
        is_after: bool,
    ) -> Result<(), TestCaseError> {
        for condition in &self.conditions {
            let (expected, _) = workers.filter(container, condition, None);
            let steps = watch(indexes);
            let (found, share) = workers.filter(container, condition, Some(indexes));
            prop_assert_eq!(&found, &expected, "{}", condition);
            let (summaries, bodies) = (
                count_steps(&steps, Step::Summary).1,
                count_steps(&steps, Step::Body).1,
            );
            met.answered |= share > 0.0;
            met.answered_after_accident |= is_after && share > 0.0;
            met.by_summary |= summaries > bodies;
            met.some_match |= found.matched > 0 && found.matched < found.checked && share > 0.0;
        }
        Ok(())
    }
}

/// `BIGJSON_FIELD_CASES` sets another number.
fn number_of_cases() -> u32 {
    let number = std::env::var("BIGJSON_FIELD_CASES").ok();
    number.map_or(256, |number| number.parse().expect("it is a number"))
}

proptest! {
    #![proptest_config(ProptestConfig {
        max_shrink_iters: 200,
        ..ProptestConfig::with_cases(number_of_cases())
    })]

    #[test]
    fn indexes_never_change_a_filter(case in cases()) {
        case.run()?;
    }
}

/// The generator keeps what makes the test above able to fail.
#[test]
fn the_cases_are_hard_enough() {
    const CASES: usize = 200;
    let mut runner = TestRunner::deterministic();
    let strategy = cases();
    let mut counts = [0; 14];
    for _ in 0..CASES {
        let case = strategy.new_tree(&mut runner).expect("a case").current();
        let met = case.run().expect("nothing is wrong");
        let is = |accident: &str| format!("{:?}", case.accident).starts_with(accident);
        let facts = [
            met.answered,
            met.answered_after_accident,
            met.by_summary,
            met.some_match,
            met.lost_pieces,
            case.is_parent,
            is("Growth"),
            is("Damage("),
            is("Damages"),
            is("Exchange"),
            is("OldCopies"),
            is("Cut"),
            is("LostGrowth"),
            case.shape != Shape::Lines,
        ];
        for (count, fact) in counts.iter_mut().zip(facts) {
            *count += usize::from(fact);
        }
    }
    // Of 200 cases.
    let least = [150, 140, 50, 100, 10, 35, 12, 12, 12, 12, 12, 12, 12, 30];
    let is_enough = counts
        .iter()
        .zip(least)
        .all(|(count, least)| *count >= least);
    assert!(is_enough, "{counts:?}, at least {least:?}");
}
