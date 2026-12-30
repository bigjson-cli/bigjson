//! `cargo xtask guide`: tries the user guide in `docs/guide/`.
//!
//! - **examples**: every command of an `sh` block is run, and ends as the text beside it
//!   says; a command that starts a server is asked for its page.
//! - **languages**: every `filter` and `query` block is read by the program, and every row
//!   of a marked table gives a record.
//! - **options**: the long options of `--help` and those of the guide are the same, and the
//!   README names no other one.
//! - **keys**: `keyboard.md` has the keys of the shortcuts dialog of the page.
//! - **links**: every link to a file or a heading of the repository, and every picture of
//!   an `img` or a `source`, leads somewhere. Links to the web are listed and not opened.
//!
//! How a block is marked is written at the top of `parse`.

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

/// How long one command may take. Reached only when something is wrong.
const COMMAND_TIME_MAX: Duration = Duration::from_secs(120);

/// How long what a command has started may hold its error output after it has ended.
const HELD_TIME_MAX: Duration = Duration::from_secs(5);

/// Programs whose words in a line are theirs, and not options of bigjson.
const OTHER_PROGRAMS: [&str; 7] = ["cargo", "ssh", "find", "kubectl", "npm", "npx", "git"];

/// Options of `cargo xtask guide`.
#[derive(clap::Args)]
pub struct Args {
    /// The folder with `docs/guide/` and `README.md` [default: the repository]
    #[arg(long, value_name = "DIR")]
    root: Option<PathBuf>,
    /// The program to try [default: target/release/bigjson, else the one beside xtask]
    #[arg(long, value_name = "PATH")]
    program: Option<PathBuf>,
    /// Make only this check. Can be given more than once
    #[arg(long, value_enum, value_name = "CHECK")]
    only: Vec<Check>,
}

#[derive(clap::ValueEnum, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Check {
    Examples,
    Languages,
    Options,
    Keys,
    Links,
}

/// Runs the command: 1 when something is wrong.
pub fn run(args: Args) -> ExitCode {
    match check(&args) {
        Ok(found) if found.is_empty() => ExitCode::SUCCESS,
        Ok(found) => {
            for line in found {
                println!("{line}");
            }
            ExitCode::FAILURE
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// The findings, each with its file and line.
fn check(args: &Args) -> Result<Vec<String>, String> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lies in the repository");
    let root = args.root.as_deref().unwrap_or(repository);
    let wanted = |check| args.only.is_empty() || args.only.contains(&check);
    let guide = root.join("docs").join("guide");
    let mut files: Vec<PathBuf> = fs::read_dir(&guide)
        .map_err(|error| format!("{}: {error}", guide.display()))?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ending| ending == "md"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("{}: no guide", guide.display()));
    }

    let mut found = Vec::new();
    let needs_program = [Check::Examples, Check::Languages, Check::Options]
        .into_iter()
        .any(wanted);
    let program = needs_program
        .then(|| program(args, repository))
        .transpose()?;

    if let Some(program) = &program {
        if wanted(Check::Examples) || wanted(Check::Languages) {
            // The README has examples too.
            let readme = Some(root.join("README.md")).filter(|readme| readme.is_file());
            for file in files.iter().chain(&readme) {
                let text = read(file)?;
                let name = shown(root, file);
                let mut run = Run::new(program)?;
                for (line, block) in parse(&text) {
                    let mut say = |check, why: String| {
                        if wanted(check) {
                            found.push(format!("{name}:{line}: {why}"));
                        }
                    };
                    run.block(block, wanted(Check::Examples), &mut say)?;
                }
            }
        }
        if wanted(Check::Options) {
            options(program, root, &files, &mut found)?;
        }
    }
    if wanted(Check::Keys) {
        keys(root, &mut found)?;
    }
    if wanted(Check::Links) {
        let mut all = files.clone();
        all.extend(Some(root.join("README.md")).filter(|readme| readme.is_file()));
        links(root, &all, &mut found)?;
    }
    Ok(found)
}

/// The program that is tried, as a full path.
fn program(args: &Args, repository: &Path) -> Result<PathBuf, String> {
    let name = format!("bigjson{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|own| {
        let folder = own.parent()?;
        Some(folder.join(&name))
    });
    let release = repository.join("target").join("release").join(&name);
    let candidates = match &args.program {
        Some(path) => vec![path.clone()],
        None => [Some(release), beside].into_iter().flatten().collect(),
    };
    candidates
        .iter()
        .find(|path| path.is_file())
        .map(|path| std::path::absolute(path).unwrap_or_else(|_| path.clone()))
        .ok_or_else(|| "the program is not built: cargo build --release -p bigjson".to_owned())
}

