//! `bigjson export`: an export without the page, for scripts and pipes (design spec,
//! section 11a, "On the command line").
//!
//! Standard output holds only the export. What there is to say goes to the error output, at
//! the end, in lines without control characters.
//!
//! A signal ends the program soon, whatever it is doing. Work that does not hear of it, such
//! as a write into a pipe that nobody reads, is left behind on its thread, and the files
//! that it would have deleted are deleted here.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::field_path;
use bigjson_core::container::Container;
use bigjson_core::doc::Containers;
use bigjson_core::error::Error;
use bigjson_core::limits::QUERY_MAX_BYTES;
use bigjson_core::path::{self, FieldPath, FieldStep};
use bigjson_core::profile::Profile;
use bigjson_core::query::line_and_column;
use bigjson_core::save::{Counted, Left, To, delete_unfinished};
use bigjson_core::scan::validate;
use bigjson_text::{Text, exporting, files, terminal};
use same_file::Handle;
use tokio::task::{JoinHandle, spawn_blocking};
use tokio::time::{sleep, timeout};

use super::{Plan, Settings, Taken, beside_index};
use crate::browse::{Access, Browser, shown_path};
use crate::cli::{Command, ExportOptions};
use crate::failure::Failure;
use crate::files::conditions::List;
use crate::files::{File as OpenFile, Files, Moment, Track, Waiter, lock};
use crate::folders::Folders;
use crate::pipe::{DeletedAtEnd, Place, copy_all};
use crate::prefs::check_query_length;
use crate::protocol::{ContainerPath, ErrorCode, ExportFormat, FileId, FileKind, MissingValue};
use crate::protocol::{PathStep, RecordId};
use crate::saved_sessions::Origin;
use crate::server::testing::Hooks;
use crate::server::work::{Work, internal};
use crate::server::{
    END_TIME_MAX, Interrupts, complain, hide_panics, printable, runtime, say_problem,
};
use crate::session::chain::Chain;
use crate::session::filter::{CompiledFilter, Filter};

/// How long the end after a signal waits for an export to take back what it has written.
/// It usually needs a few milliseconds. All waits together stay below a second.
const STOP_TIME_MAX: Duration = Duration::from_millis(400);

/// How long it then waits for the answer of an export that has nothing unfinished any more,
/// or is just giving its file the name.
const ANSWER_TIME_MAX: Duration = Duration::from_millis(100);

/// How long the last line may take after a signal. Nobody may read it.
const SAY_TIME_MAX: Duration = Duration::from_millis(150);

/// How long the end waits until the index of the file is in the cache.
const CACHE_TIME_MAX: Duration = Duration::from_millis(700);

/// The signal wakes nobody, so whoever waits looks this often.
const CANCEL_INTERVAL: Duration = Duration::from_millis(20);

/// The least time between two looks at the progress.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// The most characters of a message about a text. It can repeat much of the text.
const MESSAGE_MAX: usize = 1_000;

/// The byte-order mark.
const MARK: &[u8] = "\u{feff}".as_bytes();

/// `bigjson export`. Gives the code for the end of the program.
#[must_use]
pub fn run_export(options: ExportOptions) -> ExitCode {
    run_export_with(options, Hooks::default())
}

/// The same with what a test changes. In a process of its own: an export changes what the
/// whole process does with signals and panics.
#[must_use]
pub fn run_export_with(options: ExportOptions, hooks: Hooks) -> ExitCode {
    hide_panics();
    // Before the runtime takes any signals.
    let hears_hangup = !Interrupts::is_hangup_ignored();
    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(error) => return cannot_start(&error),
    };
    let code = runtime.block_on(run(options, hooks, hears_hangup));
    runtime.shutdown_timeout(END_TIME_MAX);
    code
}

/// Says what is wrong with the words of the command line, or gives the help. Never with
/// control characters from the words.
#[must_use]
pub fn refuse_words(error: &clap::Error, words: &[OsString]) -> ExitCode {
    let clean = |word: &OsString| printable(&word.to_string_lossy());
    let is_clean = |word: &OsString| word.to_str().is_some_and(|text| text == clean(word));
    if words.iter().all(is_clean) {
        error.exit();
    }
    // The words are looked at once more without them: the message can repeat any of them,
    // and it has colours of its own for a terminal.
    if let Err(error) = Command::try_from_words(words.iter().map(|word| clean(word).into())) {
        error.exit();
    }
    let text = error.render().to_string();
    text.lines().for_each(complain);
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(2))
}

fn cannot_start(error: &io::Error) -> ExitCode {
    say_problem(&terminal::cannot_start(error));
    ExitCode::FAILURE
}

/// The beginning of a text that is too long to be repeated.
fn cut(mut text: String) -> String {
    if let Some((end, _)) = text.char_indices().nth(MESSAGE_MAX) {
        text.truncate(end);
        text.push('…');
    }
    text
}

/// Why there is no export.
struct Refused {
    code: u8,
    /// Empty when there is nothing to say.
    message: String,
    /// Said in a line below it.
    reason: Option<String>,
}

