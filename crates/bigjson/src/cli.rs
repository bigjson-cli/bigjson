//! The command line: section 13 of the design spec, and `bigjson export` of
//! section 11a.

use std::ffi::OsString;
use std::net::IpAddr;
use std::path::PathBuf;

use clap::builder::PossibleValue;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{ArgMatches, Args, CommandFactory, Error, FromArgMatches, Parser, ValueEnum};

use bigjson_text::terminal;

use crate::protocol::{ExportFormat, FileKind};
use crate::saved_sessions::checked_name;

/// What the words of the command line ask for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Show files in the browser.
    Serve(Options),
    /// `export` is the first word.
    Export(ExportOptions),
}

impl Command {
    /// Reads all words, the name of the program included.
    ///
    /// # Errors
    ///
    /// That of clap: a wrong option, `--help`, `--version`. Its `exit` ends the program
    /// with the right code.
    pub fn try_from_words(words: impl IntoIterator<Item = OsString>) -> Result<Self, Error> {
        let mut words: Vec<OsString> = words.into_iter().collect();
        if words.get(1).is_some_and(|word| word == "export") {
            // What is left begins with a name of the program, as clap wants it.
            words.remove(0);
            ExportOptions::try_parse_from(&words)
                .map(Self::Export)
                .map_err(|error| explained(error, &words))
        } else {
            Options::try_parse_from(words).map(Self::Serve)
        }
    }
}

/// View, filter and edit very large JSON and JSONL files in the browser
//
// The comments of the fields are the text of `--help`. Nothing is checked
// against the disk here.
#[derive(Clone, Debug, PartialEq, Eq, clap::Parser)]
#[command(
    name = "bigjson",
    version,
    after_help = "bigjson export writes records to a file or to standard output. \
                  See bigjson export --help."
)]
pub struct Options {
    #[arg(short, long, help = terminal::PORT.as_str())]
    pub port: Option<u16>,

    /// Bind this address instead of 127.0.0.1. Anyone on the network who has
    /// the link can then reach the files
    #[arg(long, value_name = "ADDR")]
    pub host: Option<IpAddr>,

    /// Do not open the browser
    #[arg(long)]
    pub no_open: bool,

    /// No editing and no saving
    #[arg(long)]
    pub read_only: bool,

    /// Limit file access to this folder. Can be given more than once
    #[arg(long, value_name = "DIR")]
    pub root: Vec<PathBuf>,

    /// Treat the given files as this kind
    #[arg(long = "as", value_name = "KIND")]
    pub kind: Option<FileKind>,

    /// Do not read or write the index cache
    #[arg(long)]
    pub no_cache: bool,

    /// Empty the cache folder first
    #[arg(long)]
    pub clear_cache: bool,

    /// Open this session, or make it. It remembers the files, their filters,
    /// places and indexes. Files that are given too are added to it
    #[arg(long, value_name = "NAME", value_parser = session_name)]
    pub session: Option<String>,

    /// Keep the sessions in this folder instead of your data folder
    #[arg(long, value_name = "DIR")]
    pub session_dir: Option<PathBuf>,

    /// List the sessions and exit
    #[arg(long)]
    pub sessions: bool,

    /// Log what the server does to the terminal, never the content of records
    #[arg(short, long)]
    pub verbose: bool,

    #[command(flatten)]
    pub sources: Sources,
}

fn session_name(name: &str) -> Result<String, String> {
    checked_name(name).map_err(|failure| failure.message)
}

/// Write the records of a file, or what a query makes of them, without the browser
//
// Section 11a of the design spec. The comments of the fields are the text of
// `--help`. Whether the filter, the query and the value of `--missing` can be
// read is not checked here.
#[derive(Clone, Debug, PartialEq, Eq, clap::Parser)]
#[command(name = "bigjson export", bin_name = "bigjson export", version)]
pub struct ExportOptions {
    /// The file to read, or - for standard input. That is first copied to the disk,
    /// to its end, and the copy is deleted when the command ends. One line alone
    /// is read as a document: for a log, give --as jsonl
    pub file: PathBuf,

