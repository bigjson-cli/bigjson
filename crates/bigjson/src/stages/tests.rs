use std::time::{Duration, Instant};

use super::*;
use crate::protocol::{PathStep, RecordId, SessionAnchor};

const FILE: FileId = FileId(1);

/// A list of a document, by its name.
fn list(name: &str) -> ContainerPath {
    ContainerPath(vec![
        PathStep::Key("0".to_owned()),
        PathStep::Key(name.to_owned()),
    ])
}

fn stage(id: u32, text: &str) -> Stage {
    Stage {
        id: StageId(id),
        parent: None,
        name: None,
        text: text.to_owned(),
        rest: false,
    }
}

#[test]
fn a_tree_goes_with_its_list() {
    let mut trees = Trees::default();
    for (name, id) in [("a", 1), ("b", 2), ("gone", 3), ("stays", 4)] {
        trees.put(FILE, &list(name), vec![stage(id, name)]);
    }
    // One that was emptied remembers the ids that it has given.
    let emptied = trees.files.get_mut(&FILE).expect("the file");
    let tree = StageTree {
        last: 9,
        ..StageTree::default()
    };
    emptied.trees.insert(list("emptied"), tree);
    // `a` is where `b` was, and `b` somewhere new.
    trees.follow(FILE, |path| {
        let [_, PathStep::Key(name)] = &path.0[..] else {
            panic!("another list: {path:?}");
        };
        match &**name {
            "a" => Some(list("b")),
            "b" => Some(list("c")),
            "gone" => None,
            "emptied" => Some(list("moved")),
            _ => Some(path.clone()),
        }
    });
    for (name, stages) in [
        ("a", vec![]),
        ("b", vec![stage(1, "a")]),
        ("c", vec![stage(2, "b")]),
        ("gone", vec![]),
        ("stays", vec![stage(4, "stays")]),
        ("emptied", vec![]),
        ("moved", vec![]),
    ] {
        assert_eq!(trees.get(FILE, &list(name)), Some(&stages[..]), "{name}");
    }
    let of = |name: &str| trees.files[&FILE].trees[&list(name)].last;
    assert_eq!((of("b"), of("c"), of("moved")), (1, 2, 9));
    // Nobody has asked for this one, so the session can know a tree.
    assert_eq!(trees.get(FILE, &list("other")), None);
    trees.is_all_known(FILE);
    assert_eq!(trees.get(FILE, &list("other")), Some(&[][..]));

    // That of another file does not move.
    trees.put(FileId(2), &list("a"), vec![stage(1, "a")]);
    trees.follow(FILE, |_| None);
    assert_eq!(trees.get(FileId(2), &list("a")).map(<[_]>::len), Some(1));
    trees.follow(FileId(3), |_| None);
    assert_eq!(trees.get(FileId(3), &list("a")), None);
}

#[test]
fn a_file_of_the_other_kind_has_no_tree() {
    let mut trees = Trees::default();
    trees.put(FILE, &list("a"), vec![stage(1, "a")]);
    trees.put(FileId(2), &list("a"), vec![stage(1, "a")]);
    trees.clear(FILE);
    for path in [ContainerPath(Vec::new()), list("a"), list("b")] {
        assert_eq!(trees.get(FILE, &path), Some(&[][..]), "{path:?}");
    }
    assert_eq!(trees.get(FileId(2), &list("a")).map(<[_]>::len), Some(1));
    // A file that is closed leaves nothing, and one with its path is another one.
    trees.forget(FILE);
    assert_eq!(trees.get(FILE, &list("a")), None);
}

// ------------------------------------------------------------------ the rules of a tree

fn add(parent: Option<u32>, text: &str) -> StageChange {
    StageChange::Add {
        parent: parent.map(StageId),
        text: text.to_owned(),
        rest: false,
    }
}

fn add_rest(parent: Option<u32>, text: &str) -> StageChange {
    StageChange::Add {
        parent: parent.map(StageId),
        text: text.to_owned(),
        rest: true,
    }
}

