//! Every text uses the words of the dictionary (`words.toml`) and plain ones (`plain.txt`).

mod support;
#[path = "support/words.rs"]
mod words;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use regex::Regex;
use support::{catalogue, catalogue_of, read, repository, root};
use words::{Words, plain_words, style};

type Wrong = BTreeMap<String, Vec<String>>;

/// The ids of texts that were moved as they were. The last package of the words empties it.
fn old() -> String {
    read(&root().join("old.txt"))
}

/// What breaks a rule and is not in the list of old texts, one fault on a line.
fn new_faults(wrong: &Wrong, old: &str) -> Vec<String> {
    let old: BTreeSet<&str> = old.lines().collect();
    let new = wrong.iter().filter(|(id, _)| !old.contains(id.as_str()));
    new.flat_map(|(id, faults)| faults.iter().map(move |fault| format!("{id}: {fault}")))
        .collect()
}

/// The faults of a small catalogue: one message of the area `x`, and one unit.
fn faults_of(kind: &str, text: &str) -> Vec<String> {
    let message = format!("[a]\nkind = {kind:?}\ntext = {text:?}\n");
    let catalogue = catalogue_of([("x", message.as_str())]).expect("a catalogue");
    new_faults(&Words::load().wrong(&catalogue), "")
}

#[test]
fn every_text_keeps_to_the_dictionary() {
    let wrong = new_faults(&Words::load().wrong(&catalogue()), &old());
    assert!(
        wrong.is_empty(),
        "{}\n\
         A new text: use the words of crates/bigjson-text/words.toml and plain.txt.\n\
         A text that was moved as it was: change no word, put its id into \
         crates/bigjson-text/old.txt, sorted. Add no plain word for it.",
        wrong.join("\n")
    );

    assert_eq!(
        faults_of("notification", "Cancelled"),
        [
            "x.a: `Cancelled`: say stop (cancel-work)",
            "x.a: `Cancelled`: say American spelling, such as color or license (british)",
        ]
    );
    let is_not_known = "is not known: take a word of the dictionary or a plain one";
    assert_eq!(
        faults_of("label", "The zebra"),
        [format!("x.a: `zebra` {is_not_known}")]
    );
    assert_eq!(
        faults_of("hint", "We open this for the user"),
        [
            format!("x.a: `we` {is_not_known}"),
            format!("x.a: `user` {is_not_known}"),
        ]
    );
    assert_eq!(
        faults_of("label", "The directory"),
        ["x.a: `directory` is not known: say folder"]
    );
    assert_eq!(
        faults_of("empty", "This list is empty."),
        ["x.a: one sentence alone has no full stop: “This list is empty.”"]
    );
    // A message shows only the place of a unit, so its words are read where they stand.
    let units = "member = { one = \"member\", other = \"members\" }";
    let units = catalogue_of([("units", units)]).expect("a catalogue");
    assert_eq!(
        new_faults(&Words::load().wrong(&units), ""),
        [
            "units.member: `member`: say key (member)",
            "units.member: `members`: say key (member)",
        ]
    );
}

/// What the list of old texts has and should not: an id that is gone or breaks no rule.
fn not_old(wrong: &Wrong, old: &str) -> Vec<String> {
    let found = old.lines().filter(|id| !wrong.contains_key(*id));
    found.map(str::to_owned).collect()
}

/// Sorted, and each line once.
fn is_sorted<'a>(lines: impl Iterator<Item = &'a str>) -> bool {
    lines.is_sorted_by(|a, b| a < b)
}

/// The list only holds what it has to: an id of the catalogue that breaks a rule.
#[test]
fn an_old_text_is_a_text() {
    let words = Words::load();
    let wrong = not_old(&words.wrong(&catalogue()), &old());
    assert!(wrong.is_empty(), "take these out of old.txt: {wrong:?}");
    assert!(is_sorted(old().lines()), "sort old.txt, each id once");

    let small = "[good]\nkind = \"action\"\ntext = \"Close\"\n\
                 [bad]\nkind = \"action\"\ntext = \"Unfold\"\n";
    let small = catalogue_of([("x", small)]).expect("a catalogue");
    assert_eq!(
        not_old(&words.wrong(&small), "x.bad\nx.gone\nx.good\n"),
        ["x.gone", "x.good"]
    );
    assert!(!is_sorted(["x.b", "x.a"].into_iter()));
}

/// What is wrong with the list of plain words.
fn wrong_in_plain(words: &Words, plain: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    if !is_sorted(plain_words(plain)) {
        wrong.push("sort plain.txt, each word once".to_owned());
    }
    for word in plain_words(plain) {
        wrong.extend(words.forbidden("", "", word));
        // Else the checker never finds it, and the line does nothing.
        if word.is_empty() || !word.bytes().all(|byte| byte.is_ascii_lowercase()) {
            wrong.push(format!("`{word}`: one word on a line, in small letters"));
        }
    }
    wrong
}

