//! `profile.get`, `analyze` and `schema.infer`.

use bigjson::protocol::{
    Analyze, FilterJoin, FilterNode, FilterPart, FilterValue, ProfileGet, SchemaInfer,
};

use crate::{answer, round_trip};

#[test]
fn profiles() {
    answer::<ProfileGet>(
        r#"{"re": 1, "sampled": 4000, "whole": false, "fields": [
            {"path": "level", "inArray": false, "presence": 1.0,
             "types": [{"type": "string", "share": 0.75}, {"type": "null", "share": 0.25}],
             "top": [{"value": "\"info\"", "share": 0.5}, {"value": "null", "share": 0.25}],
             "format": {"name": "email", "share": 0.95}},
            {"path": "items[].price", "inArray": true, "presence": 0.5,
             "types": [{"type": "number", "share": 1.0}], "top": [],
             "numbers": {"min": "-0.50", "median": "12", "p95": "1e3",
                         "max": "9007199254740993"}}],
            "suggestions": [
             {"group": "values", "text": "level == \"info\"", "share": 0.5, "field": "level"},
             {"group": "missing", "text": "missing(a)", "share": 0.5, "field": "a"},
             {"group": "types", "text": "a is string", "share": 0.5, "field": "a"},
             {"group": "formats", "text": "not (a is email)", "share": 0.5, "field": "a"},
             {"group": "numbers", "text": "a > 9", "share": 0.5, "field": "a"},
             {"group": "empties", "text": "a == null", "share": 0.5, "field": "a"},
             {"group": "broken", "text": "$valid == false", "share": 0.5, "field": null},
             {"group": "large", "text": "$bytes > 900", "share": 0.01, "field": null}]}"#,
    );
    answer::<ProfileGet>(
        r#"{"re": 1, "sampled": 3, "whole": true, "fields": [], "suggestions": [], "members": [
            {"id": "12", "key": "orders", "type": "array", "children": 250000},
            {"id": "90", "key": "meta", "type": "object", "children": 0},
            {"id": "99", "key": "ok", "type": "boolean", "children": null}]}"#,
    );
}

#[test]
fn a_profile_says_what_it_leaves_out() {
    let left_out = |numbers: &str, profile: &str| {
        let answer = answer::<ProfileGet>(&format!(
            r#"{{"re": 1, "sampled": 4, "whole": false, "suggestions": [], "fields": [
                {{"path": "a", "inArray": false, "presence": 1.0, "types": [], "top": [],
                 "numbers": {{"min": "1", "median": "2", "p95": "3", "max": "4"{numbers}}}}}]{profile}}}"#
        ));
        let numbers = answer.fields[0].numbers.as_ref().expect("numbers");
        (answer.partly, numbers.estimated)
    };
    let both = left_out(r#", "estimated": true"#, r#", "partly": true"#);
    assert_eq!(both, (true, true));
    assert_eq!(left_out("", ""), (false, false));
}

#[test]
fn analysis() {
    answer::<Analyze>(r#"{"re": 2, "tokens": [], "error": null, "completions": []}"#);
    answer::<Analyze>(
        r#"{"re": 2,
            "tokens": [{"start": 0, "end": 1, "type": "field"}, {"start": 2, "end": 3, "type": "op"}],
            "error": {"start": 3, "end": 3, "message": "Expected a value after \">\""},
            "completions": [
             {"label": "9", "kind": "value", "detail": "p95", "insert": "9", "from": 4, "to": 4}]}"#,
    );
}

#[test]
fn an_analysis_has_the_tree() {
    let analysis = answer::<Analyze>(
        r#"{"re": 2, "tokens": [], "error": null, "completions": [], "tree": {
            "start": 0, "end": 60, "kind": "level", "join": "or", "nodes": [
             {"start": 0, "end": 9, "kind": "row", "field": "a", "op": "exists", "right": []},
             {"start": 10, "end": 50, "not": true, "kind": "level", "join": "and", "nodes": [
              {"start": 11, "end": 20, "not": true, "kind": "row", "field": "b.c", "op": "in",
               "right": [{"is": "text", "text": "\"x\"", "plain": "x"},
                         {"is": "number", "text": "1"}]},
              {"start": 21, "end": 30, "kind": "code", "text": "a + 1 > 2"}]}]}}"#,
    );
    let Some(FilterNode {
        not: false, part, ..
    }) = analysis.tree
    else {
        panic!("a tree that is not turned around");
    };
    let FilterPart::Level { join, nodes } = part else {
        panic!("a level");
    };
    assert_eq!((join, nodes.len()), (FilterJoin::Or, 2));
    for kind in [
        "text", "number", "bool", "null", "date", "pattern", "kind", "field",
    ] {
        round_trip::<FilterValue>(&format!(r#"{{"is": "{kind}", "text": "a"}}"#));
    }
}

#[test]
fn token_and_completion_kinds() {
    for kind in [
        "field", "dot", "meta", "func", "keyword", "kind", "string", "number", "date", "regex",
        "bool", "null", "op", "punct", "name", "comment", "error",
    ] {
        answer::<Analyze>(&format!(
            r#"{{"re": 2, "tokens": [{{"start": 0, "end": 1, "type": "{kind}"}}], "error": null,
                "completions": []}}"#
        ));
    }
    for kind in [
        "field", "function", "record", "operator", "value", "type", "method", "query",
    ] {
        answer::<Analyze>(&format!(
            r#"{{"re": 2, "tokens": [], "error": null, "completions": [{{"label": "a",
                "kind": "{kind}", "detail": "", "insert": "a ", "from": 0, "to": 1}}]}}"#
        ));
    }
}

#[test]
fn inferred_schemas() {
    answer::<SchemaInfer>(r#"{"re": 3, "schema": "{\n  \"type\": \"object\"\n}"}"#);
}

#[test]
fn an_inferred_schema_can_be_partly() {
    // The round trip in `answer` says that it is written as it stands here.
    let whole = answer::<SchemaInfer>(r#"{"re": 3, "schema": "{}"}"#);
    let partly = answer::<SchemaInfer>(r#"{"re": 3, "schema": "{}", "partly": true}"#);
    assert_eq!((whole.partly, partly.partly), (false, true));
}
