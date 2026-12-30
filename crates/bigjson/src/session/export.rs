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
use super::requests::{Context, not_yet};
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
        more,
        format,
        path,
        overwrite,
        query,
        missing,
        guard,
        excel,
    } = request;
    if !more.is_empty() {
        return Err(not_yet());
    }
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
    let taken = taken_of(app, view, &context.call.cancel).await?;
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
            let profile = app.files.profile_at(&track, taken.moment(), true).await;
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

/// The records of a view as they look now, for somebody who goes on without it. A list that a
/// change has taken away has none to write, and `container_gone` says so.
pub(super) async fn taken_of(
    app: &App,
    view: Arc<View>,
    cancel: &Cancel,
) -> Result<Taken, Failure> {
    let (files, cancel) = (app.files.clone(), cancel.clone());
    let take = move || {
        let track = Arc::clone(&view.track);
        let taken = match &view.filter {
            Some(filter) => Taken::matching(&files, track, filter)?,
            None => {
                let moment = files.moment(&view.file, &track);
                Taken::every(&files, track, moment)
            }
        };
        if taken.laid().is_gone(&cancel)? {
            return Err(Error::ContainerGone.into());
        }
        Ok(taken)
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
    app.files.is_for_the_user(&target)?;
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
                let counted = write(&path, false);
                let counted = counted.map_err(|error| taken.failure_of_download(error))?;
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

#[cfg(test)]
mod tests {
    use bigjson_core::container::{Chunk, Container, Record};
    use bigjson_core::limits::{CURRENT_SPLICES_MAX, TESTED_RECORD_MAX_BYTES};
    use bigjson_core::overlay::{Current, Inserted, Laid, Look, Mark, Marks, Now};
    use bigjson_core::span::Span;

    use super::super::chain::Chain;
    use super::super::filter::{CompiledFilter, Filter};
    use super::*;
    use crate::browse::Access;
    use crate::files::conditions::List;
    use crate::files::{Files, Moment, Track};
    use crate::folders::Folders;
    use crate::protocol::{ContainerPath, FileId};
    use crate::server::testing::{Hooks, runtime};

    /// Stands in for changes that take minutes to make: a million places in one record.
    struct TooMany {
        container: Arc<dyn Container>,
        /// By their places in the first chunk.
        touched: u64,
        deleted: u64,
        /// Where the record with too many changes starts.
        too_many: u64,
        /// The first record has this text now.
        first: Option<Arc<Vec<u8>>>,
    }

    impl Laid for TooMany {
        fn is_empty(&self) -> bool {
            false
        }

        fn marks(&self, chunk: &Chunk, _cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
            Ok((chunk.index == 0).then(|| {
                Arc::new(Marks {
                    touched: vec![self.touched],
                    deleted: vec![self.deleted],
                })
            }))
        }

        fn now(&self, record: &Record, look: Look, _: &Cancel) -> Result<Option<Now>, Error> {
            if record.start == self.too_many && look == Look::Whole {
                let limit = CURRENT_SPLICES_MAX as u64;
                let bytes = limit + 1;
                return Err(Error::TooLarge { bytes, limit });
            }
            let place = record.number.exact().expect("it is indexed") - 1;
            if let (0, Some(text)) = (place, &self.first) {
                let span = Span::new(0, text.len() as u64);
                return Ok(Some(Now {
                    mark: Mark::Edited,
                    text: Current::new(Arc::<Vec<u8>>::clone(text), span, Arc::default()),
                    key: None,
                    changed: Vec::new(),
                }));
            }
            if place > 63 || self.touched >> place & 1 == 0 {
                return Ok(None);
            }
            let span = record.text().expect("it has an end");
            let mark = if self.deleted >> place & 1 == 1 {
                Mark::Deleted
            } else {
                Mark::Edited
            };
            Ok(Some(Now {
                mark,
                text: Current::new(self.container.bytes(), span, Arc::default()),
                key: None,
                changed: Vec::new(),
            }))
        }

        fn inserted(&self, _cancel: &Cancel) -> Result<&[Inserted], Error> {
            Ok(&[])
        }

        fn deleted(&self) -> u64 {
            u64::from(self.deleted.count_ones())
        }
    }

    struct Place {
        _folder: tempfile::TempDir,
        files: Files,
        work: Work,
        _file: Arc<File>,
        track: Arc<Track>,
    }

    impl Place {
        async fn new(content: &str) -> Self {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            std::fs::write(&path, content).expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let hooks = Hooks {
                no_watcher: true,
                ..Hooks::default()
            };
            let work = Work::new();
            let files = Files::new(folders, access, false, work.clone(), hooks);
            let file = files.open(&path, None).expect("it opens");
            let track = file.track(&ContainerPath(Vec::new()), &Cancel::new());
            let track = track.expect("a container");
            files.start_track(&track);
            let mut waiter = Waiter::new(&track);
            waiter.wait_until_done(&files).await.expect("it is indexed");
            Self {
                _folder: folder,
                files,
                work,
                _file: file,
                track,
            }
        }

        fn moment(&self, touched: u64, deleted: u64, too_many: u64) -> Moment {
            let container: Arc<dyn Container> = Arc::<Track>::clone(&self.track);
            Moment {
                laid: Arc::new(TooMany {
                    container,
                    touched,
                    deleted,
                    too_many,
                    first: None,
                }),
                // Else a pass would take over what one of other changes has found.
                ..Moment::of_file(1 + deleted)
            }
        }

        /// The first record has another text, and the second one too many changes.
        fn grown(&self, text: Vec<u8>) -> Moment {
            let container: Arc<dyn Container> = Arc::<Track>::clone(&self.track);
            Moment {
                laid: Arc::new(TooMany {
                    container,
                    touched: 0b11,
                    deleted: 0,
                    too_many: 2,
                    first: Some(Arc::new(text)),
                }),
                ..Moment::of_file(100)
            }
        }

        /// The records that a filter takes at a moment.
        fn matching(
            &self,
            runtime: &tokio::runtime::Runtime,
            filter: &str,
            moment: Moment,
        ) -> Taken {
            let taken = runtime.block_on(async {
                let list = List {
                    tab: 0,
                    file: FileId(0),
                    container: ContainerPath(Vec::new()),
                };
                let chain = Chain::of(filter.to_owned(), Vec::new());
                let chain = chain.expect("it is short").expect("a filter");
                let compiled = CompiledFilter::new(&self.files, &self.work, chain, &list).await;
                let compiled = compiled.expect("it compiles");
                let filter = Filter::open_at(&self.files, &self.track, compiled, moment);
                let filter = filter.expect("a pass");
                Taken::matching(&self.files, Arc::clone(&self.track), &filter)
            });
            taken.expect("a pass")
        }
    }

    fn as_they_are(format: ExportFormat) -> Plan {
        let settings = Settings {
            format,
            query: None,
            missing: MissingValue::Omit,
            guard: true,
            excel: false,
        };
        settings.plan(None).expect("a plan")
    }

    /// An export can only leave out a record that is too large. One with more changes than can
    /// be looked at would be left out without a word, or be written as it is in the file.
    #[test]
    fn a_record_with_too_many_changes_ends_an_export() {
        let runtime = runtime().expect("a runtime");
        let place = runtime.block_on(Place::new("1\n2\n3\n"));
        let moment = place.moment(0b10, 0, 2);
        let mut taken = Taken::every(&place.files, Arc::clone(&place.track), moment);
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("out");
        for format in [ExportFormat::Jsonl, ExportFormat::Json] {
            for of_download in [false, true] {
                let to = To::File {
                    path: &path,
                    overwrite: false,
                };
                let finish = &mut || panic!("it does not come to its end");
                let done = taken.write(
                    &as_they_are(format),
                    to,
                    &mut |_| (),
                    finish,
                    &Cancel::new(),
                );
                let error = done.expect_err("it ends");
                let failure = if of_download {
                    taken.failure_of_download(error)
                } else {
                    taken.failure_of(error)
                };
                assert_eq!(failure.code(), ErrorCode::TooLarge);
                let limit = CURRENT_SPLICES_MAX as u64;
                let words = exporting::too_many_changes(limit);
                assert_eq!(failure.message(), words.as_str());
                // Neither the file nor a part of it.
                let left = std::fs::read_dir(folder.path()).expect("the folder");
                assert_eq!(left.count(), 0);
            }
        }
        runtime.block_on(async { place.files.stop() });
    }

    /// Of the records in the chunk of one that the filter cannot test, each is looked at as it
    /// is now: one with too many changes was not tested, one marked deleted does not count, and
    /// all others were tested.
    #[test]
    fn each_record_that_cannot_be_tested_is_counted_as_it_looks() {
        let runtime = runtime().expect("a runtime");
        let most = usize::try_from(TESTED_RECORD_MAX_BYTES).expect("it fits in memory");
        let large = "x".repeat(most);
        let content = format!("1\n1\n1\n\"{large}\"\n{}", "1\n".repeat(30));
        let place = runtime.block_on(Place::new(&content));
        // The second one has too many changes, and the third one is edited.
        for (touched, deleted, failed) in [(0b0110, 0, 2), (0b1110, 0b1000, 1)] {
            let moment = place.moment(touched, deleted, 2);
            let mut taken = place.matching(&runtime, ". == 1", moment);
            let mut out = Vec::new();
            let done = taken.write(
                &as_they_are(ExportFormat::Jsonl),
                To::Stream(&mut out),
                &mut |_| (),
                &mut || Ok(()),
                &Cancel::new(),
            );
            let done = done.expect("it is written");
            assert_eq!(out, b"1\n".repeat(32));
            assert_eq!((done.failed, done.first_failed), (failed, Some(2)));
            // A preview that ends before the last record counts one by one.
            let end = content.len() as u64 - 20;
            let before = taken.untested_before(Some(end), &Cancel::new());
            assert_eq!(before.expect("it reads"), failed);
            let before = taken.untested_before(Some(2), &Cancel::new());
            assert_eq!(before.expect("it reads"), 0);
        }
        runtime.block_on(async { place.files.stop() });
    }
    /// The size alone says no to one that was small and has grown, and that is its size of now.
    /// The pass keeps no places, so it is looked at again beside one that nobody can test.
    #[test]
    fn a_record_that_has_grown_is_tested_by_its_size_of_now() {
        let runtime = runtime().expect("a runtime");
        let place = runtime.block_on(Place::new("1\n1\n1\n"));
        let most = usize::try_from(TESTED_RECORD_MAX_BYTES).expect("it fits in memory");
        for (filter, expected) in [
            (format!(". == 1 and $bytes <= {most}"), (1, Some(2))),
            // Here nobody can test the first one, either.
            (". == 1".to_owned(), (2, Some(1))),
        ] {
            let moment = place.grown(vec![b'x'; most + 1]);
            let mut taken = place.matching(&runtime, &filter, moment);
            let mut out = Vec::new();
            let done = taken.write(
                &as_they_are(ExportFormat::Jsonl),
                To::Stream(&mut out),
                &mut |_| (),
                &mut || Ok(()),
                &Cancel::new(),
            );
            let done = done.expect("it is written");
            assert_eq!((done.failed, done.first_failed), expected, "{filter}");
            assert_eq!(out, b"1\n");
        }
        runtime.block_on(async { place.files.stop() });
    }
}