fn read(file: &Path) -> Result<String, String> {
    fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))
}

fn shown(root: &Path, file: &Path) -> String {
    let path = file.strip_prefix(root).unwrap_or(file);
    path.to_string_lossy().replace('\\', "/")
}

// ------------------------------------------------------------------- reading a guide file

/// What the checks take from a guide file.
#[derive(Debug, PartialEq)]
enum Block {
    /// A block behind `<!-- file: name -->`.
    File { name: String, body: String },
    /// A `sh` block, with what the `text` block behind it says.
    Commands {
        body: String,
        /// `sh not run: …`: the reason.
        not_run: Option<String>,
        expected: Option<Expected>,
    },
    /// A `filter` or `query` block.
    Language { language: Language, text: String },
    /// A table behind `<!-- run-table: filter on file -->`.
    Table {
        language: Language,
        file: String,
        examples: Vec<String>,
    },
    /// A mark that cannot be read.
    Wrong(String),
}

#[derive(Debug, PartialEq)]
struct Expected {
    text: String,
    code: i32,
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Language {
    Filter,
    Query,
}

impl Language {
    fn of(word: &str) -> Option<Self> {
        match word {
            "filter" => Some(Self::Filter),
            "query" => Some(Self::Query),
            _ => None,
        }
    }

    fn option(self) -> &'static str {
        match self {
            Self::Filter => "--filter",
            Self::Query => "--query",
        }
    }
}

/// The blocks of a guide file, each with the line on which it begins.
///
/// - `<!-- file: name -->` before a fenced block: the block is a file of the examples.
/// - `<!-- run-table: filter on name -->` or `query on name` before a table: the code in
///   its column `Example` is run on that file, row by row.
/// - A fenced `sh` block is run; `sh not run: reason` is not.
/// - A `text` or `text exit: N` block behind an `sh` block, with blank lines alone between
///   them, is what the last command of that block prints.
/// - Fenced `filter` and `query` blocks hold one text of that language.
///
/// A mark without its block, a `text` block that belongs to no command, and a command of
/// bigjson in a block that is not run are wrong.
fn parse(text: &str) -> Vec<(usize, Block)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks: Vec<(usize, Block)> = Vec::new();
    // A mark that waits for its block or table.
    let mut mark: Option<(usize, String)> = None;
    // Whether only blank lines came since the last `sh` block.
    let mut behind_commands = false;
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at].trim();
        let number = at + 1;
        if let Some(comment) = line
            .strip_prefix("<!--")
            .and_then(|rest| rest.strip_suffix("-->"))
        {
            let comment = comment.trim();
            if (comment.starts_with("file:") || comment.starts_with("run-table:"))
                && let Some((number, lost)) = mark.replace((number, comment.to_owned()))
            {
                let why = format!("nothing follows the mark {lost:?}");
                blocks.push((number, Block::Wrong(why)));
            }
            behind_commands = false;
        } else if let Some(fence) = fence(line) {
            let info = &line[fence.len()..];
            let indent = lines[at].len() - lines[at].trim_start().len();
            let mut body = String::new();
            at += 1;
            while at < lines.len() && lines[at].trim() != fence {
                let inner = lines[at];
                body.push_str(inner.get(indent..).unwrap_or(inner.trim_start()));
                body.push('\n');
                at += 1;
            }
            if at == lines.len() {
                blocks.push((number, Block::Wrong("the block has no end".to_owned())));
                break;
            }
            let info = info.trim();
            let (word, rest) = info.split_once(' ').unwrap_or((info, ""));
            let was_behind = std::mem::take(&mut behind_commands);
            if let Some((_, mark)) = mark.take_if(|(_, mark)| mark.starts_with("file:")) {
                let name = mark["file:".len()..].trim().to_owned();
                blocks.push((number, Block::File { name, body }));
            } else if word == "sh" && fence == "```" {
                let rest = rest.trim();
                let not_run = match rest.strip_prefix("not run") {
                    Some(reason) => Some(reason.trim_start_matches(':').trim().to_owned()),
                    None if rest.is_empty() => None,
                    None => {
                        let why = format!("an sh block is marked {rest:?}");
                        blocks.push((number, Block::Wrong(why)));
                        None
                    }
                };
                behind_commands = true;
                let expected = None;
                blocks.push((
                    number,
                    Block::Commands {
                        body,
                        not_run,
                        expected,
                    },
                ));
            } else if word == "text" && was_behind {
                let code = match rest.trim() {
                    "" => Some(0),
                    rest => rest
                        .strip_prefix("exit:")
                        .and_then(|code| code.trim().parse().ok()),
                };
                match (code, blocks.last_mut()) {
                    (Some(code), Some((_, Block::Commands { expected, .. }))) => {
                        *expected = Some(Expected { text: body, code });
                    }
                    _ => {
                        let why = format!("a text block is marked {rest:?}");
                        blocks.push((number, Block::Wrong(why)));
                    }
                }
            } else if word == "text" {
                let why = "a text block is compared only directly behind its sh block".to_owned();
                blocks.push((number, Block::Wrong(why)));
            } else if body.lines().any(is_command) {
                let why = "a command of bigjson is run only in a ```sh block".to_owned();
                blocks.push((number, Block::Wrong(why)));
            } else if let Some(language) = Language::of(word) {
                let text = body.trim_end().to_owned();
                blocks.push((number, Block::Language { language, text }));
            }
        } else if line.starts_with('|') {
            behind_commands = false;
            let from = at;
            while at < lines.len() && lines[at].trim().starts_with('|') {
                at += 1;
            }
            if let Some((marked, mark)) = mark.take_if(|(_, mark)| mark.starts_with("run-table:")) {
                let block = table(&mark["run-table:".len()..], &lines[from..at]);
                blocks.push((marked, block));
            }
            continue;
        } else if !line.is_empty() {
            behind_commands = false;
        }
        at += 1;
    }
    if let Some((number, mark)) = mark {
        let why = format!("nothing follows the mark {mark:?}");
        blocks.push((number, Block::Wrong(why)));
    }
    blocks
}