fn edit(stage: u32, text: &str) -> StageChange {
    StageChange::Edit {
        stage: StageId(stage),
        text: text.to_owned(),
    }
}

fn rename(stage: u32, name: Option<&str>) -> StageChange {
    StageChange::Rename {
        stage: StageId(stage),
        name: name.map(str::to_owned),
    }
}

fn delete(stage: u32) -> StageChange {
    StageChange::Delete {
        stage: StageId(stage),
    }
}

/// The tree of one list.
#[derive(Default)]
struct One(Trees);

impl One {
    fn with(stages: Vec<Stage>) -> Self {
        let mut one = Self::default();
        one.0.begin(FILE, &list("a"), stages);
        one
    }

    fn change(&mut self, change: StageChange) -> Result<Changed, Failure> {
        self.0.change(FILE, &list("a"), change)
    }

    /// A stage that is new, and its id.
    fn adds(&mut self, change: StageChange) -> u32 {
        let changed = self.change(change).expect("it is added");
        assert!(changed.is_changed);
        changed.stage.expect("an id").0
    }

    /// Whether a change that is no `add` has changed something.
    fn does(&mut self, change: StageChange) -> bool {
        let changed = self.change(change).expect("it is done");
        assert_eq!(changed.stage, None);
        changed.is_changed
    }

    /// Why a change is refused. It changes nothing then.
    fn refuses(&mut self, change: StageChange) -> (ErrorCode, String) {
        let before = self.stages();
        let failure = self.change(change).expect_err("it is refused");
        assert!(self.stages() == before, "it has changed something");
        assert_eq!((failure.span, failure.link), (None, None));
        (failure.code, failure.message)
    }

    fn stages(&self) -> Vec<Stage> {
        let stages = self.0.get(FILE, &list("a"));
        stages.unwrap_or_default().to_vec()
    }

    fn ids(&self) -> Vec<u32> {
        self.stages().iter().map(|stage| stage.id.0).collect()
    }

    /// The ids with their filters.
    fn texts(&self) -> Vec<(u32, String)> {
        let stages = self.stages().into_iter();
        stages.map(|stage| (stage.id.0, stage.text)).collect()
    }
}

/// A sentence of the table under "Protocol" in the plan.
fn said(code: ErrorCode, message: &str) -> (ErrorCode, String) {
    (code, message.to_owned())
}

fn is_gone() -> (ErrorCode, String) {
    said(ErrorCode::StageRefused, "This stage is no longer there")
}

#[test]
fn a_stage_gets_an_id_of_its_own() {
    let mut one = One::default();
    assert_eq!(one.adds(add(None, "a")), 1);
    assert_eq!(one.adds(add(None, "b")), 2);
    assert!(one.does(delete(2)));
    assert_eq!(one.adds(add(Some(1), "c")), 3);
    assert_eq!(one.ids(), [1, 3]);
    assert!(one.does(delete(1)));
    assert_eq!(one.ids(), [0; 0]);
    assert_eq!(one.adds(add(None, "a")), 4);

    // The highest one need not be the last one.
    let child = Stage {
        parent: Some(StageId(7)),
        ..stage(3, "b")
    };
    let mut one = One::with(vec![stage(7, "a"), child]);
    assert_eq!(one.adds(add(Some(3), "c")), 8);
    // A later stage of an early parent stands behind it, too.
    assert_eq!(one.adds(add(Some(7), "d")), 9);
    assert_eq!(one.ids(), [7, 3, 8, 9]);
    // What is known here counts, and not what a session says.
    one.0.begin(FILE, &list("a"), vec![stage(1, "old")]);
    assert_eq!(one.ids(), [7, 3, 8, 9]);
}

