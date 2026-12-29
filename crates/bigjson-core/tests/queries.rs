//! The cases of the query language (Queries reference, section 17), and the outputs that a
//! JavaScript engine gives, through a whole export.

#[path = "ordered_support/mod.rs"]
#[allow(dead_code)]
mod ordered_support;
mod overlay_support;
mod pass_support;

use std::fs;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::STACK_BYTES;
use bigjson_core::container::{Container, Record};
use bigjson_core::error::Error;
use bigjson_core::kind::FileKind;
use bigjson_core::overlay::changes::{Action, Place};
use bigjson_core::overlay::{Laid, untouched};
use bigjson_core::path::ContainerPath;
use bigjson_core::query::{Outputs, compile, is_all};
use bigjson_core::save::{
    Choice, First, Matching, Ordered, To, export_made, export_rows, export_to, first_of_rows,
};
use bigjson_core::table::{Form, Format, Missing};
use ordered_support::rows::{Elsewhere, Rows, rows_of, shown};
use ordered_support::{Cut, all, document, lines, within_patience};
use overlay_support::{insert, key, rename, rename_all, set, set_all};
use serde_json::{Map, Value};

fn read(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/queries");
    fs::read_to_string(path.join(name)).expect("the file is there")
}

/// What an export gives.
#[derive(Debug, PartialEq)]
struct Given {
    text: String,
    skipped: u64,
    failed: u64,
}

/// How a query is exported.
struct Settings {
    format: Format,
    missing: Missing,
    guard: bool,
    excel: bool,
}

impl Settings {
    const JSONL: Self = Self {
        format: Format::Jsonl,
        missing: Missing::Omit,
        guard: true,
        excel: false,
    };

    fn of(case: &Map<String, Value>) -> Self {
        let is = |name: &str, other: bool| case.get(name).map_or(other, |value| value == true);
        Self {
            format: match case.get("format").and_then(Value::as_str) {
                None | Some("jsonl") => Format::Jsonl,
                Some("json") => Format::Json,
                Some("csv") => Format::Csv,
                Some("tsv") => Format::Tsv,
                Some(other) => panic!("{other} is no format"),
            },
            missing: match case.get("missing").and_then(|missing| missing.get("value")) {
                None => Missing::Omit,
                Some(json) => {
                    let json = json.as_str().expect("a text");
                    Missing::write(json).expect("it is JSON")
                }
            },
            guard: is("guard", true),
            excel: is("excel", false),
        }
    }
}

/// Reads a query where there is stack for it.
fn compiled(text: &str) -> bigjson_core::query::Query {
    let compile = || compile(text).unwrap_or_else(|error| panic!("{text}: {error:?}"));
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn_scoped(scope, compile);
        thread.expect("a thread").join().expect("it is read")
    })
}

fn export(
    query: &str,
    settings: &Settings,
    (container, laid): (&Arc<dyn Container>, &Arc<dyn Laid>),
    threads: usize,
) -> Given {
    let query = compiled(query);
    let columns = if settings.format.is_table() {
        query.columns().expect("a table has columns")
    } else {
        Vec::new()
    };
    let form = Form::new(settings.format, settings.missing.clone(), columns)
        .with_guard(settings.guard)
        .for_excel(settings.excel);
    let frame = form.frame();
    let cancel = Cancel::new();
    let mut out = Vec::new();
    let work = Ordered {
        container,
        laid,
        choice: Choice::Every,
        maker: &Outputs::new(Arc::new(query), form),
        frame: &frame,
        threads: NonZeroUsize::new(threads).expect("a thread"),
        progress: &mut |_| (),
        before_finish: &mut || Ok(()),
    };
    let done = within_patience(&cancel, || {
        export_made(work, To::Stream(&mut out), &cancel).expect("it is written")
    });
    Given {
        text: String::from_utf8(out).expect("UTF-8"),
        skipped: done.skipped,
        failed: done.failed,
    }
}

struct EveryRecord(Option<Vec<Record>>);

impl Matching for EveryRecord {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        Ok(self.0.take())
    }
}

fn export_as_it_is(format: Format, container: &Arc<dyn Container>) -> Given {
    let kind = match format {
        Format::Jsonl => FileKind::Jsonl,
        Format::Json => FileKind::Json,
        Format::Csv | Format::Tsv => panic!("a table has a query"),
    };
    let (mut out, mut of_rows) = (Vec::new(), Vec::new());
    let (progress, cancel) = (&mut |_| (), Cancel::new());
    let mut records = EveryRecord(Some(all(&**container)));
    let to = To::Stream(&mut out);
    let done = export_to(&**container, &mut records, kind, to, progress, &cancel);
    let done = done.expect("it is written");
    // The same with changes elsewhere in the file.
    let mut rows = Rows::of(&rows_of(&shown(&**container, &Elsewhere)), 2);
    let to = To::Stream(&mut of_rows);
    let again = export_rows(
        &**container,
        &Elsewhere,
        &mut rows,
        kind,
        to,
        progress,
        &cancel,
    );
    assert_eq!((done, &out), (again.expect("it is written"), &of_rows));
    Given {
        text: String::from_utf8(out).expect("UTF-8"),
        skipped: done.skipped,
        failed: 0,
    }
}

