//! Changes on disk (design spec, section 6, "Changes on disk").
//!
//! The system tells the watcher that something in a folder has changed. The files
//! there are marked, and after a short while a task compares each marked file
//! with its identity. The system may tell too much or nothing at all: only the
//! comparison counts, and the page asks for it too when it gets the focus.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use bigjson_core::container::Container;
use bigjson_core::source::{DiskState, ReadAt, SourceFile, compare};
use notify::event::EventKindMask;
use notify::{Config, Event as Notice, RecommendedWatcher, RecursiveMode};
use tokio::runtime::Handle;
use tokio::sync::Notify;

use super::pending::{NoStep, STEP_PAUSE};
use super::{File, Files, Shared, lock, to_core};
use crate::failure::Failure;
use crate::protocol::{ErrorCode, FileChange, FileChanged, ServerEvent};
use crate::session::tab::Event;

/// How long changes are collected before a file is looked at. A program that
/// writes a file causes many notices, and one that replaces it deletes it
/// first. It counts from the first change, so a program that never stops
/// writing is followed all the same: a file is looked at at most once in this
/// time.
pub const COLLECT_TIME: Duration = Duration::from_millis(200);

/// How long the watcher waits before it tries again to watch a folder. The system refuses it as
/// long as no file handle is free.
const RETRY_TIME: Duration = Duration::from_secs(5);

/// What is known about a file on the disk.
pub(super) struct Disk {
    pub source: Arc<SourceFile>,
    /// The state that the pages were told last, with `canSaveAs`. `None` as long
    /// as the file is the one that was opened.
    told: Option<(FileChange, bool)>,
    /// A save has found other bytes in it, although its size and its time are the same. So no
    /// look can find out that it is the same file again.
    is_proven_changed: bool,
    /// Bytes were added that are not indexed yet.
    pub growth: Option<Growth>,
    look: Look,
    /// The watcher has seen a change.
    is_marked: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Growth {
    /// The number of records before, if it was known.
    pub records_before: Option<u64>,
}

/// Only one thread looks at a file at a time: on a drive that hangs there would
/// be more and more of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Idle,
    Running,
    /// Something changed while it ran.
    RunningAndAgain,
}

impl Disk {
    pub fn new(source: Arc<SourceFile>) -> Self {
        Self {
            source,
            told: None,
            is_proven_changed: false,
            growth: None,
            look: Look::Idle,
            is_marked: false,
        }
    }
}

/// Nobody else looks at a file as long as this is there.
struct LookAlone<'a> {
    files: &'a Files,
    file: &'a Arc<File>,
}

impl Drop for LookAlone<'_> {
    fn drop(&mut self) {
        let look = std::mem::replace(&mut lock(&self.file.disk).look, Look::Idle);
        if look == Look::RunningAndAgain {
            self.files.check(self.file);
        }
    }
}

/// Marked files are not looked at as long as this is there, and no folder begins to be watched.
pub(crate) struct WatchPaused<'a> {
    watcher: &'a Watcher,
    /// The thread of the watcher waits until this is gone.
    _until: mpsc::Sender<()>,
}

impl Drop for WatchPaused<'_> {
    fn drop(&mut self) {
        self.watcher.is_paused.store(false, Ordering::Release);
        self.watcher.marked.notify_one();
    }
}

enum Command {
    Watch(PathBuf),
    Unwatch(PathBuf),
    /// Until the other end is gone.
    Wait(mpsc::Receiver<()>),
    Stop,
}

/// Its thread is the only one that talks to the system: a call can take long.
pub(super) struct Watcher {
    /// `None` in a test that turned it off.
    commands: Option<Mutex<mpsc::Sender<Command>>>,
    marked: Arc<Notify>,
    /// See [`Files::pause_watching`].
    is_paused: AtomicBool,
}

/// Dropped with the open files. The task that looks at them then ends.
impl Drop for Watcher {
    fn drop(&mut self) {
        self.marked.notify_one();
    }
}

impl Watcher {
    pub fn start(files: Weak<Shared>, runtime: &Handle, is_on: bool) -> Self {
        let marked = Arc::new(Notify::new());
        if !is_on {
            return Self {
                commands: None,
                marked,
                is_paused: AtomicBool::new(false),
            };
        }
        runtime.spawn(look_at_marked(files.clone(), Arc::clone(&marked)));
        let (sender, commands) = mpsc::channel();
        let of_thread = Arc::clone(&marked);
        let thread = std::thread::Builder::new()
            .name("watcher".to_owned())
            .spawn(move || watch_folders(&files, &of_thread, &commands));
        if let Err(error) = thread {
            tracing::warn!("Files are not watched: {error}");
        }
        Self {
            commands: Some(Mutex::new(sender)),
            marked,
            is_paused: AtomicBool::new(false),
        }
    }

