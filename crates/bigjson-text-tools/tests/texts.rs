//! `src/areas/` and `web/src/texts/` are written from `texts/` by `cargo texts`. The tests
//! here fail when they are out of date.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use support::{
    Catalogue, Message, Part, Unit, catalogue, catalogue_of, is_name, parts, read, repository, root,
};

const NOTE: &str = "// Written from crates/bigjson-text/texts/. Do not edit.\n\
                    // To write it again: cargo texts\n";

/// What the types of places are in both languages, and how they are written.
fn place(
    units: &BTreeMap<String, Unit>,
    name: &str,
    of: &str,
) -> Result<[(String, String); 2], String> {
    let ts = camel(name);
    let pair = |rust: &str, value: String, page: &str, shown: String| {
        [(rust.to_owned(), value), (page.to_owned(), shown)]
    };
    let number = |rust: &str, page: &str| {
        let value = format!("format::{of}({name})");
        pair(rust, value, "number", format!("{page}({ts})"))
    };
    Ok(match of {
        "data" | "system" => pair("impl Display", name.to_owned(), "string", ts),
        "apart" => {
            let value = format!("format!(\"\\u{{2068}}{{{name}}}\\u{{2069}}\")");
            let shown = format!("`\\u2068${{{ts}}}\\u2069`");
            pair("impl Display", value, "string", shown)
        }
        "text" => pair("&Text", name.to_owned(), "Text", ts),
        "plain" => pair("u64", name.to_owned(), "number", ts),
        "number" => number("u64", "formatCount"),
        "bytes" => number("u64", "formatBytes"),
        "seconds" => number("u64", "formatSeconds"),
        "percent" => number("f64", "formatPercent"),
        "percent0" | "percent2" => {
            let digits = &of["percent".len()..];
            let shown = format!("formatPercent({ts}, {digits})");
            pair("f64", format!("format::{of}({name})"), "number", shown)
        }
        unit => {
            let Unit { one, other } = units
                .get(unit)
                .ok_or_else(|| format!("{name}: no unit and no type `{unit}`"))?;
            let value = format!("format::counted({name}, {one:?}, {other:?})");
            pair(
                "u64",
                value,
                "number",
                format!("plural({ts}, '{one}', '{other}')"),
            )
        }
    })
}

/// The place that decides between `one` and `other`: the first that is a whole number.
fn chooser(message: &Message, places: &[(String, String)]) -> Result<String, String> {
    let others = [
        "data", "system", "apart", "text", "percent", "percent0", "percent2",
    ];
    let found = places.iter().find(|(_, of)| !others.contains(&of.as_str()));
    found
        .map(|(name, _)| name.clone())
        .ok_or_else(|| format!("{}: two forms and no whole number", message.id()))
}

fn camel(name: &str) -> String {
    let mut parts = name.split('_');
    let mut whole = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        whole.extend(part.chars().take(1).map(|first| first.to_ascii_uppercase()));
        whole.push_str(part.get(1..).unwrap_or_default());
    }
    whole
}

/// The words of a message in a comment, which `*/` would end.
fn comment(message: &Message) -> String {
    message.written.join(" | ").replace("*/", "* /")
}

fn rust_form(form: &[Part]) -> String {
    let mut pattern = String::new();
    for part in form {
        match part {
            Part::Words(words) => pattern.push_str(&words.replace('{', "{{").replace('}', "}}")),
            Part::Place(name, _) => {
                let _ = write!(pattern, "{{{name}}}");
            }
        }
    }
    format!("Text::made(format!({pattern:?}))")
}

fn typescript_form(form: &[Part], shown: &BTreeMap<String, String>) -> String {
    let mut pattern = String::new();
    for part in form {
        match part {
            Part::Words(words) => {
                let words = words.replace('\\', "\\\\").replace('`', "\\`");
                pattern.push_str(&words.replace("${", "\\${"));
            }
            Part::Place(name, _) => {
                let _ = write!(pattern, "${{{}}}", shown[name]);
            }
        }
    }
    format!("made(`{pattern}`)")
}