impl Refused {
    /// A wrong option.
    fn option(message: impl Into<String>) -> Self {
        Self {
            code: 2,
            message: message.into(),
            reason: None,
        }
    }

    /// Something about a file.
    fn file(message: impl Into<String>) -> Self {
        Self {
            code: 1,
            message: message.into(),
            reason: None,
        }
    }

    /// `text` of this option was refused. Says where it is wrong, when that is known.
    fn text(option: &str, text: &str, failure: Failure) -> Self {
        let is_about_text = matches!(
            failure.code,
            ErrorCode::Query | ErrorCode::Filter | ErrorCode::Regex | ErrorCode::BadRequest
        );
        if !is_about_text {
            return failure.into();
        }
        let message = cut(failure.message);
        let message = format!("{option}: {message}");
        let Some(span) = failure.span else {
            return Self::option(message);
        };
        let at = usize::try_from(span.start).unwrap_or(usize::MAX);
        Self::option(placed(&message, line_and_column(text, at)))
    }
}

impl From<Failure> for Refused {
    fn from(failure: Failure) -> Self {
        match failure.code {
            // Somebody was faster: the target was not there at the beginning.
            ErrorCode::Exists => Self::file(exporting::add_overwrite(&failure.message)),
            _ => Self::file(cut(failure.message)),
        }
    }
}

impl From<Error> for Refused {
    fn from(error: Error) -> Self {
        Failure::from(error).into()
    }
}

/// `message` with where in its text the option is wrong.
fn placed(message: &str, (line, column): (usize, usize)) -> Text {
    exporting::at_place(column as u64, line as u64, message)
}

/// An export that has come to its end.
enum Done {
    /// Whoever read standard output wants no more.
    Unread,
    Written {
        counted: Counted,
        /// The columns of the table are those of a sample.
        is_sampled: bool,
        /// Where the document is broken, and why.
        broken: Option<(u64, Text)>,
    },
}

impl Done {
    /// A script has to notice that a part is missing. What is there stays.
    fn code(&self) -> u8 {
        match self {
            Self::Written {
                broken: Some(_), ..
            } => 1,
            Self::Written { broken: None, .. } | Self::Unread => 0,
        }
    }
}

/// What the export and its end after a signal share.
#[derive(Clone, Default)]
struct Shared {
    cancel: Cancel,
    /// The writing has begun, so it may have something to take back.
    is_writing: Arc<AtomicBool>,
    progress: Progress,
}

async fn run(options: ExportOptions, hooks: Hooks, hears_hangup: bool) -> ExitCode {
    // First, so that no signal ends the program without the cleaning.
    let mut interrupts = match Interrupts::listen_to(hears_hangup) {
        Ok(interrupts) => interrupts,
        Err(error) => return cannot_start(&error),
    };
    let copy = DeletedAtEnd::default();
    let shared = Shared {
        progress: Progress::new(&options),
        ..Shared::default()
    };
    let is_file = options.out.is_some();
    let (ended, left) = {
        let mut export = pin!(export(options, hooks, &shared, &copy.0));
        tokio::select! {
            biased;
            ended = &mut export => (Some(ended), None),
            () = interrupts.next() => {
                shared.cancel.cancel();
                let is_writing = shared.is_writing.load(Ordering::Acquire);
                let mut ended = None;
                if is_writing {
                    ended = timeout(STOP_TIME_MAX, &mut export).await.ok();
                }
                let left = delete_unfinished();
                if is_writing && ended.is_none() && left != Left::Deleted {
                    ended = timeout(ANSWER_TIME_MAX, export).await.ok();
                }
                (ended, Some(left))
            }
        }
    };
    drop(copy);
    let is_stopped = left.is_some();
    let (lines, code) = match (ended, left) {
        // Also after a signal, when that came at the last moment.
        (Some(Ok(done)), _) => {
            let code = done.code();
            (sentences(done), code)
        }
        (Some(Err(refused)), None) => {
            let lines = [refused.message].into_iter().chain(refused.reason);
            (lines.collect(), refused.code)
        }
        // Nobody knows how many records it has: the export has not said it.
        (None, Some(Left::Finished)) => (vec![exporting::STOPPED_COMPLETE.to_string()], 1),
        // The new file may have its name or not: the disk does not answer.
        (None, Some(Left::Finishing)) => (vec![exporting::STOPPED_UNSAID.to_string()], 1),
        _ if is_file => (vec![exporting::STOPPED_NOTHING.to_string()], 1),
        _ => (vec![exporting::STOPPED_UNSAID.to_string()], 1),
    };
    let progress = shared.progress.clone();
    let said = spawn_blocking(move || {
        progress.wipe();
        lines.into_iter().for_each(complain);
    });
    if is_stopped {
        let _ = timeout(SAY_TIME_MAX, said).await;
    } else {
        last_words(said, interrupts.next(), SAY_TIME_MAX).await;
    }
    ExitCode::from(code)
}

/// Waits until the last sentence is written, or for so long after a signal. That can have
/// come before, while something was deleted.
async fn last_words(said: JoinHandle<()>, signal: impl Future<Output = ()>, most: Duration) {
    let mut said = pin!(said);
    tokio::select! {
        biased;
        _ = &mut said => {}
        () = signal => {
            let _ = timeout(most, said).await;
        }
    }
}

