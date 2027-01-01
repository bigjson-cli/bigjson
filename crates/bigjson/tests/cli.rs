//! The command line of section 13 of the design spec.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::net::{IpAddr, Ipv4Addr};
use std::process;

use bigjson::cli::{Command, ExportOptions, Input, Options, Source, Sources};
use bigjson::protocol::{ExportFormat, FileKind};
use bigjson_core::limits::SOURCE_FILES_UNASKED_MAX;
use bigjson_text::terminal;
use clap::{CommandFactory, Parser};

/// `_` stands for a blank in an argument.
fn read(arguments: &str) -> Result<Options, clap::Error> {
    let arguments = arguments
        .split_whitespace()
        .map(|word| word.replace('_', " "));
    Options::try_parse_from(std::iter::once("bigjson".to_owned()).chain(arguments))
}

#[test]
fn every_option_has_its_long_and_short_form() {
    let all = Options {
        port: Some(5000),
        host: Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
        no_open: true,
        kind: Some(FileKind::Jsonl),
        no_cache: true,
        clear_cache: true,
        session: Some("a b".to_owned()),
        session_dir: Some("s".into()),
        sessions: true,
        verbose: true,
        sources: Sources {
            list: vec![
                Source::File("x.json".into()),
                Source::Folder("d".into()),
                Source::File("y".into()),
            ],
            recursive: true,
            yes: true,
        },
    };
    let rest = "--host 0.0.0.0 --no-open --as jsonl \
                --no-cache --clear-cache --recursive --yes --session a_b \
                --session-dir s --sessions";
    let short = read(&format!("-p 5000 {rest} -v x.json --from-dir d y")).expect("short forms");
    assert_eq!(short, all);
    let long = read(&format!(
        "--port 5000 {rest} --verbose x.json --from-dir d y"
    ))
    .expect("long forms");
    assert_eq!(long, all);

    let json = read("--as json").expect("the other kind");
    assert_eq!(json.kind, Some(FileKind::Json));
}

#[test]
fn nothing_given_is_the_default() {
    assert_eq!(
        read("").expect("no arguments are fine"),
        Options {
            port: None,
            host: None,
            no_open: false,
            kind: None,
            no_cache: false,
            clear_cache: false,
            session: None,
            session_dir: None,
            sessions: false,
            verbose: false,
            sources: Sources::default(),
        }
    );
}

#[test]
fn wrong_options_have_exit_code_2() {
    for wrong in [
        "--nope",
        "--port 70000",
        "--as csv",
        "--host example.com",
        // There are none of these: whoever has the link may do what the user may.
        "--read-only a.json",
        "--root .",
    ] {
        let error = read(wrong).expect_err(wrong);
        assert_eq!(error.exit_code(), 2, "{wrong}");
    }
}

#[test]
fn help_lists_every_option() {
    for form in ["--help", "-h"] {
        let help = read(form).expect_err("help is not a set of options");
        assert_eq!(help.exit_code(), 0);
        let text = help.to_string();
        for part in [
            "bigjson [OPTIONS] [FILES]...",
            "-p, --port <PORT>",
            "--host <ADDR>",
            "--no-open",
            "--as <KIND>",
            "json",
            "jsonl",
            "--no-cache",
            "--clear-cache",
            "--session <NAME>",
            "--session-dir <DIR>",
            "--sessions",
            "--from-file <MANIFEST>",
            "--from-dir <DIR>",
            "--recursive",
            "--from-pipe[=<WHAT>]",
            "data",
            "paths",
            "paths0",
            "--yes",
            "-v, --verbose",
            "-V, --version",
            "-h, --help",
        ] {
            assert!(text.contains(part), "{form} does not show {part}:\n{text}");
        }
        assert!(!text.contains("BIGJSON_DATA_DIR"));
    }
}

#[test]
fn version_has_exit_code_0() {
    for form in ["--version", "-V"] {
        let version = read(form).expect_err("the version is not a set of options");
        assert_eq!(version.exit_code(), 0);
        assert_eq!(
            version.to_string().trim_end(),
            format!("bigjson {}", env!("CARGO_PKG_VERSION"))
        );
    }
}

#[test]
fn sources_keep_their_order() {
    let line = "a --from-dir d b --from-file m --from-pipe c --from-dir e";
    let sources = read(line).expect("they go together").sources;
    let wanted = [
        Source::File("a".into()),
        Source::Folder("d".into()),
        Source::File("b".into()),
        Source::Manifest("m".into()),
        Source::Input(Input::Data),
        Source::File("c".into()),
        Source::Folder("e".into()),
    ];
    assert_eq!(sources.list, wanted);
    assert!(!sources.recursive && !sources.yes);
}

