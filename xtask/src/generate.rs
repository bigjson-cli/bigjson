//! `cargo xtask gen`: writes synthetic test files. Written in phase 0, package 0d.
//!
//! The records are those of the preview's sample data, the recipe in
//! `design/mockup/js/data.js`. A record depends only on the seed and on its
//! index, so the same options give the same bytes on every system.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod clickstream;
mod events;
mod json;
mod orders;
mod output;
pub(crate) mod random;
mod report;
pub(crate) mod size;
mod time;
mod users;
mod vocabulary;

use output::Limit;
use report::Marks;
pub(crate) use report::Tally;

/// The data sets of the recipe.
#[derive(Clone, Copy, clap::ValueEnum)]
pub(crate) enum Dataset {
    /// Requests of a web shop, as JSONL
    Events,
    /// Orders, as one JSON document
    Orders,
    /// User accounts, as JSONL
    Users,
    /// Events of a browser, as JSONL
    Clickstream,
}

impl Dataset {
    /// True for one JSON document, false for JSONL.
    fn is_document(self) -> bool {
        matches!(self, Self::Orders)
    }

    /// Where the file goes without `--out`.
    fn default_path(self) -> PathBuf {
        PathBuf::from(match self {
            Self::Events => "target/gen/events.jsonl",
            Self::Orders => "target/gen/orders.json",
            Self::Users => "target/gen/users.jsonl",
            Self::Clickstream => "target/gen/clickstream.jsonl",
        })
    }

    /// Appends record `index` to `out`.
    fn record(self, seed: u64, index: u64, out: &mut String) -> Marks {
        let make = match self {
            Self::Events => events::record,
            Self::Orders => orders::record,
            Self::Users => users::record,
            Self::Clickstream => clickstream::record,
        };
        make(seed, index, out)
    }

    /// The names and counts of the oddities that this data set can have.
    fn oddities(self, tally: &Tally) -> Vec<(&'static str, u64)> {
        match self {
            Self::Events => vec![
                ("missing-user-id", tally.missing_user_id),
                ("bad-email", tally.bad_email),
                ("latency-as-text", tally.latency_as_text),
            ],
            Self::Orders => vec![("long-notes", tally.long_notes)],
            Self::Users | Self::Clickstream => Vec::new(),
        }
    }
}

/// How much to write: exactly one of the two.
#[derive(clap::Args)]
#[group(required = true, multiple = false)]
pub(crate) struct Amount {
    /// The size of the file, such as 500MB or 1GiB (KB, MB, GB: powers of
    /// 1000; KiB, MiB, GiB: powers of 1024). Whole records are added until the
    /// file is at least this large, so it can be larger by part of a record.
    /// 0KB gives no record. For orders, the size counts the whole document
    #[arg(long, value_parser = size::parse)]
    size: Option<u64>,
    /// The number of records
    #[arg(long, value_name = "N")]
    records: Option<u64>,
}

impl Amount {
    /// Whole records until the file has at least this number of bytes.
    pub(crate) fn of_size(bytes: u64) -> Self {
        Self {
            size: Some(bytes),
            records: None,
        }
    }
}

/// Options of `cargo xtask gen`.
#[derive(clap::Args)]
pub struct Args {
    /// The data set to write
    #[arg(long, value_enum, default_value_t = Dataset::Events)]
    dataset: Dataset,
    #[command(flatten)]
    amount: Amount,
    /// Another seed gives other records; 0 gives those of the preview
    #[arg(long, value_name = "N", default_value_t = 0)]
    seed: u64,
    /// The file to write [default: target/gen/DATASET.jsonl, or .json for
    /// orders, under the current folder]
    #[arg(long, value_name = "PATH")]
    out: Option<PathBuf>,
}

/// Runs the command and returns its exit code.
pub fn run(args: Args) -> ExitCode {
    let path = args
        .out
        .clone()
        .unwrap_or_else(|| args.dataset.default_path());
    match write(args.dataset, &args.amount, args.seed, &path) {
        Ok(tally) => {
            print(args.dataset, &path, &tally);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cannot write {}: {error}", path.display());
            ExitCode::FAILURE
        }
    }
}

/// Appends event `index` of the file with this seed, without a line end. `false` when it
/// is a broken one.
pub(crate) fn push_event(seed: u64, index: u64, out: &mut String) -> bool {
    !events::record(seed, index, out).broken
}

/// Creates the file and its folders, and writes the records.
pub(crate) fn write(
    dataset: Dataset,
    amount: &Amount,
    seed: u64,
    path: &Path,
) -> io::Result<Tally> {
    if let Some(folder) = path.parent() {
        // The parent of a bare file name is the empty path.
        if !folder.as_os_str().is_empty() {
            fs::create_dir_all(folder)?;
        }
    }
    let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
    let limit = match amount.size {
        Some(size) => Limit::Size(size),
        // clap lets exactly one of the two through.
        None => Limit::Records(amount.records.unwrap_or_default()),
    };
    let tally = output::write(dataset, seed, limit, &mut out)?;
    // Dropping the writer would hide an error of the last write.
    out.flush()?;
    Ok(tally)
}

/// Prints the path, the size and the counts.
fn print(dataset: Dataset, path: &Path, tally: &Tally) {
    println!("path: {}", path.display());
    println!("bytes: {}", tally.bytes);
    println!("records: {}", tally.records);
    println!("broken: {}", tally.broken);
    for (name, count) in dataset.oddities(tally) {
        println!("{name}: {count}");
    }
}