/// The fence that a line begins a block with.
fn fence(line: &str) -> Option<&'static str> {
    ["```", "~~~"]
        .into_iter()
        .find(|fence| line.starts_with(fence))
}

/// Whether a line of a block is a command of bigjson, with or without a prompt.
fn is_command(line: &str) -> bool {
    let line = line.trim_start();
    let line = line.strip_prefix("$ ").unwrap_or(line);
    line.split_whitespace().next() == Some("bigjson")
}

/// Whether a path of an example may lead out of the folder of the examples.
fn leads_out(path: &str) -> bool {
    path.starts_with(['/', '\\'])
        || Path::new(path).is_absolute()
        || path.split(['/', '\\']).any(|part| part == "..")
}

/// The first word of a command that may lead out. The texts of a filter, of a query and of
/// a value are no paths.
fn outside(args: &[String]) -> Option<&str> {
    let mut is_text = false;
    for arg in args {
        if std::mem::take(&mut is_text) {
            continue;
        }
        if ["--filter", "--query", "--missing"].contains(&arg.as_str()) {
            is_text = true;
            continue;
        }
        let value = match arg.split_once('=') {
            Some(("--filter" | "--query" | "--missing", _)) => continue,
            Some((option, value)) if option.starts_with('-') => value,
            // `-oPATH`, in one word.
            _ => arg.strip_prefix("-o").unwrap_or(arg),
        };
        if leads_out(value) {
            return Some(arg);
        }
    }
    None
}

/// A marked table: `what` is `filter on name` or `query on name`.
fn table(what: &str, rows: &[&str]) -> Block {
    let mut words = what.split_whitespace();
    let (Some(Some(language)), Some("on"), Some(file), None) = (
        words.next().map(Language::of),
        words.next(),
        words.next(),
        words.next(),
    ) else {
        return Block::Wrong(format!("a table is marked {what:?}"));
    };
    let Some(column) = cells(rows[0]).iter().position(|cell| cell == "Example") else {
        return Block::Wrong("the table has no column Example".to_owned());
    };
    let mut examples = Vec::new();
    // The second row is the line under the head.
    for row in rows.iter().skip(2) {
        let cells = cells(row);
        let code = cells.get(column).and_then(|cell| code_of(cell));
        match code {
            Some(code) => examples.push(code),
            None => return Block::Wrong(format!("a row has no example in code: {row}")),
        }
    }
    if examples.is_empty() {
        return Block::Wrong("the table has no row".to_owned());
    }
    Block::Table {
        language,
        file: file.to_owned(),
        examples,
    }
}

