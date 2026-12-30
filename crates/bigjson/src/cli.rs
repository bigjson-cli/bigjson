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

// The texts of `--help` are in the catalogue, area `terminal`. Nothing is checked
// against the disk here.
#[derive(Clone, Debug, PartialEq, Eq, clap::Parser)]
#[command(
    name = "bigjson",
    version,
    about = terminal::ABOUT.as_str(),
    after_help = terminal::AFTER_HELP.as_str()
)]
pub struct Options {
    #[arg(short, long, help = terminal::PORT.as_str())]
    pub port: Option<u16>,

    #[arg(long, value_name = "ADDR", help = terminal::HELP_HOST.as_str())]
    pub host: Option<IpAddr>,

    #[arg(long, help = terminal::HELP_NO_OPEN.as_str())]
    pub no_open: bool,

    #[arg(long, help = terminal::HELP_READ_ONLY.as_str())]
    pub read_only: bool,

    #[arg(long, value_name = "DIR", help = terminal::HELP_ROOT.as_str())]
    pub root: Vec<PathBuf>,

    #[arg(long = "as", value_name = "KIND", help = terminal::HELP_KIND_OF_FILES.as_str())]
    pub kind: Option<FileKind>,

    #[arg(long, help = terminal::HELP_NO_CACHE.as_str())]
    pub no_cache: bool,

    #[arg(long, help = terminal::HELP_CLEAR_CACHE.as_str())]
    pub clear_cache: bool,

    #[arg(long, value_name = "NAME", value_parser = session_name, help = terminal::HELP_SESSION.as_str())]
    pub session: Option<String>,

    #[arg(long, value_name = "DIR", help = terminal::HELP_SESSION_DIR.as_str())]
    pub session_dir: Option<PathBuf>,

    #[arg(long, help = terminal::HELP_SESSIONS.as_str())]
    pub sessions: bool,

    #[arg(short, long, help = terminal::HELP_VERBOSE.as_str())]
    pub verbose: bool,

    #[command(flatten)]
    pub sources: Sources,
}

fn session_name(name: &str) -> Result<String, String> {
    checked_name(name).map_err(|failure| failure.message().to_owned())
}

// Section 11a of the design spec. The texts of `--help` are in the catalogue, area
// `terminal`. Whether the filter, the query and the value of `--missing` can be read is
// not checked here.
#[derive(Clone, Debug, PartialEq, Eq, clap::Parser)]
// not a text: the name of the command
#[command(name = "bigjson export", bin_name = "bigjson export", version,
    about = terminal::EXPORT_ABOUT.as_str())]
pub struct ExportOptions {
    #[arg(help = terminal::HELP_FILE.as_str())]
    pub file: PathBuf,

    #[arg(long, value_name = "TEXT", help = terminal::HELP_FILTER.as_str())]
    pub filter: Option<String>,

    #[arg(long, value_name = "TEXT", conflicts_with = "query_file", help = terminal::HELP_QUERY.as_str())]
    pub query: Option<String>,

    #[arg(long, value_name = "PATH", help = terminal::HELP_QUERY_FILE.as_str())]
    pub query_file: Option<PathBuf>,

    #[arg(long, value_name = "FORMAT", help = terminal::HELP_FORMAT.as_str())]
    pub format: Option<ExportFormat>,

    #[arg(
        long,
        value_name = "omit|JSON",
        default_value = "omit",
        allow_hyphen_values = true,
        value_parser = missing_value, help = terminal::HELP_MISSING.as_str())]
    pub missing: String,

    #[arg(long, help = terminal::HELP_NO_GUARD.as_str())]
    pub no_guard: bool,

    #[arg(long, help = terminal::HELP_EXCEL.as_str())]
    pub excel: bool,

    #[arg(long = "in", value_name = "PATH", help = terminal::HELP_IN.as_str())]
    pub container: Option<String>,

    #[arg(short, long, value_name = "PATH", help = terminal::HELP_OUT.as_str())]
    pub out: Option<PathBuf>,

    #[arg(long, requires = "out", help = terminal::HELP_OVERWRITE.as_str())]
    pub overwrite: bool,

    #[arg(long = "as", value_name = "KIND", help = terminal::HELP_KIND_OF_FILE.as_str())]
    pub kind: Option<FileKind>,

    #[arg(long, help = terminal::HELP_NO_CACHE.as_str())]
    pub no_cache: bool,
}

/// Refuses the option that stands where the value was forgotten. The only JSON
/// that begins with `-` is a number.
fn missing_value(text: &str) -> Result<String, String> {
    match text.strip_prefix('-') {
        Some(rest) if !rest.starts_with(|first: char| first.is_ascii_digit()) => {
            Err(terminal::MISSING_WANTS.to_string())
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
                return ExportOptions::command()
                    .error(ErrorKind::InvalidValue, terminal::MISSING_NONE.as_str());
            }
            "--filter" | "--query" | "--in"
                if value != "--" && value.as_encoded_bytes().starts_with(b"-") =>
            {
                let tip = String::from(terminal::joined_to_option(option));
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
    #[value(help = terminal::HELP_INPUT_DATA.as_str())]
    Data,
    #[value(help = terminal::HELP_INPUT_PATHS.as_str())]
    Paths,
    #[value(help = terminal::HELP_INPUT_PATHS0.as_str())]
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
    #[arg(help = terminal::HELP_FILES.as_str())]
    files: Vec<PathBuf>,

    #[arg(long, value_name = "MANIFEST", help = terminal::HELP_FROM_FILE.as_str())]
    from_file: Vec<PathBuf>,

    #[arg(long, value_name = "DIR", help = terminal::HELP_FROM_DIR.as_str())]
    from_dir: Vec<PathBuf>,

    #[arg(long, requires = "from_dir", help = terminal::HELP_RECURSIVE.as_str())]
    recursive: bool,

    #[arg(
        long,
        value_name = "WHAT",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "data", help = terminal::HELP_FROM_PIPE.as_str())]
    from_pipe: Option<Input>,

    #[arg(long, help = terminal::HELP_YES.as_str())]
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