#[test]
fn standard_input_is_read_once() {
    let forms = ["--from-pipe", "--from-pipe=data", "--from-pipe=paths"];
    for first in forms {
        for second in forms {
            let line = format!("{first} a.json {second}");
            let error = read(&line).expect_err(&line);
            assert_eq!(error.exit_code(), 2, "{line}");
            assert!(error.to_string().contains("--from-pipe"), "{error}");
        }
    }
}

#[test]
fn the_word_after_from_pipe_is_joined() {
    let list = |line: &str| read(line).expect(line).sources.list;
    assert_eq!(
        list("--from-pipe paths"),
        [Source::Input(Input::Data), Source::File("paths".into())]
    );
    for (word, input) in [
        ("data", Input::Data),
        ("paths", Input::Paths),
        ("paths0", Input::Paths0),
    ] {
        let line = format!("--from-pipe={word}");
        assert_eq!(list(&line), [Source::Input(input)]);
    }
    for wrong in ["--from-pipe=csv", "--from-pipe="] {
        assert_eq!(read(wrong).expect_err(wrong).exit_code(), 2, "{wrong}");
    }
}

#[test]
fn recursive_needs_a_folder() {
    let error = read("--recursive a.json").expect_err("there is no folder");
    assert_eq!(error.exit_code(), 2);
    assert!(read("--from-dir d --recursive").is_ok());
}

#[test]
fn the_session_options() {
    for line in ["--session a f.jsonl", "f.jsonl --session=a"] {
        let options = read(line).expect(line);
        assert_eq!(options.session.as_deref(), Some("a"));
        assert_eq!(options.sources.list, [Source::File("f.jsonl".into())]);
    }
    // White space around a name is left out.
    let options = read("--session _a_ --session-dir d").expect("they go together");
    assert_eq!(options.session.as_deref(), Some("a"));
    assert_eq!(options.session_dir, Some("d".into()));
    let long = format!("--session {}", "x".repeat(65));
    for wrong in [
        "f.jsonl --session",
        "--session=",
        "--session _",
        "--session a/b",
        r"--session a\b",
        "--session a --session b",
        &long,
    ] {
        assert_eq!(read(wrong).expect_err(wrong).exit_code(), 2, "{wrong}");
    }
    let error = read("--session a/b").expect_err("not allowed").to_string();
    assert!(error.contains("1 to 64 characters"), "{error}");
}

/// The words as the shell hands them on, without the name of the program.
fn command(words: &[&str]) -> Result<Command, clap::Error> {
    let words = std::iter::once("bigjson").chain(words.iter().copied());
    Command::try_from_words(words.map(OsString::from))
}

/// The same with `export` in front.
fn export(words: &[&str]) -> Result<ExportOptions, clap::Error> {
    let words: Vec<&str> = std::iter::once("export")
        .chain(words.iter().copied())
        .collect();
    match command(&words)? {
        Command::Export(options) => Ok(options),
        Command::Serve(options) => panic!("{words:?} were read as {options:?}"),
    }
}

/// Only a file, and everything else as without a word about it.
fn plain_export(file: &str) -> ExportOptions {
    ExportOptions {
        file: file.into(),
        filter: None,
        query: None,
        query_file: None,
        format: None,
        missing: "omit".to_owned(),
        no_guard: false,
        excel: false,
        container: None,
        out: None,
        overwrite: false,
        kind: None,
        no_cache: false,
    }
}

#[test]
fn export_is_a_command_only_as_the_first_word() {
    assert_eq!(
        command(&["export", "a.jsonl"]).expect("the command"),
        Command::Export(plain_export("a.jsonl"))
    );
    for (words, file) in [
        (&["./export"][..], "./export"),
        (&["--no-open", "export"], "export"),
    ] {
        match command(words).expect("files to show") {
            Command::Serve(options) => {
                assert_eq!(options.sources.list, [Source::File(file.into())]);
            }
            Command::Export(options) => panic!("{words:?} were read as {options:?}"),
        }
    }
}