#[test]
fn the_plain_words_are_sorted_and_not_forbidden() {
    let words = Words::load();
    let wrong = wrong_in_plain(&words, &read(&root().join("plain.txt")));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    let sort = "sort plain.txt, each word once";
    assert_eq!(wrong_in_plain(&words, "# A note\nabout\nabout\n"), [sort]);
    assert_eq!(wrong_in_plain(&words, "all\nabout\n"), [sort]);
    assert_eq!(
        wrong_in_plain(&words, "about\ncolour\n"),
        ["`colour`: say American spelling, such as color or license (british)"]
    );
    assert_eq!(
        wrong_in_plain(&words, "Two words\n"),
        ["`Two words`: one word on a line, in small letters"]
    );
}

/// The sentences of a document without its code and its links. A sentence goes on in the
/// next line; an item of a list, a row of a table and a heading begin anew.
fn sentences(document: &str) -> Vec<String> {
    let code = Regex::new(r"(?s)```.*?```|`[^`\n]*`|\]\([^)]*\)").expect("a pattern");
    let document = code.replace_all(document, "…");
    let goes_on = Regex::new(r"\n[ \t]*([^\s|#*>-])").expect("a pattern");
    let document = goes_on.replace_all(&document, " $1");
    let end = Regex::new(r"([.:;?!]) ").expect("a pattern");
    let document = end.replace_all(&document, "$1\n");
    document.lines().map(str::to_owned).collect()
}

/// The words of each log line of a Rust file.
fn log_lines(code: &str) -> Vec<String> {
    let log = r#"(?s)\b(?:warn|info|debug|error|trace)!\((?:[^";]*?)"((?:[^"\\]|\\.)*)""#;
    let log = Regex::new(log).expect("a pattern");
    let lines = log.captures_iter(code);
    lines.map(|found| found[1].to_owned()).collect()
}

/// Where the hits and the list of old ones differ, each with its number.
fn not_as_listed(hits: Vec<String>, list: &str) -> Vec<String> {
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    for hit in hits {
        *found.entry(hit).or_default() += 1;
    }
    let listed = list.lines().map(|line| {
        let (count, what) = line.split_once(' ').expect("a number and a hit");
        (what, count.parse().expect("a number"))
    });
    let listed: Vec<(&str, usize)> = listed.collect();
    let number = |what: &str| {
        let line = listed.iter().find(|(one, _)| *one == what);
        line.map_or(0, |(_, count)| *count)
    };
    let more = found.iter().filter(|(what, count)| **count > number(what));
    let more = more.map(|(what, count)| format!("{count} {what}"));
    let fewer = listed.iter().filter_map(|(what, count)| {
        let now = found.get(*what).copied().unwrap_or(0);
        let mend = if now == 0 {
            "take this line out".to_owned()
        } else {
            format!("lower this line to {now}")
        };
        (now < *count).then(|| format!("old-elsewhere.txt: {mend}: {count} {what}"))
    });
    more.chain(fewer).collect()
}

