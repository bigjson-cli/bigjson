//! Edits of random texts against plain models of what they do.

mod generated;

use std::cell::Cell;

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::overlay::Splice;
use bigjson_core::overlay::text::{Act, Style, act, is_same_but_for_space, name_text, respaced};
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_core::scan::{children, decode_string, validate};
use generated::{Json, decoded, deep_json, json, spaces};
use proptest::prelude::*;
use proptest::test_runner::{TestCaseError, TestRunner};

const CASES: u32 = 20_000;

/// An [`Act`] that owns its texts.
#[derive(Clone, Debug)]
enum Doing {
    Set { value: Json, text: String },
    Remove,
    Rename(String),
}

impl Doing {
    fn act(&self) -> Act<'_> {
        match self {
            Self::Set { text, .. } => Act::Set(text.as_bytes()),
            Self::Remove => Act::Remove,
            Self::Rename(to) => Act::Rename(to),
        }
    }
}

#[derive(Clone, Debug)]
struct Case {
    record: Json,
    text: String,
    path: Vec<FieldStep>,
    doing: Doing,
}

impl Case {
    fn splices(&self) -> Result<Vec<Splice>, TestCaseError> {
        let path = FieldPath(self.path.clone());
        act(
            self.text.as_bytes(),
            &path,
            self.doing.act(),
            &Cancel::new(),
        )
        .map_err(|error| TestCaseError::fail(error.to_string()))
    }

    fn after(&self) -> Result<String, TestCaseError> {
        let (mut after, mut at) = (String::new(), 0);
        for splice in self.splices()? {
            let span = splice.span.range();
            after += &self.text[at..span.start];
            after += std::str::from_utf8(&splice.text).expect("it is UTF-8");
            at = span.end;
        }
        Ok(after + &self.text[at..])
    }
}

/// A path that follows the value where it can. The choices decide which way.
fn path_into(value: &Json, choices: &[(u8, u8)]) -> Vec<FieldStep> {
    let nothing = Json::Scalar("null".to_owned());
    let mut value = value;
    let mut path = Vec::new();
    for &(which, how) in choices {
        let which = usize::from(which);
        let (step, next) = match value {
            Json::List(items) if how >= 16 && !items.is_empty() => {
                let at = which % items.len();
                let step = match how % 3 {
                    0 => FieldStep::Each,
                    1 => FieldStep::Position(at as i64),
                    _ => FieldStep::Position(at as i64 - items.len() as i64),
                };
                (step, &items[at])
            }
            Json::Object(members) if how >= 16 && !members.is_empty() => {
                let (name, inner) = &members[which % members.len()];
                (FieldStep::Key(decoded(name)), inner)
            }
            _ => {
                let step = match which % 6 {
                    0 => FieldStep::Each,
                    1 => FieldStep::Position(which as i64 / 6 - 20),
                    2 => FieldStep::Key("a".to_owned()),
                    _ => FieldStep::Key("a \"new\"\n name".to_owned()),
                };
                (step, &nothing)
            }
        };
        path.push(step);
        value = next;
    }
    path
}

fn doing() -> impl Strategy<Value = Doing> {
    let names = vec!["a", "b", "", "c", "\u{1}\"\\é"];
    prop_oneof![
        (json(), spaces()).prop_map(|(value, spaces)| Doing::Set {
            text: value.spaced(&spaces),
            value,
        }),
        Just(Doing::Remove),
        prop::sample::select(names).prop_map(|to| Doing::Rename(to.to_owned())),
    ]
}

fn case() -> impl Strategy<Value = Case> {
    let choices = prop_oneof![
        9 => prop::collection::vec(any::<(u8, u8)>(), 0..5),
        1 => prop::collection::vec(any::<(u8, u8)>(), 90..105),
    ];
    (deep_json(), spaces(), choices, doing()).prop_map(|(record, spaces, choices, doing)| Case {
        text: record.spaced(&spaces),
        path: path_into(&record, &choices),
        record,
        doing,
    })
}

/// Runs a test on many cases. Of each act at least one in ten must do something.
fn run(test: impl Fn(&Case) -> Result<(), TestCaseError>) {
    let config = ProptestConfig {
        cases: CASES,
        source_file: Some(file!()),
        ..ProptestConfig::default()
    };
    let acted = [const { Cell::new(0_u32) }; 3];
    let result = TestRunner::new(config).run(&case(), |case| {
        if !case.splices()?.is_empty() {
            let kind = match case.doing {
                Doing::Set { .. } => 0,
                Doing::Remove => 1,
                Doing::Rename(_) => 2,
            };
            acted[kind].set(acted[kind].get() + 1);
        }
        test(&case)
    });
    if let Err(error) = result {
        panic!("{error}");
    }
    for count in acted {
        assert!(count.get() > CASES / 30, "{}", count.get());
    }
}

/// The text without white space outside of its strings.
fn compact(text: &str) -> String {
    let (mut in_string, mut escaped) = (false, false);
    let mut kept = String::new();
    for character in text.chars() {
        if !in_string && " \t\r\n".contains(character) {
            continue;
        }
        if character == '"' && !escaped {
            in_string = !in_string;
        }
        escaped = in_string && character == '\\' && !escaped;
        kept.push(character);
    }
    kept
}

