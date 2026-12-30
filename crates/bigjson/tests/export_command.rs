//! `bigjson export` (design spec, section 11a, "On the command line"), with the program
//! itself, as a shell starts it.

mod support;

use std::fs;
use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime};

use bigjson::cli;
use bigjson::server::testing::{Gate, Hooks};
use bigjson_core::limits::{QUERY_MAX_BYTES, SAMPLE_MAX_RECORDS};
#[cfg(unix)]
use bigjson_text::copies;
#[cfg(target_os = "linux")]
use bigjson_text::terminal;
use bigjson_text::{export_dialog, exporting, files, filter_bar, filters, json, paths, saving};
use serde_json::json;
use support::PATIENCE;
use support::program::Program;
use support::server::{
    LINES_PER_CHUNK, OpenAtEnd, Place, chunks_of_lines, is_empty, numbered_lines, saved_file,
    wait_until,
};

/// Works for more than a second on each line of [`slow_lines`], and gives nothing.
#[cfg(unix)]
const SLOW: &str = "$.map(r => r.map(x => r.map(y => r.map(z => 1).length).length).length)";

/// The query never comes to the end of these.
#[cfg(unix)]
fn slow_lines() -> String {
    let items: Vec<String> = (0..300).map(|n| n.to_string()).collect();
    format!("[{}]\n", items.join(",")).repeat(10_000)
}

/// The program at work. It is ended when it is dropped.
struct Export {
    child: Child,
    out: Option<Receiver<Vec<u8>>>,
    errors: Option<Receiver<Vec<u8>>>,
}

/// How it ended.
#[derive(Debug)]
struct Ended {
    code: Option<i32>,
    out: Vec<u8>,
    errors: String,
}

impl Ended {
    fn out(&self) -> &str {
        str::from_utf8(&self.out).expect("the output is UTF-8")
    }

    /// The code and what it said, when it wrote nothing.
    fn refused(&self) -> (Option<i32>, &str) {
        assert_eq!(self.out(), "", "{self:?}");
        (self.code, self.errors.trim_end())
    }

    /// The output of an export that went well.
    fn done(&self, said: &str) -> &str {
        assert_eq!((self.code, self.errors.trim_end()), (Some(0), said));
        self.out()
    }
}

/// `bigjson export` in the folder of a place, with the folders of that place.
fn command(place: &Place, args: &[&str]) -> Command {
    let mut command = Program::command();
    command.arg("export").args(args);
    at(place, command)
}

