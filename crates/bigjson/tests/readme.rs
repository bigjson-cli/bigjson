//! Every example of the README and of the parts of the guide that came out of it, run by the
//! program: the filters, the queries, and the command lines of `bigjson export`. A filter has
//! to keep some of the records below and leave others out, so that an example that looks for
//! nothing fails.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// So long one export of these few records may take.
const PATIENCE: Duration = Duration::from_secs(60);

const README: &str = include_str!("../../../README.md");
const FILTERS: &str = include_str!("../../../docs/guide/filter.md");
const EXPORTS: &str = include_str!("../../../docs/guide/export.md");

/// What the examples are about. The last line is broken.
const EVENTS: &str = concat!(
    r#"{"id":1,"ts":"2026-12-15T08:30:00Z","level":"error","status":500,"service":"api","latency_ms":2400,"#,
    r#""msg":"request timed out","path":"/v1","tags":["api","beta"],"user":{"id":"u1","plan":"pro"},"#,
    r#""email":"ann@example.com","user-agent":"curl/8","name":"Ann","#,
    r#""items":[{"sku":"A1","qty":6,"price":120,"owner":{"id":"u1","plan":"pro"}},{"sku":"B2","qty":2,"price":9}],"#,
    r#""pairs":[["a",2]],"env":{"HOME":"/root"},"prices":{"EUR":200},"currency":"EUR","steps":[{"no":1},{"no":2}],"amount":"150","#,
    r#""code":"500","payload":"{\"status\":500}","start_ms":0,"end_ms":2400,"total":1,"price":2,"qty":3,"#,
    r#""used":2000,"plan":"pro","limit":10,"trace_id":"t1"}"#,
    "\n",
    r#"{"id":2,"ts":"2026-12-14T23:00:00Z","level":"info","status":200,"service":"auth","latency_ms":"slow","#,
    r#""msg":"connection reset","tags":[],"user":{"id":"u2"},"email":"nobody","user-agent":"firefox","name":"Bo","#,
    r#""items":[{"sku":"C3","qty":1,"price":0}],"env":{"PATH":"/bin"},"prices":{"EUR":1},"currency":"EUR","#,
    r#""steps":[{"no":5}],"amount":"3","code":"200","payload":"no","start_ms":0,"end_ms":1,"total":6,"#,
    r#""price":2,"qty":3,"used":50,"plan":"free","limit":100}"#,
    "\n",
    r#"{"id":3,"level":"warn","status":502,"msg":"ok after retry","latency_ms":10,"tags":["x","y"]}"#,
    "\n",
    r#"{"level": "#,
    "\n",
);

/// The member `orders` of a document, for `--in orders`.
const ORDERS: &str = r#"{"orders":[{"id":1,"total":5},{"id":2,"total":7}]}"#;

/// An object, for `$key`.
const USERS: &str = r#"{"users":{"user_ann":{"id":1},"admin":{"id":2}}}"#;

struct Ran {
    code: Option<i32>,
    out: String,
    said: String,
}

/// `bigjson export` with these arguments in `folder`.
fn export(folder: &Path, args: &[String], input: &str) -> Ran {
    let (out, said) = (folder.join("stdout"), folder.join("stderr"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_bigjson"))
        .arg("export")
        .args(args)
        .current_dir(folder)
        .env("BIGJSON_DATA_DIR", folder.join("data"))
        .stdin(Stdio::piped())
        .stdout(File::create(&out).unwrap())
        .stderr(File::create(&said).unwrap())
        .spawn()
        .unwrap();
    // The input is small enough for the pipe, and the program may refuse before it reads it.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let since = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if since.elapsed() > PATIENCE {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("no end: {args:?}");
        }
        thread::sleep(Duration::from_millis(5));
    };
    Ran {
        code: status.code(),
        out: fs::read_to_string(out).unwrap(),
        said: fs::read_to_string(said).unwrap(),
    }
}

/// The number of records that `filter` keeps, and the number of them all.
fn kept(folder: &Path, option: &str, text: &str) -> (usize, usize) {
    let args = ["-", "--as", "jsonl", option, text].map(str::to_owned);
    let ran = export(folder, &args, EVENTS);
    assert_eq!(ran.code, Some(0), "{option} {text}: {}", ran.said);
    (ran.out.lines().count(), EVENTS.lines().count())
}

/// The same for the two members of an object.
fn members_kept(folder: &Path, filter: &str) -> (usize, usize) {
    fs::write(folder.join("users.json"), USERS).unwrap();
    let args = ["users.json", "--in", "users", "--filter", filter].map(str::to_owned);
    let ran = export(folder, &args, "");
    assert_eq!(ran.code, Some(0), "{filter}: {}", ran.said);
    (ran.out.lines().count(), 2)
}