fn rust(catalogue: &Catalogue, messages: &[&Message]) -> Result<String, String> {
    let mut out =
        format!("{NOTE}\n#![allow(unused_imports, reason = \"an area can do without\")]\n");
    out.push_str("#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = \"generated\")]\n\n");
    out.push_str("use std::fmt::Display;\n\nuse crate::{Text, format};\n");
    for message in messages {
        let places = message.places();
        let _ = write!(out, "\n/// {}: {}\n", message.kind, comment(message));
        if places.is_empty() {
            let [Part::Words(words)] = &message.forms[0][..] else {
                return Err(format!("{}: no words", message.id()));
            };
            let name = message.name.to_uppercase();
            let _ = writeln!(out, "pub static {name}: Text = Text::fixed({words:?});");
            continue;
        }
        let mut arguments = Vec::new();
        let mut lets = String::new();
        for (name, of) in &places {
            let [(rust, value), _] = place(&catalogue.units, name, of)?;
            arguments.push(format!("{name}: {rust}"));
            if value != *name {
                let _ = write!(lets, "let {name} = {value}; ");
            }
        }
        let body = match &message.forms[..] {
            [one, other] => {
                let by = chooser(message, &places)?;
                let (one, other) = (rust_form(one), rust_form(other));
                lets.insert_str(0, &format!("let is_one = {by} == 1; "));
                format!("{lets}if is_one {{ {one} }} else {{ {other} }}")
            }
            forms => format!("{lets}{}", rust_form(&forms[0])),
        };
        let (name, arguments) = (&message.name, arguments.join(", "));
        let _ = writeln!(out, "pub fn {name}({arguments}) -> Text {{ {body} }}");
    }
    Ok(out)
}

fn typescript(catalogue: &Catalogue, messages: &[&Message]) -> Result<String, String> {
    let mut body = String::new();
    for message in messages {
        let places = message.places();
        let name = camel(&message.name);
        let _ = write!(body, "\n/** {}: {} */\n", message.kind, comment(message));
        let mut shown = BTreeMap::new();
        let mut arguments = Vec::new();
        for (name, of) in &places {
            let [_, (page, value)] = place(&catalogue.units, name, of)?;
            arguments.push(format!("{}: {page}", camel(name)));
            shown.insert(name.clone(), value);
        }
        let forms: Vec<String> = message
            .forms
            .iter()
            .map(|form| typescript_form(form, &shown))
            .collect();
        let made = match &forms[..] {
            [one, other] => {
                let by = camel(&chooser(message, &places)?);
                format!("{by} === 1 ? {one} : {other}")
            }
            forms => forms[0].clone(),
        };
        let _ = if places.is_empty() {
            writeln!(body, "export const {name}: Text = /* @__PURE__ */ {made};")
        } else {
            let arguments = arguments.join(", ");
            writeln!(body, "export const {name} = ({arguments}): Text => {made};")
        };
    }
    let formats = [
        "formatBytes",
        "formatCount",
        "formatPercent",
        "formatSeconds",
        "plural",
    ];
    let used: Vec<&str> = formats
        .into_iter()
        .filter(|format| body.contains(&format!("{format}(")))
        .collect();
    let mut out = format!("{NOTE}\n");
    if !used.is_empty() {
        let _ = writeln!(out, "import {{ {} }} from '../format.ts';", used.join(", "));
    }
    out.push_str("import { made, type Text } from '../text.ts';\n");
    Ok(out + &body)
}

/// The area `launcher` is for the npm launcher alone, which has no build step and no
/// dependency: a file beside it that Node reads as it is.
fn javascript(messages: &[&Message]) -> Result<String, String> {
    let mut out = format!("{NOTE}\n\"use strict\";\n");
    for message in messages {
        let [form] = &message.forms[..] else {
            return Err(format!("{}: only one form can stand here", message.id()));
        };
        let mut shown = BTreeMap::new();
        let mut arguments = Vec::new();
        for (name, of) in message.places() {
            if !["data", "system"].contains(&of.as_str()) {
                return Err(format!("{}: only words can stand here", message.id()));
            }
            arguments.push(camel(&name));
            shown.insert(name.clone(), camel(&name));
        }
        let form = typescript_form(form, &shown);
        let form = form.trim_start_matches("made(").trim_end_matches(')');
        let (name, arguments) = (camel(&message.name), arguments.join(", "));
        let _ = write!(out, "\n// {}: {}\n", message.kind, comment(message));
        let _ = writeln!(out, "exports.{name} = ({arguments}) => {form};");
    }
    Ok(out)
}