/// The code of a cell that holds one code span, in one or more backquotes.
fn code_of(cell: &str) -> Option<String> {
    let inner = cell.trim_start_matches('`');
    let ticks = &cell[..cell.len() - inner.len()];
    let inner = inner.strip_suffix(ticks).filter(|_| !ticks.is_empty())?;
    // Behind two backquotes, a space keeps one that is part of the code apart.
    let spaced = inner
        .strip_prefix(' ')
        .and_then(|inner| inner.strip_suffix(' '));
    Some(spaced.unwrap_or(inner).to_owned())
}

/// The cells of a table row. `\|` stands for `|`.
fn cells(row: &str) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut chars = row.trim().chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            '\\' if chars.peek() == Some(&'|') => cells.last_mut().unwrap().extend(chars.next()),
            '|' => cells.push(String::new()),
            char => cells.last_mut().unwrap().push(char),
        }
    }
    let inner = cells.len().saturating_sub(1).max(1);
    cells[1.min(inner)..inner]
        .iter()
        .map(|cell| cell.trim().to_owned())
        .collect()
}

// ------------------------------------------------------------------------ running a block

/// A folder for the examples of one guide file, removed with its `Run`.
struct Run<'a> {
    program: &'a Path,
    folder: PathBuf,
}

impl Drop for Run<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl<'a> Run<'a> {
    fn new(program: &'a Path) -> Result<Self, String> {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "bigjson-guide-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        Ok(Self { program, folder })
    }

    /// Does what a block asks. `examples` false: only what makes files is run.
    fn block(
        &mut self,
        block: Block,
        examples: bool,
        say: &mut dyn FnMut(Check, String),
    ) -> Result<(), String> {
        match block {
            Block::Wrong(why) => {
                say(Check::Examples, why.clone());
                if !examples {
                    say(Check::Languages, why);
                }
            }
            Block::File { name, .. } if leads_out(&name) => {
                let why = format!("{name}: a file of the examples lies in their folder");
                say(Check::Examples, why.clone());
                if !examples {
                    say(Check::Languages, why);
                }
            }
            Block::File { name, body } => {
                let path = self.folder.join(&name);
                let folder = path.parent().unwrap_or(&self.folder);
                fs::create_dir_all(folder)
                    .and_then(|()| fs::write(&path, body))
                    .map_err(|error| format!("{name}: {error}"))?;
            }
            Block::Commands {
                not_run: Some(reason),
                ..
            } => {
                if reason.is_empty() {
                    say(Check::Examples, "not run, without a reason".to_owned());
                }
            }
            Block::Commands { body, expected, .. } => {
                self.commands(&body, expected.as_ref(), examples, say)?;
            }
            Block::Language { language, text } => {
                fs::write(self.folder.join("probe.jsonl"), "{\"a\":1}\n")
                    .map_err(|error| error.to_string())?;
                let ran = self.export("probe.jsonl", language, &text)?;
                if ran.code != Some(0) {
                    say(
                        Check::Languages,
                        format!("this does not compile: {}", ran.said()),
                    );
                }
            }
            Block::Table {
                language,
                file,
                examples: rows,
            } => {
                for text in rows {
                    let ran = self.export(&file, language, &text)?;
                    if ran.code != Some(0) {
                        let why = format!("{text:?} does not run: {}", ran.said());
                        say(Check::Languages, why);
                    } else if ran.out.trim().is_empty() {
                        say(Check::Languages, format!("{text:?} gives no record"));
                    }
                }
            }
        }
        Ok(())
    }

    fn export(&self, file: &str, language: Language, text: &str) -> Result<Ran, String> {
        let option = format!("{}={text}", language.option());
        let args = ["export", file, "--no-cache", &option];
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        self.start(self.program, &args, None)
    }