#[test]
fn a_stage_is_there_once() {
    let mut one = One::default();
    assert_eq!(one.adds(add(None, "a == 1")), 1);
    for text in ["a == 1", " a == 1\t\n", "\u{feff}a == 1\u{a0}"] {
        let again = one.change(add(None, text)).expect("it is there");
        let expected = Changed {
            stage: Some(StageId(1)),
            is_changed: false,
        };
        assert_eq!(again, expected, "{text:?}");
    }
    assert_eq!(one.adds(add_rest(None, " a == 1 ")), 2);
    let again = one.change(add_rest(None, "a == 1")).expect("it is there");
    assert_eq!((again.stage, again.is_changed), (Some(StageId(2)), false));
    // Below another parent it is another one.
    assert_eq!(one.adds(add(Some(1), "a == 1")), 3);
    let texts = one.texts();
    assert!(texts.iter().all(|(_, text)| text == "a == 1"), "{texts:?}");
    let rests: Vec<_> = one.stages().iter().map(|stage| stage.rest).collect();
    assert_eq!(rests, [false, true, false]);
}

#[test]
fn a_stage_and_its_rest_have_one_filter() {
    let mut one = One::default();
    one.adds(add(None, "a"));
    one.adds(add_rest(None, "a"));
    one.adds(add(Some(2), "a"));
    one.adds(add(None, "z"));
    one.adds(add_rest(None, "y"));
    for (id, text) in [(1, "b"), (2, " c ")] {
        assert!(one.does(edit(id, text)));
        let text = text.trim();
        let expected = [(1, text), (2, text), (3, "a"), (4, "z"), (5, "y")];
        let expected = expected.map(|(id, text)| (id, text.to_owned()));
        assert_eq!(one.texts(), expected);
    }
    let there = "There is a stage with this filter already";
    let there = said(ErrorCode::StageRefused, there);
    for (id, text) in [(1, "z"), (2, " z"), (1, "y"), (4, "c"), (5, "z")] {
        assert_eq!(one.refuses(edit(id, text)), there, "{id} {text}");
    }
    // Below another parent it is no matter.
    assert!(one.does(edit(3, "z")));
    // The filter that it has.
    assert!(!one.does(edit(1, "c ")));
}

#[test]
fn deleting_takes_all_below() {
    let mut one = One::default();
    one.adds(add(None, "a"));
    one.adds(add(Some(1), "b"));
    one.adds(add(Some(2), "c"));
    one.adds(add_rest(Some(1), "b"));
    one.adds(add(Some(4), "d"));
    one.adds(add(Some(3), "e"));
    assert!(one.does(delete(2)));
    assert_eq!(one.ids(), [1, 4, 5]);
    assert!(one.does(delete(1)));
    assert_eq!(one.ids(), [0; 0]);
}

#[test]
fn names_are_checked() {
    let mut one = One::default();
    one.adds(add(None, "a"));
    let name = |one: &One| one.stages()[0].name.clone();
    let longest = "ä".repeat(STAGE_NAME_MAX_CHARS);
    for (given, kept) in [
        (Some("pay / auth"), Some("pay / auth")),
        (Some(&*longest), Some(&*longest)),
        (Some(""), None),
        (Some(" errors "), Some("errors")),
        (Some(" \n"), None),
        (Some("errors"), Some("errors")),
        (None, None),
    ] {
        assert!(one.does(rename(1, given)), "{given:?}");
        assert_eq!(name(&one).as_deref(), kept);
        assert!(!one.does(rename(1, given)), "{given:?}");
    }
    assert!(one.does(rename(1, Some("errors"))));
    let bad = said(ErrorCode::BadName, "A name has 1 to 64 characters");
    for given in [&*format!("{longest}a"), "a\nb", "a\u{7f}"] {
        assert_eq!(one.refuses(rename(1, Some(given))), bad, "{given:?}");
    }
    // It need not be the only one.
    one.adds(add(None, "b"));
    assert!(one.does(rename(2, Some("errors"))));
}