fn at(place: &Place, mut command: Command) -> Command {
    command
        .env("BIGJSON_DATA_DIR", place.data())
        .current_dir(place.folders().start)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn start(command: &mut Command) -> Export {
    let mut child = command.spawn().expect("the program starts");
    Export {
        out: child.stdout.take().map(all_of),
        errors: child.stderr.take().map(all_of),
        child,
    }
}

fn export(place: &Place, args: &[&str]) -> Ended {
    start(&mut command(place, args)).end()
}

/// With all of its standard input.
fn fed(place: &Place, args: &[&str], input: &[u8]) -> Ended {
    let mut export = start(command(place, args).stdin(Stdio::piped()));
    let mut pipe = export.child.stdin.take().expect("it is piped");
    // One that ends early reads no more.
    let _ = pipe.write_all(input);
    drop(pipe);
    export.end()
}

impl Export {
    fn end(mut self) -> Ended {
        let until = Instant::now() + PATIENCE;
        let code = loop {
            if let Some(status) = self.child.try_wait().expect("it can be asked") {
                break status.code();
            }
            assert!(Instant::now() < until, "the export does not end");
            std::thread::sleep(Duration::from_millis(2));
        };
        let rest = |stream: Option<Receiver<Vec<u8>>>| {
            stream.map_or_else(Vec::new, |stream| {
                let bytes = stream.recv_timeout(PATIENCE);
                bytes.expect("the stream does not end")
            })
        };
        Ended {
            code,
            out: rest(self.out.take()),
            errors: String::from_utf8(rest(self.errors.take())).expect("it is UTF-8"),
        }
    }

    #[cfg(unix)]
    fn signal(&self, name: &str) {
        let id = self.child.id().to_string();
        let sent = Command::new("kill").args(["-s", name, &id]).status();
        assert!(sent.expect("kill is there").success());
    }
}

impl Drop for Export {
    fn drop(&mut self) {
        // It fails when the program has ended.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Within a second, as the plan says, and some more for a machine that is busy.
#[cfg(unix)]
const SOON: Duration = Duration::from_secs(5);

#[cfg(unix)]
impl Export {
    /// How it ends after a signal, which it has to do soon.
    fn stopped_by(self, signal: &str) -> Ended {
        let begun = Instant::now();
        self.signal(signal);
        let ended = self.end();
        assert!(begun.elapsed() < SOON, "{signal}: {:?}", begun.elapsed());
        ended
    }
}

/// Reads on a thread, so that a wait has an end.
fn all_of(mut stream: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        let _ = sender.send(bytes);
    });
    receiver
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("a folder");
    let name = |entry: fs::DirEntry| entry.file_name().to_string_lossy().into_owned();
    let mut names: Vec<String> = entries.map(|it| name(it.expect("an entry"))).collect();
    names.sort();
    names
}

fn read(place: &Place, name: &str) -> String {
    fs::read_to_string(place.path(name)).expect("a file")
}

// ---------------------------------------------------------------- from a file

#[test]
fn it_writes_to_standard_output() {
    let place = Place::new();
    place.write(
        "a.jsonl",
        "{\"n\": 1, \"s\": \"a,b\"}\n{\"n\":2,\"s\":\"=x\"}\n",
    );
    place.write(
        "a.json",
        "[{\"n\": 1, \"s\": \"a,b\"},\n {\"n\":2,\"s\":\"=x\"}]",
    );
    for file in ["a.jsonl", "a.json"] {
        for (format, expected) in [
            (
                "jsonl",
                "{\"n\": 1, \"s\": \"a,b\"}\n{\"n\":2,\"s\":\"=x\"}\n",
            ),
            (
                "json",
                "[\n{\"n\": 1, \"s\": \"a,b\"},\n{\"n\":2,\"s\":\"=x\"}\n]\n",
            ),
            ("csv", "n,s\r\n1,\"a,b\"\r\n2,'=x\r\n"),
            ("tsv", "n\ts\n1\ta,b\n2\t'=x\n"),
        ] {
            let ended = export(&place, &[file, "--format", format]);
            assert_eq!(
                ended.done(exporting::wrote(2).as_str()),
                expected,
                "{file} {format}"
            );
        }
    }
    let ended = export(
        &place,
        &["a.json", "--filter", "n == 2", "--query", "$.map(r => r.s)"],
    );
    assert_eq!(ended.done(exporting::wrote(1).as_str()), "\"=x\"\n");
    // Blank ones are none. The two switches say nothing about this format.
    let ended = export(
        &place,
        &[
            "a.jsonl",
            "--filter",
            " ",
            "--query",
            "",
            "--in",
            "",
            "--excel",
            "--no-guard",
        ],
    );
    assert_eq!(
        ended.done(exporting::wrote(2).as_str()),
        read(&place, "a.jsonl")
    );
}

/// Acceptance point 4 of phase 2y.
#[test]
fn the_page_and_the_command_write_the_same() {
    let line = |n: u32| match n % 50 {
        7 => format!("{{\"n\":{n}\n"),
        8 => "\n".to_owned(),
        9 => "null\n".to_owned(),
        10 => format!("{{\"n\":{n}.50,\"t\":\"\\u00e4 \\\"q\\\"\\n\",\"l\":[1,{{\"a\":null}}]}}\n"),
        11 => format!("{{ \"n\" : {n} , \"odd name\" : \"@x\", \"o\": {{\"b\": 1e2}} }}\r\n"),
        _ => format!("{{\"n\":{n},\"t\":\"-{n}\",\"o\":{{\"a\":{n}}}}}\n"),
    };
    let content: String = (1..=5_000).map(line).collect();
    let place = Place::new();
    let path = place.write("a.jsonl", content);
    let server = place.start_with(&[], Hooks::default());
    let mut tab = server.tab();
    let file = tab.open(&path);

    let table =
        "$.map(r => ({n: r.n, t: r.t, o: {a: r.o.a, b: r.o.b}, l: r.l, w: r[\"odd name\"]}))";
    let missing = |json: &str| json!({ "missing": { "value": json } });
    let pairs = [
        ("", "", json!({})),
        ("n > 100", "", json!({ "guard": false })),
        ("not $valid", "", json!({ "excel": true })),
        ("", "$ // all", missing("null")),
        ("", table, json!({})),
        ("n % 3 == 0", table, missing("\"-\"")),
        (
            "t contains \"9\"",
            table,
            json!({ "excel": true, "guard": false }),
        ),
        (
            "$line > 4000",
            "$.map(r => ({line: $line, bytes: $bytes, t: r.t}))",
            missing("null"),
        ),
        (
            "",
            "$.filter(n > 10).flatMap(r => [{x: r.n}, {x: r.t}])",
            missing("-1.0"),
        ),
        ("n > 3", "$.map(r => r.o)", json!({})),
        (
            "",
            "$.map(r => ({...r, more: r.l}))",
            missing("{\"a\": [1]}"),
        ),
        ("n < 0", table, json!({ "excel": true })),
    ];
    assert_eq!(pairs.len(), 12);
    let mut exported = 0;
    for (at, (filter, query, settings)) in pairs.iter().enumerate() {
        let view = tab.filter(&file, filter);
        for format in ["jsonl", "json", "csv", "tsv"] {
            let what = format!("{filter} | {query} | {settings} | {format}");
            let by_page = format!("page-{at}.{format}");
            let mut fields = json!({
                "view": view["id"], "format": format, "path": by_page, "query": query,
            });
            let all = fields.as_object_mut().expect("an object");
            all.extend(settings.as_object().expect("an object").clone());
            let id = tab.send("export", fields);
            let answer = tab.answer(id);

            let mut args = vec!["a.jsonl", "--filter", filter, "--query", query];
            args.extend(["--format", format]);
            if settings["guard"] == json!(false) {
                args.push("--no-guard");
            }
            if settings["excel"] == json!(true) {
                args.push("--excel");
            }
            if let Some(value) = settings["missing"]["value"].as_str() {
                args.extend(["--missing", value]);
            }
            let ended = export(&server.place, &args);
            if answer["ev"] == "error" {
                assert_eq!(answer["code"], "query", "{what}: {answer}");
                let (code, said) = ended.refused();
                let message = answer["message"].as_str().expect("a message");
                assert_eq!(code, Some(2), "{what}");
                assert!(said.contains(message), "{what}: {said}");
                continue;
            }
            exported += 1;
            let page = fs::read(server.path(&by_page)).expect("a file");
            assert_eq!(ended.code, Some(0), "{what}: {}", ended.errors);
            assert!(ended.out == page, "{what}");
            let records = answer["records"].as_u64().expect("a number");
            let plain = ended.errors.replace(',', "");
            let said = exporting::wrote(records).as_str().replace([',', '.'], "");
            assert!(plain.contains(&said), "{what}: {plain}");

            // The same into a file.
            let by_command = format!("command-{at}.{format}");
            args.extend(["--out", &by_command]);
            let ended = export(&server.place, &args);
            assert_eq!(ended.done(ended.errors.trim_end()), "", "{what}");
            let written = fs::read(server.path(&by_command)).expect("a file");
            assert!(written == page, "{what}");
        }
    }
    // Two queries tell no columns, twice each.
    assert_eq!(exported, 12 * 4 - 4);
}

#[test]
fn the_format_follows_the_name() {
    let place = Place::new();
    place.write("a.jsonl", "{\"a\":1}\n");
    let (jsonl, json, csv, tsv) = ("{\"a\":1}\n", "[\n{\"a\":1}\n]\n", "a\r\n1\r\n", "a\n1\n");
    for (at, (ending, format, expected)) in [
        ("jsonl", None, jsonl),
        ("ndjson", None, jsonl),
        ("json", None, json),
        ("csv", None, csv),
        ("CSV", None, csv),
        ("tsv", None, tsv),
        ("Json", None, json),
        ("txt", None, jsonl),
        ("csv", Some("json"), json),
        ("txt", Some("tsv"), tsv),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("{at}.{ending}");
        let mut args = vec!["a.jsonl", "-o", &name];
        args.extend(format.iter().flat_map(|format| ["--format", format]));
        let ended = export(&place, &args);
        assert_eq!(ended.done(exporting::wrote(1).as_str()), "");
        assert_eq!(read(&place, &name), expected, "{name} {format:?}");
    }
    export(&place, &["a.jsonl", "-o", "csv"]).done(exporting::wrote(1).as_str());
    assert_eq!(read(&place, "csv"), jsonl);
}

#[test]
fn a_list_inside_a_document() {
    let place = Place::new();
    place.write(
        "a.json",
        "{\"name\": \"x\", \"orders\": [{\"id\": 1}], \"data\": {\"orders\": [2, 3]}, \
         \"a.b\": {\"k\": 4}}",
    );
    place.write("a.jsonl", "{\"orders\":[1]}\n");
    for (path, expected, said) in [
        ("orders", "{\"id\": 1}\n", "Exported 1 record"),
        ("data.orders", "2\n3\n", "Exported 2 records"),
        (".\"a.b\"", "4\n", "Exported 1 record"),
    ] {
        let ended = export(&place, &["a.json", "--in", path]);
        assert_eq!(ended.done(said), expected, "{path}");
    }
    let ended = export(
        &place,
        &[
            "a.json",
            "--in",
            "data.orders",
            "--query",
            "$.map(r => [$line, r])",
            "--filter",
            ". > 2",
        ],
    );
    assert_eq!(ended.done(exporting::wrote(1).as_str()), "[2,3]\n");
    let way = exporting::IN_NAME.as_str();
    for (file, path, message) in [
        ("a.json", "orders[0]", way),
        ("a.json", "orders[]", way),
        ("a.json", "a b", way),
        (
            "a.json",
            "nothing",
            exporting::in_nothing("nothing", "a.json").as_str(),
        ),
        (
            "a.json",
            "name",
            exporting::in_nothing("name", "a.json").as_str(),
        ),
        ("a.jsonl", "orders", exporting::in_lines("a.jsonl").as_str()),
    ] {
        let ended = export(&place, &[file, "--in", path]);
        assert_eq!(ended.refused(), (Some(2), message), "{path}");
    }
}

/// The root has more records than fit into the first look of its index.
#[test]
fn a_list_at_the_end_of_a_large_document() {
    let place = Place::new();
    let members: String = (0..300_000).map(|n| format!("\"k{n}\":[{n}],")).collect();
    place.write("a.json", format!("{{{members}\"last\":[1,2]}}"));
    let ended = export(&place, &["a.json", "--in", "last"]);
    assert_eq!(ended.done(exporting::wrote(2).as_str()), "1\n2\n");
}

#[test]
fn what_is_wrong_is_told_with_its_place() {
    let place = Place::new();
    place.write("a.jsonl", "{\"a\":1}\n");
    place.write("numbers.jsonl", "1\n2\n");
    place.write(
        "q.txt",
        "\u{feff}$.filter(a)\n .map(r => r.a)\n .map(r => x)\n",
    );
    place.write("bytes.txt", b"$.map(r => \"\xff\")");
    let most = usize::try_from(QUERY_MAX_BYTES).expect("it fits");
    place.write("long.txt", "\u{e4}".repeat(most));
    let unknown = "The fields of these records are not known. \
                   Write a query that ends in {…} with fixed names.";
    let unknown = format!("--query: {unknown}");
    let look_around = format!("--filter: {}", filters::LOOK_AROUND);
    let look_around = filter_bar::at_line_column(11, 1, look_around);
    let not_json = |column| {
        let message = format!("--missing: {}", export_dialog::NOT_JSON);
        filter_bar::at_line_column(column, 1, message)
    };
    for (args, message) in [
        (
            &["a.jsonl", "--filter", "a == 1 and"][..],
            "--filter: Expected a value after \"and\" (line 1, column 11)",
        ),
        (
            &["a.jsonl", "--filter", "a matches /(?=b)/"],
            look_around.as_str(),
        ),
        (
            &["a.jsonl", "--query", "$.map(r => ({a: x}))"],
            "--query: Unknown name \"x\" (line 1, column 17)",
        ),
        (
            &["a.jsonl", "--query-file", "q.txt"],
            "--query-file: Unknown name \"x\" (line 3, column 12)",
        ),
        (
            &["a.jsonl", "--query-file", "bytes.txt"],
            exporting::not_utf8_file("bytes.txt", "--query-file").as_str(),
        ),
        (
            &["a.jsonl", "--query-file", "long.txt"],
            exporting::too_long_query("--query-file").as_str(),
        ),
        (&["a.jsonl", "--missing", "nul"], not_json(4).as_str()),
        (&["a.jsonl", "--missing", ""], not_json(1).as_str()),
        (
            &["a.jsonl", "--missing", "\"\u{e4}\" x"],
            not_json(5).as_str(),
        ),
        (&["a.jsonl", "--missing", "OMIT"], not_json(1).as_str()),
        (
            &["a.jsonl", "--format", "csv", "--query", "$.map(r => r.a)"],
            "--query: A table needs a query that ends in {…} with fixed names \
             (line 1, column 3)",
        ),
        (&["numbers.jsonl", "--format", "csv"], &unknown),
    ] {
        let ended = export(&place, &[args, &["--out", "out.csv"]].concat());
        assert_eq!(ended.refused(), (Some(2), message));
        assert!(!place.path("out.csv").exists());
    }
    let ended = export(&place, &["a.jsonl", "--query-file", "none.txt"]);
    let (code, said) = ended.refused();
    assert_eq!(code, Some(2));
    assert!(
        said.starts_with(exporting::unreadable_file("", "none.txt", "--query-file").as_str()),
        "{said}"
    );
    // It is told before the file is looked at.
    let ended = export(&place, &["none.jsonl", "--query", "$.x"]);
    assert_eq!(ended.refused().0, Some(2));
    // The longest one that there can be, and one byte more.
    for (bytes, code) in [(most, 0), (most + 1, 2)] {
        let query = "$.map(r => r)";
        let query = format!("\u{feff}{query}{}", " ".repeat(bytes - query.len()));
        place.write("most.txt", query);
        let ended = export(&place, &["a.jsonl", "--query-file", "most.txt"]);
        assert_eq!(ended.code, Some(code), "{bytes}: {}", ended.errors);
    }
    // A long message is cut. Windows takes no argument above 32,767 characters.
    let long = "x".repeat(20_000);
    place.write("b.json", "{}");
    let ended = export(&place, &["b.json", "--in", &long]);
    let said = ended.refused().1;
    assert!(said.chars().count() < 1_100);
    assert!(
        said.ends_with("… leads to no list and no object in b.json"),
        "{said}"
    );
    let long = format!("$.map(r => {})", "x".repeat(20_000));
    let ended = export(&place, &["a.jsonl", "--query", &long]);
    assert!(ended.refused().1.chars().count() < 1_100);
    assert!(
        ended.errors.ends_with("(line 1, column 12)\n"),
        "{}",
        ended.errors
    );
}

#[test]
fn an_existing_file_is_kept() {
    let place = Place::new();
    let content = numbered_lines(3);
    place.write("in/a.jsonl", &content);
    place.write("b.jsonl", "old");
    let to = |out: &str| export(&place, &["in/a.jsonl", "--filter", "n > 1", "-o", out]);
    let ended = to("b.jsonl");
    let exists = exporting::add_overwrite(files::exists("b.jsonl"));
    assert_eq!(ended.refused(), (Some(1), exists.as_str()));
    assert_eq!(read(&place, "b.jsonl"), "old");
    // Before standard input is read to its end.
    let mut waits = command(&place, &["-", "-o", "b.jsonl"]);
    let mut waits = start(waits.stdin(Stdio::piped()));
    let open = waits.child.stdin.take();
    assert_eq!(waits.end().refused(), (Some(1), exists.as_str()));
    drop(open);

    let over = |out: &str| {
        let args = ["in/a.jsonl", "--filter", "n > 1", "--overwrite", "-o", out];
        export(&place, &args)
    };
    assert_eq!(over("b.jsonl").done(exporting::wrote(2).as_str()), "");
    assert_eq!(read(&place, "b.jsonl"), "{\"n\":2}\n{\"n\":3}\n");

    let mut same = vec!["in/a.jsonl", "in/../in/a.jsonl"];
    if fs::hard_link(place.path("in/a.jsonl"), place.path("hard.jsonl")).is_ok() {
        same.push("hard.jsonl");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("in/a.jsonl", place.path("link.jsonl")).expect("a link");
        same.push("link.jsonl");
    }
    for name in same {
        let last = name.rsplit('/').next().expect("a name");
        let message = exporting::out_is_input(last);
        for ended in [to(name), over(name)] {
            assert_eq!(ended.refused(), (Some(1), message.as_str()), "{name}");
        }
        assert_eq!(read(&place, name), content);
    }
    assert_eq!(names(&place.path("in")), ["a.jsonl"]);

    // The same by the streams.
    let appended = |place: &Place| {
        let file = fs::OpenOptions::new()
            .append(true)
            .open(place.path("in/a.jsonl"));
        file.expect("a file")
    };
    let mut onto_itself = command(&place, &["in/a.jsonl"]);
    let ended = start(onto_itself.stdout(appended(&place))).end();
    let message = exporting::stdout_is_input("a.jsonl");
    assert_eq!(ended.refused(), (Some(1), message.as_str()));
    let input = fs::File::open(place.path("in/a.jsonl")).expect("a file");
    let mut onto_input = command(&place, &["-", "--overwrite", "-o", "in/a.jsonl"]);
    let ended = start(onto_input.stdin(input)).end();
    let message = exporting::out_is_input("a.jsonl");
    assert_eq!(ended.refused(), (Some(1), message.as_str()));
    assert_eq!(read(&place, "in/a.jsonl"), content);
}

/// Without its secret no session of bigjson opens any more.
#[test]
fn a_file_of_bigjson_is_never_the_target() {
    let place = Place::new();
    place.write("a.jsonl", "1\n");
    fs::create_dir_all(place.data()).expect("a folder");
    let key = place.data().join("key");
    fs::write(&key, "a secret").expect("it is written");
    let out = key.to_str().expect("a path");
    let ended = export(&place, &["a.jsonl", "--overwrite", "-o", out]);
    let text = saving::TARGET_IN_OWN_FOLDER.as_str();
    assert_eq!(ended.refused(), (Some(1), text));
    assert_eq!(fs::read(&key).expect("a secret"), b"a secret");
}

#[test]
fn a_target_that_cannot_be_written() {
    let place = Place::new();
    place.write("a.jsonl", "1\n");
    place.write("folder/b.jsonl", "1\n");
    // On Windows a path that is too long is too long for an argument as well.
    #[cfg(not(windows))]
    let deep = format!("{}b.jsonl", "x/".repeat(2_500));
    let [none, a_file] = ["none", "a.jsonl"].map(paths::not_a_folder);
    let folder = files::is_folder("folder");
    #[cfg(unix)]
    let null = exporting::out_not_regular("null");
    for (out, code, message) in [
        ("folder", 1, folder.as_str()),
        ("none/b.jsonl", 1, none.as_str()),
        ("a.jsonl/b.jsonl", 1, a_file.as_str()),
        #[cfg(not(windows))]
        (&deep, 1, "The path is too long"),
        ("-", 2, exporting::OUT_DASH.as_str()),
        #[cfg(unix)]
        ("/dev/null", 1, null.as_str()),
    ] {
        for extra in [&[][..], &["--overwrite"]] {
            let ended = export(&place, &[&["a.jsonl", "-o", out], extra].concat());
            let (its_code, said) = ended.refused();
            assert_eq!(its_code, Some(code), "{out}: {said}");
            assert!(said.starts_with(message), "{out}: {said}");
        }
    }
    export(&place, &["a.jsonl", "-o", "./-"]).done(exporting::wrote(1).as_str());
    assert_eq!(names(&place.path("")), ["-", "a.jsonl", "folder"]);
}

/// `/dev/stdout` is a link to a link to the pipe. Nothing would come out of that, and the
/// link would be a file.
#[cfg(target_os = "linux")]
#[test]
fn a_link_to_no_regular_file_is_not_replaced() {
    let place = Place::new();
    place.write("a.jsonl", "1\n");
    let fifo = Command::new("mkfifo").arg(place.path("fifo")).status();
    assert!(fifo.expect("mkfifo is there").success());
    let links = [
        ("stdout", "/proc/self/fd/1"),
        ("chain", "stdout"),
        ("to-fifo", "fifo"),
        ("null", "/dev/null"),
    ];
    for (link, to) in links {
        std::os::unix::fs::symlink(to, place.path(link)).expect("a link");
    }
    for (link, to) in links {
        for extra in [&[][..], &["--overwrite"]] {
            let ended = export(&place, &[&["a.jsonl", "-o", link], extra].concat());
            let said = if ["stdout", "chain"].contains(&link) {
                exporting::out_not_regular_stdout(link)
            } else {
                exporting::out_not_regular(link)
            };
            assert_eq!(ended.refused(), (Some(1), said.as_str()));
            assert_eq!(
                fs::read_link(place.path(link)).expect("a link"),
                Path::new(to)
            );
        }
    }
    // Standard output can be a file that has lost its name.
    let gone = tempfile::tempfile().expect("a file without a name");
    let mut to_gone = command(&place, &["a.jsonl", "-o", "stdout", "--overwrite"]);
    let ended = start(to_gone.stdout(gone)).end();
    let said = exporting::out_nameless_stdout("stdout");
    assert_eq!(ended.refused(), (Some(1), said.as_str()));
    let link = fs::read_link(place.path("stdout")).expect("a link");
    assert_eq!(link, Path::new("/proc/self/fd/1"));
    // One that leads nowhere is replaced itself, as in the page.
    std::os::unix::fs::symlink("none", place.path("nowhere")).expect("a link");
    let ended = export(&place, &["a.jsonl", "-o", "nowhere", "--overwrite"]);
    ended.done(exporting::wrote(1).as_str());
    assert_eq!(read(&place, "nowhere"), "1\n");
}

#[test]
fn a_file_that_cannot_be_read() {
    let place = Place::new();
    place.write("folder/a.jsonl", "1\n");
    place.write("a.txt", b"\xff\xfe1\0");
    // On Windows a path that is too long is too long for an argument as well.
    #[cfg(not(windows))]
    let long = "x".repeat(5_000);
    for (file, message) in [
        ("none.jsonl", "No file at none.jsonl"),
        ("folder", files::is_folder("folder").as_str()),
        ("a.txt", "This file is UTF-16. bigjson reads UTF-8 only."),
        #[cfg(not(windows))]
        (&long, "The path is too long"),
    ] {
        let ended = export(&place, &[file, "-o", "b.jsonl"]);
        let (code, said) = ended.refused();
        assert_eq!(code, Some(1), "{said}");
        assert!(said.contains(message), "{said}");
        assert_eq!(said.lines().count(), 1);
    }
    assert!(!place.path("b.jsonl").exists());
}

#[test]
fn broken_and_failed_records_are_told() {
    let place = Place::new();
    // The text of its output would have two brackets for each of 2^40 lists.
    let endless = "$.map(r => r.l.reduce((a, x) => [a, a], 0))";
    let large = format!("{{\"l\":[{}1]}}\n", "1,".repeat(39));
    let good = "{\"l\":[1]}\n";
    place.write("a.jsonl", format!("{good}{{\n\n{large}]\n{good}"));
    let ended = export(&place, &["a.jsonl", "--query", endless]);
    let [broken, too_large] = [exporting::left_broken(3), exporting::left_large_from(1, 4)];
    let said = exporting::wrote_left_out_both(&broken, 2, &too_large);
    let said = said.as_str();
    assert_eq!(ended.done(said), "[0,0]\n[0,0]\n");
    place.write("b.jsonl", format!("{good}{large}{large}"));
    let ended = export(&place, &["b.jsonl", "--query", endless]);
    let said = exporting::wrote_left_out(1, &exporting::left_large_from(2, 2));
    let said = said.as_str();
    assert_eq!(ended.done(said), "[0,0]\n");
    // Without a query section 11 holds.
    let ended = export(&place, &["a.jsonl"]);
    assert_eq!(
        ended.done(exporting::wrote(6).as_str()),
        read(&place, "a.jsonl")
    );
}

/// Whoever reads the code of a script's step must not take the part for the whole. What was
/// readable is written all the same.
#[test]
fn a_document_that_breaks_off() {
    let place = Place::new();
    let content = "[{\"a\":1},{\"a\":2},{\"a\"";
    place.write("a.json", content);
    let said = format!(
        "{}\n{}",
        exporting::wrote(2),
        exporting::document_broken(21, &json::INCOMPLETE)
    );
    let records = "{\"a\":1}\n{\"a\":2}\n";
    let told = |ended: &Ended| (ended.code, ended.errors.trim_end().to_owned());
    let expected = (Some(1), said);
    for query in ["", "$.map(r => ({a: r.a}))"] {
        for filter in ["", "a > 0"] {
            let args = ["--query", query, "--filter", filter];
            let ended = export(&place, &[&["a.json"], &args[..]].concat());
            assert_eq!((told(&ended), ended.out()), (expected.clone(), records));
            let ended = fed(&place, &[&["-"], &args[..]].concat(), content.as_bytes());
            assert_eq!((told(&ended), ended.out()), (expected.clone(), records));
            // The file stays, also in place of an old one.
            let to = ["a.json", "--overwrite", "-o", "b.jsonl"];
            let ended = export(&place, &[&to, &args[..]].concat());
            assert_eq!((told(&ended), ended.out()), (expected.clone(), ""));
            assert_eq!(read(&place, "b.jsonl"), records);
        }
    }
    assert_eq!(names(&place.path("")), ["a.json", "b.jsonl"]);
    // Whoever stops reading has asked for no more.
    let lists = "[1,2],".repeat(1_000_000);
    place.write("long.json", format!("[{lists}{{"));
    let mut child = command(&place, &["long.json"]).spawn().expect("it starts");
    let mut out = child.stdout.take().expect("it is piped");
    out.read_exact(&mut [0]).expect("it writes");
    drop(out);
    let errors = child.stderr.take().map(all_of);
    let unread = Export {
        child,
        out: None,
        errors,
    };
    assert_eq!(unread.end().done(""), "");
}

/// The document can hold the list behind the place where it breaks off. So the option is not
/// wrong: the file cannot be read (design spec, section 11a, "On the command line").
#[test]
fn a_list_in_a_document_that_breaks_off() {
    let place = Place::new();
    let whole = "{\"o\":[1,2],\"n\":3,\"z\":{\"p\":[4,";
    // The index of this one comes to the names long after they are looked for.
    let long = format!("{{\"l\":[{}0],{}", "10,".repeat(4_000_000), &whole[1..]);
    for content in [whole, &long] {
        place.write("a.json", content);
        let broken = exporting::document_broken(content.len() as u64, &json::INCOMPLETE);
        for path in ["n", "nothing"] {
            let ended = export(&place, &["a.json", "--in", path, "-o", "b.jsonl"]);
            let said = format!("{}\n{broken}", exporting::in_nothing(path, "a.json"));
            assert_eq!(ended.refused(), (Some(1), said.as_str()), "{path}");
            assert_eq!(names(&place.path("")), ["a.json"], "{path}");
        }
        // All of this one is there.
        let ended = export(&place, &["a.json", "--in", "o"]);
        assert_eq!(ended.done(exporting::wrote(2).as_str()), "1\n2\n");
        // These break off themselves.
        for (path, written) in [("z", ""), ("z.p", "4\n")] {
            let ended = export(&place, &["a.json", "--in", path]);
            let count = written.lines().count() as u64;
            let said = format!("{}\n{broken}", exporting::wrote(count));
            let told = (ended.code, ended.errors.trim_end(), ended.out());
            assert_eq!(told, (Some(1), said.as_str(), written), "{path}");
        }
    }
}

/// What is there of a list that breaks off is written, however far the index of the document
/// has come by then.
#[test]
fn a_list_that_breaks_off_is_written_every_time() {
    let place = Place::new();
    for (items, times) in [(11, 5), (100_000, 20)] {
        let content = format!("{{\"o\":[{}1", "1,".repeat(items - 1));
        place.write("a.json", &content);
        let broken = exporting::document_broken(content.len() as u64, &json::INCOMPLETE);
        let said = format!("{}\n{broken}", exporting::wrote(items as u64));
        for time in 0..times {
            let ended = export(&place, &["a.json", "--in", "o", "--no-cache"]);
            let told = (ended.code, ended.errors.trim_end());
            assert_eq!(told, (Some(1), said.as_str()), "{items} items, {time}");
            assert_eq!(ended.out().lines().count(), items);
        }
    }
}

/// A document without a value, with and without a query.
#[test]
fn a_document_of_blanks_has_no_value() {
    let place = Place::new();
    let said = format!(
        "{}\n{}",
        exporting::wrote(0),
        exporting::document_broken(4, &json::EMPTY)
    );
    place.write("a.json", " \n \n");
    for query in ["", "$.map(r => r)"] {
        let ended = export(&place, &["a.json", "--query", query]);
        assert_eq!((ended.code, ended.errors.trim_end()), (Some(1), &said[..]));
        assert_eq!(ended.out(), "");
    }
}

#[test]
fn a_whole_document_ends_well() {
    let place = Place::new();
    place.write("a.json", "[{\"a\":1},{\"a\":2},{\"a\":3}]");
    for query in ["", "$.map(r => ({a: r.a}))"] {
        let ended = export(&place, &["a.json", "--query", query]);
        let records = "{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n";
        assert_eq!(ended.done(exporting::wrote(3).as_str()), records);
        let ended = export(
            &place,
            &["a.json", "--query", query, "--overwrite", "-o", "b.jsonl"],
        );
        assert_eq!(ended.done(exporting::wrote(3).as_str()), "");
        assert_eq!(read(&place, "b.jsonl"), records);
    }
    // A broken line of a file of lines is a record that is left out, as before.
    place.write("a.jsonl", "1\n{\n2\n");
    let ended = export(&place, &["a.jsonl", "--query", "$.map(r => r)"]);
    let said = exporting::wrote_left_out(2, &exporting::left_broken(1));
    let said = said.as_str();
    assert_eq!(ended.done(said), "1\n2\n");
}

#[test]
fn a_table_from_a_sample_says_so() {
    let place = Place::new();
    let most = SAMPLE_MAX_RECORDS;
    place.write("all.jsonl", numbered_lines(9));
    place.write("many.jsonl", numbered_lines(most * 3));
    let to = |file: &str| export(&place, &[file, "--format", "csv"]);
    assert_eq!(
        to("all.jsonl")
            .done(exporting::wrote(9).as_str())
            .lines()
            .count(),
        10
    );
    let said = format!(
        "{}\n{}",
        exporting::COLUMNS_SAMPLED,
        exporting::wrote(60_000)
    );
    let lines = to("many.jsonl").done(&said).lines().count();
    assert_eq!(lines as u64, most * 3 + 1);
}

#[test]
fn names_do_not_reach_the_terminal_as_they_are() {
    let place = Place::new();
    let name = "a\u{1b}[2J\u{202e}.jsonl";
    place.write("a.jsonl", "1\n");
    let options = |args: &[&str]| export(&place, args);
    let mut said = vec![
        (options(&[name]), 1),
        (
            options(&["a.jsonl", "--query", "$.map(r => \u{1b}[2J\r\n)"]),
            2,
        ),
        (
            options(&["a.jsonl", "--query", "$.map(r => r.\u{1b}[2J)"]),
            2,
        ),
        (options(&["a.jsonl", "--filter", "\u{1b}]0;x\u{7} == 1"]), 2),
        (options(&["a.jsonl", "--query-file", name]), 2),
        (options(&["a.jsonl", "--in", name]), 2),
        (options(&["a.jsonl", "-o", &format!("{name}/b")]), 1),
        // By clap.
        (options(&["a.jsonl", name]), 2),
        (options(&["a.jsonl", "--format", name]), 2),
        (options(&["a.jsonl", "--\u{1b}[2J\n"]), 2),
    ];
    // The options of the server come the same way.
    let mut server = Program::command();
    server.args(["--port", name]);
    said.push((start(&mut at(&place, server)).end(), 2));
    // A name that not every system allows.
    if fs::write(place.path(name), "1\n").is_ok() {
        said.push((options(&["a.jsonl", "-o", name]), 1));
        said.push((options(&[name, "-o", name]), 1));
        said.push((options(&[name, "--in", "x"]), 2));
    }
    for (ended, code) in said {
        assert_eq!(ended.refused().0, Some(code), "{ended:?}");
        let acts = |character: char| {
            (character.is_control() && character != '\n') || character == '\u{202e}'
        };
        assert!(!ended.errors.is_empty());
        assert!(!ended.errors.contains(acts), "{:?}", ended.errors);
        let is_own = |line: &str| !line.is_empty();
        assert!(ended.errors.lines().any(is_own));
    }
}

#[test]
fn it_starts_no_server() {
    let place = Place::new();
    let mut export = command(&place, &["-", "-o", "b.jsonl"]);
    let mut export = start(export.stdin(Stdio::piped()));
    let mut pipe = export.child.stdin.take().expect("it is piped");
    pipe.write_all(b"1\n").expect("it reads");
    let copies = place.folders().copies;
    wait_until("the copy", || !is_empty(&copies));
    #[cfg(target_os = "linux")]
    assert_eq!(ports_of(export.child.id()), Vec::<String>::new());
    drop(pipe);
    export.end().done(exporting::wrote(1).as_str());
    // No key, no preferences with recent files, no sessions.
    assert_eq!(names(&place.data()), ["cache"]);
    assert!(is_empty(&copies));
}

/// The sockets of the network that a process has.
#[cfg(target_os = "linux")]
fn ports_of(process: u32) -> Vec<String> {
    let folder = PathBuf::from(format!("/proc/{process}/fd"));
    let links = names(&folder)
        .into_iter()
        .filter_map(|name| fs::read_link(folder.join(name)).ok());
    let sockets: Vec<String> = links
        .filter_map(|link| {
            let text = link.to_string_lossy().into_owned();
            let number = text.strip_prefix("socket:[")?.strip_suffix(']')?;
            Some(number.to_owned())
        })
        .collect();
    let lists = ["tcp", "tcp6", "udp", "udp6"];
    let lists = lists.map(|list| fs::read_to_string(format!("/proc/{process}/net/{list}")));
    let all = lists.into_iter().flatten().collect::<String>();
    let is_own = |line: &&str| {
        let socket = line.split_whitespace().nth(9);
        socket.is_some_and(|socket| sockets.iter().any(|own| own == socket))
    };
    all.lines().filter(is_own).map(str::to_owned).collect()
}

/// Something that happens to the file.
type Change<'a> = &'a dyn Fn(&Place);

/// The writer is held by a pipe that is full, long before the end of the file.
#[test]
fn a_file_that_changes_meanwhile() {
    let line = |n: u32| format!("{{\"n\":{}}}\n", 10_000_000 + n);
    let content: String = (0..2_500_000).map(line).collect();
    let rename = |place: &Place| {
        place.write("new.jsonl", "1\n");
        fs::rename(place.path("new.jsonl"), place.path("a.jsonl")).expect("a new name");
    };
    let write = |place: &Place, append: bool, text: &str| {
        let mut file = fs::OpenOptions::new();
        let file = file.write(true).append(append).open(place.path("a.jsonl"));
        file.expect("a file")
            .write_all(text.as_bytes())
            .expect("it is written");
    };
    let shorten = |place: &Place| {
        let file = fs::OpenOptions::new()
            .write(true)
            .open(place.path("a.jsonl"));
        file.expect("a file").set_len(100).expect("it is shorter");
    };
    let changes: [(Change<'_>, bool); 5] = [
        (&shorten, false),
        (&|place| write(place, false, "{\"n\":9"), false),
        (&|place| write(place, true, "{\"n\":1}\n"), true),
        (
            // A log that is rotated.
            &|place| {
                write(place, true, "{\"n\":1}\n");
                rename(place);
            },
            true,
        ),
        // Not on Windows, where the name of an open file is not free.
        (if cfg!(unix) { &rename } else { &|_| () }, true),
    ];
    for query in ["", "$.map(r => ({n: r.n}))"] {
        for (at, (change, is_fine)) in changes.iter().enumerate() {
            let place = Place::new();
            place.write("a.jsonl", &content);
            let mut export = command(&place, &["a.jsonl", "--query", query]);
            let mut child = export.spawn().expect("it starts");
            let mut out = child.stdout.take().expect("it is piped");
            let mut first = [0; 1];
            out.read_exact(&mut first).expect("it writes");
            change(&place);
            let export = Export {
                out: Some(all_of(out)),
                errors: child.stderr.take().map(all_of),
                child,
            };
            let ended = export.end();
            let what = format!("{at} {query:?} {}", ended.errors);
            if *is_fine {
                assert_eq!(ended.code, Some(0), "{what}");
                assert!(
                    [&first, &ended.out[..]].concat() == content.as_bytes(),
                    "{what}"
                );
            } else {
                let said = "The file changed since it was opened";
                assert_eq!(
                    (ended.code, ended.errors.trim_end()),
                    (Some(1), said),
                    "{what}"
                );
            }
        }
    }
}

/// Its last line can be at work at any moment.
#[test]
fn a_log_that_never_stops() {
    let place = Place::new();
    let line = b"{\"n\":1234567}\n";
    place.write("a.jsonl", line.repeat(500_000));
    let is_over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        /// Also when the test fails.
        struct Ends<'a>(&'a AtomicBool);
        impl Drop for Ends<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let _ends = Ends(&is_over);
        scope.spawn(|| {
            let log = fs::OpenOptions::new()
                .append(true)
                .open(place.path("a.jsonl"));
            let mut log = log.expect("a file");
            while !is_over.load(Ordering::Acquire) {
                log.write_all(line).expect("it is written");
                std::thread::sleep(Duration::from_micros(100));
            }
        });
        for query in ["", "$.map(r => r)"] {
            let args = ["a.jsonl", "--query", query, "--overwrite", "-o", "b.jsonl"];
            let ended = export(&place, &args);
            assert_eq!((ended.code, ended.out()), (Some(0), ""), "{}", ended.errors);
            let written = fs::read(place.path("b.jsonl")).expect("a file");
            assert!(written.len() >= 500_000 * line.len());
            assert!(written.chunks(line.len()).all(|one| one == line));
        }
    });
}

