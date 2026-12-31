//! Random chains of stages against their links, one by one, and against their copy as
//! one text. The columns of field indexes have a test of their own,
//! `src/cond/chain/property_tests.rs`; here the whole way through a pass is tried.

mod pass_support;
#[path = "../src/cond/chain/words.rs"]
mod words;

use std::collections::HashSet;
use std::sync::Arc;
use std::thread;
use std::time::{Instant, SystemTime};

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Condition, Content, Link, Subject};
use bigjson_core::cond::{compile, compile_chain, field_path, joined_text};
use bigjson_core::container::{Chunk, Container, Walk};
use bigjson_core::error::Error;
use bigjson_core::fields::{FieldIndexes, FieldReader, Room};
use bigjson_core::jsonl::{Kept, Lines};
use bigjson_core::limits::{CHUNK_BYTES, FIELD_INDEXES_MAX_BYTES, TESTED_RECORD_MAX_BYTES};
use bigjson_core::pass::{Answered, Candidate, Count, Filtered, Passes, RecordTest, Verdict};
use bigjson_core::path::ContainerPath;
use bigjson_core::save::Matching;
use bigjson_core::saved::{IndexFolder, Seal};
use bigjson_core::scan::validate;
use bigjson_core::source::Identity;
use pass_support::{ByCondition, PATIENCE, workers};
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

/// A link with a text of its own. One that begins with [`SEARCH`] is a search.
type Stage = (String, bool);

const SEARCH: char = '\u{1}';

fn links(stages: &[Stage]) -> Vec<Link<'_>> {
    stages
        .iter()
        .map(|(text, is_rest)| {
            let search = text.strip_prefix(SEARCH);
            Link {
                text: search.unwrap_or(text),
                is_rest: *is_rest,
                is_search: search.is_some(),
                search_in: None,
            }
        })
        .collect()
}

/// A chain, and each of its links compiled alone.
struct Chain {
    whole: Condition,
    alone: Vec<(Condition, bool)>,
}

impl Chain {
    fn of(stages: &[Stage]) -> Self {
        let alone = stages.iter().map(|stage| {
            let (text, is_rest) = stage;
            let condition = if text.starts_with(SEARCH) {
                compile_chain(&links(std::slice::from_ref(stage))).map_err(|refused| refused.error)
            } else {
                compile(text)
            };
            let condition = condition.unwrap_or_else(|error| panic!("{text}: {error}"));
            (condition, *is_rest)
        });
        Self {
            alone: alone.collect(),
            whole: compile_chain(&links(stages)).expect("each link compiles"),
        }
    }

    /// What the links say, one after the other.
    fn lets_through(&self, subject: &Subject<'_>) -> bool {
        let mut alone = self.alone.iter();
        alone.all(|(condition, is_rest)| condition.test(subject).is_true() != *is_rest)
    }
}

// --------------------------------------------------------------------- records

const VALUES: [&str; 22] = [
    "1",
    "1.0",
    "2",
    "2.5",
    "-3",
    "0",
    "9007199254740992",
    "9007199254740993",
    "\"a\"",
    "\"\\u0061\"",
    "\"ab\"",
    "\"x and y\"",
    "\"(b\"",
    "\"\"",
    "\"2026-12-15\"",
    "\"2026-12-14T23:59Z\"",
    "null",
    "true",
    "false",
    "[]",
    "{}",
    "\"é\\n\"",
];

fn values() -> BoxedStrategy<String> {
    let scalar = select(&VALUES[..]).prop_map(str::to_owned);
    let inner = scalar.clone().prop_recursive(2, 6, 3, |inner| {
        let member = (select(&["b", "b", "c", "a"][..]), inner.clone())
            .prop_map(|(name, value)| format!("\"{name}\":{value}"));
        prop_oneof![
            prop::collection::vec(inner, 0..4).prop_map(|items| format!("[{}]", items.join(","))),
            prop::collection::vec(member, 0..3).prop_map(|all| format!("{{{}}}", all.join(","))),
        ]
    });
    prop_oneof![3 => scalar, 2 => inner].boxed()
}

