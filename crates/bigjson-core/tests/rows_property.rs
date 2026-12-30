//! Windows, searches and the rows of an export against a plain list of what stands on the
//! screen, over random files and random changes.

#[allow(dead_code, reason = "a part is enough here")]
mod ordered_support;
mod pass_support;

use std::collections::HashMap;
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place};
use bigjson_core::error::Error;
use bigjson_core::overlay::Mark;
use bigjson_core::pass::{Candidate, Filtered, Passes, Question, RecordTest, Verdict};
use bigjson_core::record::RecordId;
use bigjson_core::rows::{
    FoundRows, Row, RowPlace, RowQuery, RowSearch, RowsInOrder, every_row, matching_rows, rows,
};
use bigjson_core::truth::Truth;
use ordered_support::{Cut, document, lines};
use pass_support::changes::{Once, World, follow_with, plans};
use pass_support::{wait_until_done, workers};
use proptest::prelude::*;

/// What is known of a row: its id, its mark, and whether it is only kept.
type Seen = (RecordId, Option<Mark>, bool);

fn seen(row: &Row) -> Seen {
    (row.id(), row.mark, row.is_kept)
}

/// All rows in the order on the screen.
fn model(world: &World) -> Vec<Seen> {
    let new_behind = |after: Option<u64>| {
        let new = world.state.new.iter().filter(move |new| new.after == after);
        new.map(|new| (new.id, Some(Mark::Inserted), false))
    };
    let mut all: Vec<Seen> = new_behind(None).collect();
    for start in &*world.starts {
        let edit = world.state.edits.get(start);
        let mark = edit.map(|edit| {
            if edit.is_deleted {
                Mark::Deleted
            } else {
                Mark::Edited
            }
        });
        all.push((RecordId::File(*start), mark, false));
        all.extend(new_behind(Some(*start)));
    }
    all
}

/// Those that are left of all, each with whether it is only kept.
fn only(all: &[Seen], listed: &HashMap<RecordId, bool>) -> Vec<Seen> {
    let left = all
        .iter()
        .filter_map(|(id, mark, _)| listed.get(id).map(|is_kept| (*id, *mark, *is_kept)));
    left.collect()
}

fn place_of(id: RecordId) -> RowPlace {
    match id {
        RecordId::File(start) => RowPlace::File(Place::Record(start)),
        RecordId::Inserted { .. } => RowPlace::New(id),
    }
}

/// One question of a chain: its direction, how many rows, and whether the one that it starts
/// from is in it.
type Ask = (bool, usize, bool);

fn direction(is_forward: bool) -> Direction {
    if is_forward {
        Direction::Forward
    } else {
        Direction::Backward
    }
}

/// Compares an answer with the part of the list on that side of a border, and gives the
/// border behind it.
fn check(
    all: &[Seen],
    border: usize,
    (is_forward, count, _): Ask,
    found: &FoundRows,
) -> Result<usize, TestCaseError> {
    let rows: Vec<Seen> = found.rows.iter().map(seen).collect();
    let (expected, next, left) = if is_forward {
        let end = all.len().min(border + count);
        (&all[border..end], end, all.len() - end)
    } else {
        let start = border.saturating_sub(count);
        (&all[start..border], start, start)
    };
    prop_assert_eq!(&rows[..], expected);
    match found.end {
        End::End => prop_assert_eq!(left, 0),
        // It is only said when there was no room for more.
        End::More => prop_assert_eq!(rows.len(), count),
        End::Pending => prop_assert!(false, "all is known"),
    }
    Ok(next)
}

/// Texts with an `x` match.
struct WithX;

impl RecordTest for WithX {
    fn test(&self, record: &Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        Ok(Verdict {
            truth: Truth::from(record.text.is_some_and(|text| text.contains(&b'x'))),
            valid: None,
        })
    }

    fn needs_number(&self) -> bool {
        false
    }
}