/// The page and the command count a record that is too large to be tested alike, without a
/// query, too.
#[test]
fn a_record_that_is_too_large_to_be_tested_is_told() {
    let place = Place::new();
    let large = "x".repeat(65 << 20);
    let path = place.write(
        "a.jsonl",
        format!("{{\"n\":1}}\n{{\"n\":2,\"s\":\"{large}\"}}\n{{\"n\":3}}\n"),
    );
    let server = place.start_with(&[], Hooks::default());
    let mut tab = server.tab();
    let file = tab.open(&path);
    for filter in ["n > 0", "not (n == 9)"] {
        let view = tab.filter(&file, filter);
        for format in ["jsonl", "json"] {
            let fields = json!({
                "view": view["id"], "format": format, "path": "page", "overwrite": true,
            });
            let answer = tab.ask("export", fields);
            let told = ["records", "skipped", "failed", "firstFailed"].map(|key| &answer[key]);
            assert_eq!(told, [&json!(2), &json!(0), &json!(1), &json!(2)]);
            let ended = export(
                &server.place,
                &["a.jsonl", "--filter", filter, "--format", format],
            );
            let said = exporting::wrote_left_out(2, &exporting::left_large_from(1, 2));
            let said = said.as_str();
            assert_eq!(ended.done(said), read(&server.place, "page"));
        }
    }
}