/// A valid record. A field can be missing, and there can be another one with its name.
fn objects() -> BoxedStrategy<String> {
    let member = |name: &'static str| {
        prop::option::weighted(0.8, values()).prop_map(move |value| (name, value))
    };
    (member("a"), member("b"), member("c"), member("b"), 0..8_u8)
        .prop_map(|(a, b, c, again, twice)| {
            let all = [a, b, c, if twice == 0 { again } else { ("b", None) }];
            let all = all.into_iter().filter_map(|(name, value)| {
                let value = value?;
                Some(format!("\"{name}\":{value}"))
            });
            format!("{{{}}}", all.collect::<Vec<_>>().join(","))
        })
        .boxed()
}

#[derive(Clone, Debug)]
enum Body {
    Text(Vec<u8>),
    TooLarge(u64),
}

#[derive(Clone, Debug)]
struct Record {
    body: Body,
    number: Option<u64>,
    key: Option<&'static str>,
}

impl Record {
    fn subject(&self) -> Subject<'_> {
        Subject {
            content: match &self.body {
                Body::Text(text) => Content::Text(text),
                Body::TooLarge(bytes) => Content::TooLarge { bytes: *bytes },
            },
            number: self.number,
            key: self.key,
        }
    }
}

/// Valid, broken in each way, and too large to test, in a list or in an object.
fn records() -> BoxedStrategy<Record> {
    let body = prop_oneof![
        6 => objects().prop_map(|text| Body::Text(text.into_bytes())),
        1 => values().prop_map(|text| Body::Text(text.into_bytes())),
        3 => (objects(), 0..words::WAYS)
            .prop_map(|(object, way)| Body::Text(words::broken(&object, way))),
        2 => (1_u64..1_000).prop_map(|more| Body::TooLarge(TESTED_RECORD_MAX_BYTES + more)),
    ];
    let number = prop::option::weighted(0.9, 1_u64..12);
    let key = select(&[None, None, Some("a"), Some("k and x"), Some("")][..]);
    (body, number, key)
        .prop_map(|(body, number, key)| Record { body, number, key })
        .boxed()
}

fn stages(count: std::ops::Range<usize>) -> BoxedStrategy<Vec<Stage>> {
    let literals = VALUES.iter().filter(|text| !text.starts_with(['[', '{']));
    let literals = literals.map(|&text| text.to_owned()).collect();
    prop::collection::vec((words::conditions(literals), any::<bool>()), count).boxed()
}

/// What the page looks for, in the records here.
fn searches() -> impl Strategy<Value = Stage> {
    let text = select(
        &[
            "a", "A", "É\n", "x AND", "1", "{\"", "zz", "9007", "\\u0061",
        ][..],
    );
    text.prop_map(|text| (format!("{SEARCH}{text}"), false))
}

fn many_records() -> impl Strategy<Value = Vec<Record>> {
    prop::collection::vec(records(), 1..12)
}

/// `BIGJSON_STAGE_CASES` sets another number.
fn number_of_cases() -> u32 {
    let number = std::env::var("BIGJSON_STAGE_CASES").ok();
    number.map_or(1_500, |number| number.parse().expect("it is a number"))
}