fn item(position: i64, count: usize) -> Option<usize> {
    let count = i64::try_from(count).expect("it is small");
    let at = if position < 0 {
        count + position
    } else {
        position
    };
    (0..count).contains(&at).then_some(at as usize)
}

/// Does the edit on a list of members.
fn edit_members(value: &mut Json, path: &[FieldStep], doing: &Doing) {
    let [step, rest @ ..] = path else {
        if let Doing::Set { value: new, .. } = doing {
            *value = new.clone();
        }
        return;
    };
    match (step, value) {
        (FieldStep::Each, Json::List(items)) => {
            for item in items {
                edit_members(item, rest, doing);
            }
        }
        (FieldStep::Position(position), Json::List(items)) => {
            if let Some(at) = item(*position, items.len()) {
                edit_members(&mut items[at], rest, doing);
            }
        }
        (FieldStep::Key(name), Json::Object(members)) => {
            let last = members
                .iter()
                .rposition(|(other, _)| decoded(other) == *name);
            match (doing, last) {
                (_, Some(last)) if !rest.is_empty() => {
                    edit_members(&mut members[last].1, rest, doing);
                }
                (_, None) if !rest.is_empty() => {}
                (Doing::Set { value, .. }, Some(last)) => members[last].1 = value.clone(),
                (Doing::Set { value, .. }, None) => {
                    let name = serde_json::to_string(name).expect("a name is a text");
                    members.push((name, value.clone()));
                }
                (Doing::Remove, _) => members.retain(|(other, _)| decoded(other) != *name),
                (Doing::Rename(to), Some(last)) if to != name => {
                    let new = serde_json::to_string(to).expect("a name is a text");
                    members[last].0 = new;
                    let mut at = 0;
                    members.retain(|(other, _)| {
                        at += 1;
                        at == last + 1 || ![name, to].contains(&&decoded(other))
                    });
                }
                (Doing::Rename(_), _) => {}
            }
        }
        _ => {}
    }
}

/// Does the edit on a map, in which the last of doubled names counts, and which knows no
/// order.
fn edit_map(value: &mut serde_json::Value, path: &[FieldStep], doing: &Doing) {
    let [step, rest @ ..] = path else {
        if let Doing::Set { value: new, .. } = doing {
            *value = new.parsed();
        }
        return;
    };
    match step {
        FieldStep::Each => {
            for item in value.as_array_mut().into_iter().flatten() {
                edit_map(item, rest, doing);
            }
        }
        FieldStep::Position(position) => {
            if let Some(items) = value.as_array_mut()
                && let Some(at) = item(*position, items.len())
            {
                edit_map(&mut items[at], rest, doing);
            }
        }
        FieldStep::Key(name) => {
            let Some(members) = value.as_object_mut() else {
                return;
            };
            if !rest.is_empty() {
                if let Some(value) = members.get_mut(name) {
                    edit_map(value, rest, doing);
                }
                return;
            }
            match doing {
                Doing::Set { value, .. } => {
                    members.insert(name.clone(), value.parsed());
                }
                Doing::Remove => {
                    members.remove(name);
                }
                Doing::Rename(to) => {
                    if let Some(value) = members.remove(name) {
                        members.insert(to.clone(), value);
                    }
                }
            }
        }
    }
}

#[test]
fn an_edit_is_what_a_model_does() {
    run(|case| {
        let after = case.after()?;
        let mut members = case.record.clone();
        edit_members(&mut members, &case.path, &case.doing);
        prop_assert_eq!(compact(&after), members.compact());
        let mut map = case.record.parsed();
        edit_map(&mut map, &case.path, &case.doing);
        let parsed: serde_json::Value = serde_json::from_str(&after).expect("it is valid");
        prop_assert_eq!(parsed, map);
        Ok(())
    });
}

/// The names of the members in a part of an object, with a comma on one side at most.
fn names_in(part: &str) -> Vec<String> {
    let part = part.trim_matches([' ', '\t', '\r', '\n']);
    let part = match part.strip_prefix(',') {
        Some(part) => part,
        None => part.strip_suffix(',').unwrap_or(part),
    };
    let object = format!("{{{part}}}");
    children(object.as_bytes())
        .map(|child| {
            let name = child.expect("they are whole members").key.expect("a name");
            decode_string(&object.as_bytes()[name.range()]).into_owned()
        })
        .collect()
}