/// Each file that is written: where it is, and what is in it.
fn wanted(catalogue: &Catalogue) -> Result<BTreeMap<PathBuf, String>, String> {
    let mut areas: BTreeMap<&str, Vec<&Message>> = BTreeMap::new();
    for message in &catalogue.messages {
        areas.entry(&message.area).or_default().push(message);
    }
    let mut files = BTreeMap::new();
    let mut list = format!("{NOTE}\n");
    for (area, messages) in &areas {
        if *area == "launcher" {
            let path = repository().join("npm/launcher/bin/texts.js");
            files.insert(path, javascript(messages)?);
            continue;
        }
        let _ = writeln!(list, "pub mod {area};");
        files.insert(
            folders()[0].join(format!("{area}.rs")),
            rust(catalogue, messages)?,
        );
        files.insert(
            folders()[1].join(format!("{area}.ts")),
            typescript(catalogue, messages)?,
        );
    }
    files.insert(root().join("src/areas.rs"), list);
    Ok(files)
}

/// What is to be written for the catalogue of the product.
fn wanted_now() -> BTreeMap<PathBuf, String> {
    wanted(&catalogue()).unwrap_or_else(|problem| panic!("{problem}"))
}

fn folders() -> [PathBuf; 2] {
    [root().join("src/areas"), repository().join("web/src/texts")]
}

fn present(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .map(|entries| {
            entries
                .map(|entry| entry.expect("an entry").path())
                .collect()
        })
        .unwrap_or_default()
}

/// The files that do not hold what is wanted, and those that nothing asks for.
fn stale<'a>(
    wanted: &'a BTreeMap<PathBuf, String>,
    there: &'a BTreeMap<PathBuf, String>,
) -> BTreeSet<&'a PathBuf> {
    wanted
        .keys()
        .chain(there.keys())
        .filter(|path| wanted.get(*path) != there.get(*path))
        .collect()
}

#[test]
fn the_written_texts_are_up_to_date() {
    let wanted_now = wanted_now();
    let mut paths: Vec<PathBuf> = wanted_now.keys().cloned().collect();
    paths.extend(folders().iter().flat_map(|folder| present(folder)));
    let there: BTreeMap<PathBuf, String> = paths
        .into_iter()
        .filter(|path| path.exists())
        .map(|path| (path.clone(), read(&path)))
        .collect();
    let stale_now = stale(&wanted_now, &there);
    assert!(
        stale_now.is_empty(),
        "out of date: {stale_now:?}. Run `cargo texts` and commit the result"
    );

    // Another word is seen on both sides, and so is a file of an area that is gone.
    let made = |text: &str| wanted(&small(text)).expect("the files");
    let (before, mut after) = (
        made("[a]\nkind = 'hint'\ntext = 'One'"),
        made("[a]\nkind = 'hint'\ntext = 'Two'"),
    );
    let both = folders().map(|folder| folder.join("made"));
    let both = [both[0].with_extension("rs"), both[1].with_extension("ts")];
    assert!(stale(&before, &before).is_empty());
    assert_eq!(stale(&before, &after), both.iter().collect());
    after.clone_from(&before);
    let gone = folders()[0].join("gone.rs");
    after.insert(gone.clone(), String::new());
    assert_eq!(stale(&before, &after), BTreeSet::from([&gone]));
}

#[test]
#[ignore = "writes files: run it with `cargo texts`"]
fn write_the_texts() {
    let wanted = wanted_now();
    for folder in folders() {
        fs::create_dir_all(&folder).expect("the folder can be made");
        for path in present(&folder) {
            if !wanted.contains_key(&path) {
                fs::remove_file(path).expect("an old file can be removed");
            }
        }
    }
    for (path, text) in &wanted {
        fs::write(path, text).expect("a file can be written");
    }
}

/// What is wrong with the codes of a catalogue. `known` is the line of the protocol.
fn wrong_codes(catalogue: &Catalogue, known: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for message in &catalogue.messages {
        let Some(code) = &message.code else { continue };
        if message.kind != "error" {
            wrong.push(format!("{}: only an error has a code", message.id()));
        }
        if !known.contains(&format!("\"{code}\"")) {
            wrong.push(format!("{}: no code `{code}`", message.id()));
        }
    }
    wrong
}

/// `code` names a code of the protocol, as the page knows it.
#[test]
fn every_code_is_one_of_the_protocol() {
    let protocol = read(&repository().join("web/src/protocol/index.ts"));
    let known = protocol
        .lines()
        .find(|line| line.starts_with("export type ErrorCode"))
        .expect("the codes of the protocol");
    let none: [String; 0] = [];
    assert_eq!(wrong_codes(&catalogue(), known), none);

    let of = |kind: &str, code: &str| {
        let text = format!("[a]\nkind = '{kind}'\ncode = '{code}'\ntext = 'One'");
        wrong_codes(&small(&text), known)
    };
    assert_eq!(of("error", "not_found"), none);
    assert_eq!(of("error", "not_foun"), ["made.a: no code `not_foun`"]);
    assert_eq!(
        of("hint", "not_found"),
        ["made.a: only an error has a code"]
    );
}