#[test]
fn the_options_of_an_export() {
    let all = ExportOptions {
        file: "a.json".into(),
        filter: Some("level == \"error\"".to_owned()),
        query: Some("$.map(r => r.id)".to_owned()),
        query_file: None,
        format: Some(ExportFormat::Csv),
        missing: "null".to_owned(),
        no_guard: true,
        excel: true,
        container: Some("data.orders".to_owned()),
        out: Some("b.csv".into()),
        overwrite: true,
        kind: Some(FileKind::Json),
        no_cache: true,
    };
    for out in ["--out", "-o"] {
        let read = export(&[
            "--filter",
            "level == \"error\"",
            "--query",
            "$.map(r => r.id)",
            "--format",
            "csv",
            "--missing",
            "null",
            "--no-guard",
            "a.json",
            "--excel",
            "--in",
            "data.orders",
            out,
            "b.csv",
            "--overwrite",
            "--as",
            "json",
            "--no-cache",
        ]);
        assert_eq!(read.expect(out), all);
    }
    let read = export(&["--query-file", "q.js", "a.json"]).expect("a file with the query");
    assert_eq!(read.query_file, Some("q.js".into()));
    assert_eq!(read.query, None);

    assert_eq!(export(&["a"]).expect("only a file"), plain_export("a"));

    for (word, format) in [
        ("jsonl", ExportFormat::Jsonl),
        ("json", ExportFormat::Json),
        ("csv", ExportFormat::Csv),
        ("tsv", ExportFormat::Tsv),
    ] {
        let read = export(&["a", "--format", word]).expect(word);
        assert_eq!(read.format, Some(format));
    }
    for wrong in [["--format", "xml"], ["--as", "csv"]] {
        let error = export(&["a", wrong[0], wrong[1]]).expect_err(wrong[0]);
        assert_eq!(error.exit_code(), 2, "{wrong:?}");
    }
}

#[test]
fn a_missing_value_can_be_negative() {
    for text in ["-1", "-0.5e-3", "null", "\"-\"", "omit"] {
        for words in [["--missing", text, "a"], ["a", "--missing", text]] {
            assert_eq!(export(&words).expect(text).missing, text);
        }
    }
    assert_eq!(export(&["a"]).expect("without it").missing, "omit");
    // What follows is an option, and not the value.
    for words in [
        &["a", "--missing", "--excel"][..],
        &["--missing", "-o", "a"],
        &["--missing", "--", "a"],
        &["--missing", "-", "a"],
        &["a", "--missing"],
        &["a", "--missing", "-o", "b"],
        &["a", "--missing=-x"],
        &["a", "--missing", "-Infinity"],
    ] {
        let error = export(words).expect_err("there is no value");
        assert_eq!(error.exit_code(), 2, "{words:?}");
        assert!(error.to_string().contains("--missing"), "{error}");
    }
}

#[test]
fn options_that_do_not_go_together() {
    for (words, told) in [
        (
            &["a", "--query", "$", "--query-file", "q.js"][..],
            "--query-file",
        ),
        (&["a", "--overwrite"], "--out"),
        (&[], "<FILE>"),
        (&["a", "b"], "'b'"),
        (&["a", "--port", "1"], "--port"),
    ] {
        let error = export(words).expect_err(told);
        assert_eq!(error.exit_code(), 2, "{words:?}");
        let text = error.to_string();
        assert!(text.contains(told), "{told} is not in:\n{text}");
        assert!(text.contains("Usage: bigjson export "), "{text}");
    }
}

#[test]
fn standard_input_is_a_dash() {
    assert_eq!(export(&["-"]).expect("a dash"), plain_export("-"));
    let read = export(&["--excel", "-", "--no-guard"]).expect("a dash between options");
    assert_eq!(read.file, std::path::Path::new("-"));
}

#[test]
fn all_options_of_the_server_are_as_before() {
    for line in [
        "",
        "-p 5000 --host 0.0.0.0 --no-open --as jsonl \
         --no-cache --clear-cache --recursive --yes --session a --session-dir s \
         --sessions -v x.json --from-dir d y",
        "a --from-dir d b --from-file m --from-pipe c --from-dir e",
        "-- export",
        "a export b",
        "--nope",
        "--port 70000",
        "--recursive a.json",
        "--from-pipe=csv",
        "--session a/b",
        "--format csv",
        "--help",
        "--version",
    ] {
        let words: Vec<&str> = line.split_whitespace().collect();
        match (read(line), command(&words)) {
            (Ok(options), Ok(command)) => assert_eq!(command, Command::Serve(options), "{line}"),
            (Err(alone), Err(error)) => {
                assert_eq!(error.exit_code(), alone.exit_code(), "{line}");
                assert_eq!(error.to_string(), alone.to_string(), "{line}");
            }
            (alone, command) => panic!("{line}: {alone:?} and {command:?}"),
        }
    }
    // Not even the name of the program.
    assert_eq!(
        Command::try_from_words([]).expect("no words"),
        Command::Serve(read("").expect("no arguments"))
    );
}

