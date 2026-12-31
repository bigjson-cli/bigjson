//! Random chains on the columns of random chunks: what they say is what the links say,
//! one by one. `tests/stages_property.rs` compares chains without columns.
//!
//! The chunk and one of the links are those of the property test of the columns, and
//! the other links ask for the values that the chunk has.

use std::cell::Cell;

use proptest::prelude::*;
use proptest::sample::Index;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

use super::{Link, compile_chain, joined_text, words};
use crate::cancel::Cancel;
use crate::column::{Column, Records, Summary};
use crate::cond::columns::chunks::TestChunk;
use crate::cond::columns::property_tests::{Case, cases};
use crate::cond::{ChunkColumns, Condition, compile, field_path};
use crate::error::Error;
use crate::scan::{children, validate};

/// The most links beside the one of the case.
const MORE_LINKS: usize = 5;

#[derive(Clone, Debug)]
struct Chained {
    case: Case,
    /// The text of each link, and whether it is a rest.
    stages: Vec<(String, bool)>,
    /// Records that are broken in one of the ways of `words`.
    broken: Vec<(Index, usize)>,
    /// More records that were not read.
    unread: Vec<Index>,
}

impl Chained {
    fn chunk(&self) -> TestChunk {
        let texts = self.case.records.iter();
        let mut texts: Vec<_> = texts.map(|text| text.as_bytes().to_vec()).collect();
        for (at, way) in &self.broken {
            let at = at.index(texts.len());
            let text = &self.case.records[at];
            if text.starts_with('{') && text.ends_with('}') {
                texts[at] = words::broken(text, *way);
            }
        }
        let more = self.unread.iter().map(|at| at.index(texts.len()));
        let unread: Vec<_> = self.case.unread.iter().copied().chain(more).collect();
        let fields = self.case.fields.split(' ').map(field_path);
        let fields = fields.map(|field| field.expect("it is a path")).collect();
        let mut chunk = TestChunk::new(texts, &unread, fields);
        chunk.read_again();
        if let Some(field) = self.case.without
            && let Some(column) = chunk.columns.get_mut(field)
        {
            *column = None;
        }
        chunk.knows_number = self.case.knows_number;
        chunk
    }

    fn links(&self) -> Vec<Link<'_>> {
        let links = self.stages.iter();
        links
            .map(|(text, is_rest)| Link {
                text,
                is_rest: *is_rest,
                is_search: false,
                search_in: None,
            })
            .collect()
    }

    /// Each link alone.
    fn alone(&self) -> Vec<(Condition, bool)> {
        let alone = self.stages.iter().map(|(text, is_rest)| {
            let condition = compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
            (condition, *is_rest)
        });
        alone.collect()
    }
}

fn lets_through(alone: &[(Condition, bool)], chunk: &TestChunk, at: usize) -> bool {
    let mut alone = alone.iter();
    alone.all(|(condition, is_rest)| chunk.truth(condition, at).is_true() != *is_rest)
}

/// The scalars in a JSON text, as a condition writes them. Those that are too long to
/// keep are among them.
fn literals_in(json: &str, literals: &mut Vec<String>) {
    if json.starts_with(['[', '{']) {
        for child in children(json.as_bytes()).flatten() {
            literals_in(&json[child.value.span.range()], literals);
        }
    } else {
        literals.push(json.to_owned());
        // A date as a date literal too.
        let text = json.trim_matches('"');
        if text.starts_with("20") && text.len() < json.len() && compile(text).is_ok() {
            literals.push(text.to_owned());
        }
    }
}

fn chained() -> impl Strategy<Value = Chained> {
    let case = cases().prop_flat_map(|case| {
        let mut literals = Vec::new();
        for text in &case.records {
            if validate(text.as_bytes()).is_ok() {
                literals_in(text, &mut literals);
            }
        }
        literals.sort_unstable();
        literals.dedup();
        let stages = (words::conditions(literals), any::<bool>());
        (
            Just(case),
            // Hardly a record is left at the end of a long chain.
            prop_oneof![
                prop::collection::vec(stages.clone(), 0..=1),
                prop::collection::vec(stages, 0..=MORE_LINKS),
            ],
            (any::<Index>(), any::<bool>()),
            prop::collection::vec((any::<Index>(), 0..words::WAYS), 0..6),
            prop_oneof![2 => Just(Vec::new()), 1 => prop::collection::vec(any::<Index>(), 1..4)],
        )
    });
    case.prop_map(|(case, mut stages, (at, is_rest), broken, unread)| {
        let own = (case.condition.clone(), is_rest);
        stages.insert(at.index(stages.len() + 1), own);
        Chained {
            case,
            stages,
            broken,
            unread,
        }
    })
}

/// Sets the signal at a certain question.
struct Stopped<'a> {
    chunk: &'a TestChunk,
    /// How many questions come before that.
    left: Cell<usize>,
    cancel: Cancel,
}

impl Stopped<'_> {
    fn note(&self) {
        match self.left.get().checked_sub(1) {
            Some(left) => self.left.set(left),
            None => self.cancel.cancel(),
        }
    }
}

