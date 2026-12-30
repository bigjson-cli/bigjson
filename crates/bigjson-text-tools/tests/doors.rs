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
use source::{free_lines, in_markup, is_prose, strings, values, without_tests};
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
        | \b(?:data|told|tell|say)\(\s*['`]
        | \b(?:title|label|hint|placeholder|'aria-label')\s*:\s*['`]
        | \bas\ (?:Text|never|any)\b | \bmade\(
        | \bnew\ (?:Refusal|RequestError)\(\s*(?:'\w+'|[\w.]+),\s*['`]
        | \bnew\ QueryError\(\s*['`]",
    ),
];

/// They put each of their values into the page: a string among these is a door too.
const APPENDS: &str = r"\.(?:append|prepend|replaceChildren|replaceWith|before|after)\(";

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
        let free = free_lines(code);
        for one in find.find_iter(code) {
            if one.as_str() == "as Text" && !has_text {
                continue;
            }
            // A note can say that a string is no text. An old door takes any words: that is
            // for no note to change.
            let door = one.as_str();
            let is_old = door.starts_with("import") || door.starts_with("setAttribute");
            let is_string =
                !is_old && (door.ends_with(['\'', '`', '"']) || door.ends_with("format!"));
            if is_string && free[line(one.end()) - 1] {
                continue;
            }
            let words = one
                .as_str()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            found.push(format!("{name}:{}: the door {words}", line(one.start())));
        }
        let appends = Regex::new(APPENDS).expect("a pattern");
        for one in appends.find_iter(code).filter(|_| !is_rust) {
            let is_words =
                |at: &usize| code[*at..].starts_with(['\'', '"', '`']) && !free[line(*at) - 1];
            if values(code, one.end(), false).iter().any(is_words) {
                let door = one.as_str();
                found.push(format!("{name}:{}: the door {door}", line(one.start())));
            }
        }
    }
    let words = strings(code, is_rust, &DEVELOPER).into_iter();
    for (line, text) in words {
        let texts = in_markup(&text).unwrap_or_else(|| {
            let whole = is_prose(&text).then(|| (0, text.clone()));
            whole.into_iter().collect()
        });
        for (below, text) in texts {
            found.push(format!("{name}:{}: the words {text:?}", line + below));
        }
    }
    if is_rust {
        found.extend(
            help_in_comments(code)
                .into_iter()
                .map(|at| format!("{name}:{}: help in a comment", line(at))),
        );
    }
    found
}

/// Where a comment stands that clap shows: before a field or a value of a type that clap
/// makes, and before a command itself.
fn help_in_comments(code: &str) -> Vec<usize> {
    let made = Regex::new(r"#\[derive\([^)]*\b(Parser|Subcommand|Args|ValueEnum)\b[^)]*\)\]");
    let made = made.expect("a pattern");
    let mut from = 0;
    let lines: Vec<(usize, &str)> = code
        .split_inclusive('\n')
        .map(|line| {
            from += line.len();
            (from - line.len(), line.trim_end())
        })
        .collect();
    let indent = |line: &str| line.len() - line.trim_start().len();
    let is_help = |line: &str| {
        let line = line.trim_start();
        ["///", "/**", "#[doc"]
            .iter()
            .any(|sign| line.starts_with(sign))
    };
    // Comments and attributes of the type go up and down from the `derive`.
    let is_before = |line: &str| {
        let line = line.trim_start();
        ["//", "/*", "#[", ")]"]
            .iter()
            .any(|sign| line.starts_with(sign))
    };
    let mut found = Vec::new();
    for item in made.captures_iter(code) {
        let at = item.get(0).expect("the whole").start();
        let derive = lines.partition_point(|(start, _)| *start <= at) - 1;
        let edge = indent(lines[derive].1);
        let belongs = |line: &str| !line.is_empty() && (is_before(line) || indent(line) > edge);
        let above = lines[..derive].iter().rev();
        let above = above.take_while(|(_, line)| belongs(line)).count();
        let below = lines[derive..].iter();
        let head = derive + below.take_while(|(_, line)| belongs(line)).count();
        if matches!(&item[1], "Parser" | "Subcommand") {
            let own = lines[derive - above..head].iter();
            let own = own.filter(|(_, line)| indent(line) == edge && is_help(line));
            found.extend(own.map(|(start, _)| *start));
        }
        let is_open = lines
            .get(head)
            .is_some_and(|(_, line)| !line.ends_with(';'));
        let body = lines.iter().skip(head + 1).take_while(|(_, line)| {
            is_open
                && (line.is_empty() || indent(line) > edge || !line.trim_start().starts_with('}'))
        });
        let fields = body.filter(|(_, line)| is_help(line));
        found.extend(fields.map(|(start, _)| *start));
    }
    found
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
        // A font holds no words to read, and is no text.
        .filter(|path| path.extension().is_none_or(|end| end != "woff2"))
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

/// Where code of the product stands that decides something, as [`walk`] reads it.
fn sources(folder: &Path, tests: &mut Vec<PathBuf>, found: &mut Vec<(String, String)>) {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .expect("a folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    paths.sort_by_key(|path| path.is_dir());
    let files = paths.iter().filter(|path| is_code(&name_of(path)));
    let codes: Vec<(&PathBuf, String)> = files.map(|path| (path, read(path))).collect();
    for (path, code) in &codes {
        let stem = path.file_stem().expect("a name").to_string_lossy();
        tests.extend(only_tests(folder, code, &stem));
    }
    for (path, code) in codes {
        if !tests.contains(path) {
            found.push((name_of(path), code));
        }
    }
    let left_out = ["/tests", "/texts", "/protocol"];
    for path in paths.iter().filter(|path| path.is_dir()) {
        if !left_out.iter().any(|end| name_of(path).ends_with(end)) {
            sources(path, tests, found);
        }
    }
}

/// How code looks that takes a sentence apart, or compares it with one.
const READS: [(&str, &str); 2] = [
    (
        ".rs",
        r#"(?x)
        \bmessage(?:\.as_str\(\)|\.to_string\(\))?\s*\.(?:contains|r?split\w*|replacen?|starts_with|ends_with|find|strip_\w+)\(
        | \bmessage\s*[!=]=\s*"[^"]
        | \.as_str\(\)\s*\.(?:r?split\w*|replacen|find)\("#,
    ),
    (
        ".ts",
        r"(?x)
        \b(?:message|textContent|label|detail)\??\.(?:includes|split|startsWith|endsWith|match|search|indexOf)\(
        | \b(?:message|textContent|label|detail)\??\.replace(?:All)?\(\s*['`]
        | \b(?:message|textContent|label|detail)\s*[!=]==\s*['`][^'`]
        | [!=]==\s*'stdin'",
    ),
];

/// The names that a file gives to the areas of the catalogue.
fn areas_in(code: &str, is_rust: bool) -> Vec<String> {
    let pattern = |pattern: &str| Regex::new(pattern).expect("a pattern");
    if !is_rust {
        let import = pattern(r"import \* as (\w+) from '[./]*/texts/\w+\.ts'");
        return import
            .captures_iter(code)
            .map(|one| one[1].to_owned())
            .collect();
    }
    let imports = pattern(r"use bigjson_text::(?:\{([^}]*)\}|([^;{]*));");
    let names = imports.captures_iter(code).flat_map(|one| {
        let list = one.get(1).or(one.get(2)).expect("a list").as_str();
        list.split(',').collect::<Vec<_>>()
    });
    names
        .filter_map(|name| name.split_whitespace().last())
        .map(str::to_owned)
        .collect()
}

/// Each place that decides something by the words of a text.
fn reads_in(name: &str, code: &str) -> Vec<String> {
    let is_rust = name.ends_with(".rs");
    let code = without_tests(code, is_rust);
    let (_, look) = READS
        .iter()
        .find(|(end, _)| name.ends_with(end))
        .expect("Rust or TypeScript");
    let mut patterns = vec![(*look).to_owned()];
    let areas = areas_in(code, is_rust).join("|");
    if !areas.is_empty() {
        // Behind a dot stands a field with the same name, and no area.
        patterns.push(if is_rust {
            format!(r"[!=]=\s*[&*]*(?:{areas})::[A-Z]\w*|[^:\w](?:{areas})::[A-Z]\w*\s*[!=]=[^>]")
        } else {
            format!(r"[!=]==\s*(?:{areas})\.\w+|(?:^|[^.\w])(?:{areas})\.\w+\s*[!=]==|\bcase\s+(?:{areas})\.\w+")
        });
    }
    let mut found = Vec::new();
    for pattern in patterns {
        for one in Regex::new(&pattern).expect("a pattern").find_iter(code) {
            let line = code[..one.start()].matches('\n').count() + 1;
            found.push(format!("{name}:{line}: {}", one.as_str().trim()));
        }
    }
    found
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
        "{wrong}Put the text into crates/bigjson-text/texts/ and use a strict door. For a \
         string that no user reads, write `// not a text: <reason>` behind it, or alone on \
         the line above its statement. An old door itself has no note: take the strict one."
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

/// Words change. So nothing is decided by them: the code of an error says which one it is, and
/// a value stands beside its text.
#[test]
fn no_code_reads_a_sentence() {
    let mut codes = Vec::new();
    for (folder, _) in DOORS {
        sources(&repository().join(folder), &mut Vec::new(), &mut codes);
    }
    assert!(codes.len() > 200, "{}", codes.len());
    let found: Vec<String> = codes
        .iter()
        .flat_map(|(name, code)| reads_in(name, code))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The places that there were, and others of their kind.
#[test]
fn each_way_to_read_a_sentence_is_seen() {
    let page = "import * as texts from './texts/a.ts';\n";
    let area = "use bigjson_text::{Text, files as files_texts, sessions};\n";
    for (name, code) in [
        (
            "a.ts",
            "if (error.message.includes(' cannot be saved: ')) go();",
        ),
        ("a.ts", "const [first] = message.split('. ');"),
        (
            "a.ts",
            "const said = error.message.replace('The session', name);",
        ),
        ("a.ts", "if (message === 'No space') go();"),
        (
            "a.ts",
            "all.find(({ label }) => label === texts.startFromFields);",
        ),
        ("a.ts", "return texts.badPattern !== message;"),
        ("a.ts", "names.filter((name) => name === 'stdin');"),
        ("a.ts", "switch (said) { case texts.gone: go(); }"),
        ("a.rs", "failure.message.replacen(begins, name, 1)"),
        ("a.rs", "if failure.message.contains(\"No space\") {}"),
        ("a.rs", "let first = alone.as_str().split_once(\". \");"),
        ("a.rs", "if message == \"No space\" {}"),
        ("a.rs", "if text == files_texts::GONE {}"),
        ("a.rs", "if *text != &sessions::GONE {}"),
        ("a.rs", "if sessions::GONE == text {}"),
    ] {
        let code = format!("{}{code}", if name == "a.ts" { page } else { area });
        assert_eq!(reads_in(name, &code).len(), 1, "{code}");
    }
    for (name, code) in [
        ("a.ts", "if (error.code === 'unsaved') say(texts.gone);"),
        ("a.ts", "if (message === '' || message === null) go();"),
        ("a.ts", "if (file.texts.length === 0) go();"),
        ("a.ts", "const line = error.message.replace(/\\s+/g, ' ');"),
        (
            "a.rs",
            "if failure.code == ErrorCode::Unsaved { say(&sessions::GONE) }",
        ),
        ("a.rs", "match code { Code::A => sessions::GONE.clone() }"),
    ] {
        let code = format!("{}{code}", if name == "a.ts" { page } else { area });
        assert_eq!(reads_in(name, &code), [""; 0], "{code}");
    }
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
fn markup_gives_one_use_for_each_text() {
    let code = "const MARKUP = `\n<header>\n  <button title=\"Add a file\" aria-label='Add'>Open… <kbd></kbd></button>\n\
                \n  <p>\n    The disk\n    is full.</p>\n</header>`;\n";
    let found = found_in("web/src/new.ts", code);
    let place = |line: usize, text: &str| format!("web/src/new.ts:{line}: the words {text:?}");
    assert_eq!(
        found,
        [
            place(3, "Add a file"),
            place(3, "Add"),
            place(3, "Open…"),
            place(6, "The disk\n    is full."),
        ]
    );
    // One more in a file of the list raises its number.
    let more = code.replace("</header>", "<button>Discard all</button></header>");
    assert_eq!(found_in("web/src/new.ts", &more).len(), found.len() + 1);
}

#[test]
fn a_note_frees_a_string_and_no_old_door() {
    let note = "// not a text: a test";
    for (name, code) in [
        (
            "web/src/new.ts",
            format!("h('p', {{}}, data('$line')); {note}"),
        ),
        (
            "web/src/new.ts",
            format!("{note}\nh('p', {{}}, data(`${{a}}/${{b}}`));"),
        ),
        ("web/src/new.ts", format!("{note}\nf({{ title: 'x-1' }});")),
        ("web/src/new.ts", format!("{note}\nel.append('$line');")),
        // Where Biome puts a long one.
        (
            "web/src/new.ts",
            format!("{note}\nconst a = document.querySelector(\n  'input, textarea, select',\n);"),
        ),
        (
            "web/src/new.ts",
            format!("{note}\nel.append(\n  h('p', {{}}),\n  '$line',\n);"),
        ),
        (
            "crates/bigjson/src/new.rs",
            format!("{note}\nText::data(format!(\"{{a}}/{{b}}\"));"),
        ),
        // An attribute, and a reason of two lines.
        (
            "crates/bigjson/src/new.rs",
            format!(
                "{note}\n// that goes on\n#[cfg(\n    unix\n)]\nconst A: &str = \"two words\";"
            ),
        ),
    ] {
        assert_eq!(found_in(name, &code), [""; 0], "{code}");
        let without = code.replace(note, "//");
        assert_eq!(found_in(name, &without).len(), 1, "{without}");
    }
    for (name, code) in [
        (
            "web/src/new.ts",
            format!("import {{ h }} from './dom.ts'; {note}"),
        ),
        (
            "web/src/new.ts",
            format!("h('p', {{}}, words as never); {note}"),
        ),
        ("web/src/new.ts", format!("el.textContent = words; {note}")),
        (
            "web/src/new.ts",
            format!("el.setAttribute('title', words); {note}"),
        ),
        (
            "crates/bigjson/src/new.rs",
            format!("println!(\"Hello\"); {note}"),
        ),
        (
            "crates/bigjson/src/new.rs",
            format!("anyhow::bail!(reason); {note}"),
        ),
        (
            "crates/bigjson/src/new.rs",
            format!("Failure::new(code, words); {note}"),
        ),
        // It ends with the statement, and does not go into a block.
        (
            "web/src/new.ts",
            format!("{note}\nf('one two');\nf('three four');"),
        ),
        (
            "web/src/new.ts",
            format!("{note}\nfunction a() {{\n  f('one two');\n}}"),
        ),
        ("web/src/new.ts", format!("f(1); {note}\nf('one two');")),
        (
            "web/src/new.ts",
            format!("{note}\nf(\n  () => {{\n    g('one two');\n  }},\n);"),
        ),
    ] {
        assert_eq!(found_in(name, &code).len(), 1, "{code}");
    }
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
        "el.append(h('p', {}), 'Hello');",
        "el.append(\n  'Hello',\n);",
        "el.replaceWith(`Hello`);",
        "throw new RequestError('no_space', 'Hello');",
        "throw new Refusal(code, `Hello`);",
        "throw new QueryError('Hello', span);",
        "f('Pick a file');",
        "f('a file');",
        "f('one\\u00a0two');",
        "el.innerHTML = MARKUP;",
        "const a = `<button class=\"btn\">Hello</button>`;",
        "const a = `<button title=\"Hello\"></button>`;",
        "const a = '<input placeholder=\"Hello\">';",
        "const a = `Hello<br>`;",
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
        "/// Hello\n//\n// More.\n#[derive(clap::Parser)]\nstruct A {\n    a: bool,\n}",
        "/// Hello\n#[command(\n    version\n)]\n#[derive(clap::Parser)]\nstruct A;",
        "#[derive(clap::Parser)]\n/// Hello\nstruct A;",
        "mod a {\n    #[derive(clap::Args)]\n    struct A {\n        /// Hello\n        a: bool,\n    }\n}",
        "#[derive(clap::Args)]\nstruct A {\n    #[doc = \"Hello\"]\n    a: bool,\n}",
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
        // The right way in the demo: a code, and a message of the catalogue.
        (
            "web/src/demo/new.ts",
            "throw new RequestError('no_space', saving.noSpace(name));\n\
             throw new Refusal('exists', files.exists(name));\nthrow new QueryError(queries.empty, span);",
        ),
        (
            "web/src/new.ts",
            "el.append(h('p', {}, files.gone), icon('close'));",
        ),
        // Markup without words, and a comparison.
        (
            "web/src/new.ts",
            "const a = `<p class=\"two words\" title=\"${b}\">${c}&nbsp;</p><!-- not here -->`; f('a<b');",
        ),
        // Behind the type that clap makes stands another one.
        (
            "crates/bigjson/src/new.rs",
            "#[derive(clap::Args)]\nstruct A {\n    a: bool,\n}\nstruct B {\n    /// Hello\n    b: bool,\n}",
        ),
        (
            "crates/bigjson/src/new.rs",
            "#[derive(clap::Args)]\nstruct A;\nstruct B {\n    /// Hello\n    b: bool,\n}",
        ),
        (
            "crates/bigjson/src/new.rs",
            "mod a {\n    #[derive(clap::Args)]\n    struct A {\n        a: bool,\n    }\n    struct B {\n        /// Hello\n        b: bool,\n    }\n}",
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