#[test]
fn the_limits_hold() {
    let mut one = One::default();
    for depth in 0..20 {
        assert_eq!(one.adds(add((depth > 0).then_some(depth), "a")), depth + 1);
    }
    let too_deep = said(ErrorCode::StageRefused, "A chain has at most 20 stages");
    assert_eq!(one.refuses(add(Some(20), "a")), too_deep);
    assert_eq!(one.adds(add_rest(Some(19), "a")), 21);

    for number in 22..=500 {
        assert_eq!(one.adds(add(None, &format!("a == {number}"))), number);
    }
    let too_many = "A list has at most 500 stages. Delete some first.";
    let too_many = said(ErrorCode::StageRefused, too_many);
    assert_eq!(one.refuses(add(None, "b")), too_many);
    // One that is there is found all the same.
    let there = one.change(add(None, "a == 500")).expect("it is there");
    assert_eq!(there.stage, Some(StageId(500)));
    assert!(one.does(delete(500)));
    assert_eq!(one.adds(add(None, "b")), 501);
}

#[test]
fn the_filters_and_names_of_a_tree_have_a_limit() {
    let most = usize::try_from(STAGE_TEXTS_MAX_BYTES).expect("it fits");
    let too_long = "The filters of these stages are too long together. Delete some stages first.";
    let too_long = said(ErrorCode::StageRefused, too_long);
    let text = |length: usize| "a".repeat(length);
    let half = most / 2;

    let mut one = One::default();
    one.adds(add(None, &text(half)));
    assert_eq!(one.refuses(add(Some(1), &text(half + 1))), too_long);
    one.adds(add(Some(1), &text(half - 3)));
    assert_eq!(one.refuses(rename(2, Some("äb1"))), too_long);
    assert!(one.does(rename(2, Some("äb"))));
    assert_eq!(one.refuses(edit(2, &text(half - 2))), too_long);
    assert!(one.does(rename(2, None)));
    assert!(one.does(edit(2, &text(half))));
    assert_eq!(one.refuses(add(None, "b")), too_long);

    // An edit counts for the stage and for its rest.
    let mut one = One::default();
    one.adds(add(None, "a"));
    one.adds(add_rest(None, "a"));
    assert_eq!(one.refuses(edit(1, &text(half + 1))), too_long);
    assert!(one.does(edit(1, &text(half))));
    assert!(one.does(edit(2, "b")));
}

#[test]
fn a_stage_that_is_gone() {
    let mut one = One::default();
    one.adds(add(None, "a"));
    one.adds(add(None, "b"));
    assert!(one.does(delete(2)));
    for id in [0, 2, 3, u32::MAX] {
        for change in [
            add(Some(id), "a"),
            add_rest(Some(id), "a"),
            edit(id, "c"),
            rename(id, Some("c")),
            rename(id, None),
            delete(id),
        ] {
            assert_eq!(one.refuses(change), is_gone(), "{id}");
        }
    }
    let blank = said(ErrorCode::Filter, "A stage needs a filter");
    for change in [add(None, ""), add(Some(1), " \t"), edit(1, "\u{feff}")] {
        assert_eq!(one.refuses(change), blank);
    }
}

/// A place with these stages, each with a place of its own.
fn place_with(stages: Vec<Stage>, shown: Option<u32>) -> SessionPlace {
    let stages = stages.into_iter().map(|stage| SessionStage {
        fraction: f64::from(stage.id.0 % 4) / 4.0,
        anchor: Some(SessionAnchor {
            id: RecordId(stage.id.0.to_string()),
            line: 0,
            px: 0.0,
        }),
        id: stage.id,
        parent: stage.parent,
        name: stage.name,
        text: stage.text,
        rest: stage.rest,
    });
    SessionPlace {
        file: "/data/a.json".to_owned(),
        container: list("a"),
        filter: Some("c".to_owned()),
        query: None,
        anchor: None,
        fraction: 0.5,
        stages: stages.collect(),
        stage: shown.map(StageId),
    }
}

fn sound(stages: Vec<Stage>, shown: Option<u32>) -> SessionPlace {
    let mut place = place_with(stages, shown);
    make_sound(&mut place);
    place
}