/// Neither the README, the user guide nor a log line is in the catalogue. They keep to its words.
#[test]
fn the_readme_and_the_log_have_no_forbidden_word() {
    let words = Words::load();
    let hits = |name: &str, area: &str, texts: Vec<String>| -> Vec<String> {
        let found = texts
            .iter()
            .flat_map(|text| words.forbidden(area, "", text));
        found.map(|what| format!("{name}: {what}")).collect()
    };
    // These are terms of the dictionary, and no `view` in the sense of a list.
    let written = |text: &str| sentences(&text.replace("in view", "…").replace("out of view", "…"));
    let readme = |text: &str| hits("README.md", "readme", written(text));
    let log = |name: &str, code: &str| hits(name, "log", log_lines(code));

    let mut wrong = readme(&read(&repository().join("README.md")));
    let mut pages: Vec<_> = fs::read_dir(repository().join("docs/guide"))
        .expect("the user guide")
        .map(|entry| entry.expect("a page of the guide").path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "md"))
        .collect();
    pages.sort();
    assert!(pages.len() >= 9, "only {} pages of the guide", pages.len());
    for page in pages {
        let name = page
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        wrong.extend(hits(
            &format!("docs/guide/{name}"),
            "readme",
            written(&read(&page)),
        ));
    }
    let mut lines = 0;
    for (name, code) in sources(&repository().join("crates/bigjson/src")) {
        lines += log_lines(&code).len();
        wrong.extend(log(&name, &code));
    }
    assert!(lines > 30, "only {lines} log lines were found");
    let wrong = not_as_listed(wrong, &read(&root().join("old-elsewhere.txt")));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    let one = "1 README.md: `condition`: say filter (condition)\n";
    let known = |text: &str| not_as_listed(readme(text), one);
    assert!(known("Type a condition. Then `a condition`.\n").is_empty());
    let two = ["2 README.md: `condition`: say filter (condition)"];
    assert_eq!(known("Type a condition.\n\n- A condition\n"), two);
    assert_eq!(known("Type a condition, or a condition.\n"), two);
    assert_eq!(
        not_as_listed(readme("Closing a file takes it\n  out of the list.\n"), ""),
        ["1 README.md: `takes it out`: say remove (take-out)"]
    );
    assert_eq!(
        readme("- You can take it\n- The way out\n"),
        [""; 0],
        "two items"
    );
    // The list only shrinks: what is mended leaves it.
    let hits = || readme("One tree. Two trees. A tree.\n");
    let list = "9 README.md: `tree`: say stages (chain)\n\
                1 README.md: `trees`: say stages (chain)\n\
                1 README.md: `stored`: say save (store)\n";
    assert_eq!(
        not_as_listed(hits(), list),
        [
            "old-elsewhere.txt: lower this line to 2: 9 README.md: `tree`: say stages (chain)",
            "old-elsewhere.txt: take this line out: 1 README.md: `stored`: say save (store)",
        ]
    );
    let code = "warn!(\n  target: X,\n  \"It could not be read: {error}\",\n);";
    assert_eq!(
        not_as_listed(log("a.rs", code), ""),
        ["1 a.rs: `could not`: say cannot (could-not)"]
    );
}

/// The words that the dictionary does not want, and that nothing holds.
fn not_held(words: &Words) -> Vec<&(String, String)> {
    let is_held = |one: &str| {
        !words.forbidden("", "", one).is_empty()
            || !words.unknown(one).is_empty()
            || words.terms.contains(one)
            || words.reviewer.contains(one)
    };
    let all = words.not.iter();
    all.filter(|(_, one)| !is_held(one)).collect()
}

/// Each word that the dictionary does not want is refused by a rule, is not known, is a
/// term for something else, or stands in the list for reviewers.
#[test]
fn each_word_not_to_use_is_held() {
    let free = Words::load();
    let free = not_held(&free);
    assert!(free.is_empty(), "nothing holds these: {free:?}");

    let file = |name: &str| read(&root().join(name));
    let with_directory = file("plain.txt") + "directory\n";
    let words = Words::of(&file("words.toml"), &with_directory);
    let directory = ("folder".to_owned(), "directory".to_owned());
    assert_eq!(not_held(&words), [&directory]);
}

/// One sentence for each rule that breaks it, and those that look like it and are right.
#[test]
fn each_rule_finds_its_word() {
    let words = Words::load();
    let broken = [
        ("row-for-record", "Three rows and an entry"),
        ("line-for-record", "Broken lines are left out"),
        ("element", "Any element of the list"),
        ("member", "This object has no members"),
        ("condition", "This condition is too long"),
        ("pattern", "It needs a pattern"),
        ("chain", "The chain has too many stages"),
        ("container", "This view is gone"),
        ("fold", "Fold all"),
        ("cancel-work", "The export was canceled"),
        ("skip", "Broken records are skipped"),
        ("drop-changes", "Drop them and switch"),
        ("take-out", "Take it out of the session"),
        ("go-on", "Go on with the search"),
        ("could-not", "The file could not be read"),
        ("may-not", "You may not read this file"),
        ("store", "The setting is stored"),
        ("pipe", "Data comes through the pipe"),
        ("stdin", "What came from stdin"),
        ("drive", "Is the drive connected"),
        ("upload", "The upload has ended"),
        ("violation", "Three violations"),
        ("too-big", "The file is too big"),
        ("british", "Colours"),
        ("polite", "Please wait"),
        ("dots", "Searching..."),
        ("cache-folder", "Clear the cache folder"),
        ("empty-it", "Empty the list first"),
        ("field-index", "Two field indexes"),
        ("quit", "Press it again to quit"),
    ];
    for (id, text) in broken {
        let found = words.forbidden("x", "hint", text);
        let is_named = found.iter().any(|what| what.ends_with(&format!("({id})")));
        assert!(is_named, "{id}: {text}: {found:?}");
        assert!(
            found.iter().all(|what| what.contains(&format!("({id})"))),
            "{text}: {found:?}"
        );
    }
    let tried: BTreeSet<&str> = broken.iter().map(|(id, _)| *id).collect();
    let all: BTreeSet<&str> = words.rules.iter().map(|rule| rule.id.as_str()).collect();
    assert_eq!(tried, all, "each rule needs a sentence here");

    // Other ways to say the same.
    for (id, text) in [
        ("fold", "Unfold a record"),
        ("take-out", "Take … out"),
        ("take-out", "The file was taken out"),
        ("take-out", "This takes the open file out of the session"),
        ("polite", "Saved!"),
        ("member", "A non-member"),
        ("pipe", "What was piped in"),
        ("may-not", "It may not be read"),
    ] {
        let found = words.forbidden("x", "hint", text);
        assert!(
            found.iter().any(|what| what.contains(id)),
            "{id}: {text}: {found:?}"
        );
    }
    for (area, kind, text) in [
        ("x", "action", "Cancel"),
        ("terminal", "help", "Read standard input"),
        ("log", "", "Standard input has ended"),
        ("copies", "part", "stdin"),
        ("x", "hint", "Drop a file here"),
        ("schema", "hint", "It has a list of patterns"),
        (
            "x",
            "status",
            "Records that take too much work are left out",
        ),
        ("x", "status", "… took too much work and is left out"),
        ("x", "hint", "Your changes will be lost"),
        ("x", "reason", "it is not valid"),
        ("x", "hint", "A line of the filter"),
    ] {
        assert_eq!(words.forbidden(area, kind, text), [""; 0], "{text}");
    }
}