/// The part of a text from a heading to the next one of its level or above.
fn section(text: &'static str, heading: &str) -> &'static str {
    let at = text
        .find(&format!("\n{heading}\n"))
        .unwrap_or_else(|| panic!("no {heading}"));
    let rest = &text[at + heading.len() + 2..];
    let level = heading.find(' ').unwrap();
    let is_end = |line: &str| {
        line.find(' ')
            .is_some_and(|n| n > 0 && n <= level && line[..n].bytes().all(|b| b == b'#'))
    };
    let mut end = 0;
    let mut fenced = false;
    for line in rest.split_inclusive('\n') {
        fenced ^= line.starts_with("```");
        if !fenced && is_end(line) {
            break;
        }
        end += line.len();
    }
    &rest[..end]
}

/// The lines of the blocks of a language.
fn blocks(text: &'static str, language: &str) -> Vec<Vec<&'static str>> {
    let mut found = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line
            .strip_prefix("```")
            .is_some_and(|name| !name.is_empty())
        {
            let block: Vec<_> = lines.by_ref().take_while(|line| *line != "```").collect();
            if line == format!("```{language}") {
                found.push(block);
            }
        }
    }
    found
}

/// What stands between backquotes.
fn codes(text: &str) -> Vec<&str> {
    text.split('`').skip(1).step_by(2).collect()
}

#[test]
fn each_filter_keeps_some_records_and_not_all() {
    let folder = tempfile::tempdir().unwrap();
    let language = section(FILTERS, "### The filter language");
    let table: Vec<String> = language
        .lines()
        // What stands behind the table is about what is wrong.
        .take_while(|line| !line.starts_with("**"))
        .filter(|line| line.starts_with("| `"))
        .flat_map(|line| codes(line.split(" | ").next().unwrap()))
        .map(|code| code.replace("\\|", "|"))
        .collect();
    assert!(
        table.len() >= 35,
        "only {} filters in the table",
        table.len()
    );
    let mut bar = blocks(FILTERS, "filters").concat();
    assert!(bar.len() >= 4);
    bar.extend(blocks(README, "filters").concat());
    for filter in table.iter().map(String::as_str).chain(bar) {
        let (some, all) = if filter.starts_with("$key") {
            members_kept(folder.path(), filter)
        } else {
            kept(folder.path(), "--filter", filter)
        };
        assert!(some > 0 && some < all, "{filter}: keeps {some} of {all}");
    }
}

#[test]
fn what_surprises_keeps_nothing_and_what_is_written_for_it_does_not() {
    let folder = tempfile::tempdir().unwrap();
    let start = FILTERS.find("**Two that surprise.**").unwrap();
    let end = FILTERS.find("**What a filter cannot say:**").unwrap();
    let steps: Vec<&str> = codes(&FILTERS[start..end])
        .into_iter()
        .filter(|code| code.starts_with(".filter("))
        .collect();
    let [wrong_a, right_a, wrong_b, right_b] = steps[..] else {
        panic!("two pairs were expected: {steps:?}");
    };
    for (wrong, right) in [(wrong_a, right_a), (wrong_b, right_b)] {
        let (none, _) = kept(folder.path(), "--query", &format!("${wrong}"));
        assert_eq!(none, 0, "{wrong}");
        let (some, _) = kept(folder.path(), "--query", &format!("${right}"));
        assert!(some > 0, "{right}");
    }
}

#[test]
fn each_query_gives_an_output() {
    let folder = tempfile::tempdir().unwrap();
    let mut queries = Vec::new();
    for block in [README, FILTERS, EXPORTS]
        .into_iter()
        .flat_map(|text| blocks(text, "js"))
    {
        // Lines that begin with `$` are one query each, or the block is one.
        if block.iter().all(|line| line.starts_with('$')) {
            queries.extend(block.iter().map(|line| (*line).to_owned()));
        } else {
            queries.push(block.join("\n"));
        }
    }
    assert!(queries.len() >= 6, "{queries:?}");
    for query in queries {
        let (outputs, _) = kept(folder.path(), "--query", &query);
        assert!(outputs > 0, "no output: {query}");
    }
}

#[test]
fn a_habit_from_javascript_answers_wrongly_and_what_is_written_for_it_does_not() {
    let folder = tempfile::tempdir().unwrap();
    let rows: Vec<_> = section(FILTERS, "### The filter language")
        .lines()
        .skip_while(|line| *line != "| Not | But |")
        .skip(2)
        .take_while(|line| line.starts_with("| `"))
        .map(|line| {
            let (not, but) = line.split_once(" | ").unwrap();
            (codes(not)[0], codes(but)[0])
        })
        .collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    for (not, but) in rows {
        // In the bar and in a step, which say the same.
        for (option, before, after) in [("--filter", "", ""), ("--query", "$.filter(", ")")] {
            let (wrong, all) = kept(folder.path(), option, &format!("{before}{not}{after}"));
            // A broken record never enters a query, and no filter here keeps it.
            assert!(
                wrong == 0 || wrong == all - 1,
                "{not}: keeps {wrong} of {all}"
            );
            let (some, all) = kept(folder.path(), option, &format!("{before}{but}{after}"));
            assert!(some > 0 && some < all - 1, "{but}: keeps {some} of {all}");
        }
    }
}

/// What the README and the help say of a filter in a method, where a name of the function
/// around it is known.
#[test]
fn a_filter_in_a_method_is_as_the_readme_and_the_help_say() {
    let folder = tempfile::tempdir().unwrap();
    let record = concat!(
        r#"{"level":"error","l":[null,false,0,""],"#,
        r#""items":[{"level":"error","a":1,"tags":[1,2]},{"level":"info"}]}"#,
    );
    let output = |query: &str| {
        let args = ["-", "--as", "jsonl", "--query", query].map(str::to_owned);
        let ran = export(folder.path(), &args, record);
        assert_eq!(ran.code, Some(0), "{query}: {}", ran.said);
        ran.out.trim_end().to_owned()
    };
    let items = |filter: &str| output(&format!("$.map(r => r.items.filter({filter}).length)"));
    // The `r` is the record, whose level is that of an error, and not the item.
    assert_eq!(items(r#"r.level == "error""#), "2");
    assert_eq!(items(r#"level == "error""#), "1");
    assert_eq!(output("$.map(x => x.l.filter(Boolean))"), "[]");
    assert_eq!(output("$.map(x => x.l.filter(.))"), r#"[0,""]"#);
    assert_eq!(items("a != undefined"), "2");
    assert_eq!(items("exists(a)"), "1");
    assert_eq!(items("tags.length > 1"), "0");
    assert_eq!(items("len(tags) > 1"), "1");
    // The item itself is `.`, with the words of the README and of the help.
    let paragraph = FILTERS.find("In a method the item itself is `.`").unwrap();
    let written = codes(&FILTERS[paragraph..]);
    let (right, wrong) = (written[1], written[2]);
    let tags = |some: &str| {
        let args = [
            "-",
            "--as",
            "jsonl",
            "--query",
            &format!("$.map(r => {some})"),
        ];
        export(
            folder.path(),
            &args.map(str::to_owned),
            r#"{"tags":["beta"]}"#,
        )
        .out
    };
    assert_eq!(tags(right), "true\n", "{right}");
    assert_eq!(tags(wrong), "false\n", "{wrong}");
}

/// The words of a command line, as a shell cuts it where no word has a `\`.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in line.chars() {
        match (quote, c) {
            (Some(open), _) if c == open => quote = None,
            (None, '\'' | '"') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (None, ' ') => words.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    assert!(quote.is_none(), "{line}");
    words.extend(word);
    words
}

#[test]
fn each_command_line_of_an_export_runs() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path();
    fs::write(path.join("events.jsonl"), EVENTS).unwrap();
    fs::write(path.join("orders.json"), ORDERS).unwrap();
    fs::write(
        path.join("report.query"),
        "$.filter(level == \"error\").map(r => ({id: r.id}))\n",
    )
    .unwrap();
    let shell = section(EXPORTS, "### In a shell");
    let mut lines: Vec<&str> =
        blocks(shell, "sh not run: a shell is needed for the pipes").concat();
    assert!(lines.len() >= 6, "{lines:?}");
    // And those of the README.
    let own = blocks(README, "sh").concat();
    let own: Vec<&str> = own
        .into_iter()
        .filter(|line| line.starts_with("bigjson export "))
        .collect();
    assert!(own.len() >= 2, "{own:?}");
    lines.extend(own);
    for line in lines {
        let mut words = words(line);
        let at = words
            .windows(2)
            .position(|two| two == ["bigjson", "export"])
            .unwrap_or_else(|| panic!("no export: {line}"));
        // What stands before is the program whose output is piped in.
        let input = if at > 0 { EVENTS } else { "" };
        words.drain(..at + 2);
        if let Some(end) = words.iter().position(|word| word == "|" || word == ">") {
            words.truncate(end);
        }
        let ran = export(path, &words, input);
        assert_eq!(ran.code, Some(0), "{line}: {}", ran.said);
        let written = match words
            .iter()
            .position(|word| word == "-o" || word == "--out")
        {
            Some(at) => fs::read_to_string(path.join(&words[at + 1])).unwrap(),
            None => ran.out,
        };
        assert!(!written.is_empty(), "nothing was written: {line}");
    }
}
