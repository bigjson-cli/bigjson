//! Where words for a user stand outside of the catalogue.
//!
//! `not-moved.txt` names the files whose texts have not moved yet, each with a number: the
//! uses of an old door and the strings that read like words. The number only goes down.
//! Any other file has none of them.

#[path = "support/source.rs"]
mod source;
mod support;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use source::{is_prose, strings, without_tests};
use support::{read, repository, root};

/// Where to look, and what an old door, or a way round the strict ones, looks like there.
const DOORS: [(&str, &str); 3] = [
    (
        "crates/bigjson/src",
        r#"\bFailure::new\(|\bFailure \{ |\bcomplain\(|\bio::std(?:err|out)\(|\be?print(?:ln)?!\(|\b(?:anyhow::)?(?:bail|anyhow|ensure)!|\bText::data\(\s*(?:&?"|&?format!)|\bhelp = "|#\[error\(\s*"[^"]*[A-Za-z]{2}[^"{}]*""#,
    ),
    (
        "crates/bigjson-core/src",
        r#"#\[error\(\s*"[^"]*[A-Za-z]{2}[^"{}]*"|\bText::data\(\s*(?:&?"|&?format!)"#,
    ),
    (
        "web/src",
        r"(?x)
        import\ \{[^}]*\b(?:h|toast|openMenu|openDialog|openPopover)\b[^}]*\}\ from\ '\.\.?/(?:dom|layers)\.ts'
        | \.(?:textContent|innerText|innerHTML|outerHTML|title|placeholder|alt|aria[A-Z]\w+)\ \+?=\x20
        | \bsetAttribute\(\s*'(?:title|placeholder|alt|aria-(?:label|description|valuetext|roledescription))'
        | \b(?:insertAdjacent(?:Text|HTML)|createTextNode|setCustomValidity|alert|confirm|prompt)\(
        | \.(?:append|prepend|replaceChildren|before|after)\((?:[^()]*,\s)?['`]
        | \b(?:data|told|tell|say)\(\s*['`]
        | \b(?:title|label|hint|placeholder|'aria-label')\s*:\s*['`]
        | \bas\ (?:Text|never|any)\b | \bmade\(
        | \bnew\ (?:Refusal|QueryError|RequestError)\(\s*(?:'\w+',\s*)?['`]",
    ),
];

/// They make the doors, so the patterns of `DOORS` fit them. Their words are counted.
const MAKERS: [&str; 5] = [
    "web/src/doors.ts",
    "web/src/text.ts",
    "web/src/dom.ts",
    "web/src/layers.ts",
    "crates/bigjson/src/failure.rs",
];

/// Made records and names, which the demo shows as the files of the user.
const SAMPLES: &str = "web/src/demo/data.ts";

/// What a developer reads, and no user: log lines have a check of their own.
const DEVELOPER: [&str; 22] = [
    "#[expect(",
    "#[allow(",
    "#![allow(",
    "#[cfg(",
    "#[serde(",
    "#[ts(",
    "warn!(",
    "info!(",
    "debug!(",
    "error!(",
    "trace!(",
    "panic!(",
    "unreachable!(",
    "assert!(",
    "assert_eq!(",
    "debug_assert!(",
    "debug_assert_eq!(",
    ".expect(",
    ".expect_err(",
    "console.error(",
    "new Error(",
    "matches!(",
];

fn is_code(name: &str) -> bool {
    let is_ours = name.ends_with(".rs") || name.ends_with(".ts");
    let is_test = [
        "tests.rs",
        "testing.rs",
        "test_support.rs",
        "test_sources.rs",
    ];
    is_ours && !is_test.iter().any(|end| name.ends_with(end))
}

/// Each use of an old door and each string of words, with its place.
fn outside(find: &Regex, name: &str, code: &str) -> Vec<String> {
    let is_rust = name.ends_with(".rs");
    let code = without_tests(code, is_rust);
    let mut found = Vec::new();
    let line = |at: usize| code[..at].matches('\n').count() + 1;
    if !MAKERS.contains(&name) {
        // The query language of the demo has a class with the name `Text`.
        let folders = name.matches('/').count().saturating_sub(2);
        let up = if folders == 0 {
            "./"
        } else {
            &"../".repeat(folders)
        };
        let has_text = code.contains(&format!("'{up}text.ts'"));
        for one in find.find_iter(code) {
            if one.as_str() == "as Text" && !has_text {
                continue;
            }
            let words = one
                .as_str()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            found.push(format!("{name}:{}: the door {words}", line(one.start())));
        }
    }
    let words = strings(code, is_rust, &DEVELOPER).into_iter();
    let words = words.filter(|(_, text)| is_prose(text));
    found.extend(words.map(|(line, text)| format!("{name}:{line}: the words {text:?}")));
    if is_rust {
        found.extend(
            help_in_comments(code).map(|at| format!("{name}:{}: help in a comment", line(at))),
        );
    }
    found
}

/// Where a comment stands that clap shows: before a field or a value of a type that clap
/// makes, and before a command itself.
fn help_in_comments(code: &str) -> impl Iterator<Item = usize> {
    let made = Regex::new(
        r"(?ms)^(?:///[^\n]*\n|#\[[^\n]*\n)*#\[derive\([^)]*\b(Parser|Subcommand|Args|ValueEnum)\b[^)]*\)\].*?^\}",
    );
    let made = made.expect("a pattern");
    let mut found = Vec::new();
    for item in made.captures_iter(code) {
        let whole = item.get(0).expect("the whole");
        let is_command = matches!(&item[1], "Parser" | "Subcommand");
        let mut at = whole.start();
        for line in whole.as_str().split_inclusive('\n') {
            if line.trim_start().starts_with("///") && (is_command || line.starts_with(' ')) {
                found.push(at);
            }
            at += line.len();
        }
    }
    found.into_iter()
}

/// Files that only tests use: `#[cfg(test)] mod name;`.
fn only_tests(folder: &Path, code: &str, stem: &str) -> Vec<PathBuf> {
    let declared =
        Regex::new(r"#\[cfg\(test\)\]\s*(?:pub(?:\(\w+\))? )?mod (\w+);").expect("a pattern");
    let names = declared
        .captures_iter(code)
        .map(|one| format!("{}.rs", &one[1]));
    names
        .flat_map(|name| [folder.join(&name), folder.join(stem).join(name)])
        .collect()
}

fn walk(
    find: &Regex,
    folder: &Path,
    tests: &mut Vec<PathBuf>,
    found: &mut BTreeMap<String, Vec<String>>,
) {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .expect("a folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    // The files before the folders: a file says which of the modules below it are tests.
    paths.sort_by_key(|path| path.is_dir());
    let codes: Vec<(PathBuf, String)> = paths
        .iter()
        .filter(|path| path.is_file())
        .map(|path| (path.clone(), read(path)))
        .collect();
    for (path, code) in &codes {
        let stem = path.file_stem().expect("a name").to_string_lossy();
        tests.extend(only_tests(folder, code, &stem));
    }
    for (path, code) in codes {
        let name = name_of(&path);
        if is_code(&name) && name != SAMPLES && !tests.contains(&path) {
            let outside = outside(find, &name, &code);
            if !outside.is_empty() {
                found.insert(name, outside);
            }
        }
    }
    for path in paths.iter().filter(|path| path.is_dir()) {
        let name = name_of(path);
        if !["/tests", "/texts", "/protocol"]
            .iter()
            .any(|end| name.ends_with(end))
        {
            walk(find, path, tests, found);
        }
    }
}

fn name_of(path: &Path) -> String {
    let name = path
        .strip_prefix(repository())
        .expect("inside")
        .to_string_lossy();
    name.replace('\\', "/")
}

fn now() -> BTreeMap<String, Vec<String>> {
    let mut found = BTreeMap::new();
    for (folder, find) in DOORS {
        let find = Regex::new(find).expect("a pattern");
        walk(
            &find,
            &repository().join(folder),
            &mut Vec::new(),
            &mut found,
        );
    }
    found
}

fn list_path() -> PathBuf {
    root().join("not-moved.txt")
}

/// The files of `not-moved.txt`, each with its number.
fn listed(text: &str) -> BTreeMap<String, usize> {
    let lines = text.lines().map(|line| {
        let (uses, name) = line.split_once(' ').expect("a number and a file");
        (name.to_owned(), uses.parse().expect("a number"))
    });
    lines.collect()
}

/// What there is more than the list allows, a line for each, and the files that have
/// fewer uses than the list says.
fn compared(
    now: &BTreeMap<String, Vec<String>>,
    listed: &BTreeMap<String, usize>,
) -> (String, Vec<String>) {
    let mut wrong = String::new();
    for (name, uses) in now {
        match listed.get(name) {
            None => {
                let _ = writeln!(wrong, "{}", uses.join("\n"));
            }
            Some(known) if uses.len() > *known => {
                let _ = writeln!(wrong, "{name}: {} uses, {known} are allowed", uses.len());
            }
            Some(_) => {}
        }
    }
    let mut fewer = Vec::new();
    for (name, known) in listed {
        let uses = now.get(name).map_or(0, Vec::len);
        if uses < *known {
            fewer.push(format!(
                "{name}: {uses} uses, {known} are listed. Its mover will correct the list."
            ));
        }
    }
    (wrong, fewer)
}

#[test]
fn no_words_stand_outside_of_the_catalogue() {
    let now = now();
    let (wrong, fewer) = compared(&now, &listed(&read(&list_path())));
    assert!(
        wrong.is_empty(),
        "{wrong}Put the text into crates/bigjson-text/texts/ and use a strict door. For words \
         that no user reads, write `// not a text: <reason>` on the line or above it."
    );
    for note in fewer {
        println!("{note}");
    }

    // One use more in a file of the list, one fewer, and a file that is not in it.
    let (one, two) = ("f('one two');\n", "f('one two');\nf('three four');\n");
    let uses = |code: &str| {
        let name = "web/src/a.ts".to_owned();
        let found = found_in(&name, code);
        BTreeMap::from([(name, found)])
    };
    let known = listed("1 web/src/a.ts\n");
    assert_eq!(compared(&uses(one), &known), (String::new(), vec![]));
    assert_eq!(
        compared(&uses(two), &known).0,
        "web/src/a.ts: 2 uses, 1 are allowed\n"
    );
    let (wrong, fewer) = compared(&BTreeMap::new(), &known);
    assert_eq!((wrong.as_str(), fewer.len()), ("", 1));
    assert!(fewer[0].starts_with("web/src/a.ts: 0 uses, 1 are listed"));
    assert_eq!(
        compared(&uses(two), &BTreeMap::new()).0,
        "web/src/a.ts:1: the words \"one two\"\nweb/src/a.ts:2: the words \"three four\"\n"
    );
}

/// What is found in a file with this name and this code.
fn found_in(name: &str, code: &str) -> Vec<String> {
    let (_, find) = DOORS
        .iter()
        .find(|(folder, _)| name.starts_with(folder))
        .expect("a folder of ours");
    outside(&Regex::new(find).expect("a pattern"), name, code)
}

#[test]
fn each_known_way_round_is_seen() {
    let page = [
        "h('p', {}, data('Hello'));",
        "h('p', {}, told('Hello'));",
        "h('p', {}, words as never);",
        "el.textContent = 'Hello';",
        "el.textContent += 'Hello';",
        "el.append('Hello');",
        "el.append(name, 'Hello');",
        "el.setAttribute('title', 'Hello');",
        "el.ariaLabel = 'Hello';",
        "el.insertAdjacentText('beforeend', 'Hello');",
        "el.insertAdjacentHTML('beforeend', 'Hello');",
        "Object.assign(el, { title: 'Hello' });",
        "document.createTextNode('Hello');",
        "field.setCustomValidity('Hello');",
        "alert('Hello');",
        "session.tell('Hello');",
        "session.tell(name + ' saved');",
        "x.on('drop', () => tell('The file is gone'));",
        "import { h } from './dom.ts';",
        "import { toast } from '../layers.ts';",
    ];
    let program = [
        "let a = Text::data(\"Hello\");",
        "let a = Text::data(format!(\"Hello{b}\"));",
        "let a = Failure { code, message };",
        "Failure::new(code, message)",
        "#[error(\"{0} is wrong\")]",
        "#[error(\"wrong\")]",
        "let _ = writeln!(any, \"Hello there\");",
        "println!(\"Hello\");",
        "eprintln!(\"Hello\");",
        "#[arg(long, help = \"Hello\")]",
        "anyhow::bail!(\"Hello\");",
        "bail!(\"Hello\");",
        "/// Hello\n#[derive(Debug, clap::Parser)]\nstruct A {\n    a: bool,\n}",
        "#[derive(Debug, clap::Args)]\nstruct A {\n    /// Hello\n    a: bool,\n}",
        "#[derive(ValueEnum, Debug)]\nenum A {\n    /// Hello\n    A,\n}",
    ];
    let core = [
        "#[error(\"{0} is wrong\")]",
        "let a = Text::data(\"Hello\");",
        "let a = Text::data(format!(\"Hello{b}\"));",
        "let a = format!(\"Hello there {b}\");",
    ];
    let places = [
        ("web/src/new.ts", &page[..]),
        ("web/src/demo/new.ts", &page[..]),
        ("crates/bigjson/src/new.rs", &program[..]),
        ("crates/bigjson-core/src/new.rs", &core[..]),
    ];
    for (name, attacks) in places {
        for attack in attacks {
            // Behind a line, so that the place is told too.
            let found = found_in(name, &format!("\n{attack}\n"));
            let line = 1 + attack.lines().count();
            assert!(!found.is_empty(), "{name}: {attack}");
            let is_placed = (2..=line).any(|at| found[0].starts_with(&format!("{name}:{at}: ")));
            assert!(is_placed, "{attack}: {found:?}");
        }
    }
    for (name, code) in [
        (
            "web/src/new.ts",
            "import type { Text } from './text.ts'; h('p', {}, words as Text);",
        ),
        (
            "web/src/demo/queries/new.ts",
            "import type { Text } from '../../text.ts'; h('p', {}, words as Text);",
        ),
    ] {
        assert_eq!(found_in(name, code).len(), 1, "{code}");
    }
    // The strict doors, and data that goes through them, are none of these.
    for (name, code) in [
        (
            "web/src/new.ts",
            "h('p.note', { title: banners.reload }, banners.recordsAdded(1), data(name));",
        ),
        (
            "web/src/new.ts",
            "import { h, say } from './doors.ts';\nsay(line, told(error.message));",
        ),
        (
            "crates/bigjson/src/new.rs",
            "Failure::said(code, error.text()); say_problem(&terminal::PORT);",
        ),
        // Another type with this name.
        (
            "web/src/new.ts",
            "import { Text } from './values.ts'; const a = b as Text;",
        ),
        (
            "web/src/demo/queries/new.ts",
            "import { sign } from './text.ts'; const a = b as Text;",
        ),
        // Comments that clap does not show.
        (
            "crates/bigjson/src/new.rs",
            "use clap::Error;\n/// Hello\n#[derive(clap::Args)]\nstruct A {\n    a: bool,\n}\n\
             impl A {\n    /// Hello\n    fn a() {}\n}",
        ),
        (
            "crates/bigjson-core/src/new.rs",
            "#[error(\"{}\", self.text())]\nfiles::not_found(path.display())",
        ),
    ] {
        assert_eq!(found_in(name, code), [""; 0], "{code}");
    }
}

#[test]
fn words_are_told_from_code() {
    let rust = r##"
        // "a comment here"
        fn a<'a>(x: &'a str) { let q = '"'; b("two words"); warn!("a log {} line", 1); }
        #[expect(dead_code, reason = "not for users")]
        const C: &str = r#"{"a": "raw words"}"#; f("{0} is wrong"); f("code_only"); f("{a}/{b}");
        f("free of it"); // not a text: a test
        // not a text:
        f("no reason given");
        #[cfg(test)]"##;
    let words = |text, is_rust| -> Vec<String> {
        let all = strings(text, is_rust, &DEVELOPER).into_iter();
        all.map(|(_, text)| text)
            .filter(|text| is_prose(text))
            .collect()
    };
    let found = words(rust, true);
    assert_eq!(found, ["two words", "{} is wrong", "no reason given"]);
    let lifetime = "fn a(x: &'static str) { b(\"behind it\") }";
    assert_eq!(words(lifetime, true), ["behind it"]);
    // A note without a reason frees nothing, with or without a blank at its end.
    let note = "f(\"free of it\"); // not a text: a test\nf(\"no reason\"); // not a text:  \n";
    assert_eq!(words(note, true), ["no reason"]);
    let page = "import { a } from './the two words here.ts';\nconst r = x / 2 + /[\"'] a b/.exec('one two');\n\
                f(`${n === 1 ? 'was it' : g} records`, 'btn primary', \"a-b\"); throw new Error('no user here');";
    let found = words(page, false);
    assert_eq!(found, ["one two", "was it", "{} records", "btn primary"]);
    // A pattern behind a word, with signs that would begin a string.
    let page = "if (a) return /[`']/.test(b); f('one two'); c.return / 2; g(`three four`); 1 / 2";
    assert_eq!(words(page, false), ["one two", "three four"]);
    // An escape is its sign, and no word.
    let page = r"f('\u{fffd}'); f(`\ufffd`); f('one\u0020two'); f('Wait\u2026 now'); f('\nword');";
    assert_eq!(words(page, false), ["one two", "Wait… now", " word"]);
    assert_eq!(
        words(r#"f("\u{feff}"); f(b"\xef\xbb"); f("a\u{2068}{b}")"#, true),
        [""; 0]
    );
    let page = "s.on('changes files', () => tell(name + ' saved')); f({ class: 'btn primary', label: 'Two words' });";
    assert_eq!(words(page, false), [" saved", "Two words"]);
}

/// The list with the numbers of now. A number never goes up and a file never comes in,
/// but when there is no list yet.
fn lowered(
    listed: Option<&BTreeMap<String, usize>>,
    now: &BTreeMap<String, Vec<String>>,
) -> String {
    let mut out = String::new();
    for (name, uses) in now {
        let uses = uses.len();
        let uses = listed.map_or(uses, |listed| {
            uses.min(listed.get(name).copied().unwrap_or(0))
        });
        if uses > 0 {
            let _ = writeln!(out, "{uses} {name}");
        }
    }
    out
}

#[test]
fn the_list_never_grows() {
    let now = BTreeMap::from([
        ("a.rs".to_owned(), vec![String::new(); 3]),
        ("b.rs".to_owned(), vec![String::new(); 1]),
        ("new.rs".to_owned(), vec![String::new(); 2]),
    ]);
    let known = listed("2 a.rs\n4 b.rs\n5 gone.rs\n");
    assert_eq!(lowered(Some(&known), &now), "2 a.rs\n1 b.rs\n");
    assert_eq!(lowered(None, &now), "3 a.rs\n1 b.rs\n2 new.rs\n");
}

/// Writes the numbers of now, and never a higher one or a new file.
#[test]
#[ignore = "writes a file: run it with `cargo not-moved`"]
fn write_the_files_that_have_not_moved() {
    let path = list_path();
    let known = path.exists().then(|| listed(&read(&path)));
    fs::write(path, lowered(known.as_ref(), &now())).expect("a file can be written");
}
