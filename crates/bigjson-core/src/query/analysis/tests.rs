//! The work of an analysis grows with the text and the fields and not faster, whatever they
//! are. The steps are counted, because a time tells that badly.

use std::thread;

use proptest::prelude::*;

use super::*;
use crate::cond::STACK_BYTES;
use crate::path::{FieldPath, FieldStep};
use crate::profile::{Field, SeenType};

fn profile(names: impl Iterator<Item = String>) -> Profile {
    let field = |name| Field {
        path: FieldPath(vec![FieldStep::Key(name)]),
        presence: 0.5,
        types: vec![(SeenType::String, 1.0)],
        values: Vec::new(),
        numbers: None,
        format: None,
    };
    Profile {
        fields: names.map(field).collect(),
        ..Profile::default()
    }
}

/// Checks the steps of an analysis at the end of each text.
fn is_linear(profile: &Profile, texts: &[(&str, String)]) {
    let names = profile.fields.iter().map(|field| match &field.path.0[..] {
        [FieldStep::Key(name)] => name.len() + 1,
        _ => 0,
    });
    let names: usize = names.sum();
    with_a_stack(|| {
        for (what, text) in texts {
            assert!(text.len() as u64 <= QUERY_MAX_BYTES, "{what}");
            println!("{what}");
            // The letters of the names are read only to compare them with what is typed.
            let names = if text.ends_with('.') { 0 } else { 2 * names };
            let most = 200_000 + 16 * (text.len() + profile.fields.len()) + names;
            let steps = work::steps_of(most, || {
                let _ = analyze(text, text.len(), ContainerKind::List, false, Some(profile));
            });
            assert!(steps > 0, "{what}: nothing is counted");
        }
    });
}

