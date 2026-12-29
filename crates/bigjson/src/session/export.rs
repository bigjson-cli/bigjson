//! `export`: writes the records of a view, or what a query makes of them, to a file, or
//! offers them as a download (design spec, section 11, "Save as and export", and section
//! 11a).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::profile::Profile;
use bigjson_core::save::{Counted, To};
use bigjson_text::{exporting, saving};
use tokio::sync::OwnedSemaphorePermit;

use super::message::refused_in_read_only;
use super::requests::Context;
use super::tab::Holder;
use crate::browse::shown_path;
use crate::export::{Plan, Settings, Taken, beside_index};
use crate::failure::Failure;
use crate::files::{File, View, Waiter};
use crate::prefs::check_query_length;
use crate::protocol::{ErrorCode, Export, ExportAnswer, ExportFormat, ExportTarget, MissingValue};
use crate::server::App;
use crate::server::work::Work;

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
    let app = &context.app;
    if app.read_only && path.is_some() {
        return Err(refused_in_read_only());
    }
    let settings = Settings {
        format,
        query,
        missing: missing.unwrap_or(MissingValue::Omit),
        guard: guard.unwrap_or(true),
        excel,
    };
    let view = {
        let hub = app.files.hub();
        let view = hub.view(&context.tab, view)?;
        context.call.end_with(Holder::File(view.file.id()));
        view
    };
    // From here on nothing depends on the view: the user may close it.
    let name = download_name(&view, format);
    let (file, track) = (Arc::clone(&view.file), Arc::clone(&view.track));
    let taken = taken_of(app, view).await?;
    // After the pass was opened, as for a view: an index that fails ends it.
    app.files.start_track(&track);

    // A wrong query is told before anything else is looked at. The one of the fields has
    // to wait for them, and a file that cannot be written is told before that.
    let mut plan = None;
    if settings.needs_fields() {
        settings.missing()?;
    } else {
        plan = Some(read_plan(&app.work, settings.clone(), None).await?);
    }
    let target = match path {
        Some(path) => {
            let target = context.look_at_folders(move |app| target(app, &path));
            Some(target.await?)
        }
        None => None,
    };
    let plan = match plan {
        Some(plan) => plan,
        None => {
            let profile = app.files.final_profile(&track).await;
            context.note_change(&file, &profile);
            read_plan(&app.work, settings, Some(profile?)).await?
        }
    };
    if taken.waits_for_index(&plan.plan) {
        let mut waiter = Waiter::new(&track);
        waiter.wait_until_done(&app.files).await?;
    }
    // The file can grow, or its index fail, while others are written.
    let place = Work::place(&app.work.exports).await;
    let is_made = matches!(plan.plan, Plan::Made { .. });
    let job = Job {
        app: Arc::clone(app),
        file: Arc::clone(&file),
        taken,
        plan,
        target,
        name,
        overwrite,
        cancel: context.call.cancel.clone(),
    };
    let written = async { app.work.run_at(place, move || job.run()).await? };
    let done = if is_made {
        beside_index(&app.files, &track, &context.call.cancel, written).await
    } else {
        // It has all of its index, or a pass that ends with it.
        written.await
    };
    context.note_change(&file, &done);
    context.answer(&done?);
    Ok(())
}

/// The records of a view as they look now, for somebody who goes on without it.
pub(super) async fn taken_of(app: &App, view: Arc<View>) -> Result<Taken, Failure> {
    let files = app.files.clone();
    let take = move || {
        let track = Arc::clone(&view.track);
        match &view.filter {
            Some(filter) => Taken::matching(&files, track, filter),
            None => {
                let moment = files.moment(&view.file, &track);
                Ok(Taken::every(&files, track, moment))
            }
        }
    };
    // It can wait for another request that takes the filter to a new state.
    app.work.run(&app.work.records, take).await?
}

/// What is to be made of the records, and the place of its query.
struct Planned {
    plan: Plan,
    _place: Option<OwnedSemaphorePermit>,
}

/// Reads the query of an export, when there is room for it.
async fn read_plan(
    work: &Work,
    settings: Settings,
    profile: Option<Arc<Profile>>,
) -> Result<Planned, Failure> {
    if !settings.is_made() {
        let plan = settings.plan(None)?;
        return Ok(Planned { plan, _place: None });
    }
    // It never waits.
    check_query_length(settings.query.as_deref().unwrap_or_default())?;
    let place = Work::place(&work.plans).await;
    let read = move || {
        // The place goes with the query, also when nobody waits for it any more.
        let plan = settings.plan(profile.as_deref())?;
        Ok(Planned {
            plan,
            _place: place,
        })
    };
    work.read(read).await?
}

/// What the browser calls a download.
fn download_name(view: &View, format: ExportFormat) -> String {
    let name = Path::new(view.file.name());
    let stem = name.file_stem().unwrap_or(name.as_os_str());
    let extension = match format {
        ExportFormat::Jsonl => "jsonl",
        ExportFormat::Json => "json",
        ExportFormat::Csv => "csv",
        ExportFormat::Tsv => "tsv",
    };
    let stem = stem.to_string_lossy();
    if view.filter.is_some() {
        exporting::name_filtered(extension, stem).into()
    } else {
        exporting::name_export(extension, stem).into()
    }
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
    Failure::said(
        ErrorCode::WriteFailed,
        saving::target_is_open(name.to_string_lossy()),
    )
}

/// An export that has its turn.
struct Job {
    app: Arc<App>,
    file: Arc<File>,
    taken: Taken,
    plan: Planned,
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
            file,
            mut taken,
            plan,
            target,
            name,
            overwrite,
            cancel,
        } = self;
        let mut is_open_now = false;
        let mut before_finish = || {
            if let Some(gate) = &app.hooks.flush_gate {
                gate.wait(&Cancel::new());
            }
            // What was changed in place meanwhile is read as it is now, and the export
            // would mix both. More at the end of a file changes nothing.
            if file.is_as_it_was_read() == Some(false) {
                return Err(Error::Changed);
            }
            // An export can take minutes, and the target can have been opened meanwhile.
            is_open_now = target
                .as_deref()
                .is_some_and(|target| app.files.is_open_at(target));
            // This ends the export. Below it is said why.
            if is_open_now {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        };
        let mut write = |path: &Path, overwrite| {
            let to = To::File { path, overwrite };
            let finish = &mut before_finish;
            taken.write(&plan.plan, to, &mut |_| (), finish, &cancel)
        };
        let (counted, target) = match &target {
            Some(path) => {
                let counted = write(path, overwrite);
                if is_open_now {
                    return Err(is_open(path));
                }
                let counted = counted.map_err(|error| taken.failure_of(error))?;
                (counted, ExportTarget::Path(shown_path(path)))
            }
            None => {
                let path = app.downloads.place()?;
                let counted = write(&path, false).map_err(|error| match error {
                    Error::Changed | Error::TooLarge { .. } => taken.failure_of(error),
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
                (counted, ExportTarget::Download(id))
            }
        };
        let Counted {
            outputs,
            skipped,
            failed,
            first_failed,
        } = counted;
        Ok(ExportAnswer {
            records: outputs,
            skipped,
            failed,
            first_failed,
            target,
        })
    }
}
