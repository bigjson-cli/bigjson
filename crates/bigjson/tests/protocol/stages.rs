//! `stages.*`, and the stages in `view.open`, in a place of a session and in an error.

use bigjson::protocol::{
    ClientRequest, SchemaShow, SearchIn, ServerEvent, SessionCheck, SessionPlace, SessionStage,
    Stage, StageChange, StageFilter, StageId, StagesChange, StagesGet, StagesText, ViewOpen,
    ViewSpec,
};
use serde_json::{Value, json};

use crate::examples::stages::{ADD, ADD_REST, CHAIN, DELETE, EDIT, RENAME, SEARCH, TEXT, UNNAME};
use crate::{answer, request, round_trip};

/// The two links of the examples.
fn links() -> Vec<StageFilter> {
    let link = |text: &str, rest| StageFilter {
        text: text.to_owned(),
        rest,
        search: false,
        search_in: None,
    };
    vec![link("a", false), link("b", true)]
}

fn written(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).expect("it can be written")
}

#[test]
fn a_filter_without_stages_is_as_before() {
    let spec: ViewSpec = round_trip(r#"{"mode": "filter", "text": "a"}"#);
    let expected = ViewSpec::Filter {
        text: "a".to_owned(),
        within: Vec::new(),
    };
    assert_eq!(spec, expected);
    assert_eq!(written(spec), json!({"mode": "filter", "text": "a"}));
}

#[test]
fn a_chain_is_a_list_from_the_top() {
    let ClientRequest::ViewOpen(ViewOpen {
        spec: Some(ViewSpec::Filter { text, within }),
        ..
    }) = request(CHAIN)
    else {
        panic!("not a view.open with a filter");
    };
    assert_eq!((text.as_str(), within), ("", links()));
    assert_eq!(
        written(links()),
        json!([{"text": "a"}, {"text": "b", "rest": true}])
    );
    let ClientRequest::StagesText(StagesText { within }) = request(TEXT) else {
        panic!("not a stages.text");
    };
    assert_eq!(within, links());
}

#[test]
fn a_search_is_a_link() {
    let ClientRequest::ViewOpen(ViewOpen {
        spec: Some(ViewSpec::Filter { within, .. }),
        ..
    }) = request(SEARCH)
    else {
        panic!("not a view.open with a filter");
    };
    let search = StageFilter {
        text: " a ".to_owned(),
        rest: false,
        search: true,
        search_in: None,
    };
    assert_eq!(within, [search]);
}

#[test]
fn a_search_can_look_in_one_value() {
    for (text, place) in [
        (r#"{"path": "a[*].b"}"#, SearchIn::Path("a[*].b".to_owned())),
        (r#"{"key": "a b"}"#, SearchIn::Key("a b".to_owned())),
    ] {
        let link = format!(r#"{{"text": "x", "search": true, "in": {text}}}"#);
        assert_eq!(round_trip::<StageFilter>(&link).search_in, Some(place));
    }
    for odd in [
        "{}",
        r#""a""#,
        r#"{"path": 1}"#,
        r#"{"path": "a", "key": "b"}"#,
    ] {
        let link = format!(r#"{{"text": "x", "search": true, "in": {odd}}}"#);
        assert!(serde_json::from_str::<StageFilter>(&link).is_err(), "{odd}");
    }
}

#[test]
fn a_check_without_stages_is_as_before() {
    let text = r#"{"mode": "schema", "schema": "{}", "show": "violations"}"#;
    let spec: ViewSpec = round_trip(text);
    let expected = ViewSpec::Schema {
        schema: "{}".to_owned(),
        show: SchemaShow::Violations,
        kind: None,
        within: Vec::new(),
    };
    assert_eq!(spec, expected);
    let fields = json!({"mode": "schema", "schema": "{}", "show": "violations"});
    assert_eq!(written(spec), fields);
}

#[test]
fn a_check_can_be_within_stages() {
    let spec: ViewSpec = round_trip(
        r#"{"mode": "schema", "schema": "{}", "show": "matches", "kind": "a · type",
            "within": [{"text": "a"}, {"text": "b", "rest": true}]}"#,
    );
    let expected = ViewSpec::Schema {
        schema: "{}".to_owned(),
        show: SchemaShow::Matches,
        kind: Some("a · type".to_owned()),
        within: links(),
    };
    assert_eq!(spec, expected);
}

#[test]
fn each_change_says_its_kind() {
    let text = || "a".to_owned();
    for (example, change) in [
        (
            ADD,
            StageChange::Add {
                parent: None,
                text: text(),
                rest: false,
            },
        ),
        (
            ADD_REST,
            StageChange::Add {
                parent: Some(StageId(4)),
                text: text(),
                rest: true,
            },
        ),
        (
            EDIT,
            StageChange::Edit {
                stage: StageId(4),
                text: "b".to_owned(),
            },
        ),
        (
            RENAME,
            StageChange::Rename {
                stage: StageId(4),
                name: Some("errors".to_owned()),
            },
        ),
        (
            UNNAME,
            StageChange::Rename {
                stage: StageId(4),
                name: None,
            },
        ),
        (DELETE, StageChange::Delete { stage: StageId(4) }),
    ] {
        let message: Value = serde_json::from_str(example).expect("it is JSON");
        // From the type: a field that says nothing is not there.
        assert_eq!(written(&change), message["change"], "{example}");
        let ClientRequest::StagesChange(StagesChange { change: read, .. }) = request(example)
        else {
            panic!("not a stages.change: {example}");
        };
        assert_eq!(read, change);
    }
}

#[test]
fn the_tree_is_answered() {
    let tree = r#"{"re": 1, "stages": [{"id": 1, "text": "a", "name": "errors"},
        {"id": 3, "parent": 1, "text": "b", "rest": true}]}"#;
    let tree = answer::<StagesGet>(tree);
    assert_eq!((tree.stage, tree.stages.len()), (None, 2));
    let added = r#"{"re": 2, "stage": 1, "stages": [{"id": 1, "text": "a"}]}"#;
    assert_eq!(answer::<StagesChange>(added).stage, Some(StageId(1)));
    let text = answer::<StagesText>(r#"{"re": 3, "text": "(a) and (b)"}"#);
    assert_eq!(text.text, "(a) and (b)");
}

#[test]
fn a_stage_leaves_out_what_it_has_not() {
    let stage = Stage {
        id: StageId(1),
        parent: None,
        name: None,
        text: "a".to_owned(),
        rest: false,
    };
    assert_eq!(written(&stage), json!({"id": 1, "text": "a"}));
    assert_eq!(round_trip::<Stage>(r#"{"id": 1, "text": "a"}"#), stage);
    let saved = SessionStage {
        id: StageId(1),
        parent: None,
        name: None,
        text: "a".to_owned(),
        rest: false,
        anchor: None,
        fraction: 0.5,
    };
    assert_eq!(
        written(&saved),
        json!({"id": 1, "text": "a", "fraction": 0.5})
    );
    assert_eq!(Stage::from(saved), stage);
    let whole: SessionStage = round_trip(
        r#"{"id": 2, "parent": 1, "name": "n", "text": "a", "rest": true,
            "anchor": {"id": "0", "line": 0, "px": 1.5}, "fraction": 0.25}"#,
    );
    let expected = Stage {
        id: StageId(2),
        parent: Some(StageId(1)),
        name: Some("n".to_owned()),
        text: "a".to_owned(),
        rest: true,
    };
    assert_eq!(Stage::from(whole), expected);
}

#[test]
fn an_old_place_has_no_stages() {
    let place: SessionPlace = round_trip(
        r#"{"file": "/data/a.jsonl", "container": [], "filter": "a",
            "anchor": {"id": "0", "line": 0, "px": 0.0}, "fraction": 0.5}"#,
    );
    assert_eq!((place.stages, place.stage), (Vec::new(), None));
    let place: SessionPlace = round_trip(
        r#"{"file": "/data/a.jsonl", "container": [], "fraction": 0.5, "stage": 1,
            "stages": [{"id": 1, "text": "a", "fraction": 0.0}]}"#,
    );
    assert_eq!((place.stages.len(), place.stage), (1, Some(StageId(1))));
}

#[test]
fn a_place_has_its_check() {
    let place = |check: &str| {
        let start = r#"{"file": "/data/a.jsonl", "container": [], "fraction": 0.5"#;
        let place: SessionPlace = round_trip(&format!(r#"{start}, "check": {check}}}"#));
        place.check.expect("it has one")
    };
    let whole = SessionCheck {
        on: true,
        schema: Some("{ }".to_owned()),
        show: SchemaShow::Violations,
        kind: Some("a · type".to_owned()),
    };
    let text = r#"{"on": true, "schema": "{ }", "show": "violations", "kind": "a · type"}"#;
    assert_eq!(place(text), whole);
    let least = SessionCheck {
        on: false,
        schema: None,
        show: SchemaShow::Matches,
        kind: None,
    };
    assert_eq!(place(r#"{"show": "matches"}"#), least);
    assert_eq!(written(least), json!({"show": "matches"}));
}

#[test]
fn an_old_place_has_no_check() {
    let place: SessionPlace = round_trip(
        r#"{"file": "/data/a.jsonl", "container": [], "filter": "a", "query": "$",
            "anchor": {"id": "0", "line": 0, "px": 0.0}, "fraction": 0.5, "stage": 1,
            "stages": [{"id": 1, "text": "a", "fraction": 0.0}]}"#,
    );
    assert_eq!(place.check, None);
}

#[test]
fn an_error_names_its_link() {
    let link = |more: &str| {
        let text = format!(
            r#"{{"ev": "error", "re": 7, "code": "filter", "message": "Expected a value",
                "span": {{"start": 3, "end": 7}}{more}}}"#
        );
        let ServerEvent::Error(report) = round_trip(&text) else {
            panic!("not an error: {text}");
        };
        report.link
    };
    assert_eq!(link(r#", "link": 1"#), Some(1));
    assert_eq!(link(""), None);
}