    fn commands(
        &self,
        body: &str,
        expected: Option<&Expected>,
        examples: bool,
        say: &mut dyn FnMut(Check, String),
    ) -> Result<(), String> {
        let joined = body.replace("\\\n", " ");
        let commands: Vec<&str> = joined
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        for (at, command) in commands.iter().enumerate() {
            let expected = expected.filter(|_| at + 1 == commands.len());
            let (mut words, input) = match words(command) {
                Ok(words) => words,
                Err(why) => {
                    say(Check::Examples, format!("{command}: {why}"));
                    continue;
                }
            };
            let makes_files = words.starts_with(&["cargo".into(), "xtask".into(), "gen".into()]);
            let (program, args) = if makes_files {
                let own = std::env::current_exe().map_err(|error| error.to_string())?;
                (own, words.split_off(2))
            } else if words.first().is_some_and(|word| word == "bigjson") {
                if !examples {
                    continue;
                }
                let mut args = words.split_off(1);
                prepare(&mut args)?;
                (self.program.to_owned(), args)
            } else {
                say(
                    Check::Examples,
                    format!("{command}: only bigjson and cargo xtask gen are run; mark the block"),
                );
                continue;
            };
            let path = input.as_deref().filter(|name| leads_out(name));
            if let Some(path) = path.or_else(|| outside(&args)) {
                let why = format!("{command}: {path} leads out of the folder of the examples");
                say(Check::Examples, why.clone());
                if makes_files {
                    say(Check::Languages, why);
                }
                continue;
            }
            let input = match input {
                Some(name) => match fs::File::open(self.folder.join(&name)) {
                    Ok(file) => Some(file),
                    Err(error) => {
                        say(Check::Examples, format!("{command}: {name}: {error}"));
                        continue;
                    }
                },
                None => None,
            };
            let ran = self.start(&program, &args, input)?;
            let wrong = judge(&ran, expected, makes_files);
            if let Some(why) = wrong {
                say(Check::Examples, format!("{command}: {why}"));
                // What makes a file is needed by what follows.
                if makes_files {
                    say(Check::Languages, format!("{command}: {why}"));
                }
            }
        }
        Ok(())
    }

    /// Runs a program in the folder. A server is asked for its page and ended.
    fn start(
        &self,
        program: &Path,
        args: &[String],
        input: Option<fs::File>,
    ) -> Result<Ran, String> {
        let serves = args.first().is_none_or(|first| first != "export");
        let mut child = Command::new(program)
            .args(args)
            .current_dir(&self.folder)
            .env("BIGJSON_DATA_DIR", self.folder.join(".bigjson-data"))
            .stdin(input.map_or_else(Stdio::null, Stdio::from))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("{}: {error}", program.display()))?;
        let out = lines(child.stdout.take().expect("piped"));
        let errors = lines(child.stderr.take().expect("piped"));
        let until = Instant::now() + COMMAND_TIME_MAX;
        let mut ran = Ran::default();
        loop {
            match out.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(line) => {
                    if serves && let Some(link) = link(&line) {
                        ran.page = Some(page(&link));
                        break;
                    }
                    ran.out.push_str(&line);
                    ran.out.push('\n');
                }
                // The end of the output.
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    ran.late = true;
                    break;
                }
            }
        }
        if ran.page.is_some() || ran.late {
            let _ = child.kill();
        }
        // A program that has closed its output and does not end is ended too.
        while child
            .try_wait()
            .map_err(|error| error.to_string())?
            .is_none()
        {
            if Instant::now() > until {
                ran.late = true;
                let _ = child.kill();
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let status = child.wait().map_err(|error| error.to_string())?;
        ran.code = status.code();
        let until = Instant::now() + HELD_TIME_MAX;
        loop {
            match errors.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(line) => {
                    ran.errors.push_str(&line);
                    ran.errors.push('\n');
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    ran.held = true;
                    break;
                }
            }
        }
        Ok(ran)
    }
}

/// What a command did.
#[derive(Default)]
struct Ran {
    out: String,
    errors: String,
    code: Option<i32>,
    /// It printed a link: what was wrong when its page was asked for.
    page: Option<Result<(), String>>,
    late: bool,
    /// Something that it started still holds its error output.
    held: bool,
}

impl Ran {
    /// What a terminal shows.
    fn said(&self) -> String {
        format!("{}{}", self.errors, self.out).trim_end().to_owned()
    }
}

fn judge(ran: &Ran, expected: Option<&Expected>, makes_files: bool) -> Option<String> {
    if ran.late {
        return Some(format!("it did not end within {COMMAND_TIME_MAX:?}"));
    }
    if ran.held {
        return Some(format!(
            "something that it started still holds its error output after {HELD_TIME_MAX:?}"
        ));
    }
    if let Some(page) = &ran.page {
        return match (page, expected) {
            (Err(why), _) => Some(why.clone()),
            (Ok(()), Some(_)) => Some("it starts a server, so no text is compared".to_owned()),
            // A server that leaves a file out says so there, and serves the others.
            (Ok(()), None) if !ran.errors.trim().is_empty() => Some(format!(
                "it serves, but says on standard error: {}",
                ran.errors.trim_end()
            )),
            (Ok(()), None) => None,
        };
    }
    let code = expected.map_or(0, |expected| expected.code);
    if ran.code != Some(code) {
        return Some(format!(
            "it ended with {:?}, not with {code}: {}",
            ran.code,
            ran.said()
        ));
    }
    match expected {
        Some(expected) if !makes_files && !matches(&expected.text, &ran.said()) => Some(format!(
            "it printed\n{}\nand not\n{}",
            ran.said(),
            expected.text.trim_end()
        )),
        _ => None,
    }
}

