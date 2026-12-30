//! How a caller uses `table`: it gives each output of a query to a form, which appends
//! the bytes, and puts the frame around them.

use std::borrow::Cow;
use std::rc::Rc;
use std::thread;

use bigjson_core::cond::STACK_BYTES;
use bigjson_core::kind::ValueKind;
use bigjson_core::query::{Number, Raw, TableColumn, Value};
use bigjson_core::span::Span;
use bigjson_core::table::{Form, Format, Frame, Missing, Written};
use proptest::prelude::*;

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

/// A table with these columns. A dot in a name leads into an object.
fn table(format: Format, missing: Missing, names: &[&str]) -> Form {
    let column = |name: &&str| TableColumn {
        path: name.split('.').map(str::to_owned).collect(),
    };
    Form::new(format, missing, names.iter().map(column).collect())
}

/// The cell of a value in a row whose second cell is `1`.
fn cell(form: &Form, value: Value<'_>) -> String {
    let row = object([("a", value), ("b", number("1"))]);
    let row = written(form, &row).expect("it is written");
    let cell = row.strip_suffix(",1\r\n").or(row.strip_suffix("\t1\n"));
    cell.unwrap_or_else(|| panic!("no such row: {row:?}"))
        .to_owned()
}

/// The first line of a table with the guard and one without.
fn head(format: Format, names: &[&str], guard: bool) -> String {
    let form = table(format, Missing::Omit, names).with_guard(guard);
    String::from_utf8(form.frame().head).expect("a name is UTF-8")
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

        for (format, line) in [(Format::Csv, "a,b.c\r\n"), (Format::Tsv, "a\tb.c\n")] {
            let form = table(format, Missing::Omit, &["a", "b.c"]).for_excel(excel);
            let mark = if excel { "\u{feff}" } else { "" };
            let head = format!("{mark}{line}");
            let expected = frame(head.as_bytes(), b"", b"", head.as_bytes());
            assert_eq!(form.frame(), expected);
        }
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

        let form = table(Format::Csv, Missing::Omit, &["a", "b"]);
        assert_eq!(cell(&form, made), expected);
        assert_eq!(cell(&form, raw(&deep)), deep.replace(' ', ""));
    });
}

// ------------------------------------------------------------------------ tables

const TABLES: [Format; 2] = [Format::Csv, Format::Tsv];