#[test]
fn the_help_tells_of_the_command() {
    for form in ["--help", "-h"] {
        let help = command(&[form]).expect_err("help is not a command");
        assert_eq!(help.exit_code(), 0);
        let text = help.to_string();
        assert_eq!(
            text.trim_end().lines().last(),
            Some(terminal::AFTER_HELP.as_str())
        );

        let help = export(&[form]).expect_err("help is not a set of options");
        assert_eq!(help.exit_code(), 0);
        let text = help.to_string();
        for part in [
            "Usage: bigjson export [OPTIONS] <FILE>",
            "--filter <TEXT>",
            "--query <TEXT>",
            "--query-file <PATH>",
            "--format <FORMAT>",
            "[possible values: jsonl, json, csv, tsv]",
            "--missing <omit|JSON>",
            "[default: omit]",
            "--no-guard",
            "--excel",
            "--in <PATH>",
            "-o, --out <PATH>",
            "--overwrite",
            "--as <KIND>",
            "[possible values: json, jsonl]",
            "--no-cache",
            "-V, --version",
            "-h, --help",
        ] {
            assert!(text.contains(part), "{form} does not show {part}:\n{text}");
        }
    }
    for form in ["--version", "-V"] {
        let version = export(&[form]).expect_err("the version is not a set of options");
        assert_eq!(version.exit_code(), 0);
        assert_eq!(
            version.to_string().trim_end(),
            format!("bigjson export {}", env!("CARGO_PKG_VERSION"))
        );
    }
}

#[test]
fn a_text_that_begins_with_a_dash_is_joined() {
    let read = export(&["a", "--filter=-n < 3"]).expect("a filter");
    assert_eq!(read.filter.as_deref(), Some("-n < 3"));
    for (option, text) in [("--filter", "-n < 3"), ("--query", "-$"), ("--in", "-x")] {
        let error = export(&["a", option, text]).expect_err("it looks like an option");
        assert_eq!(error.exit_code(), 2);
        let told = error.to_string();
        let tip = format!("tip: {}", terminal::joined_to_option(option));
        assert!(told.contains(&tip), "{told}");
        // The tip of clap, which does not help here.
        assert!(!told.contains("-- -"), "{told}");
    }
    // Behind `--` nothing is an option.
    let error = export(&["--nope", "--", "--filter", "-n"]).expect_err("an unknown option");
    assert!(!error.to_string().contains("joined"), "{error}");
}

#[test]
fn a_file_name_can_look_like_an_option() {
    for name in ["-a", "--help", "--filter"] {
        assert_eq!(export(&["--", name]).expect(name), plain_export(name));
    }
}

#[test]
fn an_option_of_an_export_is_given_once() {
    for words in [
        &["a", "-o", "b", "-o", "c"][..],
        &["a", "--excel", "--excel"],
        &["a", "--filter", "x", "--filter", "y"],
    ] {
        let error = export(words).expect_err("twice");
        assert_eq!(error.exit_code(), 2, "{words:?}");
        assert!(error.to_string().contains("multiple times"), "{error}");
    }
}

#[cfg(unix)]
#[test]
fn a_file_name_need_not_be_text() {
    use std::os::unix::ffi::OsStringExt;

    let name = OsString::from_vec(b"a\xff.jsonl".to_vec());
    let read = |words: &[&str]| {
        let words = ["bigjson", "export"].iter().chain(words);
        let words = words.map(OsString::from).chain([name.clone()]);
        Command::try_from_words(words)
    };
    let mut file = plain_export("");
    file.file = name.clone().into();
    let mut out = plain_export("a");
    out.out = Some(name.clone().into());
    let mut query = plain_export("a");
    query.query_file = Some(name.clone().into());
    for (words, options) in [
        (&[][..], file),
        (&["a", "--out"], out),
        (&["a", "--query-file"], query),
    ] {
        assert_eq!(read(words).expect("a name"), Command::Export(options));
    }
    // A filter is a text.
    let error = read(&["a", "--filter"]).expect_err("no UTF-8");
    assert_eq!(error.exit_code(), 2);
}