/// Set for a test program that is itself the export: see [`held_export`].
const HELD_EXPORT: &str = "BIGJSON_TEST_HELD_EXPORT";

/// The arguments of the export, one on each line. The first one is the file.
fn held_arguments() -> Option<Vec<String>> {
    let lines = std::env::var(HELD_EXPORT).ok()?;
    Some(lines.lines().map(str::to_owned).collect())
}

/// `bigjson export` with its index held at a gate: `test` in a process of its own, which
/// calls [`be_a_held_export`].
fn held_export(place: &Place, test: &str, args: &[&str]) -> Ended {
    let program = std::env::current_exe().expect("this program");
    let mut command = at(place, Command::new(program));
    command.args(["--exact", test, "--nocapture"]);
    start(command.env(HELD_EXPORT, args.join("\n"))).end()
}

/// The records of a document are found by its index, so that goes on as soon as the export
/// waits for it: it has begun its new file, and the index is at the gate. Lines are found
/// without an index, so theirs is held to the end.
fn be_a_held_export(args: &[String]) {
    let words = ["bigjson", "export"].map(str::to_owned);
    let words = words.iter().chain(args).map(Into::into);
    let Ok(cli::Command::Export(options)) = cli::Command::try_from_words(words) else {
        panic!("the words are right");
    };
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        // One alone reads the chunks in their order, and never has to wait for a number.
        export_threads: NonZeroUsize::new(4),
        ..Hooks::default()
    };
    let is_document = args[0].ends_with(".json");
    let opener = is_document.then(|| {
        let gate = gate.clone();
        std::thread::spawn(move || {
            let opened = OpenAtEnd(gate);
            wait_until("the export and its index", || {
                let is_begun = |name: &String| name.ends_with(".tmp");
                opened.0.waiting() == 1 && names(Path::new(".")).iter().any(is_begun)
            });
        })
    });
    assert_eq!(bigjson::run_export_with(options, hooks), ExitCode::SUCCESS);
    if let Some(opener) = opener {
        opener.join().expect("the index was held");
    }
}