fn below(parent: u32, id: u32, text: &str) -> Stage {
    Stage {
        parent: Some(StageId(parent)),
        ..stage(id, text)
    }
}

#[test]
fn a_strange_tree_is_made_sound() {
    let named = |name: &str| Stage {
        name: Some(name.to_owned()),
        ..stage(1, "a")
    };
    let rest = |id, text: &str| Stage {
        rest: true,
        ..stage(id, text)
    };
    let half = "a".repeat(STAGE_TEXTS_MAX_BYTES as usize / 2);
    let chain = (1..=22).map(|id| Stage {
        parent: (id > 1).then(|| StageId(id - 1)),
        ..stage(id, "a")
    });
    let many = (1..=501).map(|id| stage(id, &format!("a == {id}")));
    let ids = |ids: std::ops::RangeInclusive<u32>| ids.collect::<Vec<_>>();
    for (name, stages, left) in [
        (
            "no id",
            vec![stage(0, "a"), below(0, 1, "b"), stage(2, "a")],
            vec![2],
        ),
        (
            "an id twice",
            vec![stage(1, "a"), stage(1, "b"), below(1, 2, "c")],
            vec![1, 2],
        ),
        (
            "a parent that comes later, itself, or never",
            vec![
                below(2, 1, "a"),
                stage(2, "a"),
                below(3, 3, "a"),
                below(9, 4, "a"),
                below(4, 5, "a"),
            ],
            vec![2],
        ),
        ("too deep", chain.collect(), ids(1..=20)),
        ("too many", many.collect(), ids(1..=500)),
        (
            "too long",
            vec![
                stage(1, &half),
                stage(2, &half[1..]),
                stage(3, "bc"),
                stage(4, "d"),
            ],
            vec![1, 2],
        ),
        (
            "there twice",
            vec![
                stage(1, "a"),
                stage(2, " a"),
                below(2, 3, "b"),
                rest(4, "a"),
                rest(5, "a"),
                below(1, 6, "a"),
            ],
            vec![1, 4, 6],
        ),
        (
            "blank",
            vec![stage(1, " \n"), below(1, 2, "a"), stage(3, "")],
            vec![],
        ),
    ] {
        let place = sound(stages, Some(2));
        let found: Vec<_> = place.stages.iter().map(|stage| stage.id.0).collect();
        assert_eq!(found, left, "{name}");
        let shown = left.contains(&2).then_some(StageId(2));
        assert_eq!(place.stage, shown, "{name}");
        // Nothing else of the place has changed.
        let stages = place.stages.clone();
        let rest = SessionPlace {
            stages: Vec::new(),
            stage: Some(StageId(2)),
            ..place
        };
        assert_eq!(rest, place_with(Vec::new(), Some(2)));
        for stage in stages {
            assert_eq!(stage.fraction, f64::from(stage.id.0 % 4) / 4.0);
            assert_eq!(stage.anchor.map(|it| it.id.0), Some(stage.id.0.to_string()));
        }
    }

    let long = "a".repeat(65);
    for (name, kept) in [
        ("errors", Some("errors")),
        (" errors", Some("errors")),
        ("", None),
        ("a\nb", None),
        (&*long, None),
    ] {
        let place = sound(vec![named(name)], None);
        assert_eq!(place.stages[0].name.as_deref(), kept, "{name:?}");
    }
}

#[test]
fn a_huge_tree_costs_little() {
    let long = "a".repeat(100);
    let deep = |id: u32| below(id.max(2) - 1, id, &long);
    let blank = |id: u32| below(1, id, " ");
    let twice = |id: u32| {
        if id == 1 {
            stage(1, "a")
        } else {
            below(1, id, "b")
        }
    };
    let wide = |id: u32| stage(id, &format!("a == {id}"));
    let kinds: [&dyn Fn(u32) -> Stage; 4] = [&deep, &blank, &twice, &wide];
    for (kind, left) in kinds.into_iter().zip([0, 0, 2, 500]) {
        let mut place = place_with((1..=100_000).map(kind).collect(), None);
        let begun = Instant::now();
        make_sound(&mut place);
        let took = begun.elapsed();
        assert!(took < Duration::from_secs(1), "{took:?}");
        assert_eq!(place.stages.len(), left);
    }
}

