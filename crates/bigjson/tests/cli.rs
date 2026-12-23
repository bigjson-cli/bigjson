//! The command line of section 13 of the design spec.

use std::net::{IpAddr, Ipv4Addr};

use bigjson::cli::Options;
use bigjson::protocol::FileKind;
use clap::Parser;

fn read(arguments: &str) -> Result<Options, clap::Error> {
    Options::try_parse_from(std::iter::once("bigjson").chain(arguments.split_whitespace()))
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
        verbose: true,
        files: vec!["x.json".into(), "y".into()],
    };
    let rest = "--host 0.0.0.0 --no-open --read-only --root a --root b --as jsonl \
                --no-cache --clear-cache";
    let short = read(&format!("-p 5000 {rest} -v x.json y")).expect("short forms");
    assert_eq!(short, all);
    let long = read(&format!("--port 5000 {rest} --verbose x.json y")).expect("long forms");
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
            verbose: false,
            files: Vec::new(),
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
