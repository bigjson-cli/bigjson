//! The command line of section 13 of the design spec.

use std::net::{IpAddr, Ipv4Addr};

use bigjson::cli::{Input, Options, Source, Sources};
use bigjson::protocol::FileKind;
use clap::Parser;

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
        read_only: true,
        root: vec!["a".into(), "b".into()],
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
    let rest = "--host 0.0.0.0 --no-open --read-only --root a --root b --as jsonl \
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
            read_only: false,
            root: Vec::new(),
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
    for wrong in ["--nope", "--port 70000", "--as csv", "--host example.com"] {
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
            "--read-only",
            "--root <DIR>",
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