/// What to say at the end of an export.
fn sentences(done: Done) -> Vec<String> {
    let Done::Written {
        counted,
        is_sampled,
        broken,
    } = done
    else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    if is_sampled {
        lines.push(exporting::COLUMNS_SAMPLED.to_string());
    }
    lines.push(sentence(&counted));
    if let Some((offset, reason)) = broken {
        lines.push(exporting::document_broken(offset, &reason).into());
    }
    lines
}

fn sentence(counted: &Counted) -> String {
    let Counted {
        outputs,
        skipped,
        failed,
        first_failed,
    } = *counted;
    let broken = (skipped > 0).then(|| exporting::left_broken(skipped));
    // With a filter, or without a query, the size alone can be the reason.
    let large = (failed > 0).then(|| match first_failed {
        Some(first) => exporting::left_large_from(failed, first),
        None => exporting::left_large(failed),
    });
    let text = match (broken, large) {
        (None, None) => exporting::wrote(outputs),
        (Some(left), None) | (None, Some(left)) => exporting::wrote_left_out(outputs, &left),
        (Some(broken), Some(large)) => exporting::wrote_left_out_both(&broken, outputs, &large),
    };
    text.into()
}

/// How far the export is, on the error output when that is a terminal.
#[derive(Clone, Default)]
struct Progress(Arc<Mutex<Line>>);

#[derive(Default)]
struct Line {
    is_on: bool,
    /// When it was written last, and with which number.
    last: Option<(Instant, u32)>,
}

impl Progress {
    /// Not when the records go to a terminal, too: the two would mix there.
    fn new(options: &ExportOptions) -> Self {
        let is_apart = options.out.is_some() || !io::stdout().is_terminal();
        Self(Arc::new(Mutex::new(Line {
            is_on: is_apart && io::stderr().is_terminal(),
            last: None,
        })))
    }

    /// `part` is from 0 to 1.
    fn tell(&self, part: f64) {
        let mut line = lock(&self.0);
        let percent = (part * 100.0) as u32;
        let is_due = line
            .last
            .is_none_or(|(time, last)| last != percent && time.elapsed() >= PROGRESS_INTERVAL);
        if line.is_on && is_due {
            line.last = Some((Instant::now(), percent));
            let mut errors = io::stderr();
            let text = exporting::progress(u64::from(percent));
            let _ = write!(errors, "\r{text}").and_then(|()| errors.flush());
        }
    }

    /// Takes the line away. None is written after it.
    fn wipe(&self) {
        let mut line = lock(&self.0);
        line.is_on = false;
        if line.last.is_some() {
            // Blanks, because not every console of Windows knows a sequence for this.
            let _ = write!(io::stderr(), "\r{:14}\r", "");
        }
    }
}

/// Runs the writing, on a thread with the stack of conditions.
async fn write_with<T: Send + 'static>(
    work: &Work,
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Failure> {
    work.run(&work.exports, job).await
}

/// Runs a job that asks for files. One that hangs is left behind by a signal.
async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Failure> {
    spawn_blocking(job).await.map_err(|_| internal())
}