fn collected(mut rows: Box<dyn RowsInOrder>) -> Vec<Seen> {
    let mut all = Vec::new();
    while let Some(part) = rows.next(&Cancel::new()).expect("it reads") {
        assert!(!part.is_empty(), "there is at least one");
        all.extend(part.iter().map(seen));
    }
    all
}

fn text() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "1",
        "\"x\"",
        "[1, 2]",
        "{\"x\":1}",
        "{\"a\": [3]}",
        "null",
    ])
    .prop_map(str::to_owned)
}

/// A file of lines, a list or an object, with chunks of a few records.
fn container(kind: u8, texts: &[String], in_a_chunk: usize) -> Arc<dyn Container> {
    let inner = match kind {
        0 => lines(
            texts
                .iter()
                .map(|text| format!("{text}\n"))
                .collect::<String>(),
        ),
        1 => document(format!(" [{}]", texts.join(" ,"))),
        _ => {
            let member = |(text, at): (&String, usize)| format!("\"{}\":{text}", at % 3);
            let members: Vec<String> = texts.iter().zip(0..).map(member).collect();
            document(format!("{{{}}}", members.join(",")))
        }
    };
    Arc::new(Cut::new(inner, in_a_chunk))
}

fn asks() -> impl Strategy<Value = Vec<Ask>> {
    prop::collection::vec((any::<bool>(), 0..7_usize, any::<bool>()), 1..12)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Any chain of windows, forward and backward, of any size, gives the list of the model.
    #[test]
    fn windows_give_the_list_of_a_model(
        kind in 0..3_u8,
        texts in prop::collection::vec(text(), 0..30),
        in_a_chunk in 1..10_usize,
        steps in plans(text().prop_map(String::into_bytes), 0..6),
        chains in prop::collection::vec((any::<prop::sample::Index>(), asks()), 1..6),
        fraction in 0.0..=1.0_f64,
    ) {
        let container = container(kind, &texts, in_a_chunk);
        let mut world = World::new(&container);
        let mut earlier = vec![world.state.clone()];
        for step in &steps {
            world.follow_plan(step, &earlier);
            earlier.push(world.state.clone());
        }
        let (all, laid) = (model(&world), world.laid());
        let ask = |from, (is_forward, count, inclusive): Ask| {
            let query = RowQuery { from, direction: direction(is_forward), count, inclusive };
            rows(&*container, &*laid, &query, &Cancel::new()).expect("it reads")
        };
        for (start, asks) in chains {
            if all.is_empty() {
                break;
            }
            let mut at = start.index(all.len());
            for one in asks {
                let (is_forward, _, inclusive) = one;
                let border = at + usize::from(is_forward != inclusive);
                let next = check(&all, border, one, &ask(place_of(all[at].0), one))?;
                // It goes on from the last row that way, if there was one.
                if next != border {
                    at = if is_forward { next - 1 } else { next };
                }
            }
        }

        // The row that a fraction leads to: the first one whose place is there or behind it.
        let offset = container.extent().at(fraction);
        let start = container.extent().span.start;
        let place = |id: RecordId| match id {
            RecordId::File(at) => at,
            // Right behind its record, and so before the next one.
            RecordId::Inserted { after, .. } => after.map_or(start, |after| after + 1),
        };
        let is_file = |one: &Seen| one.0.file_offset().is_some();
        let expected = if all.iter().any(is_file) {
            let first = all.iter().position(|one| {
                let is_new_at_start = one.0.file_offset().is_none() && place(one.0) == start;
                place(one.0) >= offset && (is_file(one) || is_new_at_start)
            });
            first.or(all.len().checked_sub(1))
        } else {
            (!all.is_empty()).then_some(0)
        };
        for is_forward in [true, false] {
            let found = ask(RowPlace::File(Place::Offset(offset)), (is_forward, 1, true));
            let found: Vec<Seen> = found.rows.iter().map(seen).collect();
            prop_assert_eq!(found.first(), expected.map(|at| &all[at]), "{}", offset);
        }

        let every = collected(every_row(Arc::clone(&container), Arc::clone(&laid)));
        let is_there = |one: &&Seen| one.1 != Some(Mark::Deleted);
        prop_assert_eq!(every, all.iter().filter(is_there).copied().collect::<Vec<_>>());
    }

    /// The same for the rows of a filter, after steps that let some match no more.
    #[test]
    fn searches_give_the_list_of_a_model(
        kind in 0..3_u8,
        texts in prop::collection::vec(text(), 0..30),
        in_a_chunk in 1..10_usize,
        steps in plans(text().prop_map(String::into_bytes), 1..6),
        starts in prop::collection::vec(
            (any::<prop::sample::Index>(), any::<bool>(), any::<bool>()), 1..6),
        parts in prop::collection::vec(1..7_usize, 1..5),
    ) {
        let container = container(kind, &texts, in_a_chunk);
        let mut world = World::new(&container);
        let passes = Passes::new();
        let _workers = workers(&passes, 2);
        let question = Question {
            name: "x",
            test: Arc::new(WithX),
            laid: world.laid(),
            rev: world.rev,
            focus: 0,
        };
        let mut view = passes.open_over(&container, question, Arc::new(|| ()));
        wait_until_done(&view);
        let mut once = Once::default();
        world.shown(&WithX, &mut once);
        let mut earlier = vec![world.state.clone()];
        for step in &steps {
            let (change, is_settled) = world.follow_plan(step, &earlier);
            earlier.push(world.state.clone());
            view = follow_with(&view, &change, is_settled, Arc::new(|| ()));
            if is_settled {
                once = Once::default();
            }
            wait_until_done(&view);
            let shown = world.shown(&WithX, &mut once);
            let all = model(&world);
            let of_file = shown.listed.iter().map(|(at, is_kept)| (RecordId::File(*at), *is_kept));
            let listed: HashMap<_, _> = of_file.chain(shown.new.iter().copied()).collect();
            let expected = only(&all, &listed);
            for (start, is_forward, inclusive) in &starts {
                if all.is_empty() {
                    break;
                }
                // Any row can be the start, also one that is not listed.
                let at = start.index(all.len());
                let before = all[..at + usize::from(is_forward != inclusive)].iter();
                let border = before.filter(|one| listed.contains_key(&one.0)).count();
                search(&view, place_of(all[at].0), &expected, border, *is_forward, *inclusive, &parts)?;
            }
            let ends = [(0, true, 0), (u64::MAX, false, expected.len())];
            for (offset, is_forward, border) in ends {
                // The list of a document does not start where the file does.
                let offset = offset.max(container.extent().span.start);
                let from = RowPlace::File(Place::Offset(offset));
                search(&view, from, &expected, border, is_forward, true, &parts)?;
            }

            let counted = |one: &&Seen| one.1 != Some(Mark::Deleted) && !one.2;
            let counted: Vec<Seen> = expected.iter().filter(counted).copied().collect();
            prop_assert_eq!(collected(matching_rows(&view)), counted);
        }
    }
}

/// Asks one search again and again until it has come to its end.
fn search(
    view: &Filtered,
    from: RowPlace,
    expected: &[Seen],
    mut border: usize,
    is_forward: bool,
    inclusive: bool,
    parts: &[usize],
) -> Result<(), TestCaseError> {
    let mut search = RowSearch::new(view, from, direction(is_forward), inclusive, &Cancel::new())
        .expect("the row is there");
    for most in parts.iter().cycle().take(200) {
        let found = search.next(*most, &Cancel::new()).expect("it reads");
        border = check(expected, border, (is_forward, *most, inclusive), &found)?;
        if found.end == End::End {
            return Ok(());
        }
    }
    prop_assert!(false, "the search does not end");
    Ok(())
}
