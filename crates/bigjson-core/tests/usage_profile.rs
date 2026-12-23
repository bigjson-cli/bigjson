//! How a caller uses `profile`: take the profile of a list and of an object.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::doc::Containers;
use bigjson_core::formats::Format;
use bigjson_core::profile::{
    Field, Member, Numbers, Profile, Scalar, SeenType, SeenValue, profile,
};

fn profile_of(text: &str) -> Profile {
    let bytes = Arc::new(text.as_bytes().to_vec());
    let root = Containers::new().document(bytes, 0).expect("it opens");
    profile(&*root, &Cancel::new()).expect("it reads")
}

fn field<'a>(profile: &'a Profile, path: &str) -> &'a Field {
    profile
        .fields
        .iter()
        .find(|field| field.path.to_string() == path)
        .expect("it is listed")
}

fn value(value: Scalar, share: f64) -> SeenValue {
    SeenValue { value, share }
}

#[test]
#[ignore = "package 1c"]
fn profile_a_list() {
    let profile = profile_of(
        r#"[
            {"level": "info", "ms": 10, "items": [{"id": 1}, {"id": 2, "x": null}]},
            {"level": "warn", "ms": 2.50, "items": []},
            {"level": "info", "ms": 30, "mail": "ada@example.com"},
            {"level": "info", "ms": 20}
        ]"#,
    );
    assert_eq!(
        (profile.sampled, profile.whole, profile.provisional),
        (4, true, false)
    );
    assert_eq!(profile.members, None);
    let paths: Vec<_> = profile
        .fields
        .iter()
        .map(|field| field.path.to_string())
        .collect();
    assert_eq!(
        paths,
        ["level", "ms", "items", "items[].id", "items[].x", "mail"]
    );

    let level = field(&profile, "level");
    assert_eq!(level.presence, 1.0);
    assert_eq!(level.types, [(SeenType::String, 1.0)]);
    let text = |text: &str| Scalar::String(text.to_owned());
    assert_eq!(
        level.values,
        [value(text("info"), 0.75), value(text("warn"), 0.25)]
    );
    assert_eq!((&level.numbers, level.format), (&None, None));

    let ms = field(&profile, "ms");
    assert_eq!(ms.types, [(SeenType::Number, 1.0)]);
    let expected = Numbers {
        minimum: "2.50".to_owned(),
        median: "20".to_owned(),
        p95: "30".to_owned(),
        maximum: "30".to_owned(),
    };
    assert_eq!(ms.numbers, Some(expected));

    // Inside an array the share is one of the objects around the field.
    assert_eq!(field(&profile, "items").presence, 0.5);
    assert_eq!(
        field(&profile, "items[].id").types,
        [(SeenType::Integer, 1.0)]
    );
    let x = field(&profile, "items[].x");
    assert_eq!(
        (x.presence, &x.values[..]),
        (0.5, &[value(Scalar::Null, 0.5)][..])
    );
    assert_eq!(field(&profile, "mail").format, Some((Format::Email, 1.0)));
}

#[test]
#[ignore = "package 1c"]
fn profile_an_object() {
    let profile = profile_of(r#"{"v": 2, "orders": [{"id": 1}, {"id": 2}]}"#);
    let member = |start, name: &str, seen, children| Member {
        start,
        name: name.to_owned(),
        seen,
        children,
    };
    assert_eq!(
        profile.members,
        Some(vec![
            member(1, "v", SeenType::Integer, None),
            member(9, "orders", SeenType::Array, Some(2)),
        ])
    );
    // The fields are those of the members' values: the items of `orders`.
    let paths: Vec<_> = profile
        .fields
        .iter()
        .map(|field| field.path.to_string())
        .collect();
    assert_eq!(paths, ["[].id"]);
}