/// All of it. Dropped by a signal, unless the writing has begun.
async fn export(
    options: ExportOptions,
    hooks: Hooks,
    shared: &Shared,
    copy: &Place,
) -> Result<Done, Refused> {
    // What is wrong with the words is told before any file is looked at.
    let names = options.container.as_deref().map(names_of).transpose()?;
    let names = names.unwrap_or_default();
    if options.out.as_deref().is_some_and(is_dash) {
        return Err(Refused::option(exporting::OUT_DASH.clone()));
    }
    let (query_option, query) = query_of(&options).await?;
    let settings = settings_of(&options, query)?;
    let query = settings.query.clone().unwrap_or_default();
    check_query_length(&query).map_err(|failure| Refused::text(query_option, &query, failure))?;
    let work = Work::new();
    let read_plan = async |profile: Option<Arc<Profile>>| {
        let settings = settings.clone();
        let read = move || settings.plan(profile.as_deref());
        let plan = work.read(read).await;
        plan.and_then(|plan| plan)
            .map_err(|failure| Refused::text(query_option, &query, failure))
    };
    let mut plan = None;
    if !settings.needs_fields() {
        plan = Some(read_plan(None).await?);
    }

    let folders = Folders::find()?;
    let access = Access::new(&[], &folders)?;
    let hooks = Hooks {
        // Nobody has to be told while the file changes: see `is_unchanged`.
        no_watcher: true,
        ..hooks
    };
    let files = Files::new(
        folders.clone(),
        access.clone(),
        !options.no_cache,
        work.clone(),
        hooks,
    );
    let filter = options.filter.clone().unwrap_or_default();
    let refused = |failure| Refused::text("--filter", &filter, failure);
    let condition = match Chain::of(filter.clone(), Vec::new()).map_err(refused)? {
        Some(chain) => {
            // It only tells whose room is given back first, and here is nobody else.
            let list = List {
                tab: 0,
                file: FileId(0),
                container: ContainerPath(Vec::new()),
            };
            let condition = CompiledFilter::new(&files, &work, chain, &list).await;
            Some(condition.map_err(refused)?)
        }
        None => None,
    };

    let file = open(&options, &files, &folders, &access, copy, &shared.cancel).await?;
    let track = track_at(&files, &file, names, options.container.as_deref(), shared).await?;
    let target = target_of(&options, &files, &access, &file).await?;

    let taken = match condition {
        Some(condition) => {
            let filter = Filter::open(&files, &track, condition, file.rev())?;
            // The filter ends here: it would have each chunk tested for its count, too.
            Taken::matching(&files, Arc::clone(&track), &filter)?
        }
        None => Taken::every(&files, Arc::clone(&track), Moment::of_file(file.rev())),
    };
    let mut is_sampled = false;
    let plan = match plan {
        Some(plan) => plan,
        None => {
            let profile = files.final_profile(&track).await?;
            is_sampled = !profile.whole;
            read_plan(Some(profile)).await?
        }
    };
    if taken.waits_for_index(&plan) {
        Waiter::new(&track).wait_until_done(&files).await?;
    }

    shared.is_writing.store(true, Ordering::Release);
    let job = Job {
        taken,
        plan,
        target,
        overwrite: options.overwrite,
        file: Arc::clone(&file),
        shared: shared.clone(),
    };
    let written = async { write_with(&work, move || job.run()).await? };
    let written = beside_index(&files, &track, &shared.cancel, written).await?;
    let Some(counted) = written else {
        return Ok(Done::Unread);
    };
    if track.progress().done {
        // It is known a moment before it is in the cache.
        files.passes().stop();
        tokio::select! {
            () = work.idle(CACHE_TIME_MAX) => {}
            // The export is done, whatever is asked now.
            () = stopped(&shared.cancel) => {}
        }
    }
    let broken = track.syntax_error();
    Ok(Done::Written {
        counted,
        is_sampled,
        broken: broken.map(|broken| (broken.error.offset, broken.error.fault.text())),
    })
}

async fn stopped(cancel: &Cancel) {
    while !cancel.is_cancelled() {
        sleep(CANCEL_INTERVAL).await;
    }
}

fn is_dash(path: &Path) -> bool {
    // Not `path == "-"`, which also holds for `-/`.
    path.as_os_str() == "-"
}

/// `--in`: the names on the way to a list. None of them lead to the document itself.
fn names_of(text: &str) -> Result<Vec<String>, Refused> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let refused = || Refused::option(exporting::IN_NAME.clone());
    let FieldPath(steps) = field_path(text).map_err(|_| refused())?;
    let names = steps.into_iter().map(|step| match step {
        FieldStep::Key(name) => Ok(name),
        FieldStep::Position(_) | FieldStep::Each => Err(refused()),
    });
    names.collect()
}

/// The query, and the option that has given it.
async fn query_of(options: &ExportOptions) -> Result<(&'static str, Option<String>), Refused> {
    const FROM_FILE: &str = "--query-file";
    let Some(path) = options.query_file.clone() else {
        return Ok(("--query", options.query.clone()));
    };
    let name = cut(shown_path(&path));
    let read = blocking(move || {
        // One byte more than a query may have tells that it is too long.
        let most = QUERY_MAX_BYTES + MARK.len() as u64 + 1;
        let mut bytes = Vec::new();
        File::open(path)?.take(most).read_to_end(&mut bytes)?;
        Ok::<_, io::Error>(bytes)
    });
    let read = read.await?;
    let bytes =
        read.map_err(|error| Refused::option(exporting::unreadable_file(error, &name, FROM_FILE)))?;
    let text = bytes.strip_prefix(MARK).unwrap_or(&bytes);
    if text.len() as u64 > QUERY_MAX_BYTES {
        // Its last character may be cut.
        return Err(Refused::option(exporting::too_long_query(FROM_FILE)));
    }
    match String::from_utf8(text.to_owned()) {
        Ok(text) => Ok((FROM_FILE, Some(text))),
        Err(_) => Err(Refused::option(exporting::not_utf8_file(&name, FROM_FILE))),
    }
}

fn settings_of(options: &ExportOptions, query: Option<String>) -> Result<Settings, Refused> {
    let missing = match options.missing.as_str() {
        "omit" => MissingValue::Omit,
        json => MissingValue::Value(json.to_owned()),
    };
    let settings = Settings {
        format: format_of(options),
        query,
        missing,
        guard: !options.no_guard,
        excel: options.excel,
    };
    if let Err(failure) = settings.missing() {
        let text = &options.missing;
        let mut refused = Refused::text("--missing", text, failure);
        if let Err(error) = validate(text.as_bytes()) {
            let end = usize::try_from(error.offset).unwrap_or(usize::MAX);
            let before = &text[..text.floor_char_boundary(end)];
            let (line, column) = line_and_column(text, before.encode_utf16().count());
            refused.message = placed(&refused.message, (line, column)).into();
        }
        return Err(refused);
    }
    Ok(settings)
}

