//! What the editor gets of a query: colours, the error, the columns and the offers
//! (Queries reference, 2.2, 12 and 15), and the first query from the fields of a file.

use std::thread;

use bigjson_core::cond::STACK_BYTES;
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_core::profile::{Field, Profile, SeenType};
use bigjson_core::query::{QueryError, compile, from_fields};

/// Runs a test on a thread with the stack that a query needs.
fn with_a_stack(test: impl FnOnce() + Send) {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn_scoped(scope, test).expect("a thread");
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

/// A field with the way to it: `[]` stands for the items of a list.
fn field(path: &[&str], presence: f64, types: &[SeenType]) -> Field {
    let step = |&name: &&str| match name {
        "[]" => FieldStep::Each,
        name => FieldStep::Key(name.to_owned()),
    };
    Field {
        path: FieldPath(path.iter().map(step).collect()),
        presence,
        types: types.iter().map(|seen| (*seen, 0.5)).collect(),
        values: Vec::new(),
        numbers: None,
        format: None,
    }
}

fn profile_of(fields: Vec<Field>) -> Profile {
    Profile {
        sampled: 1_000,
        fields,
        ..Profile::default()
    }
}

/// A profile with fields of these names, each a text.
fn named(names: &[&str]) -> Profile {
    let fields = names.iter();
    profile_of(
        fields
            .map(|name| field(&[name], 1.0, &[SeenType::String]))
            .collect(),
    )
}

#[test]
fn a_query_from_the_fields() {
    with_a_stack(|| {
        let mut nested = named(&["id", "user", "items"]);
        nested
            .fields
            .insert(2, field(&["user", "id"], 1.0, &[SeenType::String]));
        let price = field(&["items", "[]", "price"], 1.0, &[SeenType::Number]);
        nested.fields.push(price);
        for (profile, expected, columns) in [
            (named(&["id"]), "$.map(r => ({id: r.id}))", &["id"][..]),
            (
                named(&["id", "ts", "level"]),
                "$.map(r => ({id: r.id, ts: r.ts, level: r.level}))",
                &["id", "ts", "level"],
            ),
            (
                named(&["id", "user-agent", "__proto__", "in"]),
                "$.map(r => ({\n  id: r.id,\n  \"user-agent\": r[\"user-agent\"],\n  \
                 __proto__: r.__proto__,\n  in: r.in\n}))",
                &["id", "user-agent", "__proto__", "in"],
            ),
            (
                named(&["a\"b\\\n\r\n\u{1}'`${é}", "", "größe"]),
                "$.map(r => ({\"a\\\"b\\\\\\n\\r\\n\\u0001'`${é}\": \
                 r[\"a\\\"b\\\\\\n\\r\\n\\u0001'`${é}\"], \"\": r[\"\"], größe: r.größe}))",
                &["a\"b\\\n\r\n\u{1}'`${é}", "", "größe"],
            ),
            // A name with a dot is one name, and those of the language are names too.
            (
                named(&["a.b", "$line", "$"]),
                "$.map(r => ({\"a.b\": r[\"a.b\"], $line: r.$line, $: r.$}))",
                &["a.b", "$line", "$"],
            ),
            // Only the fields of the record itself.
            (
                nested,
                "$.map(r => ({id: r.id, user: r.user, items: r.items}))",
                &["id", "user", "items"],
            ),
        ] {
            let text = from_fields(&profile).expect("it has fields");
            assert_eq!(text, expected);
            let query = compile(&text).unwrap_or_else(|error| panic!("{text}: {error:?}"));
            let found = query.columns().expect("it has columns");
            let found: Vec<_> = found.iter().map(|column| column.name()).collect();
            assert_eq!(found, columns);
        }

        let many = |count: usize, length: usize| {
            let names: Vec<_> = (0..count)
                .map(|at| format!("{at:x>length$}", at = format!("n{at}")))
                .collect();
            named(&names.iter().map(String::as_str).collect::<Vec<_>>())
        };
        let text = from_fields(&many(1_000, 10)).expect("they fit");
        let query = compile(&text).unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(query.columns().expect("it has columns").len(), 1_000);

        let not_known = "The fields of these records are not known. Write a query that ends in \
                         {…} with fixed names.";
        let items = field(&["[]", "a"], 1.0, &[SeenType::String]);
        for (profile, message) in [
            (Profile::default(), not_known),
            (profile_of(vec![items]), not_known),
            (
                many(1_001, 10),
                "These records have more than 1,000 fields. Write a query with those that you \
                 want.",
            ),
            (
                many(1_000, 200),
                "The names of these fields are too long for one query. Write a query with those \
                 that you want.",
            ),
        ] {
            let expected = QueryError {
                message: message.to_owned(),
                span: None,
            };
            assert_eq!(from_fields(&profile), Err(expected));
        }
    });
}
