//! The command line of section 13 of the design spec.

use std::net::IpAddr;
use std::path::PathBuf;

use clap::builder::PossibleValue;
use clap::{ArgMatches, Args, Command, Error, FromArgMatches, ValueEnum};

use crate::protocol::FileKind;
use crate::saved_sessions::checked_name;

/// View, filter and edit very large JSON and JSONL files in the browser
//
// The comments of the fields are the text of `--help`. Nothing is checked
// against the disk here.
#[derive(Clone, Debug, PartialEq, Eq, clap::Parser)]
#[command(name = "bigjson", version)]
pub struct Options {
    /// Use this port
    #[arg(short, long)]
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
    fn augment_args(command: Command) -> Command {
        SourceArgs::augment_args(command)
    }

    fn augment_args_for_update(command: Command) -> Command {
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