/// That of `--format`, or of the ending of `--out`.
fn format_of(options: &ExportOptions) -> ExportFormat {
    let of_name = || {
        let ending = options.out.as_deref()?.extension()?.to_str()?;
        match ending.to_ascii_lowercase().as_str() {
            "json" => Some(ExportFormat::Json),
            "csv" => Some(ExportFormat::Csv),
            "tsv" => Some(ExportFormat::Tsv),
            _ => None,
        }
    };
    options
        .format
        .or_else(of_name)
        .unwrap_or(ExportFormat::Jsonl)
}

/// Opens the file, or a copy of standard input.
async fn open(
    options: &ExportOptions,
    files: &Files,
    folders: &Folders,
    access: &Access,
    copy: &Place,
    cancel: &Cancel,
) -> Result<Arc<OpenFile>, Refused> {
    let (mut path, mut kind) = (options.file.clone(), options.kind);
    let mut origin = Origin::Named;
    if is_dash(&path) {
        if io::stdin().is_terminal() {
            return Err(Refused::option(terminal::NOTHING_PIPED_EXPORT.clone()));
        }
        if let Some(out) = options.out.clone() {
            // Before all of the input is read, which can take hours.
            let (access, overwrite) = (access.clone(), options.overwrite);
            blocking(move || free_target(&access, &out, overwrite)).await??;
        }
        let browser = Browser::new(folders.clone(), access.clone());
        let place = copy.clone();
        let folders = folders.clone();
        let copied = blocking(move || {
            folders.remove_old_pipes(SystemTime::now());
            copy_all(io::stdin().lock(), kind, &browser, &place)
        });
        let (copied, its_kind) = copied.await??;
        files.set_own_copy(&copied, copy.clone());
        (path, kind, origin) = (copied, Some(its_kind), Origin::Pipe);
    }
    let (files, cancel) = (files.clone(), cancel.clone());
    let added = blocking(move || files.add(&path, kind, origin, &cancel)).await?;
    Ok(added?.0)
}

/// Whether the file still has the bytes that were read, or more behind them. If not, the
/// export can hold a part of each state. One that gets shorter is noticed earlier.
///
/// # Errors
///
/// `Changed`. A log that goes on is as it was, also when it is moved away meanwhile.
fn is_unchanged(file: &OpenFile) -> Result<(), Error> {
    if file.is_as_it_was_read() == Some(false) {
        return Err(Error::Changed);
    }
    Ok(())
}

/// The list that these names lead to, or the file itself.
async fn track_at(
    files: &Files,
    file: &Arc<OpenFile>,
    names: Vec<String>,
    given: Option<&str>,
    shared: &Shared,
) -> Result<Arc<Track>, Refused> {
    let root = file.track(&ContainerPath(Vec::new()), &shared.cancel)?;
    if names.is_empty() {
        return Ok(root);
    }
    if file.info().kind == FileKind::Jsonl {
        return Err(Refused::option(exporting::in_lines(file.name())));
    }
    let (of_file, cancel) = (Arc::clone(&root), shared.cancel.clone());
    let found = blocking(move || {
        Containers::new()
            .find(&*of_file, &names, &cancel)
            .map(shown)
    })
    .await?;
    let path = match found {
        Ok(path) => path,
        Err(Error::ContainerGone) => return Err(leads_to_nothing(files, file, &root, given).await),
        Err(error) => return Err(error.into()),
    };
    let mut waiter = Waiter::new(&root);
    loop {
        waiter.mark();
        let is_all_known = root.progress().done;
        let (of_file, path, cancel) = (Arc::clone(file), path.clone(), shared.cancel.clone());
        match blocking(move || of_file.track(&path, &cancel)).await? {
            // The index has not come so far.
            Err(failure) if failure.code == ErrorCode::ContainerGone && !is_all_known => {
                waiter.wait(files).await?;
            }
            Err(failure) if failure.code == ErrorCode::ContainerGone => {
                return Err(leads_to_nothing(files, file, &root, given).await);
            }
            track => return Ok(track?),
        }
    }
}

/// `--in` leads to no list. The option is wrong, unless the document breaks off: then the list
/// can stand behind that place, and the file is what cannot be read.
async fn leads_to_nothing(
    files: &Files,
    file: &OpenFile,
    root: &Arc<Track>,
    given: Option<&str>,
) -> Refused {
    if let Err(failure) = Waiter::new(root).wait_until_done(files).await {
        return failure.into();
    }
    let given = cut(given.unwrap_or_default().to_owned());
    let said = exporting::in_nothing(given, file.name());
    match root.syntax_error() {
        Some(broken) => {
            let (offset, reason) = (broken.error.offset, broken.error.fault.text());
            Refused {
                reason: Some(exporting::document_broken(offset, &reason).into()),
                ..Refused::file(said)
            }
        }
        None => Refused::option(said),
    }
}

/// As the protocol writes it.
fn shown(path: path::ContainerPath) -> ContainerPath {
    let path::ContainerPath::Inside { record, steps } = path else {
        return ContainerPath(Vec::new());
    };
    let first = PathStep::Key(RecordId(record.to_string()).0);
    let steps = steps.into_iter().map(|step| match step {
        path::PathStep::Key(key) => PathStep::Key(key),
        path::PathStep::Position(position) => PathStep::Position(position),
    });
    ContainerPath([first].into_iter().chain(steps).collect())
}