/// The options that an example cannot be run with as written.
fn prepare(args: &mut Vec<String>) -> Result<(), String> {
    let serves = !args.iter().any(|arg| {
        ["export", "--help", "-h", "--version", "-V", "--sessions"].contains(&arg.as_str())
    });
    for at in 1..args.len() {
        if args[at - 1] == "--port" || args[at - 1] == "-p" {
            let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .and_then(|listener| listener.local_addr())
                .map_err(|error| error.to_string())?;
            args[at] = free.port().to_string();
        }
    }
    if serves && !args.iter().any(|arg| arg == "--no-open") {
        args.insert(0, "--no-open".to_owned());
    }
    Ok(())
}

/// A command as its words, and the file that `<` names.
fn words(command: &str) -> Result<(Vec<String>, Option<String>), String> {
    let mut words = Vec::new();
    let mut input = None;
    let mut word: Option<String> = None;
    let mut redirect = false;
    let mut chars = command.chars().chain([' ']);
    let mut end = |word: &mut Option<String>, redirect: &mut bool| {
        if let Some(word) = word.take() {
            if std::mem::take(redirect) {
                input = Some(word);
            } else {
                words.push(word);
            }
        }
    };
    while let Some(char) = chars.next() {
        match char {
            ' ' | '\t' => end(&mut word, &mut redirect),
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(char) => word.push(char),
                        None => return Err("a quote has no end".to_owned()),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(next @ ('"' | '\\' | '$' | '`')) => word.push(next),
                            Some(next) => word.extend(['\\', next]),
                            None => return Err("a quote has no end".to_owned()),
                        },
                        Some('$' | '`') => return Err("the shell would change this".to_owned()),
                        Some(char) => word.push(char),
                        None => return Err("a quote has no end".to_owned()),
                    }
                }
            }
            '<' => {
                end(&mut word, &mut redirect);
                redirect = true;
            }
            '|' | '&' | ';' | '>' | '$' | '`' | '(' | ')' | '*' | '?' | '\\' => {
                return Err(format!("{char} needs a shell; quote it or mark the block"));
            }
            char => word.get_or_insert_default().push(char),
        }
    }
    Ok((words, input))
}

/// Each line of a stream, as it comes.
fn lines(stream: impl Read + Send + 'static) -> Receiver<String> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let mut stream = BufReader::new(stream);
        let mut line = Vec::new();
        while stream
            .read_until(b'\n', &mut line)
            .is_ok_and(|read| read > 0)
        {
            let text = String::from_utf8_lossy(&line);
            if sender
                .send(text.trim_end_matches(['\n', '\r']).to_owned())
                .is_err()
            {
                break;
            }
            line.clear();
        }
    });
    receiver
}

/// The link in a line, if it has one.
fn link(line: &str) -> Option<String> {
    let at = line.find("http://127.0.0.1:")?;
    let rest = &line[at..];
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    rest[..end].contains("/?t=").then(|| rest[..end].to_owned())
}

/// Asks for the page of a link.
fn page(link: &str) -> Result<(), String> {
    let ask = || -> std::io::Result<String> {
        let rest = link.trim_start_matches("http://");
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let mut stream = TcpStream::connect(host)?;
        stream.set_read_timeout(Some(COMMAND_TIME_MAX))?;
        write!(
            stream,
            "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )?;
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer)?;
        Ok(String::from_utf8_lossy(&answer).into_owned())
    };
    let answer = ask().map_err(|error| format!("its page cannot be asked for: {error}"))?;
    let status = answer.lines().next().unwrap_or_default();
    let without_page = std::env::var_os("BIGJSON_REQUIRE_PAGE").is_none()
        && answer.contains("built without its page");
    if status.contains(" 200 ") || without_page {
        Ok(())
    } else {
        Err(format!("its page answered {status:?}"))
    }
}

/// Whether `actual` is what `expected` says. `…` stands for any text within a line; a line
/// of `…` alone for any lines.
fn matches(expected: &str, actual: &str) -> bool {
    let expected: Vec<&str> = expected.trim_end().lines().collect();
    let actual: Vec<&str> = actual.trim_end().lines().collect();
    lines_match(&expected, &actual)
}

fn lines_match(expected: &[&str], actual: &[&str]) -> bool {
    match expected.split_first() {
        None => actual.is_empty(),
        Some((&"…", rest)) => (0..=actual.len()).any(|from| lines_match(rest, &actual[from..])),
        Some((first, rest)) => actual
            .split_first()
            .is_some_and(|(line, more)| line_matches(first, line) && lines_match(rest, more)),
    }
}