/// The chunks after the first one are read before anybody has counted the records in front
/// of them.
#[test]
fn line_numbers_wait_for_the_index() {
    if let Some(args) = held_arguments() {
        return be_a_held_export(&args);
    }
    let place = Place::new();
    let lines = chunks_of_lines(6);
    let count = 6 * LINES_PER_CHUNK;
    place.write("a.jsonl", &lines);
    let text = str::from_utf8(&lines).expect("it is UTF-8");
    let items = text.trim_end().replace('\n', ",");
    place.write("a.json", format!("[{items}]"));
    for file in ["a.jsonl", "a.json"] {
        for (filter, step) in [("", 1), ("$line % 2 == 0", 2)] {
            let query = "$.map(r => [$line, r.n])";
            let args = [file, "--filter", filter, "--query", query];
            let args = [&args[..], &["--overwrite", "-o", "b.jsonl"]].concat();
            let ended = held_export(&place, "line_numbers_wait_for_the_index", &args);
            let what = format!("{file} {filter:?}: {}", ended.errors);
            assert_eq!(ended.code, Some(0), "{what}");
            let said = exporting::wrote((count / step) as u64);
            assert_eq!(ended.errors.trim_end(), said.as_str(), "{what}");
            let numbers = (step..=count).step_by(step);
            let expected: String = numbers.map(|n| format!("[{n},{n}]\n")).collect();
            assert_eq!(read(&place, "b.jsonl"), expected, "{what}");
        }
    }
}