#[test]
fn the_outside_of_a_text() {
    let begins_small = "a reason or a part begins small and has no full stop";
    let capital = "begin with a capital letter";
    let one = "one sentence alone has no full stop";
    let several = "the last of several sentences has a full stop";
    let none = "no full stop here";
    let asks = "a question ends with ?";
    let wrong = [
        ("empty", "This list is empty.", one),
        ("error", "The file is gone.", one),
        ("warning", "The file is gone.", one),
        ("notification", "The file is gone.", one),
        ("hint", "The file is gone.", one),
        ("status", "The file is gone.", one),
        ("error", "Port … is in use. Choose another", several),
        ("error", "… is gone. … is there", several),
        ("hint", "Click it. bigjson opens it", several),
        ("error", "It is empty. \"matches\" needs a text", several),
        ("error", "It is in use. --port takes another", several),
        ("status", "searching…", capital),
        ("reader", "clear the filter", capital),
        ("action", "Close.", none),
        ("title", "Files that were not opened.", none),
        ("label", "Filters.", none),
        ("placeholder", "Filter records.", none),
        ("question", "Replace the file", asks),
        ("reason", "The value is not complete", begins_small),
        ("reason", "A value is missing", begins_small),
        ("reason", "the value is not complete.", begins_small),
        ("part", "New", begins_small),
    ];
    for (kind, text, what) in wrong {
        assert_eq!(style(kind, text), [what], "{kind}: {text}");
    }
    for (kind, text) in [
        ("empty", "This list is empty"),
        ("error", "Port … is in use. Choose another with --port."),
        (
            "warning",
            "… was deleted. bigjson still shows what it had open.",
        ),
        ("question", "… exists. Replace it?"),
        ("question", "Delete …?"),
        ("error", "The file cannot be read: …"),
        ("status", "bigjson is searching…"),
        ("error", "\"matches\" needs a regular expression"),
        ("reason", "the value is not complete"),
        ("reason", "JSON has no comments"),
        ("part", "new"),
        ("help", "begins with"),
    ] {
        assert_eq!(style(kind, text), [""; 0], "{kind}: {text}");
    }
}

#[test]
fn quoted_words_are_not_ours() {
    let words = Words::load();
    for text in [
        "Use $line, $bytes",
        "Use --from-pipe",
        "Use \"matches\", \"rows\" or \"zebras\"",
        "Open a.jsonl",
        "Look at #/minLength",
        "Use Object.entries(r)",
    ] {
        assert_eq!(words.forbidden("x", "hint", text), [""; 0], "{text}");
        assert_eq!(words.unknown(text), [""; 0], "{text}");
    }
    // A hyphen inside a word begins no option.
    assert_eq!(words.unknown("The non-zebra"), ["non", "zebra"]);
}

#[test]
fn a_rule_is_not_against_itself() {
    let words = Words::load();
    for rule in &words.rules {
        assert_eq!(
            words.forbidden("", "", &rule.say),
            [""; 0],
            "{}: {}",
            rule.id,
            rule.say
        );
    }
}

fn sources(folder: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            found.extend(sources(&path));
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            let name = path
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned();
            found.push((name, read(&path)));
        }
    }
    found.sort();
    found
}