/// Up to 6 links. The short ones come often, because hardly a record is left at the end
/// of a long one.
fn chains() -> impl Strategy<Value = Vec<Stage>> {
    prop_oneof![1 => stages(1..3), 1 => stages(1..7)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(number_of_cases()))]

    #[test]
    fn a_chain_is_its_links(stages in chains(), records in many_records()) {
        let chain = Chain::of(&stages);
        for record in &records {
            let subject = record.subject();
            let expected = chain.lets_through(&subject);
            prop_assert_eq!(chain.whole.test(&subject).is_true(), expected, "{:?}", record);
        }
    }

    #[test]
    fn a_chain_with_a_search_is_its_links(
        search in searches(),
        at in any::<prop::sample::Index>(),
        mut stages in stages(0..3),
        records in many_records(),
    ) {
        stages.insert(at.index(stages.len() + 1), search);
        let chain = Chain::of(&stages);
        for record in &records {
            let subject = record.subject();
            let expected = chain.lets_through(&subject);
            prop_assert_eq!(chain.whole.test(&subject).is_true(), expected, "{:?}", record);
            if let Body::Text(text) = &record.body {
                prop_assert!(!(expected && chain.whole.cannot_match(text)), "{:?}", record);
            }
        }
    }

    #[test]
    fn a_chain_is_its_text(stages in chains(), records in many_records()) {
        let chain = Chain::of(&stages);
        let text = joined_text(&links(&stages)).expect("each link compiles");
        let copy = compile(&text);
        prop_assert!(copy.is_ok(), "{}: {:?}", text, copy.err());
        let copy = copy.expect("it compiles");
        for record in &records {
            let subject = record.subject();
            let expected = chain.lets_through(&subject);
            prop_assert_eq!(copy.test(&subject).is_true(), expected, "{} on {:?}", text, record);
            if let Body::Text(record) = &record.body {
                prop_assert!(!(expected && copy.cannot_match(record)), "{}", text);
            }
        }
    }

    #[test]
    fn a_stage_and_its_rest_make_up_the_parent(
        parent in stages(0..6),
        filter in stages(1..2),
        records in many_records(),
    ) {
        let below = |is_rest: bool| {
            let mut stages = parent.clone();
            stages.push((filter[0].0.clone(), is_rest));
            Chain::of(&stages)
        };
        let (stage, rest) = (below(false), below(true));
        for record in &records {
            let subject = record.subject();
            let mut above = stage.alone[..parent.len()].iter();
            let is_there = above.all(|(one, is_rest)| one.test(&subject).is_true() != *is_rest);
            let (one, other) = (&stage.whole, &rest.whole);
            let found = [one, other].map(|chain| chain.test(&subject).is_true());
            let times = found.into_iter().filter(|&is_match| is_match).count();
            prop_assert_eq!(times, usize::from(is_there), "{:?}", record);
        }
    }

    #[test]
    fn what_is_skipped_does_not_match(stages in chains(), records in many_records()) {
        let chain = Chain::of(&stages);
        for record in &records {
            if let Body::Text(text) = &record.body
                && chain.whole.cannot_match(text)
            {
                prop_assert!(!chain.lets_through(&record.subject()), "{:?}", record);
            }
        }
    }
}

/// The generators keep what makes the tests above able to fail.
#[test]
fn the_chains_are_hard_enough() {
    const CASES: usize = 1_000;
    let mut runner = TestRunner::deterministic();
    let strategy = (chains(), many_records());
    let (mut all, mut matches, mut broken, mut too_large) = (0, 0, 0, 0);
    let (mut skipped, mut replaced, mut unlike_not) = (0, 0, 0);
    let mut faults = HashSet::new();
    for _ in 0..CASES {
        let (stages, records) = strategy.new_tree(&mut runner).expect("a case").current();
        let chain = Chain::of(&stages);
        let text = joined_text(&links(&stages)).expect("each link compiles");
        replaced += usize::from(text.contains("and not ("));
        // As if a rest were `not (…)`.
        let nots = stages.iter().map(|(text, is_rest)| {
            let not = if *is_rest { "not " } else { "" };
            format!("{not}({text})")
        });
        let nots = compile(&nots.collect::<Vec<_>>().join(" and ")).expect("it compiles");
        for record in &records {
            let subject = record.subject();
            let is_match = chain.whole.test(&subject).is_true();
            all += 1;
            matches += usize::from(is_match);
            unlike_not += usize::from(is_match != nots.test(&subject).is_true());
            match &record.body {
                Body::TooLarge(_) => too_large += usize::from(is_match),
                Body::Text(text) => {
                    skipped += usize::from(chain.whole.cannot_match(text));
                    if let Err(error) = validate(text) {
                        faults.insert(error.fault);
                        broken += usize::from(is_match);
                    }
                }
            }
        }
    }
    assert_eq!(faults.len(), 7, "{faults:?}");
    let shares = [
        ("match", matches, all / 5),
        ("match and are broken", broken, all / 30),
        ("match and are too large", too_large, all / 40),
        ("are skipped", skipped, all / 50),
        ("are another thing than `not`", unlike_not, all / 30),
        ("texts with something replaced", replaced, CASES / 5),
    ];
    println!("{all} records in {CASES} cases");
    for (what, found, _) in shares {
        println!("{what}: {found}");
    }
    for (what, found, least) in shares {
        assert!(found >= least, "{what}: {found} of at least {least}");
    }
}