    /// Only the records that match this filter, written as in the filter bar.
    /// One that begins with - is given as --filter=TEXT
    #[arg(long, value_name = "TEXT")]
    pub filter: Option<String>,

    /// Write what this query makes of the records, such as
    /// '$.map(r => ({id: r.id}))'. Without a query they are written as they are
    #[arg(long, value_name = "TEXT", conflicts_with = "query_file")]
    pub query: Option<String>,

    /// Read the query from this file
    #[arg(long, value_name = "PATH")]
    pub query_file: Option<PathBuf>,

    /// Write this format. Without it, the ending of --out tells the format,
    /// and otherwise it is jsonl
    #[arg(long, value_name = "FORMAT")]
    pub format: Option<ExportFormat>,

    /// What stands for a value that is not there: omit leaves it out, and any
    /// JSON is written in its place, such as null or '"-"'
    #[arg(
        long,
        value_name = "omit|JSON",
        default_value = "omit",
        allow_hyphen_values = true,
        value_parser = missing_value
    )]
    pub missing: String,

    /// Do not put a ' before texts that begin with =, +, - or @. Spreadsheets
    /// run such cells of a table as formulas
    #[arg(long)]
    pub no_guard: bool,

    /// Begin a table with the mark that Excel needs to read UTF-8
    #[arg(long)]
    pub excel: bool,

    /// Export this list inside a JSON document, not its top, such as
    /// data.orders
    #[arg(long = "in", value_name = "PATH")]
    pub container: Option<String>,

    /// Write to this file instead of standard output
    #[arg(short, long, value_name = "PATH")]
    pub out: Option<PathBuf>,

    /// Replace the file of --out if it exists
    #[arg(long, requires = "out")]
    pub overwrite: bool,

    /// Treat the file as this kind
    #[arg(long = "as", value_name = "KIND")]
    pub kind: Option<FileKind>,

    /// Do not read or write the index cache
    #[arg(long)]
    pub no_cache: bool,
}

/// Refuses the option that stands where the value was forgotten. The only JSON
/// that begins with `-` is a number.
fn missing_value(text: &str) -> Result<String, String> {
    match text.strip_prefix('-') {
        Some(rest) if !rest.starts_with(|first: char| first.is_ascii_digit()) => {
            Err("give omit or JSON, such as null".to_owned())
        }
        _ => Ok(text.to_owned()),
    }
}

/// Clap tells of the first word that it has no place for. When that comes from an
/// option before it whose value looks like an option, this says so.
//
// The words of the user are not repeated: they can hold quotes and control characters.
fn explained(mut error: Error, words: &[OsString]) -> Error {
    if error.kind() != ErrorKind::UnknownArgument {
        return error;
    }
    let mut pairs = words.windows(2);
    while let Some([option, value]) = pairs.next()
        && option != "--"
    {
        let Some(option) = option.to_str() else {
            continue;
        };
        match option {
            "--missing"
                if value
                    .to_str()
                    .is_some_and(|text| missing_value(text).is_err()) =>
            {
                return ExportOptions::command().error(
                    ErrorKind::InvalidValue,
                    "a value is required for '--missing <omit|JSON>' but none was supplied",
                );
            }
            "--filter" | "--query" | "--in"
                if value != "--" && value.as_encoded_bytes().starts_with(b"-") =>
            {
                let tip =
                    format!("a text that begins with - is joined to its option: {option}='…'");
                error.insert(
                    ContextKind::Suggested,
                    ContextValue::StyledStrs(vec![tip.into()]),
                );
                return error;
            }
            _ => {}
        }
    }
    error
}

/// What to open (design spec, section 13, "Several files at once").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// In the order of the command line, in which the files open.
    pub list: Vec<Source>,
    /// Also the subfolders of each [`Source::Folder`].
    pub recursive: bool,
    /// Many files are fine.
    pub yes: bool,
}

