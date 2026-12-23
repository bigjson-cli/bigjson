//! The command line of section 13 of the design spec.

use std::net::IpAddr;
use std::path::PathBuf;

use clap::ValueEnum;
use clap::builder::PossibleValue;

use crate::protocol::FileKind;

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

    /// Log what the server does to the terminal, never the content of records
    #[arg(short, long)]
    pub verbose: bool,

    /// Files to open. For a folder, the file dialog opens there
    pub files: Vec<PathBuf>,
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