    pub fn watch(&self, file: &Path) {
        self.send(file.parent().map(|folder| Command::Watch(folder.into())));
    }

    pub fn unwatch(&self, file: &Path) {
        self.send(file.parent().map(|folder| Command::Unwatch(folder.into())));
    }

    /// As if the system had told of a change of this file.
    pub fn mark(&self, file: &File) {
        lock(&file.disk).is_marked = true;
        self.marked.notify_one();
    }

    pub fn stop(&self) {
        self.send(Some(Command::Stop));
    }

    fn send(&self, command: Option<Command>) {
        if let (Some(commands), Some(command)) = (&self.commands, command) {
            // Without its thread, files are not watched.
            let _ = lock(commands).send(command);
        }
    }
}

/// The thread of the watcher. Each folder is watched once, however many open
/// files it holds.
fn watch_folders(files: &Weak<Shared>, marked: &Arc<Notify>, commands: &mpsc::Receiver<Command>) {
    let handler = {
        let (files, marked) = (files.clone(), Arc::clone(marked));
        move |notice: notify::Result<Notice>| {
            let shared = files.upgrade();
            if shared.is_some_and(|shared| mark(&shared, notice.as_ref().ok())) {
                marked.notify_one();
            }
        }
    };
    // Without opening and closing: bigjson itself does both when it looks at a
    // file, and that would never end.
    let config = Config::default().with_event_kinds(EventKindMask::CORE);
    match <RecommendedWatcher as notify::Watcher>::new(handler, config) {
        Ok(watcher) => follow(Watched::new(watcher), files, marked, commands, RETRY_TIME),
        Err(error) => tracing::warn!("Files are not watched: {error}"),
    }
}