// ---------------------------------------------------------------------- a pass

/// A chain that asks the indexes first, as the program does.
struct WithIndex {
    chain: Condition,
    reader: Option<FieldReader>,
    by_record: ByCondition,
}

impl RecordTest for WithIndex {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.by_record.test(record, cancel)
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        self.by_record.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        self.by_record.needs_number()
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        match &self.reader {
            Some(reader) => reader.answer(&self.chain, container, chunk, how.cancel),
            None => Ok(None),
        }
    }
}

/// A file in memory with indexes on some of its fields.
struct File {
    _place: tempfile::TempDir,
    text: Arc<Vec<u8>>,
    container: Arc<dyn Container>,
    indexes: Arc<FieldIndexes>,
}

impl File {
    fn new(text: Vec<u8>, fields: &[&str], passes: &Arc<Passes>) -> Self {
        let text = Arc::new(text);
        let identity = Identity {
            size: text.len() as u64,
            modified: SystemTime::UNIX_EPOCH,
            head: [0; 32],
            tail: [0; 32],
        };
        let place = tempfile::tempdir().expect("a folder");
        let folder = IndexFolder::new(place.path().join("indexes"), Seal::new([1; 32]));
        let kept = Kept::Session {
            folder: folder.clone(),
            identity,
        };
        let lines = Arc::new(Lines::new(Arc::clone(&text) as _, 0, Some(kept)));
        lines.index(&Cancel::new()).expect("it reads");
        let room = Room::new(FIELD_INDEXES_MAX_BYTES, 0);
        let indexes = FieldIndexes::open(&folder, &ContainerPath::File, &room);
        let container: Arc<dyn Container> = lines;
        let fields = fields
            .iter()
            .map(|name| field_path(name).expect("it is a path"));
        let build = indexes
            .build(&fields.collect::<Vec<_>>())
            .expect("it is made");
        ended(&passes.open(&container, "build", build, 0, 0, Arc::new(|| ())));
        Self {
            _place: place,
            text,
            container,
            indexes,
        }
    }

    /// What the links say of each line, one by one.
    fn plain(&self, chain: &Chain) -> Found {
        let mut found = Found::default();
        let mut start = 0;
        for (at, line) in self.text.split_inclusive(|&byte| byte == b'\n').enumerate() {
            let own = line.strip_suffix(b"\n").unwrap_or(line);
            let own = own.strip_suffix(b"\r").unwrap_or(own);
            let is_large = own.len() as u64 > TESTED_RECORD_MAX_BYTES;
            let subject = Subject {
                content: if is_large {
                    Content::TooLarge {
                        bytes: own.len() as u64,
                    }
                } else {
                    Content::Text(own)
                },
                number: Some(at as u64 + 1),
                key: None,
            };
            if chain.lets_through(&subject) {
                found.starts.push(start);
                found.broken += u64::from(!is_large && validate(own).is_err());
            }
            start += line.len() as u64;
        }
        found
    }