fn with_a_stack(check: impl FnOnce() + Send) {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn_scoped(scope, check).expect("a thread");
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

#[test]
fn the_work_grows_with_the_text() {
    let many = |before: &str, part: &str, count: usize, after: &str| {
        format!("{before}{}{after}", part.repeat(count))
    };
    let closed = |count| many(&"(".repeat(count), "}", count, "");
    let fields = profile((0..10_000).map(|at| format!("field_{at}")));
    is_linear(
        &fields,
        &[
            ("braces that close nothing", closed(30_000)),
            ("the most of them", closed(131_000)),
            (
                "braces in a function",
                format!("$.map(r=>{}", closed(60_000)),
            ),
            (
                "braces behind one that is open",
                format!("$.map(r=>({{a:{}", closed(60_000)),
            ),
            (
                "spreads of spreads",
                many(
                    "$.map(r=>({...r}))",
                    ".map(r=>({...r,...r}))",
                    13,
                    ".map(r=>r.",
                ),
            ),
            (
                "more spreads of spreads",
                many(
                    "$.map(r=>({...r}))",
                    ".map(r=>({...r,...r}))",
                    1_000,
                    ".map(r=>r.",
                ),
            ),
            (
                "many spreads of the record",
                many("$.map(r=>({", "...r,", 50_000, "})."),
            ),
            (
                "a long body that is asked for often",
                format!(
                    "$.map(r=>{}",
                    many(&"1+".repeat(20_000), "", 0, "1).map(x=>({")
                ) + &many("", "...x.a,", 5_000, "})."),
            ),
            (
                "a long body with commas",
                many("$.map(r=>[", "1,", 20_000, "1]).map(x=>({")
                    + &many("", "...x.a,", 5_000, "})."),
            ),
            (
                "names in many brackets",
                many("$.map(r=>", "(", 36_000, "({") + &many("", "...q,", 20_000, "})."),
            ),
            (
                "names in many functions",
                many("$.map(r=>", "r.map(s=>", 12_000, "({") + &many("", "...q,", 20_000, "})."),
            ),
            (
                "members of a long object",
                many("$.map(r=>({", "a:r,", 20_000, "})).map(x=>({")
                    + &many("", "...x.a,", 20_000, "})."),
            ),
            (
                "a condition behind many copies of the record",
                (0..20_000).fold("$.map(r=>({".to_owned(), |text, at| {
                    text + &format!("a{at}:r,")
                }) + "})).filter(",
            ),
            (
                "a condition in many functions",
                many("$.map(r=>", "r.a.map(s=>", 12_000, "s.filter("),
            ),
            (
                "a condition with many brackets",
                many("$.map(r=>r.l.some(", "(", 60_000, "a"),
            ),
            (
                "a condition behind many steps",
                many("$", ".map(r=>({...r}))", 10_000, ".filter("),
            ),
            (
                "a long member of an object",
                many("$.map(r=>({a:", "1+", 40_000, "1})).map(x=>({")
                    + &many("", "...x.a,", 20_000, "})."),
            ),
        ],
    );
}

#[test]
fn the_work_grows_with_the_names() {
    let long = "a_".repeat(2_000);
    let fields = profile((0..10_000).map(|at| format!("{long}{at}")));
    let typed = |count: usize| format!("$.map(r=>r.{}b", "a_".repeat(count));
    is_linear(
        &fields,
        &[
            ("five parts are typed", typed(5)),
            ("fifty", typed(50)),
            ("more than a name has", typed(100_000)),
            (
                "names in many functions",
                format!(
                    "$.map(r=>{}({{{}}}).",
                    "r.reduce((a,b,c)=>".repeat(6_000),
                    "...q,".repeat(6_000)
                ),
            ),
            (
                "spreads of the record",
                format!("$.map(r=>({{{}}}).", "...r,".repeat(50_000)),
            ),
        ],
    );
}

/// Fields with these paths, `.` between the names and `[]` for the items of a list.
fn nested(paths: &[&str]) -> Profile {
    let steps = |path: &str| {
        let steps = path.split('.').map(|name| match name {
            "[]" => FieldStep::Each,
            name => FieldStep::Key(name.to_owned()),
        });
        FieldPath(steps.collect())
    };
    let types = [SeenType::Object, SeenType::String, SeenType::Integer];
    let field = |(at, path): (usize, &&str)| Field {
        path: steps(path),
        // Each has a detail of its own.
        presence: f64::from(u32::try_from(at + 1).expect("a few")) / 100.0,
        types: vec![(types[at % 3], 1.0)],
        values: Vec::new(),
        numbers: None,
        format: None,
    };
    Profile {
        fields: paths.iter().enumerate().map(field).collect(),
        ..Profile::default()
    }
}

fn fields_with_one_name() -> Profile {
    nested(&["u", "u.id", "u.id.secret", "l", "l.[]", "l.[].q", "id"])
}

#[test]
fn a_spent_budget_offers_nothing_wrong() {
    let profile = fields_with_one_name();
    let labels = |text: &str| -> Vec<_> {
        let found = analyze(text, text.len(), ContainerKind::List, false, Some(&profile));
        let offers = found.completions.into_iter();
        offers.map(|offer| offer.label).collect()
    };
    with_a_stack(|| {
        let doubled = |count: usize, end: &str| {
            format!(
                "$.map(r=>r.l.map(q=>({{...q}})){}.map(x=>({{...r.u,...x,id:{{zz:1}}}})).map(x=>{end}",
                ".map(x=>({...x,...x}))".repeat(count)
            )
        };
        let deep = |count: usize, end: &str| {
            format!(
                "$.map(r=>r.l.map(q=>({{id:{{zz:1}}}})){}.map(x=>({{...r.u,...x}})).map(x=>{end}",
                ".map(x=>({...x}))".repeat(count)
            )
        };
        assert_eq!(labels(&doubled(5, "x.id.")), ["zz"]);
        assert_eq!(labels(&doubled(5, "x.i")), ["id"]);
        assert_eq!(labels(&deep(150, "x.id.")), ["zz"]);
        // The budget and the depth end before the last member is seen.
        for text in [
            doubled(11, "x.id."),
            doubled(30, "x.id."),
            doubled(30, "x.id.s"),
            deep(199, "x.id."),
            deep(199, "x."),
            deep(1_000, "x.id."),
        ] {
            let labels = labels(&text);
            let is_right = labels.iter().all(|label| label == "zz");
            assert!(is_right, "{labels:?}");
        }
    });
}

/// Steps that make objects of the one before, with names that hide each other: `most` of them
/// at most, and one at least.
fn chain(numbers: &[usize], most: usize) -> String {
    const PARTS: [&str; 16] = [
        "...x",
        "...x.u",
        "...r.u",
        "...r",
        "id:x",
        "id:x.u",
        "id:{zz:1}",
        "id:r.id",
        "u:x.id",
        "u:r.u",
        "l:x.l",
        "l:r.l.map(q=>({...q,id:x,u:r}))",
        "...x.l.at(0)",
        "...{id:x.id,...x.u}",
        "...((x))",
        "...x.l.filter(q=>q.id).find(q=>q.u).id",
    ];
    const ENDS: [&str; 14] = [
        "x.",
        "x.id.",
        "x.u.",
        "x.u.id.",
        "x.l.",
        "x.l.map(q=>q.",
        "x.l.map(q=>q.id.",
        "x.l.slice(1).at(0).u.",
        "x[\"",
        "x.id[\"",
        "({...x,...x.id}).id.",
        "x.id == ",
        "x.l.filter(",
        "x.l.some(q.id == x.",
    ];
    let mut numbers = numbers.iter().copied();
    let mut next = |count: usize| numbers.next().unwrap_or(0) % count;
    let mut text = "$.map(r=>[r]".to_owned();
    if next(2) == 0 {
        text = "$.map(r=>r.l".to_owned();
    }
    let end = next(ENDS.len());
    for _ in 0..(next(6) + 1).min(most) {
        let parts: Vec<_> = (0..=next(4)).map(|_| PARTS[next(PARTS.len())]).collect();
        text += &format!(".map(x=>({{{}}}))", parts.join(","));
    }
    text + ".map(x=>" + ENDS[end]
}

/// Whether each offer with little budget is one of those with all of it, with the same detail.
/// Gives the number of all.
///
/// A list that is as long as it may be can lack some of them, and any profile has chains with
/// so many. Such a chain loses its last steps until the list is whole.
fn compare_offers(
    numbers: &[usize],
    limits: (usize, usize, usize),
) -> Result<usize, TestCaseError> {
    let profile = fields_with_one_name();
    let offers = |text: &str| {
        analyze(text, text.len(), ContainerKind::List, false, Some(&profile)).completions
    };
    let (mut text, mut few, mut all) = (String::new(), Vec::new(), Vec::new());
    with_a_stack(|| {
        for most in (1..=6).rev() {
            text = chain(numbers, most);
            all = offers(&text);
            if all.len() < 100 {
                break;
            }
        }
        few = work::with_limits(limits, || offers(&text));
    });
    prop_assert!(all.len() < 100, "none is left out for its place: {}", text);
    for offer in few {
        prop_assert!(
            all.contains(&offer),
            "{}: {:?} is not in {:?}",
            text,
            offer,
            all
        );
    }
    Ok(all.len())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3_000))]

    #[test]
    fn fewer_offers_are_no_other_ones(
        numbers in prop::collection::vec(0_usize..10_000, 0..32),
        steps in 0_usize..400,
        letters in prop_oneof![0_usize..200, Just(usize::MAX)],
        depth in prop_oneof![0_usize..12, Just(200)],
    ) {
        compare_offers(&numbers, (steps, letters, depth))?;
    }
}

/// A chain whose list is full. A run of the test above found it.
#[test]
fn a_chain_with_too_many_offers_is_shortened() {
    let numbers = [
        0, 1693, 184, 474, 0, 0, 0, 887, 0, 0, 0, 4003, 5594, 7092, 4984, 9451, 3245, 12, 644,
        1491, 0, 2059, 3736, 1531,
    ];
    let profile = fields_with_one_name();
    let text = chain(&numbers, 6);
    with_a_stack(|| {
        let whole = analyze(
            &text,
            text.len(),
            ContainerKind::List,
            false,
            Some(&profile),
        );
        assert_eq!(whole.completions.len(), 100);
    });
    for steps in [0, 1, 10, 50, 100, 200, 399] {
        for limits in [(steps, 0, 0), (steps, usize::MAX, 200), (steps, 100, 5)] {
            let all = compare_offers(&numbers, limits).unwrap_or_else(|error| panic!("{error}"));
            assert!(all > 5, "enough is left to compare: {all}");
        }
    }
}
