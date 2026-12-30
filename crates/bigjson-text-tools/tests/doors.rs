//! Every text of the product stands in the catalogue, and goes through a door that takes a
//! `Text` and nothing else. The compiler holds the doors. The tests here look for the ways round
//! them, and for messages that nobody needs.

#[path = "support/source.rs"]
mod source;
mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use source::{
    free_lines, in_markup, is_prose, strings, strings_of_call, without_comments, without_tests,
};
use support::{Catalogue, Message, Part, catalogue, catalogue_of, read, repository};

/// Where to look, and what a way round the strict doors looks like there.
const DOORS: [(&str, &str); 3] = [
    (
        "crates/bigjson/src",
        r#"\bio::std(?:err|out)\(|\be?print(?:ln)?!\(|\b(?:anyhow::)?(?:bail|anyhow|ensure)!|\bhelp = "|#\[error\(\s*"[^"]*[A-Za-z]{2}[^"{}]*""#,
    ),
    (
        "crates/bigjson-core/src",
        r#"#\[error\(\s*"[^"]*[A-Za-z]{2}[^"{}]*""#,
    ),
    (
        "web/src",
        r"(?x)
        \.(?:textContent|innerText|innerHTML|outerHTML|title|placeholder|alt|aria[A-Z]\w+)\ \+?=\x20
        | \bsetAttribute\(\s*'(?:title|placeholder|alt|aria-(?:label|description|valuetext|roledescription))'
        | \b(?:insertAdjacent(?:Text|HTML)|createTextNode|setCustomValidity|alert|confirm|prompt)\(
        | \b(?:tell|say)\(\s*['`]
        | \b(?:title|label|hint|placeholder|'aria-label')\s*:\s*['`]
        | \bas\ (?:Text|never|any)\b | \bmade\(
        | \bnew\ (?:Refusal|RequestError)\(\s*(?:'\w+'|[\w.]+),\s*['`]
        | \bnew\ QueryError\(\s*['`]",
    ),
];

/// They put each of their values into the page: a string among these is a door too.
const APPENDS: &str = r"\.(?:append|prepend|replaceChildren|replaceWith|before|after)\(";

/// The lines that make a door, or print what is no sentence: the file, the line, and why it
/// is no way round. Each stands in its file once.
const THE_DOORS: [(&str, &str, &str); 18] = [
    // The program.
    (
        "crates/bigjson/src/server/program.rs",
        r#"let _ = writeln!(io::stderr(), "{}", printable(text.as_str()));"#,
        "the door to the terminal",
    ),
    (
        "crates/bigjson/src/server/program.rs",
        r#"let _ = writeln!(io::stdout(), "{}", terminal::open_the_link(url));"#,
        "prints one message of the catalogue",
    ),
    (
        "crates/bigjson/src/server/program.rs",
        "let mut out = io::stdout().lock(); // the sessions, one on a line",
        "prints names, sizes and times",
    ),
    (
        "crates/bigjson/src/server/program.rs",
        "let mut out = io::stdout().lock(); // the links",
        "prints addresses, and one message of the catalogue",
    ),
    (
        "crates/bigjson/src/server/program.rs",
        ".with_ansi(io::stderr().is_terminal());",
        "asks and prints nothing",
    ),
    (
        "crates/bigjson/src/export/command.rs",
        "let is_apart = options.out.is_some() || !io::stdout().is_terminal();",
        "asks and prints nothing",
    ),
    (
        "crates/bigjson/src/export/command.rs",
        "is_on: is_apart && io::stderr().is_terminal(),",
        "asks and prints nothing",
    ),
    (
        "crates/bigjson/src/export/command.rs",
        "let mut errors = io::stderr();",
        "prints `exporting::progress` over the line before",
    ),
    (
        "crates/bigjson/src/export/command.rs",
        r#"let _ = write!(io::stderr(), "\r{:14}\r", "");"#,
        "prints blanks over that line",
    ),
    (
        "crates/bigjson/src/export/command.rs",
        "let stdout = io::stdout().as_fd().try_clone_to_owned().map(File::from);",
        "asks and prints nothing",
    ),
    (
        "crates/bigjson/src/export/command.rs",
        "stdout = io::stdout().lock();",
        "writes the export itself",
    ),
    // The page.
    (
        "web/src/dom.ts",
        "element.textContent = text;",
        "the door `say`",
    ),
    (
        "web/src/dom.ts",
        "const [before = '', after = ''] = sentence(PLACE).split(PLACE) as Text[];",
        "both sides of a message",
    ),
    (
        "web/src/layout.ts",
        "template.innerHTML = MARKUP;",
        "the words of the markup are looked at as all others",
    ),
    (
        "web/src/text.ts",
        "export const made = (words: string): Text => words as Text;",
        "for the written texts alone",
    ),
    (
        "web/src/text.ts",
        "export const data = (value: string): Text => value as Text;",
        "`data_is_no_text` looks at each use",
    ),
    (
        "web/src/text.ts",
        "export const joined = (parts: readonly Text[], sign: '' | ' · ' | ', '): Text => parts.join(sign) as Text;",
        "takes texts and gives one",
    ),
    (
        "web/src/text.ts",
        "export const told = (message: string): Text => message as Text;",
        "`data_is_no_text` looks at each use",
    ),
];

/// The calls that make a text out of a value.
const FROM_DATA: [(&str, &str); 2] = [
    (".rs", r"\bText::data\("),
    (".ts", r"(?:^|[^.#\w])(?:data|told)\("),
];

/// Another name for one of them, under which its uses would not be seen.
const RENAMED: [(&str, &str); 2] = [
    (
        ".rs",
        r"\buse bigjson_text::[^;]*\bText as \w+|\btype \w+ = (?:bigjson_text::)?Text;|=\s*(?:bigjson_text::)?Text::data\s*;",
    ),
    (
        ".ts",
        r"(?x)
        \b(?:im|ex)port\ \*(?:\ as\ \w+)?\ from\ '[./]*/text\.ts'
        | \b(?:im|ex)port\ \{[^}]*\b(?:(?:data|told)\ as\ \w+|made\b)[^}]*\}\ from\ '[./]*/text\.ts'
        | \bimport\('[./]*/text\.ts'\)",
    ),
];

/// The same in a file that has the two of `text.ts`: elsewhere it is a variable of its own.
const KEPT: &str = r"=\s*(?:data|told)\s*;";

/// Words that go to one of them without a call that names them: `['Saved'].map(data)`.
const HANDED: [(&str, &str); 2] = [
    (
        ".rs",
        r#"(?x)
        (?:\b(?:Some|Ok|Err)\(\s*&?"[^"]*"\s*\) | (?:^|[^\w\])])\[[^\[\]]*"[^\[\]]*\])
        \s*(?:\.\s*(?:iter|into_iter)\(\)\s*)?\.\s*map(?:_err)?\(\s*(?:bigjson_text::)?Text::data\s*\)"#,
    ),
    (
        ".ts",
        r"(?:^|[^\w\])])\[[^\[\]]*['`][^\[\]]*\]\s*\.\s*(?:map|flatMap)\(\s*(?:data|told)\s*\)",
    ),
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

/// The line of `code` around a place, from 1, and what stands in it.
fn line_at(code: &str, at: usize) -> (usize, &str) {
    let begins = code[..at].rfind('\n').map_or(0, |end| end + 1);
    let text = code[begins..].lines().next().unwrap_or_default().trim();
    (code[..at].matches('\n').count() + 1, text)
}

fn makes_a_door(name: &str, line: &str) -> bool {
    let mut doors = THE_DOORS.iter();
    doors.any(|(file, known, _)| *file == name && *known == line)
}

/// Each way round a door and each string of words, with its place.
fn outside(find: &Regex, name: &str, code: &str) -> Vec<String> {
    let is_rust = name.ends_with(".rs");
    let code = without_tests(code, is_rust);
    let mut found = Vec::new();
    let line = |at: usize| line_at(code, at).0;
    // The query language of the demo has a class with the name `Text`.
    let folders = name.matches('/').count().saturating_sub(2);
    let up = if folders == 0 {
        "./"
    } else {
        &"../".repeat(folders)
    };
    let has_text = name == "web/src/text.ts" || code.contains(&format!("'{up}text.ts'"));
    let free = free_lines(code);
    for one in find.find_iter(code) {
        let door = one.as_str();
        if (door == "as Text" && !has_text) || makes_a_door(name, line_at(code, one.start()).1) {
            continue;
        }
        // A note can say that a string is no text. What takes any words is for no note to
        // change.
        let is_string = !door.starts_with("setAttribute")
            && (door.ends_with(['\'', '`', '"']) || door.ends_with("format!"));
        if is_string && free[line(one.end()) - 1] {
            continue;
        }
        let words = door.split_whitespace().collect::<Vec<_>>().join(" ");
        found.push(format!("{name}:{}: the door {words}", line(one.start())));
    }
    let appends = Regex::new(APPENDS).expect("a pattern");
    for one in appends.find_iter(code).filter(|_| !is_rust) {
        let (strings, _) = strings_of_call(code, one.end(), false);
        if strings.iter().any(|at| !free[line(*at) - 1]) {
            let door = one.as_str();
            found.push(format!("{name}:{}: the door {door}", line(one.start())));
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

/// Reads the code of the product below a folder, without its tests.
fn read_sources(folder: &Path, tests: &mut Vec<PathBuf>, found: &mut Vec<(String, String)>) {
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
            read_sources(path, tests, found);
        }
    }
}

/// How code looks that takes a sentence apart, or compares it with one.
const READS: [(&str, &str); 2] = [
    (
        ".rs",
        r#"(?x)
        \bmessage(?:\(\))?(?:\.as_str\(\)|\.to_string\(\))?\s*\.(?:contains|r?split\w*|replacen?|starts_with|ends_with|find|strip_\w+)\(
        | \bmessage(?:\(\))?\s*[!=]=\s*"[^"]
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
    let uses = uses_of_texts(code).into_iter();
    uses.filter(|(path, _)| !path.contains("::"))
        .map(|(_, own)| own)
        .collect()
}

/// What a Rust file imports of `bigjson_text`: each path below it, and the name in this file.
fn uses_of_texts(code: &str) -> Vec<(String, String)> {
    let uses = Regex::new(r"\buse bigjson_text::([^;]*);").expect("a pattern");
    let mut found = Vec::new();
    for one in uses.captures_iter(code) {
        read_use("", &one[1], &mut found);
    }
    found
}

/// Reads one part of a `use`, below `path`: `a`, `a as b`, `a::B`, `{…, …}`, `a::{self, …}`.
fn read_use(path: &str, part: &str, found: &mut Vec<(String, String)>) {
    let part = part.trim();
    if let Some((before, inside)) = part.split_once('{') {
        let path = format!("{path}{before}");
        let inside = inside.rsplit_once('}').map_or(inside, |(inside, _)| inside);
        let mut depth = 0_usize;
        let pieces = inside.split(|sign| {
            match sign {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            sign == ',' && depth == 0
        });
        for piece in pieces {
            read_use(&path, piece, found);
        }
        return;
    }
    if part.is_empty() {
        return;
    }
    let (name, own) = part.split_once(" as ").unwrap_or((part, part));
    let whole = format!("{path}{}", name.trim());
    let whole = whole.strip_suffix("::self").unwrap_or(&whole);
    let own = if own == "self" { whole } else { own };
    let own = own.rsplit("::").next().unwrap_or(own).trim();
    found.push((whole.to_owned(), own.to_owned()));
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

/// The code of the program, the core and the page: the name of each file, and what is in it.
fn sources() -> Vec<(String, String)> {
    let mut codes = Vec::new();
    for (folder, _) in DOORS {
        read_sources(&repository().join(folder), &mut Vec::new(), &mut codes);
    }
    // Fewer would be a fault of this test.
    assert!(codes.len() > 200, "{}", codes.len());
    codes
}

/// What each file has outside of the catalogue.
fn all_outside(codes: &[(String, String)]) -> Vec<String> {
    let codes = codes.iter().filter(|(name, _)| name != SAMPLES);
    codes
        .flat_map(|(name, code)| outside(doors_of(name), name, code))
        .collect()
}

fn doors_of(name: &str) -> &'static Regex {
    static FINDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        let find = |(folder, find)| (folder, Regex::new(find).expect("a pattern"));
        DOORS.map(find).into()
    });
    let mut finds = FINDS.iter();
    let (_, find) = finds
        .find(|(folder, _)| name.starts_with(folder))
        .expect("a folder of ours");
    find
}

/// The lines of `doors` that do not stand in their file once.
fn stale_doors(codes: &[(String, String)], doors: &[(&str, &str, &str)]) -> Vec<String> {
    let times = |file: &str, line: &str| {
        let code = codes.iter().find(|(name, _)| name == file);
        code.map_or(0, |(name, code)| {
            let code = without_tests(code, name.ends_with(".rs"));
            code.lines().filter(|one| one.trim() == line).count()
        })
    };
    let stale = doors.iter().filter(|(file, line, why)| {
        times(file, line) != 1 || why.is_empty() || !doors_of(file).is_match(line)
    });
    stale
        .map(|(file, line, _)| format!("{file}: {line}"))
        .collect()
}

#[test]
fn no_words_stand_outside_of_the_catalogue() {
    let codes = sources();
    let wrong = all_outside(&codes);
    assert!(
        wrong.is_empty(),
        "{}\nPut the text into crates/bigjson-text/texts/ and use a door that takes a `Text`. \
         For a string that no user reads, write `// not a text: <reason>` behind it, or alone on \
         the line above its statement.",
        wrong.join("\n")
    );
    let stale = stale_doors(&codes, &THE_DOORS);
    assert!(stale.is_empty(), "no line of a door: {}", stale.join("\n"));

    // A file more is seen, whatever its name is.
    let more = [(
        "web/src/a.ts".to_owned(),
        "f('one two');\nf('three four');\n".to_owned(),
    )];
    assert_eq!(
        all_outside(&more),
        [
            "web/src/a.ts:1: the words \"one two\"",
            "web/src/a.ts:2: the words \"three four\""
        ]
    );
}

/// A line is a door in its own file alone, and there once.
#[test]
fn a_door_stands_in_one_place() {
    let line = "template.innerHTML = MARKUP;";
    assert_eq!(found_in("web/src/layout.ts", line), [""; 0]);
    assert_eq!(
        found_in("web/src/other.ts", line),
        ["web/src/other.ts:1: the door .innerHTML ="]
    );
    let layout = |code: String| [("web/src/layout.ts".to_owned(), code)];
    let stale = |code: String, door| stale_doors(&layout(code), &[door]).len();
    let door = ("web/src/layout.ts", line, "a reason");
    assert_eq!(stale(format!("a;\n  {line}\n"), door), 0);
    assert_eq!(stale(format!("{line}\n{line}\n"), door), 1);
    assert_eq!(stale("a;\n".to_owned(), door), 1);
    assert_eq!(
        stale(line.to_owned(), ("web/src/gone.ts", line, "a reason")),
        1
    );
    assert_eq!(stale(line.to_owned(), ("web/src/layout.ts", line, "")), 1);
    // A line that no pattern finds needs no place in the list.
    assert_eq!(
        stale("a;\n".to_owned(), ("web/src/layout.ts", "a;", "a reason")),
        1
    );
}

/// The uses of `data`, `told` and `Text::data` in a file, and those with words of ours: a
/// string at its beginning, or one with a word in it anywhere between its brackets.
fn from_data(name: &str, code: &str) -> (usize, Vec<String>) {
    let is_rust = name.ends_with(".rs");
    let mut ways = FROM_DATA.iter();
    let (_, find) = ways
        .find(|(end, _)| name.ends_with(end))
        .expect("Rust or TypeScript");
    let find = Regex::new(find).expect("a pattern");
    let word = Regex::new(r"\p{L}{2}").expect("a pattern");
    let code = without_tests(code, is_rust);
    let free = free_lines(code);
    let mut uses = 0;
    let mut wrong = Vec::new();
    let mut names = RENAMED.iter();
    let (_, renamed) = names
        .find(|(end, _)| name.ends_with(end))
        .expect("Rust or TypeScript");
    let pattern = |pattern: &str| Regex::new(pattern).expect("a pattern");
    let mut renamed: Vec<_> = pattern(renamed).find_iter(code).collect();
    let has_them = pattern(r"\bimport \{[^}]*\b(?:data|told)\b[^}]*\} from '[./]*/text\.ts'");
    let kept = pattern(KEPT);
    if !is_rust && has_them.is_match(code) {
        renamed.extend(kept.find_iter(code));
    }
    for one in renamed {
        let line = line_at(code, one.start()).0;
        wrong.push(format!("{name}:{line}: another name: {}", one.as_str()));
    }
    let mut ways = HANDED.iter();
    let (_, handed) = ways
        .find(|(end, _)| name.ends_with(end))
        .expect("Rust or TypeScript");
    for one in pattern(handed).find_iter(code) {
        let (line, text) = line_at(code, one.end() - 1);
        if !free[line - 1] {
            wrong.push(format!("{name}:{line}: {text}"));
        }
    }
    for one in find.find_iter(code) {
        let (line, text) = line_at(code, one.end() - 1);
        // Where a method of this name is made.
        if text.starts_with("told(") && text.ends_with('{') {
            continue;
        }
        uses += 1;
        let (_, end) = strings_of_call(code, one.end(), is_rust);
        let inside = &code[one.end()..end];
        let first = inside.trim_start();
        let begins = line + inside[..inside.len() - first.len()].matches('\n').count();
        let is_literal = first.trim_start_matches('&').starts_with(['"', '`', '\''])
            || first.trim_start_matches('&').starts_with("format!");
        let words = strings(inside, is_rust, &[]).into_iter();
        let words = words.filter(|(_, text)| word.is_match(&text.replace("{}", " ")));
        let mut lines = words.map(|(below, _)| line + below - 1);
        let is_wrong = (is_literal && !free[begins - 1]) || lines.any(|line| !free[line - 1]);
        if is_wrong {
            wrong.push(format!("{name}:{line}: {text}"));
        }
    }
    (uses, wrong)
}

/// `data` and its like make a text out of a name, a path, a value, or the words of another
/// program. Never out of words of ours.
#[test]
fn data_is_no_text() {
    let mut uses = [0, 0];
    let mut wrong = Vec::new();
    for (name, code) in sources() {
        let (count, more) = from_data(&name, &code);
        uses[usize::from(name.ends_with(".ts"))] += count;
        wrong.extend(more);
    }
    assert!(
        wrong.is_empty(),
        "{}\nThese are words of ours: put them into the catalogue. For the name of a key or the \
         syntax of a language, write `// not a text: <reason>`.",
        wrong.join("\n")
    );
    println!(
        "`Text::data`: {} uses. `data` and `told`: {}.",
        uses[0], uses[1]
    );
    assert!(uses[0] > 0 && uses[1] > 100, "{uses:?}");

    for (name, code) in [
        ("a.ts", "say(el, data('Saved'));"),
        ("a.ts", "say(el, data(''));"),
        ("a.ts", "say(el, told(`Saved`));"),
        ("a.ts", "say(el, data(\n  'Saved',\n));"),
        ("a.ts", "say(el, data(isOn ? 'Saved' : name));"),
        ("a.ts", "say(el, data(name + ' saved'));"),
        ("a.ts", "say(el, data(cut(`${name} saved`, 9)));"),
        ("a.ts", "say(el, data(['Saved', name].join(' ')));"),
        ("a.rs", "let a = Text::data(\"Saved\");"),
        ("a.rs", "let a = Text::data(&\"Saved\");"),
        ("a.rs", "let a = Text::data(format!(\"{name} saved\"));"),
        ("a.rs", "let a = Text::data(name.unwrap_or(\"nothing\"));"),
        (
            "a.rs",
            "let a = names.map_or(b, |name| Text::data(\"a name\"));",
        ),
        // Under another name.
        (
            "a.ts",
            "import * as words from './text.ts';\nsay(el, words.data('Saved'));",
        ),
        (
            "a.ts",
            "import { data as plain, type Text } from '../text.ts';\nsay(el, plain('Saved'));",
        ),
        ("a.ts", "export { told as plain } from './text.ts';"),
        // It is for the written texts alone.
        ("a.ts", "import { made, type Text } from './text.ts';"),
        (
            "a.ts",
            "import { data, type Text } from './text.ts';\nconst plain = data;\nsay(el, plain('Saved'));",
        ),
        // Handed on without a call.
        ("a.ts", "const all = ['Saved', name].map(data);"),
        ("a.ts", "f(\n  ['Saved']\n    .map(told),\n);"),
        ("a.rs", "let a = Some(\"Saved\").map(Text::data);"),
        ("a.rs", "let a = [\"Saved\"].into_iter().map(Text::data);"),
        (
            "a.rs",
            "use bigjson_text::{Text as Words, files};\nlet a = Words::data(\"Saved\");",
        ),
        ("a.rs", "use bigjson_text::Text as Words;"),
        (
            "a.rs",
            "type Words = Text;\nlet a = Words::data(\"Saved\");",
        ),
        ("a.rs", "let make = Text::data;\nlet a = make(\"Saved\");"),
    ] {
        assert_eq!(from_data(name, &format!("\n{code}\n")).1.len(), 1, "{code}");
    }
    for (name, code) in [
        (
            "a.ts",
            "say(el, data('Enter')); // not a text: the name of a key",
        ),
        ("a.ts", "say(el, data(name), 'Saved');"),
        ("a.ts", "say(el, data(names.join('/')));"),
        ("a.ts", "this.told(told);\ntold(told: Counts): void {"),
        ("a.rs", "let a = Text::data(path.display());"),
        ("a.rs", "let a = names.map_or(b, Text::data);"),
        ("a.rs", "let a = Some(name).map(Text::data);"),
        ("a.ts", "const all = names['one'].map(data);"),
        ("a.ts", "const all = [name, other].map(data);"),
        // A variable of its own.
        ("a.ts", "const data = read();\nthis.last = data;"),
    ] {
        assert_eq!(from_data(name, code).1, [""; 0], "{code}");
    }
}

/// Words change. So nothing is decided by them: the code of an error says which one it is, and
/// a value stands beside its text.
#[test]
fn no_code_reads_a_sentence() {
    let codes = sources();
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
        ("a.rs", "failure.message().replacen(begins, name, 1)"),
        ("a.rs", "if failure.message().contains(\"No space\") {}"),
        ("a.rs", "if failure.message() == \"No space\" {}"),
        ("a.rs", "if report.message.contains(\"No space\") {}"),
        ("a.rs", "let first = alone.as_str().split_once(\". \");"),
        ("a.rs", "if message == \"No space\" {}"),
        ("a.rs", "if text == files_texts::GONE {}"),
        ("a.rs", "if *text != &sessions::GONE {}"),
        ("a.rs", "if sessions::GONE == text {}"),
        (
            "a.rs",
            "use bigjson_text::{paths::{self, GONE}, saving};\nif text == paths::GONE {}",
        ),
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
            "if failure.code() == ErrorCode::Unsaved { say(&sessions::GONE) }",
        ),
        ("a.rs", "match code { Code::A => sessions::GONE.clone() }"),
    ] {
        let code = format!("{}{code}", if name == "a.ts" { page } else { area });
        assert_eq!(reads_in(name, &code), [""; 0], "{code}");
    }
}

/// What is found in a file with this name and this code.
fn found_in(name: &str, code: &str) -> Vec<String> {
    let mut found = outside(doors_of(name), name, code);
    found.extend(from_data(name, code).1);
    found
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
fn a_note_frees_a_string_and_no_door() {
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
        "el.append(isOn ? 'Hello' : name);",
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
    ];
    let program = [
        "let a = Text::data(\"Hello\");",
        "let a = Text::data(format!(\"Hello{b}\"));",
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
            "import { h, say } from './dom.ts';\nsay(line, told(error.message));",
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

/// The area and the name of each message that a file uses. It reads the imports first: an area
/// can have another name there. What stands in a comment is no use.
fn used_in(name: &str, code: &str) -> BTreeSet<String> {
    let is_rust = name.ends_with(".rs");
    let code = without_comments(without_tests(code, is_rust), is_rust);
    let pattern = |pattern: &str| Regex::new(pattern).expect("a pattern");
    let mut used = BTreeSet::new();
    // The name of an area in this file, and the area.
    let mut areas = Vec::new();
    if name.starts_with("npm/") {
        areas.push(("texts".to_owned(), "launcher".to_owned()));
    } else if is_rust {
        for (path, own) in uses_of_texts(&code) {
            match path.split_once("::") {
                // The compiler warns of an import that nobody uses.
                Some((area, name)) => {
                    used.insert(format!("{area}.{}", name.to_lowercase()));
                }
                None => areas.push((own, path)),
            }
        }
        for one in pattern(r"\bbigjson_text::(\w+)::(\w+)").captures_iter(&code) {
            used.insert(format!("{}.{}", &one[1], one[2].to_lowercase()));
        }
    } else {
        let whole = pattern(r"import \* as (\w+) from '[./\w]*/texts/(\w+)\.ts'");
        let whole = whole.captures_iter(&code);
        areas.extend(whole.map(|one| (one[1].to_owned(), one[2].to_owned())));
        // Biome refuses an import that nobody uses.
        let some = pattern(r"import \{([^}]*)\} from '[./\w]*/texts/(\w+)\.ts'");
        for one in some.captures_iter(&code) {
            let names = one[1]
                .split(',')
                .filter_map(|name| name.split_whitespace().next());
            used.extend(names.map(|name| format!("{}.{}", &one[2], snake(name))));
        }
    }
    // `const { reload } = banners;`
    for one in pattern(r"\{([^{}]*)\} = (\w+);").captures_iter(&code) {
        let area = areas.iter().find(|(own, _)| !is_rust && *own == one[2]);
        for name in one[1].split(',').filter(|_| area.is_some()) {
            let name = name.split(':').next().unwrap_or_default().trim();
            used.extend(area.map(|(_, area)| format!("{area}.{}", snake(name))));
        }
    }
    let uses = pattern(if is_rust {
        r"(^|[^:\w])(\w+)::(\w+)"
    } else {
        r"(^|[^./\w])(\w+)\s*\.\s*(\w+)"
    });
    for one in uses.captures_iter(&code) {
        let area = areas.iter().find(|(own, _)| *own == one[2]);
        if let Some((_, area)) = area {
            let name = if is_rust {
                one[3].to_lowercase()
            } else {
                snake(&one[3])
            };
            used.insert(format!("{area}.{name}"));
        }
    }
    used
}

/// `noSuchFile` as `no_such_file`. The catalogue refuses two names that are the same then.
fn snake(name: &str) -> String {
    let letters = name.chars().flat_map(|letter| {
        let before = letter.is_uppercase().then_some('_');
        before.into_iter().chain(letter.to_lowercase())
    });
    letters.collect()
}

/// Messages of screens that a package at work, or one that is about to begin, builds: the id of
/// the message, and the package. A line goes when its message is used.
const LATER: [(&str, &str); 0] = [];

/// The messages that nobody uses and that are not in the list; and the lines of the list that
/// are not needed any more.
fn unused(
    catalogue: &Catalogue,
    used: &BTreeSet<String>,
    later: &[(&str, &str)],
) -> (Vec<String>, Vec<String>) {
    let unused: BTreeSet<String> = catalogue
        .messages
        .iter()
        .map(message_id)
        .filter(|id| !used.contains(id))
        .collect();
    let is_later = |id: &String| later.iter().any(|(known, _)| known == id);
    let wrong = unused.iter().filter(|id| !is_later(id)).cloned();
    let old = later.iter().map(|(id, _)| (*id).to_owned());
    (
        wrong.collect(),
        old.filter(|id| !unused.contains(id)).collect(),
    )
}

/// The id as [`used_in`] gives it: a digit in a name has no `_` before it in the page.
fn message_id(message: &Message) -> String {
    format!("{}.{}", message.area, snake(&support::camel(&message.name)))
}

/// A text that nobody shows is read, checked and translated for nothing.
#[test]
fn every_message_is_used() {
    let mut codes = sources();
    let launcher = repository().join("npm/launcher/bin/bigjson.js");
    codes.push((name_of(&launcher), read(&launcher)));
    let used = codes.iter().flat_map(|(name, code)| used_in(name, code));
    let (wrong, old) = unused(&catalogue(), &used.collect(), &LATER);
    assert!(
        wrong.is_empty(),
        "nobody uses {wrong:?}. Take them out of crates/bigjson-text/texts/, or name in `LATER` \
         the package that will"
    );
    assert!(old.is_empty(), "used or gone, so not in `LATER`: {old:?}");

    // A message more, and a line of the list that is not needed any more.
    let two = "[a_b]\nkind = 'hint'\ntext = 'One'\n[c]\nkind = 'hint'\ntext = 'Two'";
    let two = catalogue_of([("made", two)]).expect("a catalogue");
    let used = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    let none: [String; 0] = [];
    let (wrong, old) = unused(&two, &used(&["made.a_b"]), &[]);
    assert_eq!((wrong, old), (vec!["made.c".to_owned()], none.to_vec()));
    let later = [("made.c", "a package")];
    let (wrong, old) = unused(&two, &used(&["made.a_b"]), &later);
    assert_eq!((wrong, old), (none.to_vec(), none.to_vec()));
    let (_, old) = unused(&two, &used(&["made.a_b", "made.c"]), &later);
    assert_eq!(old, ["made.c"]);
}

#[test]
fn each_way_to_use_a_message_is_seen() {
    for (name, code, expected) in [
        (
            "a.ts",
            "import * as x from './texts/files.ts';\nsay(el, x.noSuchFile(a)); y.x.other;",
            &["files.no_such_file"][..],
        ),
        (
            "a.ts",
            "import * as x from '../texts/files.ts';\nf(`${x.one} ${x\n  .two}`); // x.three",
            &["files.one", "files.two"],
        ),
        (
            "a.ts",
            "import { one, twoThree as own } from './texts/files.ts';\nsay(el, own);",
            &["files.one", "files.two_three"],
        ),
        (
            "a.ts",
            "import * as x from './texts/files.ts';\nconst { one, twoThree: own } = x;\nconst { no } = y;",
            &["files.one", "files.two_three"],
        ),
        (
            "a.rs",
            "use bigjson_text::files as texts;\nfn a() { texts::GONE.clone(); texts::not_found(1) }",
            &["files.gone", "files.not_found"],
        ),
        (
            "a.rs",
            "use bigjson_text::{Text, files as f, saving};\n/* f::A */ f::B; saving::C; other::f::D;",
            &["files.b", "saving.c"],
        ),
        (
            "a.rs",
            "use bigjson_text::files;\nbigjson_text::saving::A;\n#[cfg(test)]\nmod tests {\nfiles::B;\n}",
            &["saving.a"],
        ),
        (
            "a.rs",
            "use bigjson_text::files::{GONE, not_found as none};\nfn a() { GONE.clone(); none(1) }",
            &["files.gone", "files.not_found"],
        ),
        (
            "a.rs",
            "use bigjson_text::{\n    Text,\n    files::{self, GONE},\n    saving::{self as texts},\n};\nfiles::A; texts::B;",
            &["files.a", "files.gone", "saving.b"],
        ),
        (
            "npm/a.js",
            "const texts = require('./texts.js');\nfail(texts.cannotStart(a));",
            &["launcher.cannot_start"],
        ),
    ] {
        let used: Vec<String> = used_in(name, code).into_iter().collect();
        assert_eq!(used, expected, "{code}");
    }
}

const LANGUAGES: &str = "the filter and the query are two languages, and each says its own errors";

/// Messages with the same words and the same kind, and why they are not one. The ids of a line
/// are sorted.
const SAME: [(&[&str], &str); 19] = [
    (
        &["bulk_edit.one_sample", "filter_syntax.group_the_record"],
        "one is above an example, the other is a part of the help",
    ),
    (
        &["filter_popup.apply", "record_editor.apply"],
        "one narrows the list, the other makes a pending change",
    ),
    (
        &["filter_popup.clear", "storage.clear"],
        "one empties a field, the other deletes files",
    ),
    (
        &["filter_popup.is_field", "layout.badge_field"],
        "one is a side of the switch with `value`, the other says what a completion is",
    ),
    (
        &["filter_syntax.go_to", "status_bar.go_to"],
        "one leads to a part of the help, the other to a record",
    ),
    (
        &[
            "filter_syntax.word_contains_note",
            "filter_syntax.word_equal_note",
        ],
        "each entry of the help has notes of its own",
    ),
    (
        &[
            "filters.expected_value_after",
            "queries.expected_value_after",
        ],
        LANGUAGES,
    ),
    (
        &["filters.function_signature", "queries.function_signature"],
        LANGUAGES,
    ),
    (&["filters.missing", "queries.missing"], LANGUAGES),
    (
        &["filters.missing_quote", "queries.missing_quote"],
        LANGUAGES,
    ),
    (
        &["filters.missing_slash", "queries.missing_slash"],
        LANGUAGES,
    ),
    (
        &["filters.pattern_too_large", "queries.pattern_too_large"],
        LANGUAGES,
    ),
    (&["filters.unexpected", "queries.unexpected"], LANGUAGES),
    (
        &["filters.unknown_field", "queries.unknown_field"],
        LANGUAGES,
    ),
    (
        &["filters.unknown_function", "queries.unknown_function"],
        LANGUAGES,
    ),
    (
        &[
            "filters.unknown_function_meant",
            "queries.unknown_function_meant",
        ],
        LANGUAGES,
    ),
    (&["filters.unknown_type", "queries.unknown_type"], LANGUAGES),
    (
        &["filters.unknown_type_meant", "queries.unknown_type_meant"],
        LANGUAGES,
    ),
    (
        &["pending.switch_while_saving", "quitting.stop_and_switch"],
        "one is a title, the other ends a sentence with the names of files",
    ),
];

/// The words of each form, and the types of its places without their names.
fn said(message: &Message) -> String {
    let mut said = message.kind.clone();
    for form in &message.forms {
        said.push('\n');
        for part in form {
            match part {
                Part::Words(words) => said.push_str(words),
                Part::Place(_, of) => {
                    let _ = write!(said, "{{:{of}}}");
                }
            }
        }
    }
    said
}

/// The messages that say the same and are not in the list; and the lines of the list whose
/// messages differ by now.
fn doubled(catalogue: &Catalogue, known: &[(&[&str], &str)]) -> (Vec<String>, Vec<String>) {
    let mut by_words: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for message in &catalogue.messages {
        by_words
            .entry(said(message))
            .or_default()
            .push(message.id());
    }
    let same: Vec<Vec<String>> = by_words.into_values().filter(|ids| ids.len() > 1).collect();
    let wrong = same
        .iter()
        .filter(|ids| known.iter().all(|(known, _)| known != ids));
    let old = known
        .iter()
        .filter(|(known, why)| why.is_empty() || same.iter().all(|ids| known != ids));
    (
        wrong.map(|ids| ids.join(", ")).collect(),
        old.map(|(ids, _)| ids.join(", ")).collect(),
    )
}

/// What is said twice is changed in one place and forgotten in the other.
#[test]
fn no_two_messages_say_the_same() {
    let (wrong, old) = doubled(&catalogue(), &SAME);
    assert!(
        wrong.is_empty(),
        "the same words with the same kind:\n{}\nUse one message for both, or name them in \
         `SAME` with the reason why they are two",
        wrong.join("\n")
    );
    assert!(
        old.is_empty(),
        "not the same any more, so not in `SAME`: {old:?}"
    );

    let of = |texts: &str| catalogue_of([("made", texts)]).expect("a catalogue");
    let two = |one: &str, other: &str| {
        of(&format!(
            "[a]\nkind = 'hint'\ntext = '{one}'\n[b]\nkind = 'hint'\ntext = '{other}'"
        ))
    };
    let none: [String; 0] = [];
    let both = ["made.a, made.b"];
    assert_eq!(doubled(&two("One", "One"), &[]).0, both);
    assert_eq!(doubled(&two("{a} is one", "{b} is one"), &[]).0, both);
    assert_eq!(doubled(&two("One", "Two"), &[]).0, none);
    let known: [(&[&str], &str); 1] = [(&["made.a", "made.b"], "a reason")];
    assert_eq!(
        doubled(&two("One", "One"), &known),
        (none.to_vec(), none.to_vec())
    );
    assert_eq!(doubled(&two("One", "Two"), &known).1, both);
    // The same words of another kind.
    let kinds = "[a]\nkind = 'hint'\ntext = 'One'\n[b]\nkind = 'action'\ntext = 'One'";
    assert_eq!(doubled(&of(kinds), &[]).0, none);
}