/// Where the export goes. `None`: to standard output.
async fn target_of(
    options: &ExportOptions,
    files: &Files,
    access: &Access,
    file: &Arc<OpenFile>,
) -> Result<Option<PathBuf>, Refused> {
    let (files, access, input) = (files.clone(), access.clone(), Arc::clone(file));
    let (out, overwrite) = (options.out.clone(), options.overwrite);
    let is_piped = is_dash(&options.file);
    let looked = blocking(move || {
        let Some(out) = out else {
            if !is_piped && is_same(input.path(), Handle::stdout()) {
                return Err(Refused::file(exporting::stdout_is_input(input.name())));
            }
            return Ok(None);
        };
        // Asked first: with `--overwrite` it would be replaced.
        let target = access.resolve_new(&out)?;
        files.is_for_the_user(&target)?;
        if files.is_open_at(&target) || (is_piped && is_same(&target, Handle::stdin())) {
            return Err(Refused::file(exporting::out_is_input(name_of(&out))));
        }
        free_target(&access, &out, overwrite).map(Some)
    });
    looked.await?
}

/// The full path of a file that may be written. Blocks.
fn free_target(access: &Access, out: &Path, overwrite: bool) -> Result<PathBuf, Refused> {
    let target = access.resolve_new(out)?;
    let Ok(facts) = fs::symlink_metadata(&target) else {
        // Nothing is there, or the writing tells more.
        return Ok(target);
    };
    let name = name_of(out);
    if facts.is_dir() {
        return Err(Refused::file(files::is_folder(name)));
    }
    // A link that stays here leads to nothing, or to something that has no path, such as the
    // pipe behind `/dev/stdout`. The bytes would not go there: the link would be replaced.
    let there = if facts.is_symlink() {
        fs::metadata(&target).ok()
    } else {
        Some(facts.clone()).filter(|facts| !facts.is_file())
    };
    if let Some(there) = there {
        let text = match (there.is_file(), is_stdout(&there)) {
            (true, false) => exporting::out_nameless(name),
            (true, true) => exporting::out_nameless_stdout(name),
            (false, false) => exporting::out_not_regular(name),
            (false, true) => exporting::out_not_regular_stdout(name),
        };
        return Err(Refused::file(text));
    }
    if !overwrite {
        let exists = files::exists(name);
        return Err(Refused::file(exporting::add_overwrite(exists)));
    }
    Ok(target)
}

/// Whether these are the facts of standard output.
#[cfg(unix)]
fn is_stdout(facts: &fs::Metadata) -> bool {
    use std::os::fd::AsFd;
    use std::os::unix::fs::MetadataExt;

    let stdout = io::stdout().as_fd().try_clone_to_owned().map(File::from);
    let own = stdout.and_then(|stdout| stdout.metadata());
    own.is_ok_and(|own| (own.dev(), own.ino()) == (facts.dev(), facts.ino()))
}

/// Windows has no path for it.
#[cfg(not(unix))]
fn is_stdout(_facts: &fs::Metadata) -> bool {
    false
}

/// The last part of a path, as the user has given it.
fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Whether a stream of this program is the regular file at the path.
fn is_same(path: &Path, stream: io::Result<Handle>) -> bool {
    // To open a pipe would wait for the one who writes to it.
    fs::metadata(path).is_ok_and(|facts| facts.is_file())
        && Handle::from_path(path).is_ok_and(|file| stream.is_ok_and(|stream| stream == file))
}

/// The writing.
struct Job {
    taken: Taken,
    plan: Plan,
    /// `None`: standard output.
    target: Option<PathBuf>,
    overwrite: bool,
    /// The one that is read.
    file: Arc<OpenFile>,
    shared: Shared,
}