/// One way in which files were given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A plain argument: a file, or a folder for the file dialog.
    File(PathBuf),
    /// `--from-file`.
    Manifest(PathBuf),
    /// `--from-dir`.
    Folder(PathBuf),
    /// `--from-pipe`. There is one at most.
    Input(Input),
}

/// What standard input holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Input {
    /// JSON or JSONL to show
    Data,
    /// A list of files to open, one path on each line
    Paths,
    /// The same with a zero byte after each path, as from `find -print0`
    Paths0,
}

impl Sources {
    /// What standard input is to be read for, if at all.
    #[must_use]
    pub fn input(&self) -> Option<Input> {
        self.list.iter().find_map(|source| match source {
            Source::Input(input) => Some(*input),
            _ => None,
        })
    }
}

/// The arguments of [`Sources`] as clap reads them: each option for itself.
#[derive(clap::Args)]
struct SourceArgs {
    /// Files to open. For a folder, the file dialog opens there
    files: Vec<PathBuf>,

    /// Open the files that this JSON file names: ["a.json", "logs/b.jsonl"].
    /// Relative paths count from its folder. An entry can also be
    /// {"path": "a.log", "as": "jsonl"}. Can be given more than once
    #[arg(long, value_name = "MANIFEST")]
    from_file: Vec<PathBuf>,

    /// Open the JSON and JSONL files in this folder. Can be given more than
    /// once
    #[arg(long, value_name = "DIR")]
    from_dir: Vec<PathBuf>,

    /// With --from-dir: also the files in its subfolders, but not in hidden
    /// ones, in node_modules or behind links
    #[arg(long, requires = "from_dir")]
    recursive: bool,

    /// Read what is piped into bigjson. Data is shown while it arrives, from a
    /// copy that is deleted when bigjson ends, unless a session is open
    #[arg(
        long,
        value_name = "WHAT",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "data"
    )]
    from_pipe: Option<Input>,

    /// Open more than 100 files from --from-file, --from-dir and --from-pipe
    #[arg(long)]
    yes: bool,
}

impl Args for Sources {
    fn augment_args(command: clap::Command) -> clap::Command {
        SourceArgs::augment_args(command)
    }

    fn augment_args_for_update(command: clap::Command) -> clap::Command {
        SourceArgs::augment_args_for_update(command)
    }
}

/// Written by hand, because clap gives the values of each option apart, and the
/// files open in the order in which they were given.
impl FromArgMatches for Sources {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, Error> {
        let args = SourceArgs::from_arg_matches(matches)?;
        let places = |id: &str| matches.indices_of(id).into_iter().flatten();
        let mut list: Vec<(usize, Source)> = Vec::new();
        list.extend(places("files").zip(args.files.into_iter().map(Source::File)));
        list.extend(places("from_file").zip(args.from_file.into_iter().map(Source::Manifest)));
        list.extend(places("from_dir").zip(args.from_dir.into_iter().map(Source::Folder)));
        list.extend(places("from_pipe").zip(args.from_pipe.map(Source::Input)));
        list.sort_by_key(|(place, _)| *place);
        Ok(Self {
            list: list.into_iter().map(|(_, source)| source).collect(),
            recursive: args.recursive,
            yes: args.yes,
        })
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

/// Written by hand, because the protocol types know nothing of the command
/// line.
impl ValueEnum for ExportFormat {
    fn value_variants<'a>() -> &'a [Self] {
        &[Self::Jsonl, Self::Json, Self::Csv, Self::Tsv]
    }

    fn to_possible_value(&self) -> Option<PossibleValue> {
        Some(PossibleValue::new(match self {
            Self::Jsonl => "jsonl",
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
        }))
    }
}

/// By hand too, for the same reason.
impl ValueEnum for FileKind {
    fn value_variants<'a>() -> &'a [Self] {
        &[Self::Json, Self::Jsonl]
    }

    fn to_possible_value(&self) -> Option<PossibleValue> {
        Some(PossibleValue::new(match self {
            Self::Json => "json",
            Self::Jsonl => "jsonl",
        }))
    }
}