#[test]
fn every_other_byte_stays() {
    run(|case| {
        let record = validate(case.text.as_bytes()).expect("it is valid").span;
        let name = match case.path.last() {
            Some(FieldStep::Key(name)) => name.clone(),
            _ => String::new(),
        };
        let mut end = record.start;
        for splice in case.splices()? {
            let (span, new) = (splice.span, std::str::from_utf8(&splice.text));
            let new = new.expect("it is UTF-8");
            prop_assert!(end <= span.start && span.end <= record.end);
            end = span.end;
            let old = &case.text[span.range()];
            prop_assert_ne!(old, new);
            // Each takes away nothing but what the edit names, and no white space beside it.
            match &case.doing {
                Doing::Set { .. } if span.is_empty() => {
                    prop_assert!(record.start < span.start && span.end < record.end);
                    prop_assert_eq!(names_in(new), [name.clone()]);
                }
                Doing::Set { text, .. } => {
                    prop_assert_eq!(new, text);
                    let value = validate(old.as_bytes()).expect("a whole value");
                    prop_assert_eq!(value.span.len(), span.len());
                }
                Doing::Rename(to) if !new.is_empty() => {
                    prop_assert_eq!(new, name_text(to));
                    prop_assert_eq!(decoded(old), name.clone());
                    prop_assert!(old.starts_with('"') && old.ends_with('"'));
                }
                Doing::Remove | Doing::Rename(_) => {
                    prop_assert_eq!(new, "");
                    let other = match &case.doing {
                        Doing::Rename(to) => to,
                        _ => &name,
                    };
                    let names = names_in(old);
                    prop_assert!(!names.is_empty());
                    for gone in names {
                        prop_assert!(gone == name || gone == *other, "{gone:?}");
                    }
                }
            }
        }
        Ok(())
    });
}

#[test]
fn the_result_is_valid() {
    run(|case| {
        let after = case.after()?;
        prop_assert!(validate(after.as_bytes()).is_ok(), "{after}");
        prop_assert!(serde_json::from_str::<serde_json::Value>(&after).is_ok());
        Ok(())
    });
}

/// The signal is set before the start. The record has a fault after a tenth of it: whoever
/// has read so far finds that nothing changes, and does not say that it was stopped.
#[test]
fn an_edit_can_be_stopped() {
    let mut record = br#"{"a":1,"b":""#.to_vec();
    record.resize(32 << 20, b'x');
    let end = record.len();
    record[end - 2..].copy_from_slice(b"\"}");
    let path = FieldPath(vec![FieldStep::Key("a".to_owned())]);
    let from_the_end = FieldPath(vec![FieldStep::Position(-1)]);
    let (free, stopped) = (Cancel::new(), Cancel::new());
    stopped.cancel();
    let acts = [
        (&path, Act::Set(b"2"), 1),
        (&path, Act::Remove, 1),
        (&path, Act::Rename("b"), 2),
        (&from_the_end, Act::Set(b"2"), 0),
    ];
    for (path, what, count) in acts {
        let found = act(&record, path, what, &free);
        assert_eq!(found.expect("nothing stops it").len(), count, "{what:?}");
    }
    record[end / 10] = 1;
    for (path, what, _) in acts {
        let found = act(&record, path, what, &free);
        assert_eq!(found.expect("nothing stops it"), [], "{what:?}");
        let found = act(&record, path, what, &stopped);
        assert!(
            matches!(found, Err(Error::Cancelled)),
            "{what:?}: {found:?}"
        );
    }
}

fn style() -> impl Strategy<Value = Style> {
    let indents = || prop::sample::select(vec!["", " ", "  ", "    ", "\t"]);
    prop_oneof![
        any::<bool>().prop_map(|is_wide| Style::Line { is_wide }),
        (indents(), indents(), any::<bool>()).prop_map(|(indent, base, is_long)| Style::Pretty {
            indent: indent.to_owned(),
            base: base.to_owned(),
            line_end: if is_long { "\r\n" } else { "\n" },
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: CASES, ..ProptestConfig::default() })]

    #[test]
    fn respacing_changes_only_spacing(value in json(), spaces in spaces(), style in style()) {
        let text = value.spaced(&spaces);
        let found = respaced(&text, &style).expect("it is valid");
        prop_assert!(is_same_but_for_space(text.as_bytes(), &found));
        prop_assert!(validate(&found).is_ok());
        let found = String::from_utf8(found).expect("it is UTF-8");
        prop_assert_eq!(compact(&found), value.compact());
        // The new text tells its style, if it has more than one value.
        let has_children = match &value {
            Json::Scalar(_) => false,
            Json::List(items) => items.len() > 1,
            Json::Object(members) => !members.is_empty(),
        };
        let base = match &style {
            Style::Line { .. } => None,
            Style::Pretty { base, .. } => Some(format!("{base}\"a\": ")),
        };
        if has_children {
            let told = Style::of(found.as_bytes(), base.as_ref().map(String::as_bytes));
            prop_assert_eq!(told, style);
        }
    }

    /// One space more changes a text only inside a string.
    #[test]
    fn a_space_in_a_string_is_a_change(
        value in json(),
        spaces in spaces(),
        at in any::<prop::sample::Index>(),
    ) {
        let text = value.spaced(&spaces);
        let mut other = text.clone().into_bytes();
        other.insert(at.index(other.len()), b' ');
        if let Ok(other_value) = serde_json::from_slice::<serde_json::Value>(&other) {
            let is_same = is_same_but_for_space(text.as_bytes(), &other);
            let names_differ = compact(&text) != compact(&String::from_utf8_lossy(&other));
            prop_assert!(is_same != names_differ);
            prop_assert!(!is_same || other_value == value.parsed());
        }
    }
}
