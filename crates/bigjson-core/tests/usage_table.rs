//! How a caller uses `table`: it gives each output of a query to a form, which appends
//! the bytes, and puts the frame around them.

use std::borrow::Cow;
use std::rc::Rc;
use std::thread;

use bigjson_core::cond::STACK_BYTES;
use bigjson_core::kind::ValueKind;
use bigjson_core::query::{Number, Raw, Value};
use bigjson_core::span::Span;
use bigjson_core::table::{Form, Format, Frame, Missing, Written};

/// More than any output here takes.
const PLENTY: usize = 1 << 20;

// ----------------------------------------------------------------- values by hand

/// A value of the record, as it is written.
fn raw(json: &str) -> Value<'_> {
    Value::Json(kind_of(json), Raw::Record(json.as_bytes()))
}

fn kind_of(json: &str) -> ValueKind {
    match json.as_bytes()[0] {
        b'{' => ValueKind::Object,
        b'[' => ValueKind::Array,
        b'"' => ValueKind::String,
        b't' | b'f' => ValueKind::Boolean,
        b'n' => ValueKind::Null,
        _ => ValueKind::Number,
    }
}

fn text(text: &str) -> Value<'_> {
    Value::Text(Cow::Borrowed(text))
}

fn number(text: &str) -> Value<'static> {
    Value::Number(Number::written(text))
}

fn list<'a>(items: impl IntoIterator<Item = Value<'a>>) -> Value<'a> {
    Value::List(Rc::new(items.into_iter().collect()))
}

fn object<'a>(members: impl IntoIterator<Item = (&'a str, Value<'a>)>) -> Value<'a> {
    let members = members.into_iter();
    Value::Object(Rc::new(
        members
            .map(|(name, value)| (Cow::Borrowed(name), value))
            .collect(),
    ))
}

// ------------------------------------------------------------------------- forms

fn missing(json: &str) -> Missing {
    Missing::write(json).unwrap_or_else(|| panic!("{json} is JSON"))
}

fn jsonl(missing: Missing) -> Form {
    Form::new(Format::Jsonl, missing, Vec::new())
}

/// What a form appends for one output, or what became of it.
fn written(form: &Form, output: &Value<'_>) -> Result<String, Written> {
    let mut out = b"before".to_vec();
    let written = form.write(output, &mut out, PLENTY);
    let added = out.strip_prefix(b"before").expect("it only appends");
    if written == Written::Yes {
        Ok(String::from_utf8(added.to_vec()).expect("an output is UTF-8"))
    } else {
        assert_eq!(added, b"", "nothing is left behind");
        Err(written)
    }
}

/// An output on a line of its own, without the line end.
fn json(output: &Value<'_>) -> String {
    let line = written(&jsonl(Missing::Omit), output).expect("it is written");
    let json = line.strip_suffix('\n').expect("a line has an end");
    json.to_owned()
}

fn on_a_stack_for_queries(run: impl FnOnce() + Send + 'static) {
    let thread = thread::Builder::new().stack_size(STACK_BYTES).spawn(run);
    let ended = thread.expect("a thread starts").join();
    assert!(ended.is_ok(), "it fits the stack");
}

// -------------------------------------------------------------------------- JSON