    /// Compares the chain without and with the indexes, and both with its links. The
    /// part that came from an index.
    fn check(&self, passes: &Arc<Passes>, stages: &[Stage]) -> Result<Count, TestCaseError> {
        let compiled = || compile_chain(&links(stages)).expect("each link compiles");
        let without: Arc<dyn RecordTest> = Arc::new(ByCondition(compiled()));
        let chain = compiled();
        let with: Arc<dyn RecordTest> = Arc::new(WithIndex {
            reader: self.indexes.reader(&chain),
            by_record: ByCondition(compiled()),
            chain,
        });
        let open =
            |name: &str, test| passes.open(&self.container, name, test, 0, 0, Arc::new(|| ()));
        // At the same time, so that they take turns.
        let passes_of_it = [open("without", without), open("with", with)];
        let counts = passes_of_it.each_ref().map(ended);
        let expected = self.plain(&Chain::of(stages));
        let lines = self.text.split_inclusive(|&byte| byte == b'\n').count() as u64;
        for (filtered, count) in passes_of_it.iter().zip(&counts) {
            prop_assert_eq!(&starts(filtered), &expected.starts);
            prop_assert_eq!(count.matched, expected.starts.len() as u64);
            prop_assert_eq!((count.checked, count.total), (lines, Some(lines)));
            prop_assert_eq!(count.broken, expected.broken);
            prop_assert_eq!(count.density.iter().sum::<u64>(), count.matched);
        }
        let [without, with] = counts;
        prop_assert_eq!(&with.density, &without.density);
        prop_assert_eq!(with.too_large, without.too_large);
        prop_assert!(without.from_index.abs() < 1e-9);
        // The next chain is a new one.
        drop(passes_of_it);
        passes.forget(&self.container);
        Ok(with)
    }
}

#[derive(Default)]
struct Found {
    starts: Vec<u64>,
    broken: u64,
}

fn starts(filtered: &Filtered) -> Vec<u64> {
    let mut in_order = filtered.in_order();
    let mut starts = Vec::new();
    while let Some(records) = in_order.next(&Cancel::new()).expect("it reads") {
        starts.extend(records.iter().map(|record| record.start));
    }
    starts
}

/// The count of a pass that has tested every record. It may take any time as long as it
/// goes on.
#[track_caller]
fn ended(filtered: &Filtered) -> Count {
    let (mut moved, mut checked) = (Instant::now(), 0);
    loop {
        let count = filtered.count();
        if count.done {
            return count;
        }
        if let Some(error) = filtered.failure() {
            panic!("the pass has failed: {error}");
        }
        if count.checked != checked {
            (moved, checked) = (Instant::now(), count.checked);
        }
        assert!(moved.elapsed() < 3 * PATIENCE, "the pass does not go on");
        thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// The records over and over again, with long texts between them, so that the file has
/// three chunks and is tested quickly.
fn file_of(records: &[Vec<u8>]) -> Vec<u8> {
    let size = CHUNK_BYTES as usize * 5 / 2;
    let mut text = Vec::with_capacity(size + (1 << 20));
    let mut round = 0;
    while text.len() < size {
        for record in records {
            text.extend(record);
            text.extend(if round % 3 == 0 { &b"\r\n"[..] } else { b"\n" });
        }
        let long = "x".repeat(20_000 + round % 7 * 9_000);
        text.extend(format!("{{\"a\":{},\"long\":\"{long}\"}}\n", round % 4).as_bytes());
        round += 1;
    }
    text
}

fn lines_of_a_file() -> impl Strategy<Value = Vec<Vec<u8>>> {
    let record = prop_oneof![
        4 => objects().prop_map(String::into_bytes),
        1 => (objects(), 0..words::WAYS).prop_map(|(object, way)| words::broken(&object, way)),
    ];
    prop::collection::vec(record, 8..60)
}

/// Half of `a`, `b`, `c` and `a.b`.
const INDEXED: [[&str; 2]; 4] = [["a", "b"], ["a.b", "c"], ["b", "c"], ["c", "a"]];

proptest! {
    // Each case is a file of 10 MiB, so a failure is not made small for minutes.
    #![proptest_config(ProptestConfig {
        max_shrink_iters: 20,
        ..ProptestConfig::with_cases(number_of_cases() / 150)
    })]

    #[test]
    fn a_pass_finds_the_chain(
        records in lines_of_a_file(),
        fields in select(&INDEXED[..]),
        chains in prop::collection::vec((stages(1..5), stages(1..2), any::<prop::sample::Index>()), 3),
        threads in 1..=3_usize,
    ) {
        let passes = Passes::new();
        let _workers = workers(&passes, threads);
        let file = File::new(file_of(&records), &fields, &passes);
        prop_assert_eq!(file.container.chunks().known, 3);
        for (mut stages, more, at) in chains {
            // One at least is a rest.
            let rest = (more[0].0.clone(), true);
            stages.insert(at.index(stages.len() + 1), rest);
            file.check(&passes, &stages)?;
        }
        // These are answered from the index, whichever fields it has.
        let field = fields[0];
        let sure = [(format!("{field} is not null"), true), (format!("{field} == 1"), true)];
        let count = file.check(&passes, &sure)?;
        prop_assert!(count.from_index > 0.7, "{}", count.from_index);
    }
}