#[test]
fn every_row_of_the_cells() {
    let quoted = |json: &str| format!("\"{}\"", json.replace('"', "\"\""));
    for format in TABLES {
        let form = |missing| table(format, missing, &["a", "b"]);
        let omit = form(Missing::Omit);
        for (value, expected) in [
            (text("x y"), "x y"),
            (text(""), ""),
            (raw(r#""\u0041 é""#), "A é"),
            (raw(r#""\ud800""#), "\u{fffd}"),
            (raw("1.50"), "1.50"),
            (raw("1E5"), "1E5"),
            (number("1.50"), "1.5"),
            (raw("true"), "true"),
            (raw("false"), "false"),
            (Value::Boolean(true), "true"),
            (Value::Boolean(false), "false"),
            (raw("null"), ""),
            (Value::Null, ""),
            (Value::Missing, ""),
            (raw("[ 1.0 ]"), "[1.0]"),
            (list([number("1.0")]), "[1]"),
            (raw("{ }"), "{}"),
            (object([]), "{}"),
        ] {
            assert_eq!(cell(&omit, value.clone()), expected, "{value:?}");
        }
        for (value, json) in [
            (
                raw(r#"{"x": 1, "y" : [ "a b", null ], "x": 2}"#),
                r#"{"x":1,"y":["a b",null],"x":2}"#,
            ),
            (
                object([("x", list([text("y"), Value::Null]))]),
                r#"{"x":["y",null]}"#,
            ),
        ] {
            let expected = if format == Format::Csv {
                quoted(json)
            } else {
                json.to_owned()
            };
            assert_eq!(cell(&omit, value), expected);
        }

        for (value, expected) in [
            ("null", ""),
            (r#""-""#, "-"),
            (r#""\u0041""#, "A"),
            (r#""""#, ""),
            ("0.0", "0.0"),
            ("true", "true"),
            ("[ 1 ]", "[1]"),
        ] {
            let form = form(missing(value));
            assert_eq!(cell(&form, Value::Missing), expected);
            assert_eq!(cell(&form, Value::Null), "", "null is there");
            let row = match format {
                Format::Csv => format!("{expected},{expected}\r\n"),
                _ => format!("{expected}\t{expected}\n"),
            };
            assert_eq!(written(&form, &Value::Missing), Ok(row));
        }
        assert_eq!(written(&omit, &Value::Missing), Err(Written::LeftOut));
    }
    let form = table(Format::Csv, missing(r#"[1, "x"]"#), &["a", "b"]);
    assert_eq!(cell(&form, Value::Missing), r#""[1,""x""]""#);
}

#[test]
fn the_guard() {
    for format in TABLES {
        let form = |guard| table(format, Missing::Omit, &["a", "b"]).with_guard(guard);
        let by_itself = table(format, Missing::Omit, &["a", "b"]);
        for (value, is_guarded) in [
            ("=1", true),
            ("+1", true),
            ("-1", true),
            ("@a", true),
            ("a=1", false),
            (" =1", false),
            ("", false),
        ] {
            let guarded = format!("{}{value}", if is_guarded { "'" } else { "" });
            let as_json = format!("\"{value}\"");
            for value in [text(value), raw(&as_json)] {
                assert_eq!(cell(&form(true), value.clone()), guarded);
                assert_eq!(cell(&by_itself, value), guarded);
            }
            assert_eq!(cell(&form(false), text(value)), value);
        }
        // Some programs pass over these, and find the formula behind them.
        for (value, csv, tsv) in [
            ("\t=1", "\t=1", "\\t=1"),
            ("\ta", "\ta", "\\ta"),
            ("\r=1", "\r=1", "\\r=1"),
        ] {
            let is_csv = format == Format::Csv;
            let quote = if is_csv && value.starts_with('\r') {
                "\""
            } else {
                ""
            };
            let written = if is_csv { csv } else { tsv };
            for value in [text(value), raw(&format!("\"{tsv}\""))] {
                assert_eq!(
                    cell(&form(true), value.clone()),
                    format!("{quote}'{written}{quote}")
                );
                assert_eq!(
                    cell(&form(false), value),
                    format!("{quote}{written}{quote}")
                );
            }
        }
        assert!(!cell(&form(true), text("\na")).contains('\''));
        assert_eq!(cell(&form(true), raw(r#""\u003d1""#)), "'=1");
        for guard in [false, true] {
            assert_eq!(cell(&form(guard), number("-1")), "-1");
            assert_eq!(cell(&form(guard), raw("-1")), "-1");
            for value in ["-", "=1"] {
                let missing = missing(&format!("\"{value}\""));
                let form = table(format, missing, &["a", "b"]).with_guard(guard);
                assert_eq!(cell(&form, Value::Missing), value);
            }
        }
    }
    let names = ["\tx"];
    assert_eq!(head(Format::Csv, &names, true), "'\tx\r\n");
    let names = ["=x", "a.=y", "-z"];
    assert_eq!(head(Format::Csv, &names, true), "'=x,a.=y,'-z\r\n");
    assert_eq!(head(Format::Tsv, &names, true), "'=x\ta.=y\t'-z\n");
    assert_eq!(head(Format::Csv, &names, false), "=x,a.=y,-z\r\n");
}

#[test]
fn quotes_of_a_cell() {
    for (value, csv, tsv) in [
        (",", "\",\"", ","),
        ("\"", "\"\"\"\"", "\""),
        ("\r", "\"'\r\"", "'\\r"),
        ("x\r", "\"x\r\"", "x\\r"),
        ("\n", "\"\n\"", "\\n"),
        ("\t", "'\t", "'\\t"),
        ("x\t", "x\t", "x\\t"),
        ("\\", "\\", "\\\\"),
        (" x ", " x ", " x "),
        ("a 'd' ;", "a 'd' ;", "a 'd' ;"),
        ("\\n", "\\n", "\\\\n"),
        ("é\"\"é", "\"é\"\"\"\"é\"", "é\"\"é"),
        ("a,\"\r\n\t\\b", "\"a,\"\"\r\n\t\\b\"", "a,\"\\r\\n\\t\\\\b"),
        ("=a,b", "\"'=a,b\"", "'=a,b"),
        ("=\t", "'=\t", "'=\\t"),
    ] {
        let form = |format| table(format, Missing::Omit, &["a", "b"]);
        assert_eq!(cell(&form(Format::Csv), text(value)), csv);
        assert_eq!(cell(&form(Format::Tsv), text(value)), tsv);
        let names = [value, "x"];
        assert_eq!(head(Format::Csv, &names, true), format!("{csv},x\r\n"));
        assert_eq!(head(Format::Tsv, &names, true), format!("{tsv}\tx\n"));
    }
    // The backslashes of JSON are signs of the cell too.
    let tabs = || raw(r#"[ "x\ty" ]"#);
    let form = |format| table(format, Missing::Omit, &["a", "b"]);
    assert_eq!(cell(&form(Format::Tsv), tabs()), r#"["x\\ty"]"#);
    assert_eq!(cell(&form(Format::Csv), tabs()), r#""[""x\ty""]""#);
}

#[test]
fn one_column_and_an_empty_cell() {
    let empty = || {
        [
            text(""),
            raw(r#""""#),
            Value::Null,
            raw("null"),
            Value::Missing,
        ]
    };
    for (format, name, alone, first) in [
        (Format::Csv, "a\r\n", "\"\"\r\n", ",x\r\n"),
        (Format::Tsv, "a\n", "\n", "\tx\n"),
    ] {
        for value in empty() {
            let form = table(format, Missing::Omit, &["a"]);
            let row = object([("a", value.clone())]);
            assert_eq!(written(&form, &row).as_deref(), Ok(alone));

            let form = table(format, Missing::Omit, &["a", "b"]);
            let row = object([("a", value), ("b", text("x"))]);
            assert_eq!(written(&form, &row).as_deref(), Ok(first));
        }
        for setting in ["null", "\"\""] {
            let form = table(format, missing(setting), &["a"]);
            assert_eq!(written(&form, &Value::Missing).as_deref(), Ok(alone));
        }
        assert_eq!(head(format, &["a"], true), name);
        assert_eq!(head(format, &[""], true), alone, "an empty name");
    }
    assert_eq!(head(Format::Csv, &["", "a"], true), ",a\r\n");
}

#[test]
fn a_cell_is_found_by_its_path() {
    let path = |names: &[&str]| TableColumn {
        path: names.iter().map(|&name| name.to_owned()).collect(),
    };
    let columns = vec![
        path(&["id"]),
        path(&["who", "id"]),
        path(&["who", "name", "first"]),
        path(&["a.b"]),
        path(&["who", "x"]),
        path(&["last"]),
    ];
    let form = Form::new(Format::Csv, missing("\"-\""), columns);
    let head = form.frame().head;
    assert_eq!(head, b"id,who.id,who.name.first,a.b,who.x,last\r\n");

    let who = || {
        object([
            ("id", number("2")),
            ("name", object([("first", number("3"))])),
            ("x", number("5")),
        ])
    };
    let in_order = object([
        ("id", number("1")),
        ("who", who()),
        ("a.b", number("4")),
        ("last", number("6")),
    ]);
    assert_eq!(written(&form, &in_order).as_deref(), Ok("1,2,3,4,5,6\r\n"));
    let mixed = object([
        ("last", number("6")),
        ("more", number("0")),
        ("a.b", number("4")),
        ("who", who()),
        ("id", number("1")),
    ]);
    assert_eq!(written(&form, &mixed).as_deref(), Ok("1,2,3,4,5,6\r\n"));

    let flat = object([("who", number("7")), ("last", Value::Null)]);
    assert_eq!(written(&form, &flat).as_deref(), Ok("-,-,-,-,-,\r\n"));
    assert_eq!(
        written(&form, &number("7")).as_deref(),
        Ok("-,-,-,-,-,-\r\n")
    );
}

#[test]
fn a_row_stays_within_its_limit() {
    let row = |a, b| object([("a", a), ("b", b)]);
    for (format, output, length) in [
        (Format::Csv, row(text("ab"), text("c")), 4),
        (Format::Csv, row(text("="), Value::Null), 3),
        (Format::Csv, row(Value::Null, Value::Missing), 1),
        (Format::Csv, row(raw(r#""a\"b""#), number("12")), 9),
        (Format::Csv, row(raw("[1, 2]"), number("1")), 9),
        (Format::Csv, row(text("="), text(",")), 6),
        (Format::Tsv, row(text("a\t\n"), raw(r#""\\""#)), 8),
        (Format::Tsv, row(raw("[1, 2]"), Value::Boolean(false)), 11),
    ] {
        let form = table(format, Missing::Omit, &["a", "b"]);
        let mut out = b"abc".to_vec();
        for most in 0..length {
            assert_eq!(form.write(&output, &mut out, most), Written::TooLarge);
            assert_eq!(out, b"abc");
        }
        assert_eq!(form.write(&output, &mut out, length), Written::Yes);
        let line_end = if format == Format::Csv { 2 } else { 1 };
        assert_eq!(out.len(), 3 + length + line_end);
    }
    let alone = table(Format::Csv, Missing::Omit, &["a"]);
    let empty = object([("a", text(""))]);
    assert_eq!(alone.write(&empty, &mut Vec::new(), 1), Written::TooLarge);
    assert_eq!(alone.write(&empty, &mut Vec::new(), 2), Written::Yes);
}

/// Reads CSV as RFC 4180 describes it. `None` when the text breaks its rules.
fn read_csv(text: &str) -> Option<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut row = Vec::new();
        loop {
            let mut cell = String::new();
            if let Some(quoted) = rest.strip_prefix('"') {
                rest = quoted;
                loop {
                    let (before, behind) = rest.split_once('"')?;
                    cell.push_str(before);
                    rest = behind;
                    let Some(behind) = rest.strip_prefix('"') else {
                        break;
                    };
                    cell.push('"');
                    rest = behind;
                }
            } else {
                let end = rest.find([',', '\r', '\n', '"'])?;
                cell.push_str(&rest[..end]);
                rest = &rest[end..];
            }
            row.push(cell);
            if let Some(behind) = rest.strip_prefix(',') {
                rest = behind;
            } else {
                rest = rest.strip_prefix("\r\n")?;
                break;
            }
        }
        rows.push(row);
    }
    Some(rows)
}

/// Reads TSV by the table of the reference. `None` when the text breaks its rules.
fn read_tsv(text: &str) -> Option<Vec<Vec<String>>> {
    let read = |cell: &str| {
        let mut read = String::new();
        let mut signs = cell.chars();
        while let Some(sign) = signs.next() {
            read.push(match sign {
                '\r' => return None,
                '\\' => match signs.next()? {
                    't' => '\t',
                    'n' => '\n',
                    'r' => '\r',
                    '\\' => '\\',
                    _ => return None,
                },
                other => other,
            });
        }
        Some(read)
    };
    let lines = text.strip_suffix('\n')?.split('\n');
    lines
        .map(|line| line.split('\t').map(read).collect())
        .collect()
}

/// A value for a cell, and the text that a reader gets back.
fn any_cell() -> impl Strategy<Value = (Value<'static>, String)> {
    let any_text = prop_oneof!["[,\"\r\n\t\\\\ab=é]{0,6}", "\\PC{0,8}", Just(String::new())];
    prop_oneof![
        any_text
            .clone()
            .prop_map(|text| (Value::Text(text.clone().into()), text)),
        any_text.prop_map(|text| {
            let json = serde_json::to_string(&[&text]).expect("a text is JSON");
            let made = Value::List(Rc::new(vec![Value::Text(text.into())]));
            (made, json)
        }),
        any::<i64>().prop_map(|value| (number(&value.to_string()), value.to_string())),
        any::<bool>().prop_map(|value| (Value::Boolean(value), value.to_string())),
        Just((Value::Null, String::new())),
        Just((Value::Missing, String::new())),
    ]
}

/// The names of up to 5 columns and the cells of up to 5 rows.
type AnyTable = (Vec<String>, Vec<Vec<(Value<'static>, String)>>);

fn any_table() -> impl Strategy<Value = AnyTable> {
    (1_usize..=5).prop_flat_map(|width| {
        let names = prop::collection::btree_set("[,\"\r\n\t\\\\ab=é]{0,4}", width);
        let row = prop::collection::vec(any_cell(), width);
        let names = names.prop_map(|names| names.into_iter().collect());
        (names, prop::collection::vec(row, 0..5))
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn a_table_comes_back((names, rows) in any_table()) {
        for format in TABLES {
            let columns = names.iter().map(|name| TableColumn { path: vec![name.clone()] });
            let form = Form::new(format, Missing::Omit, columns.collect()).with_guard(false);
            let mut out = form.frame().head;
            for row in &rows {
                let members = names.iter().zip(row);
                let row = object(members.map(|(name, (value, _))| (name.as_str(), value.clone())));
                prop_assert_eq!(form.write(&row, &mut out, PLENTY), Written::Yes);
            }
            let text = String::from_utf8(out).expect("a table is UTF-8");
            let read = if format == Format::Csv { read_csv(&text) } else { read_tsv(&text) };
            let texts = |row: &Vec<(_, String)>| row.iter().map(|(_, text)| text.clone()).collect();
            let expected: Vec<Vec<String>> =
                std::iter::once(names.clone()).chain(rows.iter().map(texts)).collect();
            prop_assert_eq!(read, Some(expected), "{:?}", text);
        }
    }
}