#[test]
fn a_value_is_written_compact() {
    for (value, expected) in [
        (Value::Null, "null"),
        (Value::Boolean(true), "true"),
        (Value::Boolean(false), "false"),
        (number("1.0"), "1"),
        (number("-2.50"), "-2.5"),
        (number("18446744073709551615"), "18446744073709551615"),
        (number("1e21"), "1e+21"),
        (text(""), r#""""#),
        (text("a b"), r#""a b""#),
        (list([]), "[]"),
        (object([]), "{}"),
        (list([number("1"), raw("1.0"), text("x")]), r#"[1,1.0,"x"]"#),
        (
            object([("b", list([Value::Null])), ("a", object([("", raw("2"))]))]),
            r#"{"b":[null],"a":{"":2}}"#,
        ),
        (raw("1.0"), "1.0"),
        (raw("-1E5"), "-1E5"),
        (raw("1e400"), "1e400"),
        (raw("true"), "true"),
        (raw("null"), "null"),
        (raw(r#""\u0041 \ud800 \/""#), r#""\u0041 \ud800 \/""#),
        (raw("[ ]"), "[]"),
        (
            raw("{ \"x\" : 1.0 ,\r\n\t\"y z\":[ 1 , \" a \\\" [ ] , \" ] , \"x\" : { } }"),
            r#"{"x":1.0,"y z":[1," a \" [ ] , "],"x":{}}"#,
        ),
        (
            raw(r#"["\\", "\\\"  ", " é "]"#),
            r#"["\\","\\\"  "," é "]"#,
        ),
    ] {
        assert_eq!(json(&value), expected, "{value:?}");
        let inside = format!("[{expected}]");
        assert_eq!(json(&list([value])), inside, "inside of a list");
    }

    let parsed: Rc<str> = r#"{"a": [1.0, "é" ]}"#.into();
    let end = u64::try_from(parsed.len()).expect("it is short") - 1;
    let part = Raw::Parsed(parsed, Span { start: 6, end });
    assert_eq!(json(&Value::Json(ValueKind::Array, part)), r#"[1.0,"é"]"#);
}

#[test]
fn a_made_text_has_the_escapes_of_javascript() {
    let mut signs: String = ('\0'..=' ').collect();
    signs.push_str("\"\\/\u{7f}\u{2028}😀");
    // What `JSON.stringify` of Node gives.
    let expected = concat!(
        r#""\u0000\u0001\u0002\u0003\u0004\u0005\u0006\u0007\b\t\n\u000b\f\r\u000e\u000f"#,
        r#"\u0010\u0011\u0012\u0013\u0014\u0015\u0016\u0017\u0018\u0019\u001a\u001b\u001c"#,
        r#"\u001d\u001e\u001f \"\\/"#,
        "\u{7f}\u{2028}😀\""
    );
    assert_eq!(json(&text(&signs)), expected);
    let member = object([(signs.as_str(), number("1"))]);
    assert_eq!(json(&member), format!("{{{expected}:1}}"));
}

#[test]
fn what_is_not_there() {
    let none = || Value::Missing;
    let inside = object([
        ("a", number("1")),
        ("b", none()),
        ("c", list([none()])),
        ("d", object([("e", none()), ("f", list([none(), none()]))])),
        ("g", none()),
    ]);
    for (setting, at_the_top, expected) in [
        (
            Missing::Omit,
            Err(Written::LeftOut),
            r#"{"a":1,"c":[null],"d":{"f":[null,null]}}"#,
        ),
        (
            missing("null"),
            Ok("null\n"),
            r#"{"a":1,"b":null,"c":[null],"d":{"e":null,"f":[null,null]},"g":null}"#,
        ),
        (
            missing(r#" "-" "#),
            Ok("\"-\"\n"),
            r#"{"a":1,"b":"-","c":["-"],"d":{"e":"-","f":["-","-"]},"g":"-"}"#,
        ),
    ] {
        let form = jsonl(setting);
        assert_eq!(written(&form, &none()), at_the_top.map(str::to_owned));
        assert_eq!(written(&form, &inside), Ok(format!("{expected}\n")));
        let first = written(&form, &object([("x", none()), ("y", Value::Null)]));
        assert!(
            first.is_ok_and(|line| !line.contains("{,")),
            "no comma first"
        );
    }
}

#[test]
fn a_missing_value_must_be_json() {
    let made = |json: &str| Missing::write(json);
    assert_eq!(made("null"), Some(Missing::Write("null".to_owned())));
    let object = Missing::Write(r#"{"a":1.0}"#.to_owned());
    assert_eq!(made(r#" {"a": 1.0} "#), Some(object));
    assert_eq!(made("1.0"), Some(Missing::Write("1.0".to_owned())));
    for wrong in ["nul", "", " ", "1 2", "-", "undefined"] {
        assert_eq!(made(wrong), None, "{wrong:?}");
    }
}

#[test]
fn the_frames() {
    let frame = |head: &[u8], lead, tail, empty: &[u8]| Frame {
        head: head.to_vec(),
        lead,
        tail,
        empty: empty.to_vec(),
    };
    for excel in [false, true] {
        let form = |format| Form::new(format, Missing::Omit, Vec::new()).for_excel(excel);
        assert_eq!(form(Format::Jsonl).frame(), frame(b"", b"", b"", b""));
        assert_eq!(
            form(Format::Json).frame(),
            frame(b"[\n", b",\n", b"\n]\n", b"[]\n")
        );
        let written = |format| written(&form(format), &raw("[1, 2]"));
        assert_eq!(written(Format::Jsonl).as_deref(), Ok("[1,2]\n"));
        assert_eq!(written(Format::Json).as_deref(), Ok(",\n[1,2]"));
    }
}

#[test]
fn an_output_is_appended_within_its_limit() {
    let outputs = [
        (raw("[1, 22]"), 6),
        (raw(r#""abc""#), 5),
        (text("a\n\"b"), 8),
        (text(""), 2),
        (number("12.5"), 4),
        (list([Value::Missing]), 6),
        (
            object([("a", Value::Boolean(true)), ("b", Value::Missing)]),
            10,
        ),
        (list([]), 2),
    ];
    for format in [Format::Jsonl, Format::Json] {
        let form = Form::new(format, Missing::Omit, Vec::new());
        for (output, length) in &outputs {
            let mut out = b"abc".to_vec();
            assert_eq!(form.write(output, &mut out, length - 1), Written::TooLarge);
            assert_eq!(out, b"abc");
            assert_eq!(form.write(output, &mut out, *length), Written::Yes);
            // The lead and the line end do not count.
            assert_eq!(
                out.len(),
                3 + length + if format == Format::Json { 2 } else { 1 }
            );
            assert_eq!(form.write(output, &mut out, usize::MAX), Written::Yes);
        }
    }
    let form = jsonl(missing("[0]"));
    let mut out = Vec::new();
    assert_eq!(form.write(&Value::Missing, &mut out, 2), Written::TooLarge);
    assert_eq!(form.write(&Value::Missing, &mut out, 3), Written::Yes);
}

#[test]
fn a_deep_value_fits_the_stack() {
    on_a_stack_for_queries(|| {
        let made = (0..1_000).fold(number("1"), |inner, _| list([inner]));
        let expected = format!("{}1{}", "[".repeat(1_000), "]".repeat(1_000));
        assert_eq!(json(&made), expected);

        let deep = format!("{}1{}", "[ ".repeat(100_000), " ]".repeat(100_000));
        assert_eq!(json(&raw(&deep)), deep.replace(' ', ""));
    });
}
