//! `export`: writes the records of a view to a file, or offers them as a download
//! (design spec, section 11, "Save as and export").

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place, Query, Record};
use bigjson_core::error::Error;
use bigjson_core::pass::InOrder;
use bigjson_core::save::{self, Exported, Matching};

use super::filter::Held;
use super::message::refused_in_read_only;
use super::requests::Context;
use super::tab::Holder;
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::files::{Track, View, Waiter, to_core};
use crate::protocol::{ErrorCode, Export, ExportAnswer, ExportFormat, ExportTarget, FileKind};
use crate::server::App;

/// Most records that are asked for at once in a view without a filter.
const RECORDS_AT_ONCE: usize = 1_024;

pub(super) async fn answer(context: &Context, request: Export) -> Result<(), Failure> {
    let Export {
        view,
        format,
        path,
        overwrite,
        query,
        missing,
        guard,
        excel,
    } = request;
    // Ignored, any of them would give the wrong file without a word.
    let is_plain = query.is_none() && missing.is_none() && guard.is_none() && !excel;
    let format = match format {
        ExportFormat::Jsonl if is_plain => FileKind::Jsonl,
        ExportFormat::Json if is_plain => FileKind::Json,
        _ => return Err(Failure::not_yet()),
    };
    let app = &context.app;
    if app.read_only && path.is_some() {
        return Err(refused_in_read_only());
    }
    let view = {
        let hub = app.files.hub();
        let view = hub.view(&context.tab, view)?;
        context.call.end_with(Holder::File(view.file.id()));
        view
    };
    // From here on nothing depends on the view: the user may close it.
    let records = match &view.filter {
        Some(filter) => Records::Matching(filter.in_order()?, filter.failures_before()),
        None => Records::Every(EveryRecord::new(&view.track)),
    };
    let name = download_name(&view, format);
    let (file, track) = (Arc::clone(&view.file), Arc::clone(&view.track));
    drop(view);

    let target = match path {
        Some(path) => {
            let target = context.look_at_folders(move |app| target(app, &path));
            Some(target.await?)
        }
        None => None,
    };
    if matches!(records, Records::Every(_)) && !is_all_known(&track) {
        let mut waiter = Waiter::new(&track);
        waiter.wait_until_done(&app.files).await?;
    }
    let job = Job {
        app: Arc::clone(app),
        track,
        records,
        format,
        target,
        name,
        overwrite,
        cancel: context.call.cancel.clone(),
    };
    let done = app.work.run(&app.work.exports, move || job.run()).await?;
    context.note_change(&file, &done);
    context.answer(&done?);
    Ok(())
}

/// Whether every record can be asked for. Lines are found without an index.
fn is_all_known(track: &Track) -> bool {
    let progress = track.progress();
    progress.done || progress.reach >= track.bytes().size()
}

/// What the browser calls a download.
fn download_name(view: &View, format: FileKind) -> String {
    let name = Path::new(view.file.name());
    let stem = name.file_stem().unwrap_or(name.as_os_str());
    let filtered = if view.filter.is_some() {
        ".filtered"
    } else {
        ""
    };
    let extension = match format {
        FileKind::Jsonl => "jsonl",
        FileKind::Json => "json",
    };
    format!("{}{filtered}.{extension}", stem.to_string_lossy())
}

/// Where a file at this path is written. Blocks.
fn target(app: &App, path: &str) -> Result<PathBuf, Failure> {
    let target = app.browser.access().resolve_new(Path::new(path))?;
    // Also without `overwrite`: the user would be asked, and refused after that.
    if app.files.is_open_at(&target) {
        return Err(is_open(&target));
    }
    Ok(target)
}

/// An export holds only a part of an open file, so it never takes its place.
fn is_open(target: &Path) -> Failure {
    let name = target.file_name().unwrap_or(target.as_os_str());
    Failure::new(
        ErrorCode::WriteFailed,
        format!(
            "{} is open here. Choose another name.",
            name.to_string_lossy()
        ),
    )
}