fn line_matches(expected: &str, actual: &str) -> bool {
    let mut parts = expected.split('…');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = actual.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

// ------------------------------------------------------------------------------- options

/// The long options that `--help` and `export --help` define, against those of the guide.
fn options(
    program: &Path,
    root: &Path,
    files: &[PathBuf],
    found: &mut Vec<String>,
) -> Result<(), String> {
    let mut defined = BTreeSet::new();
    for args in [&["--help"][..], &["export", "--help"]] {
        let output = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| error.to_string())?;
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let line = line.trim_start();
            if line.starts_with('-') {
                defined.extend(long_options(line).into_iter().take(1));
            }
        }
    }
    let mut named = BTreeSet::new();
    // The README has to name no option, but none that there is not.
    let readme = Some(root.join("README.md")).filter(|readme| readme.is_file());
    for file in files.iter().chain(&readme) {
        let is_guide = readme.as_ref() != Some(file);
        for (at, line) in read(file)?.lines().enumerate() {
            for part in line.split('|') {
                let command = part.trim_start().trim_start_matches('`');
                let first = command.split_whitespace().next().unwrap_or_default();
                // Behind `ssh` stands a command of bigjson for the other computer.
                let part = match first {
                    "ssh" => part.find("bigjson ").map_or("", |at| &part[at..]),
                    first if OTHER_PROGRAMS.contains(&first) => "",
                    _ => part,
                };
                for option in long_options(part) {
                    if !defined.contains(&option) {
                        let name = shown(root, file);
                        found.push(format!("{name}:{}: there is no option {option}", at + 1));
                    }
                    if is_guide {
                        named.insert(option);
                    }
                }
            }
        }
    }
    for option in defined.difference(&named) {
        found.push(format!(
            "docs/guide: {option} is in --help and not in the guide"
        ));
    }
    Ok(())
}

/// The words of a line that begin with `--` and a letter.
fn long_options(line: &str) -> Vec<String> {
    let mut options = Vec::new();
    for (at, _) in line.match_indices("--") {
        let before = line[..at].chars().next_back();
        if before.is_some_and(|char| char == '-' || char.is_alphanumeric()) {
            continue;
        }
        let name: String = line[at + 2..]
            .chars()
            .take_while(|char| char.is_ascii_lowercase() || *char == '-')
            .collect();
        let name = name.trim_end_matches('-');
        if name.starts_with(|char: char| char.is_ascii_lowercase()) {
            options.push(format!("--{name}"));
        }
    }
    options
}

// ---------------------------------------------------------------------------------- keys

/// The keys that the shortcuts dialog lists, against those of the first column of the tables
/// of `keyboard.md`.
fn keys(root: &Path, found: &mut Vec<String>) -> Result<(), String> {
    let code = read(&root.join("web/src/help.ts"))?;
    let texts = read(&root.join("crates/bigjson-text/texts/help_dialog.toml"))?;
    let page = keys_of_the_page(&code, &texts);
    if page.is_empty() {
        return Err("web/src/help.ts: no keys were found".to_owned());
    }
    let file = root.join("docs/guide/keyboard.md");
    let mut guide = BTreeSet::new();
    for line in read(&file)?.lines().filter(|line| line.starts_with('|')) {
        if let Some(cell) = cells(line).first() {
            // The code of the cell is every other part of it.
            let code = cell.split('`').skip(1).step_by(2);
            guide.extend(code.map(str::to_owned));
        }
    }
    for key in page.difference(&guide) {
        found.push(format!(
            "docs/guide/keyboard.md: the key `{key}` of the page is missing"
        ));
    }
    for key in guide.difference(&page) {
        found.push(format!(
            "docs/guide/keyboard.md: the page has no key `{key}`"
        ));
    }
    Ok(())
}