/// A catalogue of one area, `made`, with two units.
fn small(messages: &str) -> Catalogue {
    try_small(messages).unwrap_or_else(|problem| panic!("{problem}"))
}

fn try_small(messages: &str) -> Result<Catalogue, String> {
    let units = "record = { one = 'record', other = 'records' }\n\
                 match = { one = 'match', other = 'matches' }";
    catalogue_of([("units", units), ("made", messages)])
}

/// Why a catalogue is refused, by its reader or by the generator.
fn refusal(messages: &str) -> String {
    let made = try_small(messages).and_then(|catalogue| wanted(&catalogue));
    made.expect_err("it is refused")
}

/// What is written for `made`, as Rust and as TypeScript.
fn both(messages: &str) -> [String; 2] {
    let files = wanted(&small(messages)).expect("the files");
    let [rust, page] = folders();
    [rust.join("made.rs"), page.join("made.ts")].map(|path| files[&path].clone())
}

/// Compiles the crate of the texts with this area in the place of all others, runs
/// `prints` in it and gives the lines that it wrote.
fn run_rust(name: &str, area: &str, prints: &str) -> Vec<String> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(folder.join("areas")).expect("a folder");
    let whole = read(&root().join("src/lib.rs")) + "\nfn main() {\n" + prints + "\n}\n";
    for (file, text) in [
        ("main.rs", whole.as_str()),
        ("format.rs", &read(&root().join("src/format.rs"))),
        ("areas.rs", "pub mod made;\n"),
        ("areas/made.rs", area),
    ] {
        fs::write(folder.join(file), text).expect("a file can be written");
    }
    let program = folder.join(format!("made{}", std::env::consts::EXE_SUFFIX));
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let compiled = Command::new(rustc)
        .args(["--edition", "2024", "--cap-lints", "allow", "-o"])
        .arg(&program)
        .arg(folder.join("main.rs"))
        .output()
        .expect("rustc runs");
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(program).output().expect("the program runs");
    assert!(ran.status.success());
    let printed = String::from_utf8(ran.stdout).expect("text");
    printed.lines().map(str::to_owned).collect()
}

#[test]
fn parts_are_read() {
    let words = |text: &str| Part::Words(text.to_owned());
    let place = |name: &str, of: &str| Part::Place(name.to_owned(), of.to_owned());
    assert_eq!(
        parts("a {x} b"),
        Ok(vec![words("a "), place("x", "data"), words(" b")])
    );
    assert_eq!(parts("{x:bytes}"), Ok(vec![place("x", "bytes")]));
    assert_eq!(parts("{{x}}"), Ok(vec![words("{x}")]));
    assert_eq!(parts(""), Ok(vec![]));
    for (text, says) in [
        ("{", "Write it twice"),
        ("a } b", "Write it twice"),
        ("{A}", "Write {{ for a brace"),
        ("{x:}", "Write {{ for a brace"),
        ("{}", "Write {{ for a brace"),
    ] {
        let problem = parts(text).expect_err(text);
        assert!(problem.contains(says), "{text}: {problem}");
    }
}

#[test]
fn kept_words_are_no_names() {
    let names = [
        "delete", "use", "switch", "function", "made", "plural", "a_b", "A", "1a",
    ];
    let good: Vec<&str> = names.into_iter().filter(|name| is_name(name)).collect();
    assert_eq!(good, ["a_b"]);
    let refused = refusal("[delete]\nkind = 'action'\ntext = 'Delete'");
    assert_eq!(refused, "made.delete: this name cannot be used");
    let refused = refusal("[a]\nkind = 'action'\ntext = '{new}'");
    assert!(
        refused.starts_with("made.a: {new} is no place"),
        "{refused}"
    );
}

#[test]
fn a_unit_can_have_a_kept_name() {
    let [rust, page] = both("[found]\nkind = 'status'\ntext = '{n:match}'");
    let prints = "println!(\"{}\", made::found(1)); println!(\"{}\", made::found(62));";
    assert_eq!(run_rust("kept", &rust, prints), ["1 match", "62 matches"]);
    // What `plural` makes of it is held in web/test/texts-values.test.ts.
    let line =
        "export const found = (n: number): Text => made(`${plural(n, 'match', 'matches')}`);";
    assert!(page.contains(line), "{page}");
}