/// The indexes in the cache.
fn cached(place: &Place) -> Vec<PathBuf> {
    let entries = fs::read_dir(place.folders().index).into_iter().flatten();
    entries.flatten().map(|entry| entry.path()).collect()
}

#[test]
fn the_index_is_kept_and_used() {
    let place = Place::new();
    place.write("a.jsonl", saved_file(1 << 20));
    let sum = |extra: &[&str]| {
        let args = ["a.jsonl", "--query", "$.filter($line == 1).map(r => $line)"];
        let ended = export(&place, &[&args, extra].concat());
        assert_eq!(ended.done(exporting::wrote(1).as_str()), "1\n");
    };
    sum(&["--no-cache"]);
    assert_eq!(cached(&place), Vec::<PathBuf>::new());
    // An export that is done before the index of its file does not wait for that.
    wait_until("the index", || {
        sum(&[]);
        !cached(&place).is_empty()
    });
    let index = cached(&place);
    assert_eq!(index.len(), 1, "{index:?}");
    // One that is used gets a new time.
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let file = fs::OpenOptions::new().write(true).open(&index[0]);
    file.expect("a file").set_modified(old).expect("a time");
    let time = || {
        let facts = fs::metadata(&index[0]).expect("the index");
        facts.modified().expect("a time")
    };
    sum(&["--no-cache"]);
    assert_eq!(time(), old);
    wait_until("the new time", || {
        sum(&[]);
        time() > old
    });
    assert_eq!(cached(&place), index);
    // Nobody reads a copy again.
    let input = fs::File::open(place.path("a.jsonl")).expect("a file");
    let mut piped = command(&place, &["-", "--filter", "$line == 0"]);
    start(piped.stdin(input))
        .end()
        .done(exporting::wrote(0).as_str());
    assert_eq!(cached(&place), index);
}