#[test]
fn the_last_id_of_all_is_no_overflow() {
    let mut one = One::with(vec![stage(u32::MAX, "a"), stage(1, "b")]);
    let none = "This list cannot have more stages. Close the file and open it again.";
    let none = said(ErrorCode::StageRefused, none);
    assert_eq!(one.refuses(add(None, "c")), none);
    assert!(one.does(edit(u32::MAX, "c")));
    // Its id is not given again.
    assert!(one.does(delete(u32::MAX)));
    assert_eq!(one.refuses(add(Some(1), "c")), none);
}

/// Numbers that look random and are the same in each run (SplitMix64).
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, end: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) % end
    }
}

/// Mostly a small one, so that filters meet, and at times one that has no room.
fn random_text(numbers: &mut Numbers) -> String {
    match numbers.below(300) {
        0..=6 => " ".to_owned(),
        7 => "b".repeat(STAGE_TEXTS_MAX_BYTES as usize / 3),
        8..=50 => format!(" {} ", numbers.below(6)),
        _ => numbers.below(6).to_string(),
    }
}

fn random_change(numbers: &mut Numbers, stages: &[Stage]) -> StageChange {
    // The newest one more often, so that chains get long.
    let stage = match numbers.below(8) {
        0 => numbers.below(40) as u32,
        1..=6 => stages.last().map_or(1, |stage| stage.id.0),
        _ if stages.is_empty() => 1,
        _ => stages[numbers.below(stages.len() as u64) as usize].id.0,
    };
    match numbers.below(40) {
        0..=26 => StageChange::Add {
            parent: (numbers.below(5) > 0).then_some(StageId(stage)),
            text: random_text(numbers),
            rest: numbers.below(3) == 0,
        },
        27..=32 => edit(stage, &random_text(numbers)),
        33..=38 => {
            let names = [None, Some(""), Some(" name "), Some("a\tb")];
            rename(stage, names[numbers.below(4) as usize])
        }
        _ => delete(stage),
    }
}

#[test]
fn random_steps_keep_a_sound_tree() {
    let (mut most, mut deepest) = (0, 0);
    let mut messages = HashSet::new();
    for seed in 0..30 {
        let mut numbers = Numbers(seed);
        let mut one = One::default();
        let mut given = HashSet::new();
        for step in 0..150 {
            let before = one.stages();
            let change = random_change(&mut numbers, &before);
            let shown = format!("seed {seed}, step {step}");
            match one.change(change.clone()) {
                Err(failure) => {
                    assert!(one.stages() == before, "{shown}");
                    messages.insert(failure.message);
                }
                Ok(changed) => {
                    assert_eq!(changed.is_changed, one.stages() != before, "{shown}");
                    let is_add = matches!(change, StageChange::Add { .. });
                    assert_eq!(changed.stage.is_some(), is_add, "{shown}");
                    if is_add && changed.is_changed {
                        let id = changed.stage.expect("an id");
                        assert!(given.insert(id), "{shown}: {id:?} was given before");
                    }
                }
            }
            let place = place_with(one.stages(), None);
            let mut sound = place.clone();
            make_sound(&mut sound);
            assert!(sound == place, "{shown}: the tree is not sound");
            let mut depths = HashMap::new();
            for stage in one.stages() {
                let above = stage.parent.map_or(0, |parent| depths[&parent]);
                depths.insert(stage.id, above + 1);
                deepest = deepest.max(above + 1);
            }
            most = most.max(place.stages.len());
        }
    }
    // The steps were hard enough: every sentence but that of 500 stages was said.
    assert!(most > 25 && deepest == STAGE_DEPTH_MAX, "{most} {deepest}");
    assert_eq!(messages.len(), 6, "{messages:?}");
}