/// The filter is answered from the index, and the search beside it from the records.
#[test]
fn an_index_does_not_answer_a_search() {
    let records = [
        br#"{"a":1,"b":"Timed out"}"#.to_vec(),
        br#"{"a":1,"b":"\u0074imed out"}"#.to_vec(),
        br#"{"a":1,"b":"ok"}"#.to_vec(),
        br#"{"a":2,"b":"timed out"}"#.to_vec(),
        br#"{"a":1,"b":"timed"#.to_vec(),
    ];
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let file = File::new(file_of(&records), &["a"], &passes);
    let stage = |text: &str| (text.to_owned(), false);
    let search = |text: &str| stage(&format!("{SEARCH}{text}"));
    let count = |stages: &[Stage]| {
        let count = file.check(&passes, stages);
        count.unwrap_or_else(|error| panic!("{stages:?}: {error}"))
    };
    let filter = count(&[stage("a == 1")]);
    assert!(filter.from_index > 0.7, "{}", filter.from_index);
    let both = count(&[search("TIMED"), stage("a == 1")]);
    assert!(both.matched > 0 && both.matched < filter.matched);
    assert_eq!(
        both.matched,
        count(&[stage("a == 1"), search("TIMED")]).matched
    );
    let alone = count(&[search("TIMED")]);
    assert!(alone.matched > both.matched && alone.from_index.abs() < 1e-9);
    // The index alone says that nothing is there.
    assert_eq!(count(&[search("TIMED"), stage("a == 9")]).matched, 0);
}

/// A line that no filter can read is in a rest, and does not count as too large there.
/// Below that rest it does, as soon as a filter reads a field.
#[test]
fn a_pass_counts_what_is_too_large() {
    let records = [
        br#"{"a":1,"b":"x"}"#.to_vec(),
        br#"{"a":2,"b":"y"}"#.to_vec(),
        br#"{"a":1,"b":"#.to_vec(),
        Vec::new(),
    ];
    let mut text = file_of(&records);
    let large = format!("{{\"a\":1,\"b\":\"{}\"}}\n", "x".repeat(64 << 20));
    let start = text.len() as u64;
    text.extend(large.as_bytes());
    drop(large);
    text.extend(file_of(&records));
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let file = File::new(text, &["a"], &passes);
    let stage = |text: &str, is_rest| (text.to_owned(), is_rest);
    for (stages, too_large, is_there) in [
        (&[stage("a == 1", false)][..], 1, false),
        (&[stage("a == 1", true)], 0, true),
        (&[stage("a == 1", true), stage("b == \"y\"", true)], 0, true),
        (
            &[stage("a == 1", true), stage("b == \"y\"", false)],
            1,
            false,
        ),
        (
            &[stage("a == 1", true), stage("$bytes > 100", false)],
            0,
            true,
        ),
        (
            &[stage("\"y\"", true), stage("$bytes > 100", true)],
            0,
            false,
        ),
        (
            &[stage("$bytes < 100", false), stage("a == 1", true)],
            0,
            false,
        ),
        (&[stage("$bytes < 100 and a == 1", true)], 0, true),
        // A search cannot say anything of it.
        (&[stage("\u{1}x", false)], 1, false),
        (
            &[stage("\u{1}x", false), stage("$bytes < 100", false)],
            0,
            false,
        ),
    ] {
        let count = file
            .check(&passes, stages)
            .unwrap_or_else(|error| panic!("{stages:?}: {error}"));
        assert_eq!(count.too_large, too_large, "{stages:?}");
        let found = file.plain(&Chain::of(stages));
        assert_eq!(found.starts.contains(&start), is_there, "{stages:?}");
    }
}