// ----------------------------------------------------------- standard input

#[test]
fn standard_input_is_exported() {
    let place = Place::new();
    let copies = place.folders().copies;
    for (input, args, expected, said) in [
        ("1\n[2]\n", &[][..], "1\n[2]\n", "Exported 2 records"),
        ("[1,\n2]", &[], "1\n2\n", "Exported 2 records"),
        ("[1,2]\n[3]", &[], "[1,2]\n[3]\n", "Exported 2 records"),
        ("[1,2]", &["--as", "jsonl"], "[1,2]\n", "Exported 1 record"),
        (
            "{\"a\":[1,2]}",
            &["--in", "a", "--filter", ". > 1"],
            "2\n",
            exporting::wrote(1).as_str(),
        ),
        ("", &[], "", "Exported 0 records"),
        ("", &["--format", "json"], "[]\n", "Exported 0 records"),
        (
            "",
            &["--query", "$.map(r => ({a: r.a}))", "--format", "csv"],
            "a\r\n",
            exporting::wrote(0).as_str(),
        ),
    ] {
        let ended = fed(&place, &[&["-"], args].concat(), input.as_bytes());
        assert_eq!(ended.done(said), expected, "{input} {args:?}");
        assert!(is_empty(&copies));
    }
    let lines = numbered_lines(200_000);
    let ended = fed(&place, &["-"], lines.as_bytes());
    assert!(ended.done(exporting::wrote(200_000).as_str()) == lines);

    // A pipe that is slow: nothing is written before it ends.
    let mut slow = start(command(&place, &["-", "-o", "b.jsonl"]).stdin(Stdio::piped()));
    let mut pipe = slow.child.stdin.take().expect("it is piped");
    for part in ["{\"a\"", ":1}\n{\"a\":", "2}"] {
        pipe.write_all(part.as_bytes()).expect("it reads");
        let written = |bytes: u64| {
            let entries = fs::read_dir(&copies).into_iter().flatten().flatten();
            // Not that of the entry: on Windows the folder is late with it.
            let facts = entries.map(|entry| fs::metadata(entry.path()));
            let sizes = facts.map(|facts| facts.map_or(0, |facts| facts.len()));
            sizes.max().unwrap_or(0) >= bytes
        };
        wait_until("the part", || written(part.len() as u64));
        assert!(!place.path("b.jsonl").exists());
    }
    drop(pipe);
    slow.end().done(exporting::wrote(2).as_str());
    assert_eq!(read(&place, "b.jsonl"), "{\"a\":1}\n{\"a\":2}\n");
    assert!(is_empty(&copies));
}

/// Others can be uploads of a server that runs, or be read at this moment.
#[test]
fn only_a_copy_that_a_crash_has_left_is_deleted() {
    let place = Place::new();
    let copies = place.folders().copies;
    fs::create_dir_all(&copies).expect("a folder");
    let days = |count: u64| SystemTime::now() - Duration::from_secs(count * 24 * 60 * 60);
    let make = |name: &str, time: SystemTime| {
        let file = fs::File::create(copies.join(name)).expect("a file");
        file.set_modified(time).expect("a time");
        file
    };
    for (copy, age) in [("left", 8), ("held", 8), ("new", 6)] {
        for name in [
            copy.to_owned(),
            format!("{copy}.name"),
            format!("{copy}.lock"),
        ] {
            make(&name, days(age));
        }
    }
    for name in ["upload.jsonl", "upload.jsonl.name", "lost.name"] {
        make(name, days(8));
    }
    let lock = fs::File::open(copies.join("held.lock")).expect("a file");
    lock.lock().expect("nobody has it");
    let mut stays = names(&copies);
    stays.retain(|name| !name.starts_with("left"));
    fed(&place, &["-"], b"1\n").done(exporting::wrote(1).as_str());
    assert_eq!(names(&copies), stays);
}

/// What a program has written until it was killed is its output, as for everything that
/// reads a pipe.
#[cfg(unix)]
#[test]
fn a_writer_that_is_killed_ends_the_input() {
    let place = Place::new();
    let mut writer = Command::new("sh");
    writer.args(["-c", "printf '1\\n2\\n'; exec sleep 600"]);
    let writer = writer.stdin(Stdio::null()).stdout(Stdio::piped()).spawn();
    let mut writer = Export {
        child: writer.expect("a shell"),
        out: None,
        errors: None,
    };
    let pipe = writer.child.stdout.take().expect("it is piped");
    let export = start(command(&place, &["-"]).stdin(pipe));
    let copies = place.folders().copies;
    let has_two = |entry: fs::DirEntry| fs::read(entry.path()).is_ok_and(|it| it == b"1\n2\n");
    wait_until("the lines", || {
        let entries = fs::read_dir(&copies).into_iter().flatten().flatten();
        entries.into_iter().any(has_two)
    });
    writer.child.kill().expect("it runs");
    assert_eq!(export.end().done(exporting::wrote(2).as_str()), "1\n2\n");
    assert!(is_empty(&copies));
}

#[cfg(unix)]
#[test]
fn standard_input_that_cannot_be_read() {
    let place = Place::new();
    let folder = fs::File::open(place.path("")).expect("a folder");
    let ended = start(command(&place, &["-"]).stdin(folder)).end();
    let (code, said) = ended.refused();
    assert_eq!(code, Some(1));
    assert!(
        said.starts_with(copies::stdin_unreadable("").as_str()),
        "{said}"
    );
    assert!(is_empty(&place.folders().copies));
}

/// `script` runs a command line with a terminal as all three of its streams.
#[cfg(target_os = "linux")]
fn on_a_terminal(place: &Place, line: &str) -> Option<Export> {
    if Command::new("script").arg("--version").output().is_err() {
        eprintln!("left out: there is no `script` here");
        return None;
    }
    let mut script = Command::new("script");
    script.args(["-qec", line, "/dev/null"]);
    script.env("BIGJSON", env!("CARGO_BIN_EXE_bigjson"));
    Some(start(&mut at(place, script)))
}

#[cfg(target_os = "linux")]
#[test]
fn a_terminal_is_no_input() {
    let place = Place::new();
    let Some(export) = on_a_terminal(&place, "exec \"$BIGJSON\" export -") else {
        return;
    };
    let ended = export.end();
    let said = terminal::NOTHING_PIPED_EXPORT.as_str();
    assert_eq!((ended.code, ended.out().trim_end()), (Some(2), said));
    assert!(is_empty(&place.data()));
}

// -------------------------------------------------------------------- the end