/// Does what the commands say, until the last one.
fn follow(
    mut folders: Watched<impl notify::Watcher>,
    files: &Weak<Shared>,
    marked: &Notify,
    commands: &mpsc::Receiver<Command>,
    retry: Duration,
) {
    loop {
        let command = if folders.failed.is_empty() {
            commands.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            commands.recv_timeout(retry)
        };
        // A file can have changed before it was watched.
        let mark_those = |is_meant: &dyn Fn(&File) -> bool| {
            if let Some(shared) = files.upgrade() {
                let files = shared.hub_files();
                for file in files.iter().filter(|file| is_meant(file)) {
                    lock(&file.disk).is_marked = true;
                }
                marked.notify_one();
            }
        };
        match command {
            Ok(Command::Watch(folder)) => {
                folders.watch(&folder);
                mark_those(&|file| is_in(file, &folder));
            }
            Ok(Command::Unwatch(folder)) => folders.unwatch(&folder),
            Ok(Command::Wait(until)) => {
                // It always ends with an error: nothing is ever sent.
                let _ = until.recv();
            }
            Err(RecvTimeoutError::Timeout) => {
                if folders.try_again() {
                    mark_those(&|_| true);
                }
            }
            Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// The folders that are watched. On macOS all share one stream, which is made anew for each
/// change: when that fails, no folder is watched any more, until a later call makes it.
struct Watched<W> {
    watcher: W,
    /// How many open files each one holds.
    counts: HashMap<PathBuf, usize>,
    /// Those to be tried again.
    failed: HashSet<PathBuf>,
    /// The log has it once.
    has_warned: bool,
}

impl<W: notify::Watcher> Watched<W> {
    fn new(watcher: W) -> Self {
        Self {
            watcher,
            counts: HashMap::new(),
            failed: HashSet::new(),
            has_warned: false,
        }
    }

    fn watch(&mut self, folder: &Path) {
        let count = self.counts.entry(folder.to_owned()).or_default();
        *count += 1;
        if *count == 1 {
            self.begin(folder);
        }
    }

    /// Whether the folder is watched now.
    fn begin(&mut self, folder: &Path) -> bool {
        let begun = self.watcher.watch(folder, RecursiveMode::NonRecursive);
        let Err(error) = begun else {
            self.failed.remove(folder);
            return true;
        };
        self.failed.insert(folder.to_owned());
        if !std::mem::replace(&mut self.has_warned, true) {
            // The look at the focus remains.
            tracing::warn!("{folder:?} is not watched: {error}");
        }
        false
    }

    fn unwatch(&mut self, folder: &Path) {
        let Some(count) = self.counts.get_mut(folder) else {
            return;
        };
        *count -= 1;
        if *count > 0 {
            return;
        }
        self.counts.remove(folder);
        self.failed.remove(folder);
        // It fails when the folder is gone. It can also have ended the stream of the others:
        // to watch one of them again makes a new one for all.
        if self.watcher.unwatch(folder).is_err()
            && let Some(other) = self.counts.keys().next()
        {
            self.failed.insert(other.clone());
        }
    }

    /// Whether any folder is watched now that was not.
    fn try_again(&mut self) -> bool {
        let failed: Vec<PathBuf> = self.failed.iter().cloned().collect();
        let begun = failed.iter().filter(|folder| self.begin(folder)).count();
        begun > 0
    }
}

fn is_in(file: &File, folder: &Path) -> bool {
    file.path.parent() == Some(folder)
}

impl Shared {
    fn hub_files(&self) -> Vec<Arc<File>> {
        lock(&self.hub).files().to_vec()
    }
}

/// Marks the files that a notice is about. One that names no path, or that says
/// that notices were lost, is about all files. Returns whether there are any.
fn mark(shared: &Shared, notice: Option<&Notice>) -> bool {
    let paths = notice
        .filter(|notice| !notice.need_rescan())
        .map_or(&[][..], |notice| &notice.paths);
    let mut is_any = false;
    for file in shared.hub_files() {
        let is_about = |path: &PathBuf| *path == file.path || is_in(&file, path);
        if paths.is_empty() || paths.iter().any(is_about) {
            lock(&file.disk).is_marked = true;
            is_any = true;
        }
    }
    is_any
}

async fn look_at_marked(files: Weak<Shared>, marked: Arc<Notify>) {
    loop {
        marked.notified().await;
        tokio::time::sleep(COLLECT_TIME).await;
        let Some(shared) = files.upgrade() else {
            return;
        };
        if shared.watcher.is_paused.load(Ordering::Acquire) {
            // The files stay marked, and the end of the pause tells of them.
            continue;
        }
        let files = Files { shared };
        for file in files.shared.hub_files() {
            if std::mem::take(&mut lock(&file.disk).is_marked) {
                files.check(&file);
            }
        }
    }
}

impl File {
    /// Whether it was changed in its place, as far as was noticed: the open handle does not
    /// read the bytes any more for which the changes were made. Not so when it is gone or
    /// another file has its name.
    pub(super) fn is_known_changed(&self) -> bool {
        lock(&self.disk).told == Some((FileChange::Changed, false))
    }

    /// Whether the open handle does not read the bytes any more that were opened, wherever the
    /// file is now, as far as was noticed: then no copy of it can be written.
    pub(super) fn has_lost_its_bytes(&self) -> bool {
        matches!(lock(&self.disk).told, Some((_, false)))
    }

    /// Whether it is another file on the disk now, or none, as far as was noticed.
    pub(super) fn is_known_lost(&self) -> bool {
        lock(&self.disk).told.is_some()
    }

    /// Whether what is added to the file goes on in its last line, which has no end. Also
    /// `true` when nobody can tell. Blocks.
    fn last_line_goes_on(&self) -> bool {
        let source = Arc::clone(&lock(&self.disk).source);
        let mut last = [0];
        match source.identity().size.checked_sub(1) {
            None => false,
            Some(at) => !matches!(source.read_at(at, &mut last), Ok(1)) || last != *b"\n",
        }
    }

    /// `file.changed` for a file that is no longer the one that was opened. The
    /// caller holds the hub.
    pub(super) fn disk_event(&self) -> Option<Event> {
        let (what, can_save_as) = lock(&self.disk).told?;
        Some(Event::new(ServerEvent::FileChanged(FileChanged {
            file: self.id,
            what,
            added: None,
            can_save_as,
        })))
    }
}

impl Files {
    /// For the time in which the files of the start are opened. Each look has a second handle
    /// of its file for a moment, and those would be missing there. And macOS watches no folder
    /// when no handle is free.
    pub(crate) fn pause_watching(&self) -> WatchPaused<'_> {
        let watcher = &self.shared.watcher;
        watcher.is_paused.store(true, Ordering::Release);
        let (until, end) = mpsc::channel();
        watcher.send(Some(Command::Wait(end)));
        WatchPaused {
            watcher,
            _until: until,
        }
    }

    /// Compares an open file with the disk, on another thread, and tells the
    /// pages what happened to it.
    pub(crate) fn check(&self, file: &Arc<File>) {
        {
            let mut disk = lock(&file.disk);
            if disk.look != Look::Idle {
                disk.look = Look::RunningAndAgain;
                return;
            }
            disk.look = Look::Running;
        }
        let (files, file) = (self.clone(), Arc::clone(file));
        self.shared.runtime.spawn(async move {
            loop {
                let work = &files.shared.work;
                let look = {
                    let (files, file) = (files.clone(), Arc::clone(&file));
                    move || files.look(&file)
                };
                // A panic is reported by the thread itself.
                let _ = work.run(&work.checks, look).await;
                let mut disk = lock(&file.disk);
                if disk.look == Look::RunningAndAgain {
                    disk.look = Look::Running;
                } else {
                    disk.look = Look::Idle;
                    return;
                }
            }
        });
    }

    /// The same on this thread: when it returns, what is on the disk now is known and told.
    /// Blocks.
    pub(super) fn look_now(&self, file: &Arc<File>) {
        let _alone = self.alone_at(file);
        self.look(file);
    }

    /// A save has found that the file was changed in its place, although neither its size nor
    /// its time says so. Blocks.
    pub(super) fn has_changed(&self, file: &Arc<File>) {
        let _alone = self.alone_at(file);
        if !file.is_closed() {
            lock(&file.disk).is_proven_changed = true;
            self.tell_disk(file, FileChange::Changed);
        }
    }

    /// Waits until nobody looks at a file. Until the result is dropped nobody else does.
    fn alone_at<'a>(&'a self, file: &'a Arc<File>) -> LookAlone<'a> {
        loop {
            {
                let mut disk = lock(&file.disk);
                if disk.look == Look::Idle {
                    disk.look = Look::Running;
                    return LookAlone { files: self, file };
                }
            }
            std::thread::sleep(STEP_PAUSE);
        }
    }

    /// Blocks.
    fn look(&self, file: &Arc<File>) {
        loop {
            // A save gives the path another file, and until that is in the hub it would be a
            // change of this one. From its last moment on a save holds the steps, and as long as
            // it runs, nobody else needs them.
            let no_step = file.is_saving().then(|| file.steps_of_save());
            if file.is_closed() || !file.is_started.load(Ordering::Acquire) {
                return;
            }
            let state = self.state_on_disk(file);
            if no_step.is_none() && file.is_saving() {
                // It has begun meanwhile, so nobody knows which file this was.
                continue;
            }
            return match state {
                Ok(DiskState::Same) => {
                    {
                        let mut disk = lock(&file.disk);
                        if disk.is_proven_changed {
                            return;
                        }
                        disk.told = None;
                    }
                    file.go_on_with_indexes();
                }
                Ok(DiskState::Grown(now)) => {
                    if !self.grow(file, now, no_step) {
                        self.tell_disk(file, FileChange::Changed);
                    }
                }
                Ok(DiskState::Changed) => self.tell_disk(file, FileChange::Changed),
                Ok(DiskState::Gone) => self.tell_disk(file, FileChange::Gone),
                Err(error) => tracing::warn!("{:?} cannot be compared: {error}", file.path),
            };
        }
    }

    /// An error: the disk cannot be asked now, so nothing is known.
    fn state_on_disk(&self, file: &File) -> Result<DiskState, Failure> {
        // A link can lie at the path now, and lead to another file.
        match self.shared.access.resolve(&file.path) {
            Ok(real) if real == file.path => {}
            Ok(_) => return Ok(DiskState::Changed),
            Err(failure) => match failure.code() {
                ErrorCode::NotFound => return Ok(DiskState::Gone),
                _ => return Err(failure),
            },
        }
        let source = Arc::clone(&lock(&file.disk).source);
        let _still = self.shared.own_copy.hold(&file.path);
        Ok(compare(&file.path, source.identity(), to_core(file.kind))?)
    }

    /// `file.changed` with `changed` or `gone`, once for each new state.
    fn tell_disk(&self, file: &File, what: FileChange) {
        let source = Arc::clone(&lock(&file.disk).source);
        let is_proven = lock(&file.disk).is_proven_changed;
        let can_save_as = !is_proven && source.is_intact().unwrap_or(false);
        {
            let _hub = self.hub();
            let now = Some((what, can_save_as));
            let before = std::mem::replace(&mut lock(&file.disk).told, now);
            if before == now || file.is_closed() {
                return;
            }
        }
        tracing::info!("{:?} is {what:?} on disk", file.path);
        // Once for each change that is told, and not at each look: a filter that is opened
        // later works on what the open handle reads. Before it is told, so that a page that
        // opens one when it hears of the change keeps it.
        if what == FileChange::Changed {
            file.pause_indexes();
            for track in file.tracks() {
                self.passes().forget(&track);
            }
        }
        let hub = self.hub();
        if file.is_closed() {
            return;
        }
        // Only one thread looks at the file, so this is still the change of above.
        if let Some(event) = file.disk_event() {
            hub.tell_all(&event);
        }
    }

    /// Goes on with a file to which lines were added. The pages are told when
    /// the new part is indexed. `false`: the pending changes do not fit it any more, so it
    /// counts as changed. That is so when they need the last line, and that had no end and goes
    /// on now. `no_step`: from a caller who has the steps already. Blocks.
    pub(super) fn grow(&self, file: &File, now: SourceFile, no_step: Option<NoStep<'_>>) -> bool {
        let Some(lines) = &file.lines else {
            return true;
        };
        // A step can be about just this line, and nobody has seen it yet.
        let goes_on = file.last_line_goes_on();
        let no_step = no_step.or_else(|| goes_on.then(|| file.steps_of_save()));
        let identity = now.identity().clone();
        let now = Arc::new(now);
        {
            // Under the hub, so that no event about the old part comes in
            // between, and that about the new part after both.
            let _hub = self.hub();
            // Its last state may be on its way into the session.
            if file.is_closed() {
                return true;
            }
            if goes_on && file.pending_now().overlay.needs_last_record() {
                return false;
            }
            let before = lines.progress();
            lines.grow(now.clone(), identity);
            self.passes().grown(&file.root);
            let mut disk = lock(&file.disk);
            disk.source = now;
            disk.told = None;
            disk.growth.get_or_insert(Growth {
                records_before: before.done.then_some(before.records),
            });
        }
        drop(no_step);
        file.grown.fetch_add(1, Ordering::AcqRel);
        file.go_on_with_indexes();
        // One that was too small can have become large enough.
        file.wake_indexes();
        file.root.job().start_index(self);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Instant, SystemTime};

    use bigjson_core::cancel::Cancel;

    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::pipe::Place;
    use crate::server::testing::{Hooks, runtime};
    use crate::server::work::Work;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// A call of [`OneStream`], and the folders of which notices come after it.
    type Call = (&'static str, PathBuf, Vec<PathBuf>);

    /// What `notify` does on macOS: one stream for all folders, made anew for each change. When
    /// that fails there is none, and the next call that makes one has all folders again.
    struct OneStream {
        fails: Arc<AtomicUsize>,
        folders: BTreeSet<PathBuf>,
        is_running: bool,
        calls: mpsc::Sender<Call>,
    }

    impl OneStream {
        fn restart(&mut self, name: &'static str, folder: &Path) -> notify::Result<()> {
            let fails = |left: usize| left.checked_sub(1);
            let failed = self
                .fails
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, fails);
            self.is_running = failed.is_err();
            let told = self.folders.iter().filter(|_| self.is_running);
            let call = (name, folder.to_owned(), told.cloned().collect());
            self.calls.send(call).expect("a test");
            if self.is_running {
                Ok(())
            } else {
                Err(notify::Error::generic("no handle"))
            }
        }
    }

    impl notify::Watcher for OneStream {
        fn new<F: notify::EventHandler>(_handler: F, _config: Config) -> notify::Result<Self> {
            Err(notify::Error::generic("only a test makes one"))
        }

        fn watch(&mut self, folder: &Path, _mode: RecursiveMode) -> notify::Result<()> {
            let is_new = self.folders.insert(folder.to_owned());
            if is_new || !self.is_running {
                self.restart("watch", folder)
            } else {
                Ok(())
            }
        }

        fn unwatch(&mut self, folder: &Path) -> notify::Result<()> {
            self.folders.remove(folder);
            self.restart("unwatch", folder)
        }

        fn kind() -> notify::WatcherKind {
            notify::WatcherKind::NullWatcher
        }
    }

    /// The commands of a watcher of which so many calls fail at first, and its calls.
    type Followed = (
        mpsc::Sender<Command>,
        mpsc::Receiver<Call>,
        Arc<AtomicUsize>,
    );

    fn followed(fails: usize) -> Followed {
        let fails = Arc::new(AtomicUsize::new(fails));
        let (commands, given) = mpsc::channel();
        let (calls, called) = mpsc::channel();
        let watcher = OneStream {
            fails: Arc::clone(&fails),
            folders: BTreeSet::new(),
            is_running: false,
            calls,
        };
        std::thread::spawn(move || {
            let retry = Duration::from_millis(10);
            follow(
                Watched::new(watcher),
                &Weak::new(),
                &Notify::new(),
                &given,
                retry,
            );
        });
        (commands, called, fails)
    }

    /// The next calls are these.
    fn assert_calls(called: &mpsc::Receiver<Call>, wanted: &[(&'static str, &str, &[&str])]) {
        for (name, folder, told) in wanted {
            let call = called.recv_timeout(PATIENCE).expect("it is called");
            let told = told.iter().map(PathBuf::from).collect();
            assert_eq!(call, (*name, folder.into(), told));
        }
    }

    #[test]
    fn all_folders_come_back_after_one_is_refused() {
        let (commands, called, fails) = followed(0);
        for folder in ["a", "b"] {
            let watch = Command::Watch(folder.into());
            commands.send(watch).expect("it runs");
        }
        assert_calls(
            &called,
            &[("watch", "a", &["a"]), ("watch", "b", &["a", "b"])],
        );
        fails.store(2, Ordering::SeqCst);
        commands.send(Command::Watch("c".into())).expect("it runs");
        let refused = ("watch", "c", &[][..]);
        assert_calls(
            &called,
            &[refused, refused, ("watch", "c", &["a", "b", "c"])],
        );
        // All are watched, so nobody tries it once more.
        let more = called.recv_timeout(Duration::from_millis(200));
        assert_eq!(more, Err(RecvTimeoutError::Timeout));
    }

    #[test]
    fn a_folder_that_cannot_be_let_go_does_not_end_the_others() {
        let (commands, called, fails) = followed(0);
        for folder in ["a", "b", "c"] {
            let watch = Command::Watch(folder.into());
            commands.send(watch).expect("it runs");
            called.recv_timeout(PATIENCE).expect("it is watched");
        }
        fails.store(1, Ordering::SeqCst);
        let unwatch = Command::Unwatch("a".into());
        commands.send(unwatch).expect("it runs");
        assert_calls(&called, &[("unwatch", "a", &[])]);
        let (_, _, told) = called.recv_timeout(PATIENCE).expect("one is tried again");
        assert_eq!(told, [PathBuf::from("b"), "c".into()]);
    }

    #[test]
    fn the_watcher_ends_while_a_folder_is_refused() {
        let (commands, called, _) = followed(usize::MAX);
        let watch = Command::Watch("a".into());
        commands.send(watch).expect("it runs");
        assert_calls(&called, &[("watch", "a", &[]), ("watch", "a", &[])]);
        commands.send(Command::Stop).expect("it runs");
        let until = Instant::now() + PATIENCE;
        // The other end goes with the thread.
        let end = loop {
            match called.recv_timeout(PATIENCE) {
                Ok(_) => assert!(Instant::now() < until, "it goes on"),
                Err(end) => break end,
            }
        };
        assert_eq!(end, RecvTimeoutError::Disconnected);
    }

    #[test]
    fn no_folder_is_watched_during_a_pause() {
        let (commands, called, _) = followed(0);
        let (until, end) = mpsc::channel();
        commands.send(Command::Wait(end)).expect("it runs");
        commands.send(Command::Watch("a".into())).expect("it runs");
        let early = called.recv_timeout(Duration::from_millis(200));
        assert_eq!(early, Err(RecvTimeoutError::Timeout));
        drop(until);
        assert!(called.recv_timeout(PATIENCE).is_ok());
    }

    /// The system changes the time of a file first and its size after that. A look
    /// between the two would tell the pages that the file is another one.
    #[test]
    fn a_file_is_not_compared_while_it_is_written() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let path = folders.start.join("a.jsonl");
        std::fs::write(&path, "1\n").expect("it is written");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let access = Access::new(&folders);
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files = Files::new(folders, access, false, Work::new(), hooks);
        files.set_own_copy(&path, Place::default());
        let file = files.open(&path, None).expect("it opens");
        let is_looked_at = || lock(&file.disk).look != Look::Idle;
        let wait_until = |what: &str, most: Duration, is_so: &dyn Fn() -> bool| {
            let until = Instant::now() + most;
            while !is_so() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(is_so() || most < PATIENCE, "{what}: not in time");
        };
        files.write_own_copy(&path, || {
            let mut writer = OpenOptions::new().append(true).open(&path).expect("a file");
            let time = SystemTime::now() + Duration::from_secs(60);
            writer.set_modified(time).expect("another time");
            files.check(&file);
            // It waits for the end of this. One that does not wait is over soon.
            let moment = Duration::from_millis(300);
            wait_until("a look", moment, &|| !is_looked_at());
            writer.write_all(b"2\n").expect("the size");
        });
        wait_until("the look", PATIENCE, &|| !is_looked_at());
        assert_eq!(lock(&file.disk).told, None);
        assert_eq!(lock(&file.disk).source.identity().size, 4);
        files.stop();
    }

    #[test]
    fn a_change_during_a_pause_is_found_after_it() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let path = folders.start.join("a.jsonl");
        std::fs::write(&path, "1\n").expect("it is written");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let access = Access::new(&folders);
        let files = Files::new(folders, access, false, Work::new(), Hooks::default());
        let size = |file: &File| lock(&file.disk).source.identity().size;
        let paused = files.pause_watching();
        let file = files.open(&path, None).expect("it opens");
        std::fs::write(&path, "1\n2\n").expect("it is written");
        files.shared.watcher.mark(&file);
        std::thread::sleep(4 * COLLECT_TIME);
        assert_eq!(size(&file), 2, "it was looked at");
        drop(paused);
        let until = Instant::now() + PATIENCE;
        while size(&file) == 2 {
            assert!(Instant::now() < until, "nobody looks at it");
            std::thread::sleep(Duration::from_millis(1));
        }
        files.stop();
    }

    /// A step can be about the last line, and nobody has seen it yet. When that line has no
    /// end, growth waits for the step.
    #[test]
    fn a_last_line_does_not_go_on_during_a_step() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let path = folders.start.join("a.jsonl");
        std::fs::write(&path, "1\n2").expect("it is written");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let access = Access::new(&folders);
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files = Files::new(folders, access, false, Work::new(), hooks);
        let file = files.open(&path, None).expect("it opens");
        let size = || lock(&file.disk).source.identity().size;
        let mut writer = OpenOptions::new().append(true).open(&path).expect("a file");
        writer.write_all(b"3\n").expect("it is written");
        let grown = |most: Duration| {
            let until = Instant::now() + most;
            while size() == 3 && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
            size() == 5
        };
        {
            let _step = file.steps_of_save();
            files.check(&file);
            assert!(
                !grown(Duration::from_millis(300)),
                "the step has lost its line"
            );
        }
        assert!(grown(PATIENCE), "it does not go on after the step");
        files.stop();
    }

    /// The look begins before the save, and is so slow that it finds the file of the save.
    #[test]
    fn a_slow_look_does_not_find_our_own_save() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let path = folders.start.join("a.jsonl");
        std::fs::write(&path, "1\n").expect("it is written");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let access = Access::new(&folders);
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files = Files::new(folders, access, false, Work::new(), hooks);
        files.set_own_copy(&path, Place::default());
        let file = files.open(&path, None).expect("it opens");
        let mut saving = None;
        let mut steps = None;
        files.write_own_copy(&path, || {
            files.check(&file);
            // It waits for the end of this before it compares.
            std::thread::sleep(Duration::from_millis(100));
            let begun = file.begin_save(&Cancel::new()).expect("none runs");
            saving = Some(begun.1);
            steps = Some(file.steps_of_save());
            let new = path.with_extension("new");
            std::fs::write(&new, "the new file\n").expect("it is written");
            std::fs::rename(&new, &path).expect("it takes the name");
        });
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(lock(&file.disk).told, None);
        // It is in the hub now.
        file.is_closed.store(true, Ordering::Release);
        drop((steps, saving));
        let until = Instant::now() + PATIENCE;
        while lock(&file.disk).look != Look::Idle {
            assert!(Instant::now() < until, "the look does not end");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(lock(&file.disk).told, None);
        files.stop();
    }
}