#[test]
fn a_place_gets_the_tree_from_here() {
    let mut trees = Trees::default();
    let known = vec![stage(1, "a"), below(1, 3, "b")];
    trees.put(FILE, &list("a"), known.clone());
    trees.put(FILE, &list("empty"), Vec::new());
    trees.is_all_known(FileId(2));
    let place = |file: &str, name: &str, shown| SessionPlace {
        file: file.to_owned(),
        container: list(name),
        ..place_with(vec![stage(1, "old"), stage(2, "gone")], Some(shown))
    };
    let told = [
        place("x", "a", 2),
        place("x", "a", 1),
        place("x", "empty", 1),
        place("x", "other", 2),
        place("y", "a", 1),
        place("closed", "a", 1),
    ];
    let mut view = SessionView {
        active: None,
        places: told.to_vec(),
    };
    let open = [("x", FILE), ("y", FileId(2)), ("new", FileId(3))];
    let open = open.map(|(path, id)| (path.to_owned(), id)).into();
    let trees = trees.fill(&mut view, &open);

    let own = |stage: Stage| Stage::from(place_with(vec![stage], None).stages.remove(0));
    let filled = &view.places[0];
    let stages: Vec<_> = filled.stages.iter().cloned().map(Stage::from).collect();
    assert_eq!(stages, known.into_iter().map(own).collect::<Vec<_>>());
    // The places are those of the message. It has not heard of the second stage.
    assert_eq!(filled.stages[0].anchor, told[0].stages[0].anchor);
    assert_eq!(filled.stages[0].fraction, 0.25);
    assert_eq!(
        (&filled.stages[1].anchor, filled.stages[1].fraction),
        (&None, 0.0)
    );
    assert_eq!(
        (filled.stage, view.places[1].stage),
        (None, Some(StageId(1)))
    );
    let emptied = |place: &SessionPlace| SessionPlace {
        stages: Vec::new(),
        stage: None,
        ..place.clone()
    };
    assert_eq!(view.places[2], emptied(&told[2]));
    assert_eq!(view.places[3], told[3]);
    assert_eq!(view.places[4], emptied(&told[4]));
    assert_eq!(view.places[5], told[5]);
    assert_eq!(view.places.len(), told.len());

    // All trees are given, whether or not a place names them.
    let lists: Vec<_> = trees.lists().collect();
    assert_eq!(lists, [&("x".to_owned(), list("a"))]);
    let mut empty = place("x", "empty", 1);
    trees.put_into(&mut empty);
    assert_eq!(empty, emptied(&told[2]));
}

#[test]
fn a_file_has_so_many_trees() {
    let mut trees = Trees::default();
    let name = |number: usize| list(&number.to_string());
    let say = |failure: Failure| (failure.code, failure.message);
    for number in 0..TREES_MAX {
        trees
            .change(FILE, &name(number), add(None, "a"))
            .expect("it is added");
    }
    let full = "A file has at most 100 lists with stages. Delete the stages of some first.";
    let full = said(ErrorCode::StageRefused, full);
    let refused = trees.change(FILE, &list("new"), add(None, "a"));
    assert_eq!(refused.map_err(say), Err(full));
    assert_eq!(trees.get(FILE, &list("new")), None);
    // What is there can still be changed, and another file has a limit of its own.
    trees
        .change(FILE, &name(1), add(None, "b"))
        .expect("it is added");
    trees
        .change(FileId(2), &name(1), add(None, "a"))
        .expect("it is added");
    let gone = trees.change(FILE, &list("new"), delete(1));
    assert_eq!(gone.map_err(say), Err(is_gone()));

    // Those that are empty again have given ids, so they are kept, but not without an end.
    for number in 0..LISTS_MAX {
        let _ = trees.change(FILE, &name(number), delete(1));
        let _ = trees.change(FILE, &name(number), delete(2));
        trees
            .change(FILE, &name(number), add(None, "c"))
            .expect("it is added");
        let last = trees.files[&FILE].trees[&name(number)].last;
        trees
            .change(FILE, &name(number), delete(last))
            .expect("it is there");
    }
    let more = "This file cannot have stages in more lists. Close it and open it again.";
    let refused = trees.change(FILE, &list("new"), add(None, "a"));
    assert_eq!(
        refused.map_err(say),
        Err(said(ErrorCode::StageRefused, more))
    );
    let again = trees
        .change(FILE, &name(5), add(None, "a"))
        .expect("it is added");
    assert_eq!(again.stage, Some(StageId(3)));
}