impl ChunkColumns for Stopped<'_> {
    fn records(&self) -> &Records {
        self.chunk.records()
    }

    fn first(&self) -> Option<u64> {
        self.chunk.first()
    }

    fn summary(&self, field: usize) -> Result<Option<&Summary>, Error> {
        self.note();
        self.chunk.summary(field)
    }

    fn column(&self, field: usize) -> Result<Option<&Column>, Error> {
        self.note();
        self.chunk.column(field)
    }
}

fn has(bits: &[u64], at: usize) -> bool {
    bits[at / 64] >> (at % 64) & 1 == 1
}

/// `BIGJSON_STAGE_CASES` sets another number.
fn number_of_cases() -> u32 {
    let number = std::env::var("BIGJSON_STAGE_CASES").ok();
    number.map_or(1_500, |number| number.parse().expect("it is a number"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(number_of_cases()))]

    #[test]
    fn columns_never_change_a_chain(chained in chained()) {
        let links = chained.links();
        let chain = compile_chain(&links);
        prop_assert!(chain.is_ok(), "{:?}: {:?}", links, chain.err());
        let chain = chain.expect("it compiles");
        let alone = chained.alone();
        let chunk = chained.chunk();
        let expected: Vec<_> = (0..chunk.len()).map(|at| lets_through(&alone, &chunk, at)).collect();
        for (at, &expected) in expected.iter().enumerate() {
            prop_assert_eq!(chunk.truth(&chain, at).is_true(), expected, "record {}", at);
        }
        if let Some(decided) = chunk.decide(&chain) {
            let decided = decided.expect("nothing fails here");
            let mistake = chunk.first_mistake(&chain, &decided);
            prop_assert!(mistake.is_none(), "{:?}: {}", links, mistake.unwrap_or_default());
            for (at, &expected) in expected.iter().enumerate() {
                let (matches, open) = (has(&decided.matches, at), has(&decided.open, at));
                prop_assert!(!(matches && open), "record {}", at);
                prop_assert!(open || matches == expected, "{:?}: record {}", links, at);
            }
        }
        // The copy is a condition as any other. Of the records that were not read it says
        // something else, because they are small here.
        let text = joined_text(&links).expect("each link compiles");
        let copy = compile(&text);
        prop_assert!(copy.is_ok(), "{}: {:?}", text, copy.err());
        let copy = copy.expect("it compiles");
        if let Some(decided) = chunk.decide(&copy) {
            let mistake = chunk.first_mistake(&copy, &decided.expect("nothing fails here"));
            prop_assert!(mistake.is_none(), "{}: {}", text, mistake.unwrap_or_default());
        }
    }

    #[test]
    fn a_chain_that_is_stopped_is_never_wrong(chained in chained(), left in 0..5_usize) {
        let chain = compile_chain(&chained.links()).expect("each link compiles");
        let chunk = chained.chunk();
        if let Some(plan) = chain.plan(&chunk.fields) {
            let whole = chunk.decide(&chain).expect("the same fields");
            let cancel = Cancel::new();
            let stopped = Stopped { chunk: &chunk, left: Cell::new(left), cancel: cancel.clone() };
            let decided = chain.on_columns(&plan, &stopped, &cancel);
            if cancel.is_cancelled() {
                prop_assert!(matches!(decided, Err(Error::Cancelled)), "{:?}", decided);
            } else {
                prop_assert_eq!(decided.ok(), whole.ok());
            }
        }
    }
}

/// The generator keeps what makes the tests above able to fail.
#[test]
fn the_chains_are_hard_enough() {
    const CASES: usize = 1_000;
    let mut runner = TestRunner::deterministic();
    let strategy = chained();
    let (mut served, mut all, mut open, mut matches, mut broken) = (0, 0, 0, 0, 0);
    let (mut below_a_rest, mut stopped) = (0, 0);
    for _ in 0..CASES {
        let chained = strategy.new_tree(&mut runner).expect("a case").current();
        let chain = compile_chain(&chained.links()).expect("each link compiles");
        let chunk = chained.chunk();
        let Some(decided) = chunk.decide(&chain) else {
            continue;
        };
        let decided = decided.expect("nothing fails here");
        served += 1;
        stopped += usize::from(chunk.asked().len() > 2);
        let count = |bits: &[u64]| bits.iter().map(|word| word.count_ones() as usize).sum();
        let (sure, may_be): (usize, usize) = (count(&decided.matches), count(&decided.open));
        all += chunk.len();
        matches += sure;
        open += may_be;
        below_a_rest += usize::from(sure > 0 && chained.stages.iter().any(|stage| stage.1));
        let of_broken = decided.matches.iter().zip(chunk.records().broken());
        broken += of_broken
            .map(|(matches, broken)| (matches & broken).count_ones() as usize)
            .sum::<usize>();
    }
    let shares = [
        ("an index serves", served, CASES / 2),
        ("records that surely match", matches, all / 20),
        ("broken records that surely match", broken, all / 200),
        ("records that are open", open, all / 20),
        ("chunks with a rest and a match", below_a_rest, CASES / 10),
        ("more than two questions", stopped, CASES / 10),
    ];
    println!("{all} records in {CASES} cases");
    for (what, found, _) in shares {
        println!("{what}: {found}");
    }
    for (what, found, least) in shares {
        assert!(found >= least, "{what}: {found} of at least {least}");
    }
}