#[test]
fn the_program_knows_the_command() {
    let run = |words: &[&str]| {
        let output = process::Command::new(env!("CARGO_BIN_EXE_bigjson"))
            .args(words)
            .stdin(process::Stdio::null())
            .output()
            .expect("the bigjson program starts");
        let text = |bytes| String::from_utf8(bytes).expect("the output is UTF-8");
        (
            output.status.code(),
            text(output.stdout),
            text(output.stderr),
        )
    };
    let (code, out, err) = run(&["export", "--version"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.starts_with("bigjson export "), "{out}");

    let (code, out, err) = run(&["export", "--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("Usage: bigjson export "), "{out}");

    let (code, out, err) = run(&["export"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.contains("Usage: bigjson export "), "{err}");
}

/// The help texts of a command, each with where it stands: the command itself, an option,
/// or a value of an option.
fn helps(command: &mut clap::Command) -> BTreeMap<String, String> {
    command.build();
    let name = command.get_name().to_owned();
    let mut found = BTreeMap::new();
    let mut add = |place: String, help: Option<&clap::builder::StyledStr>| {
        if let Some(help) = help {
            found.insert(format!("{name}: {place}"), help.to_string());
        }
    };
    add("about".to_owned(), command.get_about());
    add("long about".to_owned(), command.get_long_about());
    add("before help".to_owned(), command.get_before_help());
    add(
        "long before help".to_owned(),
        command.get_before_long_help(),
    );
    add("after help".to_owned(), command.get_after_help());
    add("long after help".to_owned(), command.get_after_long_help());
    for argument in command.get_arguments() {
        let id = argument.get_id().as_str();
        // The words that clap adds itself.
        if ["help", "version"].contains(&id) {
            continue;
        }
        add(id.to_owned(), argument.get_help());
        add(format!("{id}, long"), argument.get_long_help());
        for value in argument.get_possible_values() {
            add(format!("{id}={}", value.get_name()), value.get_help());
        }
    }
    found
}

#[test]
fn every_help_text_is_in_the_catalogue() {
    let server = [
        ("about", &terminal::ABOUT),
        ("after help", &terminal::AFTER_HELP),
        ("port", &terminal::PORT),
        ("host", &terminal::HELP_HOST),
        ("no_open", &terminal::HELP_NO_OPEN),
        ("kind", &terminal::HELP_KIND_OF_FILES),
        ("no_cache", &terminal::HELP_NO_CACHE),
        ("clear_cache", &terminal::HELP_CLEAR_CACHE),
        ("session", &terminal::HELP_SESSION),
        ("session_dir", &terminal::HELP_SESSION_DIR),
        ("sessions", &terminal::HELP_SESSIONS),
        ("verbose", &terminal::HELP_VERBOSE),
        ("files", &terminal::HELP_FILES),
        ("from_file", &terminal::HELP_FROM_FILE),
        ("from_dir", &terminal::HELP_FROM_DIR),
        ("recursive", &terminal::HELP_RECURSIVE),
        ("from_pipe", &terminal::HELP_FROM_PIPE),
        ("from_pipe=data", &terminal::HELP_INPUT_DATA),
        ("from_pipe=paths", &terminal::HELP_INPUT_PATHS),
        ("from_pipe=paths0", &terminal::HELP_INPUT_PATHS0),
        ("yes", &terminal::HELP_YES),
    ];
    let export = [
        ("about", &terminal::EXPORT_ABOUT),
        ("file", &terminal::HELP_FILE),
        ("filter", &terminal::HELP_FILTER),
        ("query", &terminal::HELP_QUERY),
        ("query_file", &terminal::HELP_QUERY_FILE),
        ("format", &terminal::HELP_FORMAT),
        ("missing", &terminal::HELP_MISSING),
        ("no_guard", &terminal::HELP_NO_GUARD),
        ("excel", &terminal::HELP_EXCEL),
        ("container", &terminal::HELP_IN),
        ("out", &terminal::HELP_OUT),
        ("overwrite", &terminal::HELP_OVERWRITE),
        ("kind", &terminal::HELP_KIND_OF_FILE),
        ("no_cache", &terminal::HELP_NO_CACHE),
    ];
    for (mut command, messages) in [
        (Options::command(), &server[..]),
        (ExportOptions::command(), &export[..]),
    ] {
        let name = command.get_name().to_owned();
        let wanted: BTreeMap<String, String> = messages
            .iter()
            .map(|(place, message)| (format!("{name}: {place}"), message.to_string()))
            .collect();
        assert_eq!(helps(&mut command), wanted);
    }
}

/// The help is written by hand, and the limit is not.
#[test]
fn the_help_of_yes_names_the_limit() {
    let wanted = format!("Open more than {SOURCE_FILES_UNASKED_MAX} files ");
    let help = terminal::HELP_YES.as_str();
    assert!(help.starts_with(&wanted), "{help}");
}