#[cfg(unix)]
#[test]
fn head_ends_it_quietly() {
    let place = Place::new();
    // Much more than a pipe holds.
    let content = numbered_lines(1_000_000);
    place.write("a.jsonl", &content);
    for query in ["", "$.map(r => ({n: r.n}))"] {
        for file in ["a.jsonl", "-"] {
            let mut export = command(&place, &[file, "--query", query]);
            if file == "-" {
                export.stdin(fs::File::open(place.path("a.jsonl")).expect("a file"));
            }
            let mut child = export.spawn().expect("it starts");
            let mut out = child.stdout.take().expect("it is piped");
            let errors = child.stderr.take().map(all_of);
            let export = Export {
                child,
                out: None,
                errors,
            };
            let mut line = [0; 8];
            out.read_exact(&mut line).expect("a line");
            assert_eq!(&line, b"{\"n\":1}\n");
            drop(out);
            assert_eq!(export.end().done(""), "");
            assert!(is_empty(&place.folders().copies));
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_disk() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(3));
    place.write("large.jsonl", numbered_lines(200_000));
    for file in ["a.jsonl", "large.jsonl"] {
        for query in ["", "$.map(r => r.n)"] {
            let full = fs::OpenOptions::new().write(true).open("/dev/full");
            let mut export = command(&place, &[file, "--query", query]);
            let ended = start(export.stdout(full.expect("a full disk"))).end();
            let said = files::no_space(exporting::STANDARD_OUTPUT.as_str());
            let said = said.as_str();
            assert_eq!(ended.refused(), (Some(1), said));
        }
    }
}

/// Whether a process ignores `SIGHUP`, as the system tells it.
#[cfg(target_os = "linux")]
fn ignores_hangup(process: &str) -> bool {
    let facts = fs::read(format!("/proc/{process}/status")).expect("it runs");
    let facts = String::from_utf8_lossy(&facts);
    let mask = facts.lines().find_map(|line| line.strip_prefix("SigIgn:"));
    let mask = mask.expect("the signals that it ignores").trim();
    u128::from_str_radix(mask, 16).expect("a number") & 1 == 1
}

/// Whether an export that these tests start is ended by `SIGHUP`. Not when they run under
/// `nohup` themselves: it is handed on.
#[cfg(unix)]
fn hangup_ends_it() -> bool {
    #[cfg(target_os = "linux")]
    if ignores_hangup("self") {
        eprintln!("left out: these tests were started with SIGHUP ignored");
        return false;
    }
    true
}

/// `nohup` starts a program with this signal ignored, and the system sends it when the
/// terminal closes. Only Linux tells a program how it was started.
#[cfg(target_os = "linux")]
#[test]
fn an_export_survives_its_terminal() {
    let nohup = "trap '' HUP; exec \"$0\" \"$@\"";
    for (starts_with, signal, is_ended) in [
        (nohup, "HUP", false),
        // It hears of the others.
        (nohup, "INT", true),
        (nohup, "TERM", true),
        ("exec \"$0\" \"$@\"", "HUP", true),
    ] {
        if signal == "HUP" && is_ended && !hangup_ends_it() {
            continue;
        }
        let place = Place::new();
        let mut shell = Command::new("sh");
        shell.args(["-c", starts_with, env!("CARGO_BIN_EXE_bigjson")]);
        shell.args(["export", "-", "-o", "b.jsonl"]);
        let mut export = start(at(&place, shell).stdin(Stdio::piped()));
        let mut pipe = export.child.stdin.take().expect("it is piped");
        pipe.write_all(b"1\n").expect("it reads");
        // By then it has said which signals it wants to hear.
        let copies = place.folders().copies;
        wait_until("the copy", || !is_empty(&copies));
        let process = export.child.id().to_string();
        assert_eq!(ignores_hangup(&process), starts_with == nohup);
        if is_ended {
            let ended = export.stopped_by(signal);
            let said = exporting::STOPPED_NOTHING.as_str();
            assert_eq!(ended.refused(), (Some(1), said), "{signal}");
            assert!(is_empty(&place.path("")), "{signal}");
        } else {
            export.signal(signal);
            pipe.write_all(b"2\n").expect("it goes on");
            drop(pipe);
            assert_eq!(export.end().done(exporting::wrote(2).as_str()), "");
            assert_eq!(read(&place, "b.jsonl"), "1\n2\n");
        }
        assert!(is_empty(&copies), "{signal}");
    }
}

#[cfg(unix)]
#[test]
fn a_signal_leaves_nothing() {
    for (signal, out) in [
        ("INT", Some("b.jsonl")),
        ("INT", None),
        ("TERM", Some("b.jsonl")),
        ("HUP", Some("b.jsonl")),
        ("QUIT", None),
    ] {
        if signal == "HUP" && !hangup_ends_it() {
            continue;
        }
        let place = Place::new();
        let to: Vec<&str> = out.iter().flat_map(|out| ["-o", out]).collect();
        let mut export = command(&place, &[&["-"], &to[..]].concat());
        let mut export = start(export.stdin(Stdio::piped()));
        let mut pipe = export.child.stdin.take().expect("it is piped");
        pipe.write_all(b"1\n").expect("it reads");
        let copies = place.folders().copies;
        wait_until("the copy", || !is_empty(&copies));
        let said = match out {
            Some(_) => exporting::STOPPED_NOTHING.as_str(),
            None => exporting::STOPPED_UNSAID.as_str(),
        };
        assert_eq!(
            export.stopped_by(signal).refused(),
            (Some(1), said),
            "{signal}"
        );
        drop(pipe);
        assert!(is_empty(&copies) && is_empty(&place.path("")), "{signal}");
    }
}

#[cfg(unix)]
#[test]
fn a_signal_while_it_writes() {
    let place = Place::new();
    place.write("a.jsonl", slow_lines());
    place.write("old.jsonl", "old");
    let before = names(&place.path(""));
    for out in ["new.jsonl", "old.jsonl"] {
        let args = ["a.jsonl", "--query", SLOW, "--overwrite", "-o", out];
        let export = start(&mut command(&place, &args));
        wait_until("the unfinished file", || {
            names(&place.path(""))
                .iter()
                .any(|name| name.ends_with(".tmp"))
        });
        let said = exporting::STOPPED_NOTHING.as_str();
        assert_eq!(export.stopped_by("INT").refused(), (Some(1), said));
        assert_eq!(names(&place.path("")), before);
        assert_eq!(read(&place, "old.jsonl"), "old");
    }
}

/// The last sentence cannot be written either when both streams go into one pipe.
#[cfg(unix)]
#[test]
fn a_signal_ends_it_when_nobody_reads() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(1_000_000));
    for query in ["", "$.map(r => ({n: r.n}))"] {
        for is_shared in [false, true] {
            let (mut reader, writer) = std::io::pipe().expect("a pipe");
            let mut export = command(&place, &["a.jsonl", "--query", query]);
            if is_shared {
                export.stderr(writer.try_clone().expect("a pipe"));
            }
            let running = start(export.stdout(writer));
            // It has the other ends of the pipe, too.
            drop(export);
            // Then it writes, and soon the pipe is full.
            reader.read_exact(&mut [0]).expect("it writes");
            let ended = running.stopped_by("INT");
            assert_eq!(ended.code, Some(1));
            let said = if is_shared {
                String::new()
            } else {
                format!("{}\n", exporting::STOPPED_UNSAID)
            };
            assert_eq!(ended.errors, said);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn progress_on_a_terminal() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(300_000));
    let line = "exec \"$BIGJSON\" export a.jsonl -o b.jsonl";
    let Some(export) = on_a_terminal(&place, line) else {
        return;
    };
    let ended = export.end();
    let said = ended.out();
    assert_eq!(ended.code, Some(0));
    assert!(said.starts_with("\rExporting "), "{said:?}");
    let wiped = format!("\r{}\rExported 300,000 records\r\n", " ".repeat(14));
    assert!(said.ends_with(&wiped), "{said:?}");
    // The records would stand between the numbers.
    let line = "exec \"$BIGJSON\" export a.jsonl --filter 'n < 3'";
    let ended = on_a_terminal(&place, line).expect("it was there").end();
    assert_eq!(
        ended.out(),
        "{\"n\":1}\r\n{\"n\":2}\r\nExported 2 records\r\n"
    );
}

/// A running bigjson has changes of the file. They are pending there, and the command reads the
/// file.
#[test]
fn the_command_knows_no_changes() {
    let content = numbered_lines(3);
    let server = Place::new().start(&[]);
    let path = server.write("a.jsonl", &content);
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.view(&file);
    for change in [
        json!({ "kind": "set", "container": [], "id": "0", "path": ["n"], "text": "70" }),
        json!({ "kind": "delete", "container": [], "id": "8" }),
        json!({ "kind": "insert", "container": [], "after": null, "text": "0" }),
    ] {
        tab.ask(
            "change.add",
            json!({ "file": file["id"], "change": change }),
        );
    }
    let wrote = |count: u64| exporting::wrote(count).as_str().to_owned();
    let all = export(&server.place, &["a.jsonl"]);
    assert_eq!(all.done(&wrote(3)), content);
    let some = export(&server.place, &["--filter", "n < 3", "a.jsonl"]);
    assert_eq!(some.done(&wrote(2)), numbered_lines(2));
}
