//! The cases of the query language (Queries reference, section 17), and the outputs that a
//! JavaScript engine gives, through a whole export.

#[path = "ordered_support/mod.rs"]
#[allow(dead_code)]
mod ordered_support;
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
use bigjson_core::query::{Outputs, compile, is_all};
use bigjson_core::save::{Choice, Matching, Ordered, To, export_made, export_to};
use bigjson_core::table::{Form, Format, Missing};
use ordered_support::{Cut, all, document, lines, within_patience};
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
    container: &Arc<dyn Container>,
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
        laid: &bigjson_core::overlay::untouched(),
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
    let mut out = Vec::new();
    let done = export_to(
        &**container,
        &mut EveryRecord(Some(all(&**container))),
        kind,
        To::Stream(&mut out),
        &mut |_| (),
        &Cancel::new(),
    )
    .expect("it is written");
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
        for threads in [1, 3] {
            let given = if is_all(query) {
                export_as_it_is(settings.format, &container)
            } else {
                export(query, &settings, &container, threads)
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
            let given = export(query, &Settings::JSONL, &container, threads);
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
            &container,
            threads,
        );
        let expected = "[\"a\",1,8,1]\n[\"bb\",2,2,null]\n[\"\",3,4,null]\n";
        assert_eq!(given.text, expected);
    }
}