/// An export that has its turn.
struct Job {
    app: Arc<App>,
    track: Arc<Track>,
    records: Records,
    format: FileKind,
    /// `None` for a download.
    target: Option<PathBuf>,
    name: String,
    overwrite: bool,
    cancel: Cancel,
}

impl Job {
    /// Blocks.
    fn run(self) -> Result<ExportAnswer, Failure> {
        let Self {
            app,
            track,
            records,
            format,
            target,
            name,
            overwrite,
            cancel,
        } = self;
        let mut records = Watched {
            records,
            app: &app,
            target: target.as_deref(),
            is_open: false,
        };
        let mut write = |path: &Path, overwrite| {
            let format = to_core(format);
            save::export(&*track, &mut records, format, path, overwrite, &cancel)
        };
        let (exported, target) = match &target {
            Some(path) => {
                let exported = write(path, overwrite);
                if records.is_open {
                    return Err(is_open(path));
                }
                let exported =
                    exported.map_err(|error| records.records.failure_of(&track, error))?;
                (exported, ExportTarget::Path(shown_path(path)))
            }
            None => {
                let path = app.downloads.place()?;
                let exported = write(&path, false);
                let exported = exported.map_err(|error| match error {
                    Error::Changed => records.records.failure_of(&track, error),
                    error => Failure::of_download(error),
                })?;
                if let Some(gate) = &app.hooks.offer_gate {
                    gate.wait(&Cancel::new());
                }
                if cancel.is_cancelled() {
                    // Nobody will fetch it.
                    let _ = std::fs::remove_file(&path);
                    return Err(Error::Cancelled.into());
                }
                let id = app.downloads.offer(path, name)?;
                (exported, ExportTarget::Download(id))
            }
        };
        let Exported { records, skipped } = exported;
        Ok(ExportAnswer {
            records,
            skipped,
            failed: 0,
            first_failed: None,
            target,
        })
    }
}

/// The records of a view, in the order of the file.
enum Records {
    /// Also how often the index had failed before its pass was opened.
    Matching(Held<InOrder>, u64),
    Every(EveryRecord),
}

impl Records {
    /// Why an export of them has failed.
    fn failure_of(&self, track: &Track, error: Error) -> Failure {
        match self {
            Self::Matching(_, failures_before) => track.failure_of_pass(error, *failures_before),
            Self::Every(_) => error.into(),
        }
    }
}

impl Matching for Records {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        match self {
            Self::Matching(matches, _) => matches.pass.next(cancel),
            Self::Every(records) => records.next(cancel),
        }
    }
}

/// All records of a container whose records are all known.
struct EveryRecord {
    track: Arc<Track>,
    from: Place,
    inclusive: bool,
}

impl EveryRecord {
    fn new(track: &Arc<Track>) -> Self {
        Self {
            track: Arc::clone(track),
            from: Place::Offset(track.extent().span.start),
            inclusive: true,
        }
    }
}

impl Matching for EveryRecord {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let query = Query {
            from: self.from,
            direction: Direction::Forward,
            count: RECORDS_AT_ONCE,
            inclusive: self.inclusive,
        };
        let found = self.track.records(&query, cancel)?;
        let Some(last) = found.records.last() else {
            return match found.end {
                End::End => Ok(None),
                // Its index was complete, so this is not the same file.
                End::More | End::Pending => Err(Error::Changed),
            };
        };
        self.from = Place::Record(last.start);
        self.inclusive = false;
        Ok(Some(found.records))
    }
}

/// Looks once more, after the last record, whether the target was opened here
/// meanwhile: an export can take minutes.
struct Watched<'a> {
    records: Records,
    app: &'a App,
    target: Option<&'a Path>,
    is_open: bool,
}

impl Matching for Watched<'_> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let next = self.records.next(cancel)?;
        if next.is_none()
            && let Some(gate) = &self.app.hooks.flush_gate
        {
            gate.wait(&Cancel::new());
        }
        if next.is_none()
            && let Some(target) = self.target
            && self.app.files.is_open_at(target)
        {
            self.is_open = true;
            // Ends the export. The caller says why.
            return Err(Error::Cancelled);
        }
        Ok(next)
    }
}