/// The records as lines, in chunks of two. Records of several lines are the items of an array.
fn container_of<'a>(records: impl Iterator<Item = &'a str>) -> Arc<dyn Container> {
    let records: Vec<_> = records.collect();
    let container = if records.iter().any(|record| record.contains('\n')) {
        document(format!("[{}]", records.join(",")))
    } else {
        lines(
            records
                .iter()
                .flat_map(|record| [record, "\n"])
                .collect::<String>(),
        )
    };
    Arc::new(Cut::new(container, 2))
}

#[test]
fn every_case_gives_its_result() {
    let cases: Vec<Map<String, Value>> =
        serde_json::from_str(&read("cases.json")).expect("an array of objects");
    let mut wrong = Vec::new();
    let mut count = 0;
    for (at, case) in cases.iter().enumerate() {
        let Some(expected) = case.get("expect") else {
            continue;
        };
        count += 1;
        let query = case["query"].as_str().expect("a text");
        let number = |name: &str| {
            case.get(name)
                .map_or(0, |count| count.as_u64().expect("one"))
        };
        let expected = Given {
            text: expected.as_str().expect("a text").to_owned(),
            skipped: number("skipped"),
            failed: number("failed"),
        };
        let records = case["records"].as_array().expect("an array");
        let container = container_of(records.iter().map(|record| record.as_str().expect("one")));
        let settings = Settings::of(case);
        for (threads, laid) in [(1, untouched()), (3, untouched()), (3, Arc::new(Elsewhere))] {
            let given = if is_all(query) {
                export_as_it_is(settings.format, &container)
            } else {
                export(query, &settings, (&container, &laid), threads)
            };
            if given != expected {
                wrong.push(format!(
                    "{at}: {query} ({})\n  gives    {given:?}\n  and not  {expected:?}",
                    case["note"]
                ));
                break;
            }
        }
    }
    assert_eq!(count, 660);
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_generated_outputs_are_given() {
    let all: Value = serde_json::from_str(&read("generated.json")).expect("JSON");
    let records = all["records"].as_array().expect("an array");
    let container = container_of(
        records
            .iter()
            .map(|record| record.as_str().expect("a text")),
    );
    let cases = all["cases"].as_array().expect("an array");
    assert_eq!((records.len(), cases.len()), (40, 400));
    let mut wrong = Vec::new();
    for case in cases {
        let query = case["query"].as_str().expect("a text");
        for threads in [1, 3] {
            let given = export(query, &Settings::JSONL, (&container, &untouched()), threads);
            assert_eq!((given.skipped, given.failed), (0, 0), "{query}");
            let expected = case["expect"].as_str().expect("a text");
            if given.text != expected {
                let mut pairs = given.text.lines().zip(expected.lines());
                let first = pairs.find(|(given, expected)| given != expected);
                wrong.push(format!("{query}\n  {first:?}"));
                break;
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_member_of_an_object_has_its_key() {
    let container: Arc<dyn Container> = Arc::new(Cut::new(
        document(r#"{"a": {"n": 1}, "b\u0062": 22, "": null}"#),
        2,
    ));
    for threads in [1, 3] {
        let given = export(
            "$.map(r => [$key, $line, $bytes, r.n])",
            &Settings::JSONL,
            (&container, &untouched()),
            threads,
        );
        let expected = "[\"a\",1,8,1]\n[\"bb\",2,2,null]\n[\"\",3,4,null]\n";
        assert_eq!(given.text, expected);
    }
}

/// The outputs of a query with the changes, in every format, and in the preview.
#[track_caller]
fn assert_gives(
    query: &str,
    file: &overlay_support::Opened,
    expected: [&str; 4],
    left_out: (u64, u64),
) {
    let over = |container: &Arc<dyn Container>| {
        let path = ContainerPath::File;
        let container = Arc::clone(container);
        file.changes.overlay().over(&Place { path, container })
    };
    let container = &file.file;
    let laid = over(container);
    let formats = [Format::Jsonl, Format::Json, Format::Csv, Format::Tsv];
    for (format, expected) in formats.into_iter().zip(expected) {
        let settings = Settings {
            format,
            ..Settings::JSONL
        };
        for in_a_chunk in [1, 2, 9] {
            let cut: Arc<dyn Container> = Arc::new(Cut::new(Arc::clone(container), in_a_chunk));
            for threads in [1, 3] {
                let given = export(query, &settings, (&cut, &over(&cut)), threads);
                assert_eq!(given.text, expected);
                assert_eq!((given.skipped, given.failed), left_out);
            }
        }
        let query = compiled(query);
        let columns = query.columns().unwrap_or_default();
        let form = Form::new(format, Missing::Omit, columns);
        let frame = form.frame();
        let mut rows = Rows::of(&rows_of(&shown(&**container, &*laid)), 2);
        let most = First {
            records: 100,
            outputs: 100,
            bytes: 10_000,
        };
        let maker = Outputs::new(Arc::new(query), form);
        let cancel = Cancel::new();
        let found = first_of_rows(
            &**container,
            &*laid,
            &mut rows,
            &maker,
            &frame,
            most,
            &cancel,
        );
        let found = found.expect("it reads");
        assert!(expected.starts_with(&found.text), "{}", found.text);
        assert_eq!((found.skipped, found.failed), left_out);
        assert_eq!(expected.len() - found.text.len(), frame.tail.len());
    }
}

/// With the real list of changes.
#[test]
fn a_query_reads_the_text_of_now() {
    let text = "{\"a\":1,\"b\":\"x\"}\n{\"a\":2,\"b\":\"y\"}\n{\"a\":3,\"b\":\n{\"a\":4}\n{\"a\":5,\"b\":\"z\"}\n";
    let mut file = overlay_support::lines(text);
    let root = file.root();
    let starts: Vec<u64> = all(&*file.file).iter().map(|record| record.start).collect();
    let query = "$.map(r => ({line: $line, a: r.a, b: r.b}))";
    let given = |file: &overlay_support::Opened, expected, left_out| {
        assert_gives(query, file, expected, left_out);
    };
    given(
        &file,
        [
            "{\"line\":1,\"a\":1,\"b\":\"x\"}\n{\"line\":2,\"a\":2,\"b\":\"y\"}\n{\"line\":4,\"a\":4}\n{\"line\":5,\"a\":5,\"b\":\"z\"}\n",
            "[\n{\"line\":1,\"a\":1,\"b\":\"x\"},\n{\"line\":2,\"a\":2,\"b\":\"y\"},\n{\"line\":4,\"a\":4},\n{\"line\":5,\"a\":5,\"b\":\"z\"}\n]\n",
            "line,a,b\r\n1,1,x\r\n2,2,y\r\n4,4,\r\n5,5,z\r\n",
            "line\ta\tb\n1\t1\tx\n2\t2\ty\n4\t4\t\n5\t5\tz\n",
        ],
        (1, 0),
    );
    // A set, a rename that gives the record another `b`, a new record, and all of a set.
    file.change(&root, starts[0], set(&[key("b")], "\"new\""));
    file.change(&root, starts[1], rename(&[key("b")], "c"));
    let after = bigjson_core::record::RecordId::File(starts[1]);
    file.new_record(&root, Some(after), insert("{\"a\":9,\"b\":[1]}"));
    file.bulk(&root, &[0, 3, 4], set_all("a", "70"));
    given(
        &file,
        [
            "{\"line\":1,\"a\":70,\"b\":\"new\"}\n{\"line\":2,\"a\":2}\n{\"a\":9,\"b\":[1]}\n{\"line\":4,\"a\":70}\n{\"line\":5,\"a\":70,\"b\":\"z\"}\n",
            "[\n{\"line\":1,\"a\":70,\"b\":\"new\"},\n{\"line\":2,\"a\":2},\n{\"a\":9,\"b\":[1]},\n{\"line\":4,\"a\":70},\n{\"line\":5,\"a\":70,\"b\":\"z\"}\n]\n",
            "line,a,b\r\n1,70,new\r\n2,2,\r\n,9,[1]\r\n4,70,\r\n5,70,z\r\n",
            "line\ta\tb\n1\t70\tnew\n2\t2\t\n\t9\t[1]\n4\t70\t\n5\t70\tz\n",
        ],
        (1, 0),
    );
    // A bulk rename and a bulk delete, and the broken one is mended.
    file.bulk(&root, &[0, 1, 4], rename_all("a", "b"));
    file.bulk(&root, &[3], Action::Delete);
    file.change(&root, starts[2], overlay_support::replace("{\"b\":null}"));
    given(
        &file,
        [
            "{\"line\":1,\"b\":70}\n{\"line\":2,\"b\":2}\n{\"a\":9,\"b\":[1]}\n{\"line\":3,\"b\":null}\n{\"line\":5,\"b\":70}\n",
            "[\n{\"line\":1,\"b\":70},\n{\"line\":2,\"b\":2},\n{\"a\":9,\"b\":[1]},\n{\"line\":3,\"b\":null},\n{\"line\":5,\"b\":70}\n]\n",
            "line,a,b\r\n1,,70\r\n2,,2\r\n,9,[1]\r\n3,,\r\n5,,70\r\n",
            "line\ta\tb\n1\t\t70\n2\t\t2\n\t9\t[1]\n3\t\t\n5\t\t70\n",
        ],
        (0, 0),
    );
    // Without a query it is what a save writes.
    let laid = file.changes.overlay().over(&root);
    let mut rows = Rows::of(&rows_of(&shown(&*file.file, &*laid)), 2);
    let mut out = Vec::new();
    let (to, cancel, format) = (To::Stream(&mut out), Cancel::new(), FileKind::Jsonl);
    export_rows(
        &*file.file,
        &*laid,
        &mut rows,
        format,
        to,
        &mut |_| (),
        &cancel,
    )
    .expect("written");
    assert_eq!(String::from_utf8(out).expect("UTF-8"), file.saved());
}