#[test]
fn what_is_refused_leaves_no_list_behind() {
    let mut trees = Trees::default();
    for change in [add(None, " "), edit(1, "a"), rename(1, None), delete(1)] {
        trees
            .change(FILE, &list("a"), change)
            .expect_err("it is refused");
        assert!(trees.files.is_empty());
    }
    // Nor does a file that is read again and again.
    trees.put(FILE, &list("a"), vec![stage(1, "a")]);
    for _ in 0..5 {
        trees.follow(FILE, |_| None);
        trees.is_all_known(FILE);
        assert!(trees.files[&FILE].trees.is_empty());
        assert_eq!(trees.get(FILE, &list("a")), Some(&[][..]));
    }
}

/// Trees come from a state and from tabs, too, and not only one by one.
#[test]
fn the_limits_hold_for_every_tree_that_comes() {
    let mut trees = Trees::default();
    let name = |number: usize| list(&number.to_string());
    let count = |trees: &Trees| {
        let trees = trees.files[&FILE].trees.values();
        trees.filter(|tree| !tree.stages.is_empty()).count()
    };
    for number in 0..TREES_MAX + 5 {
        let tree = vec![stage(1, "a")];
        if number % 2 == 0 {
            trees.begin(FILE, &name(number), tree);
        } else {
            trees.take(FILE, &name(number), tree);
        }
    }
    assert_eq!(
        (count(&trees), trees.lists_of(FILE)),
        (TREES_MAX, TREES_MAX)
    );
    // The trees of lists that are not there make room again.
    for number in 0..TREES_MAX {
        trees.prove(FILE, &name(number), false);
    }
    assert_eq!(count(&trees), 0);
    for number in 0..LISTS_MAX + 5 {
        trees.take(FILE, &name(number), vec![stage(1, "a")]);
        trees.prove(FILE, &name(number), false);
    }
    assert_eq!(trees.lists_of(FILE), LISTS_MAX);
}

#[test]
fn a_list_is_proven_once() {
    let mut trees = Trees::default();
    let itself = ContainerPath(Vec::new());
    for at in [&itself, &list("a"), &list("gone")] {
        trees.begin(FILE, at, vec![stage(4, "a")]);
    }
    trees.take(FILE, &list("b"), vec![stage(1, "a")]);
    trees.state_is_read(FILE);
    let mut unproven = trees.unproven(FILE);
    unproven.sort_by_key(|list| list.0.len() * 100 + format!("{list:?}").len());
    assert_eq!(unproven, [list("a"), list("gone")]);
    trees.prove(FILE, &list("a"), true);
    trees.prove(FILE, &list("gone"), false);
    assert_eq!(trees.unproven(FILE), []);
    assert_eq!(trees.get(FILE, &list("a")).map(<[_]>::len), Some(1));
    // It does not come back, and gives no id twice.
    assert!(!trees.is_new(FILE, &list("gone")));
    trees.take(FILE, &list("gone"), vec![stage(1, "a")]);
    assert_eq!(trees.get(FILE, &list("gone")), Some(&[][..]));
    let again = trees
        .change(FILE, &list("gone"), add(None, "a"))
        .expect("it is added");
    assert_eq!(again.stage, Some(StageId(5)));
}
