use std::cell::Cell;
use std::thread;

use serde_json::json;

use super::found::{PASSED, WRITTEN};
use super::*;
use crate::cond::STACK_BYTES;

thread_local! {
    /// When no more steps than this are left, the signal is set.
    static SET_AT: Cell<Option<u64>> = const { Cell::new(None) };
    /// How many were left when it was set.
    static WAS_SET_AT: Cell<u64> = const { Cell::new(0) };
}

/// Called before each piece of work.
pub(super) fn before_steps(watch: &Watch<'_>) {
    if SET_AT.get().is_some_and(|left| watch.units_left() <= left) {
        watch.cancel().cancel();
        WAS_SET_AT.set(watch.units_left());
        SET_AT.set(None);
    }
}

fn on_a_thread(run: impl FnOnce() + Send + 'static) {
    let thread = thread::Builder::new().stack_size(STACK_BYTES);
    let done = thread.spawn(run).expect("a thread").join();
    if let Err(panic) = done {
        std::panic::resume_unwind(panic);
    }
}

fn list(count: usize, one: impl Fn(usize) -> String) -> String {
    let all: Vec<String> = (0..count).map(one).collect();
    format!("[{}]", all.join(","))
}

/// A signal that comes in the middle is heard before the next 100,000 steps, whatever the check
/// is doing then.
#[test]
fn cancelling_ends_a_check_soon() {
    const SOON: u64 = 100_000;
    let level = |keyword: &str| {
        let mut definitions = serde_json::Map::new();
        for number in 0..28 {
            let next = json!({ "$ref": format!("#/$defs/{}", number + 1) });
            definitions.insert(number.to_string(), json!({ keyword: [next, next] }));
        }
        definitions.insert("28".to_owned(), json!(keyword == "allOf"));
        json!({ "$ref": "#/$defs/0", "$defs": definitions }).to_string()
    };
    let names: Vec<String> = (0..100_000).map(|name| name.to_string()).collect();
    let choices: Vec<usize> = (0..100_000).collect();
    let numbers = list(300_000, |number| number.to_string());
    let objects = list(1_000, |_| r#"{"a":1}"#.to_owned());
    let members: Vec<String> = (0..300_000).map(|name| format!("\"{name}\":1")).collect();
    let wide = format!("{{{}}}", members.join(","));
    let long = json!(vec!["ab".repeat(1 << 20); 8]).to_string();
    let depth = json!({ "additionalProperties": { "minimum": 2 }, "propertyNames": false });
    let cases = vec![
        ("anyOf", level("anyOf"), "1".to_owned()),
        ("allOf", level("allOf"), "1".to_owned()),
        (
            "items",
            json!({ "items": { "minimum": 0 } }).to_string(),
            numbers.clone(),
        ),
        (
            "violations",
            json!({ "items": { "type": "null" } }).to_string(),
            numbers.clone(),
        ),
        (
            "contains",
            json!({ "contains": false }).to_string(),
            numbers.clone(),
        ),
        (
            "uniqueItems",
            json!({ "uniqueItems": true }).to_string(),
            numbers.clone(),
        ),
        (
            "const",
            format!(r#"{{"const":{numbers}}}"#),
            numbers.replace(',', ", "),
        ),
        (
            "unevaluatedItems",
            json!({ "unevaluatedItems": false }).to_string(),
            numbers,
        ),
        (
            "enum",
            json!({ "items": { "enum": choices } }).to_string(),
            objects.replace("{\"a\":1}", "-1"),
        ),
        (
            "required",
            json!({ "items": { "required": names } }).to_string(),
            objects,
        ),
        ("members", depth.to_string(), wide),
        (
            "pattern",
            json!({ "items": { "pattern": "[a-z]{1,200}x$" } }).to_string(),
            long.clone(),
        ),
        (
            "format",
            json!({ "items": { "format": "uri" } }).to_string(),
            long,
        ),
    ];
    on_a_thread(move || {
        for (name, schema, record) in cases {
            let schema = Schema::read(&schema).expect("a schema");
            // Without a signal: how much there is to do.
            let given = u64::MAX;
            let mut left = given;
            let said = schema.explain(record.as_bytes(), 20, &mut left, &Cancel::new());
            assert!(said.is_ok());
            let all = given - left;
            assert!(all > 4_000, "{name}: {all}");
            let allowed = SCHEMA_MAX_STEPS + SCHEMA_STEPS_PER_VALUE * values(&record);
            for at in [0, 1_000, all / 2] {
                // The items are compared in one piece, which asks the signal itself.
                if name == "uniqueItems" && at > 1_000 {
                    continue;
                }
                SET_AT.set(Some(allowed - at));
                let mut left = given;
                let ended = schema.explain(record.as_bytes(), 20, &mut left, &Cancel::new());
                assert_eq!(SET_AT.take(), None, "{name}: the signal was never set");
                assert!(matches!(ended, Err(Error::Cancelled)), "{name} at {at}");
                // An expression counts many steps at once, so it can be set later than asked.
                let at = allowed - WAS_SET_AT.get();
                let done = given - left;
                assert!(
                    done < at + SOON,
                    "{name}: {done} steps, and the signal at {at}"
                );
            }
        }
    });
}

fn values(record: &str) -> u64 {
    let mut tape = Tape::default();
    let filled = tape.fill(record.as_bytes(), usize::MAX, &Cancel::new());
    assert_eq!(filled, Ok(Filled::Whole));
    tape.len() as u64
}

/// What the thread keeps after a record, in values.
fn kept() -> usize {
    TAPE.with_borrow(Tape::len)
}

#[test]
fn a_large_room_is_not_kept() {
    const VALUE_BYTES: usize = size_of::<crate::schema::tape::Item>() + size_of::<u32>();
    // A list that grows has at most twice the room of what was put into it.
    const { assert!(KEPT_VALUES_MAX * 2 * VALUE_BYTES < 1 << 20) }
    let schema = Schema::read("{}").expect("a schema");
    let check = |record: &str| schema.check(record.as_bytes(), &Cancel::new());
    let one = |_| "1".to_owned();
    assert_eq!(
        check(&list(KEPT_VALUES_MAX - 1, one)).unwrap(),
        Checked::Fits
    );
    assert_eq!(kept(), KEPT_VALUES_MAX);
    assert_eq!(check(&list(KEPT_VALUES_MAX, one)).unwrap(), Checked::Fits);
    assert_eq!(kept(), 0);
    // Also after a record that is not whole.
    let broken = list(KEPT_VALUES_MAX, one).replace(']', "");
    assert_eq!(check(&broken).unwrap(), Checked::Broken);
    assert_eq!(kept(), 0);
}

/// Section 6 of the reference, its steps and its table.
#[test]
fn multiples_are_counted_in_decimals() {
    let long = "1".repeat(31);
    for (value, step, is_one) in [
        ("0.3", "0.1", true),
        ("-0.3", "0.1", true),
        ("0.35", "0.1", false),
        ("0", "7", true),
        ("0.0", "1e-400", true),
        ("1e2", "4", true),
        ("1e1", "4", false),
        ("1", "1e1", false),
        ("1e99999999999999999999", "1e-99999999999999999999", true),
        ("1e-99999999999999999999", "1e99999999999999999999", false),
        // 2^99 and 5^43 with at most 30 digits: the most zeros that a step can need.
        ("1e99", "633825300114114700748351602688", true),
        ("1e98", "633825300114114700748351602688", false),
        ("1e400", "633825300114114700748351602688", true),
        ("1e42", "1136868377216160297393798828125", false),
        ("12345678901234567890123456789.5", "1", false),
        ("123456789012345678901234567890.5", "1", true),
        (
            "100000000000000000000000000000",
            "100000000000000000000000000001",
            false,
        ),
        (
            "1000000000000000000000000000000",
            "1000000000000000000000000000001",
            true,
        ),
        ("1e400", "3", false),
        (
            "999999999999999999999999999999",
            "999999999999999999999999999998",
            false,
        ),
        (
            "999999999999999999999999999998e90",
            "999999999999999999999999999998",
            true,
        ),
        // By doubles: infinite, and no number.
        (&format!("{long}e300"), "1e-300", true),
        (&format!("{long}e400"), &format!("{long}e400"), false),
        ("1", &format!("{long}e400"), true),
    ] {
        let said = is_multiple(Decimal::written(value), Decimal::written(step));
        assert_eq!(said, is_one, "{value} of {step}");
    }
}

/// Values of an `enum` or a `const` are compared as in the filter, which has another way for
/// it.
#[test]
fn values_are_equal_as_in_the_filter() {
    let texts = [
        "1",
        "1.0",
        "10e-1",
        "2",
        "1e400",
        "1e500",
        "-0",
        "0",
        "9007199254740993",
        "9007199254740992",
        "9007199254740992.0",
        r#""a""#,
        r#""\u0061""#,
        r#""b""#,
        r#""é""#,
        r#""\u00e9""#,
        r#""\ud83d\ude00""#,
        r#""😀""#,
        r#""1""#,
        r#""\/""#,
        r#""/""#,
        "true",
        "false",
        "null",
        "[]",
        "[1]",
        "[1.0]",
        "[1,1]",
        "[[]]",
        "[{}]",
        "{}",
        r#"{"a":1}"#,
        r#"{"a":1.0}"#,
        r#"{"a":2,"a":1}"#,
        r#"{"a":1,"b":[2]}"#,
        r#"{"b":[2.0],"a":1}"#,
        r#"{"b":[3],"a":1}"#,
        r#"{"\u0061":1}"#,
        r#"{"a":{"b":1}}"#,
        r#"{"a":{"c":1}}"#,
        r#"{"a":1,"c":[2]}"#,
        r#"["\u0061"]"#,
        r#"["a"]"#,
        r#"["a", [ ] ]"#,
        r#"["a",[]]"#,
    ];
    let cancel = Cancel::new();
    let watch = Watch::new(&cancel);
    let value = |text: &'static str| {
        let mut tape = Tape::default();
        assert_eq!(tape.fill(text.as_bytes(), 99, &cancel), Ok(Filled::Whole));
        match tape.kind(0) {
            ValueKind::String => Val::Text(decode_string(text.as_bytes())),
            ValueKind::Number => Val::Number(Number::written(text)),
            ValueKind::Boolean => Val::Boolean(text == "true"),
            ValueKind::Null => Val::Null,
            kind => Val::Json(kind, text.as_bytes()),
        }
    };
    let mut same = 0;
    for a in texts {
        let only = Schema::read(&format!(r#"{{"const":{a}}}"#)).expect("a schema");
        let some =
            Schema::read(&format!(r#"{{"enum":["other",[[{a}],0],{a}]}}"#)).expect("a schema");
        for b in texts {
            let is_equal = crate::cond::equal(&value(a), &value(b), &watch);
            same += usize::from(is_equal);
            for schema in [&only, &some] {
                let said = schema
                    .check(b.as_bytes(), &cancel)
                    .expect("nobody stops it");
                assert_eq!(said == Checked::Fits, is_equal, "{a} and {b}");
            }
        }
    }
    assert!(same > texts.len() + 20, "{same}");
}

/// A record can break a schema a million times. What costs much for each time is done once.
#[test]
fn many_violations_are_short_work() {
    const OBJECTS: usize = 100;
    let breaks = |schema: &serde_json::Value, record: &str| {
        let schema = Schema::read(&schema.to_string()).expect("a schema");
        let left = &mut u64::MAX.clone();
        match schema.explain(record.as_bytes(), 20, left, &Cancel::new()) {
            Ok(Checked::Breaks(violations)) => violations,
            other => panic!("{other:?}"),
        }
    };
    let record = list(OBJECTS, |_| "{}".to_owned());
    for (names, has_others) in [(500, false), (3_000, true)] {
        let required: Vec<String> = (0..names).map(|name| format!("k{name}")).collect();
        WRITTEN.set(0);
        let said = breaks(&json!({ "items": { "required": required } }), &record);
        assert_eq!(
            (said.kinds.len(), said.has_others),
            (names.min(1_000), has_others)
        );
        // Behind the first one that is too much, no name matters any more.
        assert_eq!(WRITTEN.get(), names.min(1_001));
    }

    const ITEMS: usize = 10_000;
    let record = list(ITEMS, |number| usize::from(number + 50 < ITEMS).to_string());
    PASSED.set(0);
    let said = breaks(&json!({ "items": { "minimum": 1 } }), &record);
    assert_eq!(said.first.len(), 20);
    assert!(PASSED.get() < ITEMS, "{}", PASSED.get());
}

#[test]
fn hidden_members_are_left_out_whatever_their_hash_is() {
    let names = ["a", "b", "a", "c", "b", "a", "d"];
    let hashes: [fn(&str) -> u64; 2] = [|_| 7, |name| u64::from(name.as_bytes()[0])];
    for hash in hashes {
        let members = names.iter().zip(0..);
        let mut members: Vec<_> = members
            .map(|(&name, at)| Member {
                name: name.into(),
                at,
            })
            .collect();
        leave_out_hidden(&mut members, hash);
        let left: Vec<_> = members
            .iter()
            .map(|member| (&*member.name, member.at))
            .collect();
        assert_eq!(left, [("c", 3), ("b", 4), ("a", 5), ("d", 6)]);
    }
}

#[test]
fn searches_have_an_allowance() {
    assert_eq!(search_units(u64::MAX), SCHEMA_SEARCH_MAX_UNITS);
    assert_eq!(search_units(SCHEMA_MAX_STEPS), SCHEMA_SEARCH_MAX_UNITS);
    assert_eq!(search_units(7), 7 * UNITS_LIKE_A_STEP);
}

/// Zeros that are brought in one after another are work, too.
#[test]
fn high_powers_are_counted() {
    let steps = |schema: &str, record: &str| {
        let schema = Schema::read(schema).expect("a schema");
        let mut left = u64::MAX;
        let said = schema.explain(record.as_bytes(), 0, &mut left, &Cancel::new());
        assert!(said.is_ok());
        u64::MAX - left
    };
    for (value, taken) in [
        ("1", 1),
        ("1e8", 2),
        ("1e99", 13),
        ("1e999", 13),
        ("1e-9", 1),
    ] {
        assert_eq!(steps(r#"{"multipleOf":3}"#, value), taken, "{value}");
    }
}