/// What `help.ts` lists: `data('X')`, `keyLabel('X')`, which is `Ctrl X`, and the texts of
/// the kind `label`, which stand in the place of a key.
fn keys_of_the_page(code: &str, texts: &str) -> BTreeSet<String> {
    let from = code.find("const shortcuts").unwrap_or(0);
    let to = code.find("function openHelp").unwrap_or(code.len());
    let listed = &code[from..to];
    let quoted = |start: &str| {
        listed
            .split(start)
            .skip(1)
            .filter_map(|rest| rest.split_once('\''))
            .collect::<Vec<_>>()
    };
    let mut keys: BTreeSet<String> = quoted("data('")
        .into_iter()
        .map(|(key, _)| key.to_owned())
        .collect();
    for (key, rest) in quoted("keyLabel('") {
        let shift = if rest.starts_with(", true") {
            "Shift "
        } else {
            ""
        };
        keys.insert(format!("Ctrl {shift}{key}"));
    }
    let used: BTreeSet<String> = listed
        .split("helpDialog.")
        .skip(1)
        .map(|rest| {
            let name = rest.chars().take_while(char::is_ascii_alphanumeric);
            // `doubleClick` is `double_click` in the catalogue.
            name.fold(String::new(), |mut id, char| {
                if char.is_ascii_uppercase() {
                    id.push('_');
                }
                id.push(char.to_ascii_lowercase());
                id
            })
        })
        .collect();
    let (mut id, mut is_label) = ("", false);
    for line in texts.lines() {
        if let Some(name) = line.strip_prefix('[') {
            (id, is_label) = (name.trim_end_matches(']'), false);
        } else if line == "kind = \"label\"" {
            is_label = true;
        } else if is_label
            && used.contains(id)
            && let Some(text) = line.strip_prefix("text = \"")
        {
            keys.insert(text.trim_end_matches('"').to_owned());
        }
    }
    keys
}

// --------------------------------------------------------------------------------- links

/// Whether every link to a file or a heading leads somewhere.
fn links(root: &Path, files: &[PathBuf], found: &mut Vec<String>) -> Result<(), String> {
    let mut web = BTreeSet::new();
    for file in files {
        let folder = file.parent().unwrap_or(root);
        for (line, target) in targets(&read(file)?) {
            if target.starts_with("http://") || target.starts_with("https://") {
                web.insert(target);
                continue;
            }
            let (path, heading) = target.split_once('#').unwrap_or((&target, ""));
            let to = if path.is_empty() {
                file.clone()
            } else {
                folder.join(path)
            };
            let name = shown(root, file);
            if !to.exists() {
                found.push(format!("{name}:{line}: there is no file {target}"));
            } else if !heading.is_empty() && !headings(&read(&to)?).contains(heading) {
                found.push(format!("{name}:{line}: there is no heading {target}"));
            }
        }
    }
    for link in web {
        println!("to the web, not opened: {link}");
    }
    Ok(())
}

/// The targets of the links of a text and of its pictures in HTML, outside of code.
fn targets(text: &str) -> Vec<(usize, String)> {
    let mut targets = Vec::new();
    for (at, line) in prose(text) {
        // Every other part of a line is in backquotes.
        let outside: String = line.split('`').step_by(2).collect();
        for (from, _) in outside.match_indices("](") {
            let rest = &outside[from + 2..];
            if let Some(end) = rest.find(')') {
                targets.push((at, rest[..end].to_owned()));
            }
        }
        // `src` of an `img`, and `srcset` of a `source`, which can name several.
        for attribute in ["src=\"", "srcset=\""] {
            for (from, _) in outside.match_indices(attribute) {
                let rest = &outside[from + attribute.len()..];
                let value = &rest[..rest.find('"').unwrap_or(rest.len())];
                for picture in value.split(',') {
                    if let Some(path) = picture.split_whitespace().next() {
                        targets.push((at, path.to_owned()));
                    }
                }
            }
        }
    }
    targets
}

/// The lines that are not in a fenced block, with their numbers.
fn prose(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut fenced = None;
    text.lines().enumerate().filter_map(move |(at, line)| {
        match (fenced, fence(line.trim_start())) {
            (None, Some(begins)) => fenced = Some(begins),
            (Some(open), Some(ends)) if open == ends => fenced = None,
            _ => return fenced.is_none().then_some((at + 1, line)),
        }
        None
    })
}

/// The anchors of the headings, as GitHub makes them.
fn headings(text: &str) -> BTreeSet<String> {
    let mut anchors = BTreeSet::new();
    for (_, line) in prose(text) {
        if !line.starts_with('#') {
            continue;
        }
        let title = line.trim_start_matches('#').trim();
        let slug: String = title
            .to_lowercase()
            .chars()
            .filter_map(|char| match char {
                ' ' => Some('-'),
                '-' | '_' => Some(char),
                char => char.is_alphanumeric().then_some(char),
            })
            .collect();
        let mut anchor = slug.clone();
        let mut number = 0;
        while !anchors.insert(anchor) {
            number += 1;
            anchor = format!("{slug}-{number}");
        }
    }
    anchors
}
