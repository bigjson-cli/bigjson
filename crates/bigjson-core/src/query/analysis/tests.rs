//! The work of an analysis grows with the text and the fields and not faster, whatever they
//! are. The steps are counted, because a time tells that badly.

use std::thread;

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
    thread::scope(|scope| {
        let check = || {
            for (what, text) in texts {
                assert!(text.len() as u64 <= QUERY_MAX_BYTES, "{what}");
                println!("{what}");
                let most = 200_000 + 16 * (text.len() + profile.fields.len()) + 2 * names;
                let steps = work::steps_of(most, || {
                    let _ = analyze(text, text.len(), ContainerKind::List, false, Some(profile));
                });
                assert!(steps > 0, "{what}: nothing is counted");
            }
        };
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
        ],
    );
}