#[test]
fn a_name_has_one_type() {
    let refused = refusal("[a]\nkind = 'status'\ntext = '{n:record} of {n:plain}'");
    assert_eq!(refused, "made.a: `n` is a `record` and a `plain`");
    let refused = refusal("[a]\nkind = 'status'\none = '{n:record}'\nother = '{n:match}'");
    assert_eq!(refused, "made.a: `n` is a `record` and a `match`");
    let refused = refusal("[a]\nkind = 'status'\ntext = '{n:recrod}'");
    assert_eq!(refused, "n: no unit and no type `recrod`");
}

#[test]
fn the_launcher_gets_a_file_of_its_own() {
    let of = |text: &str| {
        let text = format!("[a]\nkind = 'error'\ntext = '{text}'");
        let catalogue = catalogue_of([("launcher", text.as_str())]).expect("the catalogue");
        wanted(&catalogue)
    };
    let files = of("There is no program for {system}").expect("the files");
    let path = repository().join("npm/launcher/bin/texts.js");
    let list = root().join("src/areas.rs");
    assert_eq!(files.keys().collect::<Vec<_>>(), [&list, &path]);
    assert!(!files[&list].contains("launcher"));
    let line = "exports.a = (system) => `There is no program for ${system}`;";
    assert!(files[&path].contains(line), "{}", files[&path]);
    let refused = of("{n:record}").expect_err("only words");
    assert_eq!(refused, "launcher.a: only words can stand here");
}

#[test]
fn an_unseen_character_is_refused() {
    for sign in ["\\u202e", "\\u2068", "\\n", "\\u0007"] {
        let refused = refusal(&format!("[a]\nkind = 'hint'\ntext = \"a{sign}b\""));
        assert!(refused.contains("{name:apart}"), "{sign}: {refused}");
    }
}

#[test]
fn a_comment_does_not_end_early() {
    let [rust, page] = both("[a]\nkind = 'hint'\ntext = 'Files in a/*/b'");
    assert!(page.contains("/** hint: Files in a/* /b */"), "{page}");
    assert!(page.contains("made(`Files in a/*/b`)"), "{page}");
    assert!(rust.contains("Text::fixed(\"Files in a/*/b\")"), "{rust}");
}

#[test]
fn two_forms_need_a_whole_number() {
    let of =
        |one: &str, other: &str| format!("[a]\nkind = 'status'\none = '{one}'\nother = '{other}'");
    for place in ["{name}", "{share:percent}"] {
        let refused = refusal(&of(place, place));
        assert_eq!(refused, "made.a: two forms and no whole number");
    }
    let form = "{share:percent} of {n:record}";
    let [rust, page] = both(&of(&format!("{form} fits"), &format!("{form} fit")));
    assert!(page.contains("=> n === 1 ? made("), "{page}");
    let prints = "println!(\"{}\", made::a(0.5, 1)); println!(\"{}\", made::a(1.0, 2));";
    assert_eq!(
        run_rust("forms", &rust, prints),
        ["50% of 1 record fits", "100% of 2 records fit"]
    );
}

/// Every type of a place compiles, and what stands in a text stays as it is.
#[test]
fn every_type_of_a_place_can_be_shown() {
    let text = r#"[all]
kind = "status"
text = '"{{" {a} {b:apart} {c:text} {d:plain} {e:number} {f:bytes} {g:seconds} {h:percent0} {i:percent2} {j:system} \'
"#;
    let [rust, page] = both(text);
    let prints = r#"println!("{}", made::all("a", "b", &Text::data("c"), 1_000, 1_000, 1_000, 1_000, 0.5, 0.123, "j"));"#;
    assert_eq!(
        run_rust("types", &rust, prints),
        ["\"{\" a \u{2068}b\u{2069} c 1000 1,000 1.0 KB 1.0 s 50% 12.3% j \\"]
    );
    let shown = r#"`"{" ${a} ${`\u2068${b}\u2069`} ${c} ${d} ${formatCount(e)} ${formatBytes(f)} ${formatSeconds(g)} ${formatPercent(h, 0)} ${formatPercent(i, 2)} ${j} \\`"#;
    assert!(page.contains(shown), "{page}");
}