impl Job {
    /// `None` when nobody reads standard output any more. Blocks.
    fn run(mut self) -> Result<Option<Counted>, Failure> {
        let progress = &mut |part| self.shared.progress.tell(part);
        let mut stdout;
        let to = match &self.target {
            Some(path) => To::File {
                path,
                overwrite: self.overwrite,
            },
            None => {
                stdout = io::stdout().lock();
                To::Stream(&mut stdout)
            }
        };
        let check = || is_unchanged(&self.file);
        let before_finish = &mut || check();
        let cancel = &self.shared.cancel;
        let written = self
            .taken
            .write(&self.plan, to, progress, before_finish, cancel);
        // A stream has all of it already.
        let written = match written {
            Ok(counted) if self.target.is_none() => check().map(|()| counted),
            written => written,
        };
        match written {
            Ok(counted) => Ok(Some(counted)),
            Err(Error::Write { reason, .. })
                if self.target.is_none() && reason.kind() == io::ErrorKind::BrokenPipe =>
            {
                Ok(None)
            }
            Err(error) => Err(self.taken.failure_of(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::use_the_stack;
    use bigjson_core::cond::STACK_BYTES;

    #[test]
    fn the_closing_sentence() {
        let counted = |outputs, skipped, failed, first_failed| {
            sentence(&Counted {
                outputs,
                skipped,
                failed,
                first_failed,
            })
        };
        for (text, expected) in [
            (counted(0, 0, 0, None), "Exported 0 records"),
            (counted(1, 0, 0, None), "Exported 1 record"),
            (
                counted(1_204, 3, 0, None),
                "Exported 1,204 records. Left out 3 broken records.",
            ),
            (
                counted(1_234_567, 1, 0, None),
                "Exported 1,234,567 records. Left out 1 broken record.",
            ),
            (
                counted(1_204, 3, 2, Some(17)),
                "Exported 1,204 records. Left out 3 broken records and 2 records that are too large or \
                 took too much work: the first is record 17.",
            ),
            (
                counted(100, 0, 1, Some(1_000)),
                "Exported 100 records. Left out 1 record that is too large or took too much work: it is \
                 record 1,000.",
            ),
        ] {
            assert_eq!(text, expected);
        }
    }

    /// The values of a message stand by name, so two of one type that change places still
    /// compile, and a test that uses the message does not see it either.
    #[test]
    fn each_value_of_a_sentence_stands_in_its_place() {
        use bigjson_text::{indexes, sessions};
        for (text, expected) in [
            (
                exporting::at_place(7, 3, "--filter: Nothing"),
                "--filter: Nothing (line 3, column 7)",
            ),
            (
                exporting::unreadable_file("gone", "q.js", "--query-file"),
                "--query-file: q.js cannot be read: gone",
            ),
            (
                exporting::not_utf8_file("q.js", "--query-file"),
                "--query-file: q.js is not UTF-8 text",
            ),
            (
                exporting::in_nothing("data.x", "a.json"),
                "--in: data.x leads to no list and no object in a.json",
            ),
            (
                exporting::name_filtered("csv", "events"),
                "events.filtered.csv",
            ),
            (exporting::name_export("csv", "events"), "events.export.csv"),
            (
                terminal::no_free_port(4191, 4290),
                "No port from 4191 to 4290 is free. Choose another with --port.",
            ),
            (
                terminal::needs_yes(1_101, 100),
                "These are 1101 files. Add --yes to open more than 100 at once.",
            ),
            (
                sessions::message_too_large(2_000, 1_000),
                "This needs a message of 2000 bytes. The limit is 1000 bytes.",
            ),
            (
                sessions::list_not_found("a.json", "orders"),
                "The list orders in a.json was not found in time, so its place is not restored",
            ),
            (
                sessions::and_unsaved("One", &sessions::LOSE_BOTH, "two"),
                "One, and the two. Switch, and lose both?",
            ),
            (
                sessions::same_name(1_000, "work"),
                "1000 sessions have the name work. The one that was used last is open.",
            ),
            (sessions::file_count(1_000), "1000 files"),
            (sessions::file_count(1), "1 file"),
            (sessions::minutes_ago(1_000), "1000 minutes ago"),
            (sessions::hours_ago(1_000), "1000 hours ago"),
            (sessions::days_ago(1_000), "1000 days ago"),
            (
                sessions::not_opened(1_000, &sessions::PAGE_ASKS),
                "1000 files were not opened. The page asks for each of them.",
            ),
            (
                terminal::more_problems(1_000),
                "1000 more problems. The terminal names them all.",
            ),
            (
                terminal::more_problems_at_start(1_000),
                "1000 more problems at the start. The terminal names them all.",
            ),
            (
                files::left_out(1_000),
                "The system lets bigjson open no more files, so 1000 of them were left out. \
                 On macOS and Linux, \"ulimit -n\" with a higher number before the start \
                 allows more.",
            ),
            (
                indexes::no_room("50 GB", "49 GB"),
                "All indexes on fields together take 49 GB of the 50 GB that they may take. \
                 Delete some of them to make room.",
            ),
        ] {
            assert_eq!(text.as_str(), expected);
        }
    }

    /// The sentence would be lost when the program ended first.
    #[test]
    fn a_signal_that_waits_already_leaves_the_last_words() {
        let runtime = runtime().expect("a runtime");
        let most = Duration::from_secs(20);
        let (signal, has_come) = std::sync::mpsc::channel();
        let is_said = Arc::new(AtomicBool::new(false));
        let says = Arc::clone(&is_said);
        runtime.block_on(async {
            // Written only after the signal was seen.
            let said = spawn_blocking(move || {
                if has_come.recv_timeout(most).is_ok() {
                    says.store(true, Ordering::Release);
                }
            });
            let signal = async move { signal.send(()).expect("somebody waits") };
            last_words(said, signal, most).await;
        });
        assert!(is_said.load(Ordering::Acquire));

        // And nobody waits for ever.
        let (_open, never) = std::sync::mpsc::channel::<()>();
        runtime.block_on(async {
            let said = spawn_blocking(move || {
                let _ = never.recv_timeout(most);
            });
            let begun = Instant::now();
            last_words(said, async {}, Duration::from_millis(1)).await;
            assert!(begun.elapsed() < most);
        });
        runtime.shutdown_background();
    }

    /// A file in a folder of its own, what an export needs for it, and a target that is
    /// there already.
    struct Prepared {
        folder: tempfile::TempDir,
        files: Files,
        file: Arc<OpenFile>,
        target: PathBuf,
    }

    fn prepared() -> Prepared {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        fs::write(&path, "1\n2\n").expect("a file");
        let target = folder.path().join("b.jsonl");
        fs::write(&target, "old").expect("a file");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files = Files::new(folders, access, false, Work::new(), hooks);
        let file = files.open(&path, None).expect("it opens");
        Prepared {
            folder,
            files,
            file,
            target,
        }
    }

    /// Other bytes of the same length, so that reading them gives no error.
    fn write_over(file: &OpenFile) {
        let time = fs::metadata(file.path()).and_then(|facts| facts.modified());
        let time = time.expect("the time of the file");
        fs::write(file.path(), "3\n4\n").expect("it is written");
        let file = File::options().write(true).open(file.path());
        // Also where the clock of the file system is not exact.
        let later = time + Duration::from_secs(1);
        file.expect("a file").set_modified(later).expect("a time");
    }

    /// A log gets one line more.
    fn goes_on(file: &OpenFile) {
        let file = File::options().append(true).open(file.path());
        let written = file.expect("a file").write_all(b"3\n");
        written.expect("it is written");
    }

    /// The same, and it is moved away, or deleted. On Windows an open file may stay.
    fn moves(file: &OpenFile, is_kept: bool) {
        goes_on(file);
        let moved = if is_kept {
            fs::rename(file.path(), file.path().with_extension("old"))
        } else {
            fs::remove_file(file.path())
        };
        assert!(moved.is_ok() || cfg!(windows), "{moved:?}");
    }

    #[test]
    fn only_a_file_that_was_changed_replaces_nothing() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        for query in [None, Some("$.map(r => r)".to_owned())] {
            let same: fn(&OpenFile) = |_| ();
            let changes = [
                (same, false),
                (write_over, true),
                (goes_on, false),
                (|file| moves(file, true), false),
                (|file| moves(file, false), false),
            ];
            for (change, is_changed) in changes {
                let prepared = prepared();
                let track = prepared
                    .file
                    .track(&ContainerPath(Vec::new()), &Cancel::new());
                let settings = Settings {
                    format: ExportFormat::Jsonl,
                    query: query.clone(),
                    missing: MissingValue::Omit,
                    guard: true,
                    excel: false,
                };
                let job = Job {
                    taken: Taken::every(
                        &prepared.files,
                        track.expect("the file itself"),
                        Moment::of_file(0),
                    ),
                    plan: settings.plan(None).expect("a plan"),
                    target: Some(prepared.target.clone()),
                    overwrite: true,
                    file: Arc::clone(&prepared.file),
                    shared: Shared::default(),
                };
                change(&prepared.file);
                let code = runtime
                    .block_on(async { spawn_blocking(move || job.run()).await })
                    .expect("no panic")
                    .map(|counted| counted.map(|counted| counted.outputs))
                    .map_err(|failure| failure.code);
                let now = fs::read_to_string(&prepared.target).expect("the target");
                if is_changed {
                    assert_eq!((code, now.as_str()), (Err(ErrorCode::Changed), "old"));
                } else {
                    assert_eq!((code, now.as_str()), (Ok(Some(2)), "1\n2\n"));
                }
                prepared.files.stop();
                drop(prepared.folder);
            }
        }
    }

    /// It asks the filter about records, which can go deep. A stack that is too small ends
    /// the test program.
    #[test]
    fn the_thread_that_writes_has_the_stack_of_conditions() {
        let runtime = runtime().expect("a runtime");
        let used =
            runtime.block_on(async { write_with(&Work::new(), || use_the_stack(None)).await });
        assert!(used.expect("no panic") >= STACK_BYTES / 4 * 3);
    }

    /// In a process of its own: what it does holds for the whole process.
    #[test]
    fn a_panic_tells_no_content() {
        const OWN_PROCESS: &str = "BIGJSON_TEST_PANIC";
        if std::env::var_os(OWN_PROCESS).is_some() {
            let words = ["bigjson", "export", "no such file"].map(OsString::from);
            let Ok(Command::Export(options)) = Command::try_from_words(words) else {
                panic!("the words are right");
            };
            let _ = run_export(options);
            let _ = std::thread::spawn(|| panic!("a secret of a record")).join();
            return;
        }
        let folder = tempfile::tempdir().expect("a temporary folder");
        let run = std::process::Command::new(std::env::current_exe().expect("this program"))
            .args([
                "--exact",
                "export::command::tests::a_panic_tells_no_content",
            ])
            .arg("--nocapture")
            .env(OWN_PROCESS, "1")
            .env("BIGJSON_DATA_DIR", folder.path())
            .output()
            .expect("it starts");
        let said = String::from_utf8_lossy(&run.stderr);
        assert!(said.contains("No file at "), "{said}");
        assert!(
            said.contains("Something went wrong inside bigjson, at "),
            "{said}"
        );
        assert!(!said.contains("secret"), "{said}");
    }
}
