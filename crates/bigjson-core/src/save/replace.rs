//! Save and Save as: a new copy of the file with its changes beside it, which then takes
//! its name (design spec, section 11, "Order of steps").
//!
//! The file of the user is only ever read. The one call that changes what its name leads to
//! is the rename, and before that the new file is complete, on the disk, and open for
//! reading.

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use bigjson_text::saving;

use self::content::{Copying, NewFile};
use self::look::{Looks, What};
use super::not_written;
use super::target::{self, System, Target};
use crate::cancel::Cancel;
use crate::error::Error;
use crate::jsonl::Counted;
use crate::kind::FileKind;
use crate::overlay::Edits;
use crate::record::RecordId;
use crate::source::{Facts, SourceFile};

mod content;
mod look;

/// How often the lines are copied that have come while the ones before them were. Behind
/// that, what is there at the last look is copied, and the save ends.
const ROUNDS_MAX: usize = 10;

/// The steps of a save, in their order. Each is told **before** it is done, so that whoever
/// ends the program there sees what every earlier step has left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveStep {
    /// The identity of the file is compared with the known one.
    Compare,
    /// Links, rights and the kind of the target are looked at.
    Allow,
    /// What a crash has left of an earlier save of this file is deleted.
    Clear,
    /// The free space is asked for.
    Room,
    /// The temporary file is made.
    Create,
    /// So many bytes of it are written, and more follow.
    Write(u64),
    /// It is flushed to the disk.
    Sync,
    /// It is opened for reading and its identity is taken.
    Reopen,
    /// The identity of the old file is compared again. When it has grown meanwhile, all that
    /// was copied is read once more and compared.
    CompareAgain,
    /// `last_moment` has returned, and the old file is looked at once more. What has come
    /// until this look is copied after it.
    LastLook,
    /// It gets the name.
    Rename,
    /// The entry in the folder is flushed. An error here is no failure of the save.
    SyncFolder,
    /// The old handle is asked whether somebody has written to it since the last look.
    /// An error here is no failure of the save.
    LookBack,
}

impl SaveStep {
    /// One of each, for tests that go through all.
    pub const ALL: [Self; 13] = [
        Self::Compare,
        Self::Allow,
        Self::Clear,
        Self::Room,
        Self::Create,
        Self::Write(0),
        Self::Sync,
        Self::Reopen,
        Self::CompareAgain,
        Self::LastLook,
        Self::Rename,
        Self::SyncFolder,
        Self::LookBack,
    ];
}

/// Sees each step before it is done, and can let it fail. The program has [`Unwatched`];
/// a test makes errors, changes the file, waits, or ends the process here.
pub trait SaveWatch: Send + Sync {
    /// An error counts as one of the system in this step.
    ///
    /// # Errors
    ///
    /// What the test wants to happen.
    fn before(&self, step: SaveStep) -> io::Result<()>;

    /// Lets a short time pass: the file was changed just now, and what comes next must get
    /// another time.
    fn wait(&self, time: Duration) {
        std::thread::sleep(time);
    }

    /// The free space, when a test decides it.
    fn free_space(&self) -> Option<u64> {
        None
    }
}

/// Nobody looks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unwatched;

impl SaveWatch for Unwatched {
    fn before(&self, _step: SaveStep) -> io::Result<()> {
        Ok(())
    }
}

/// What is written.
pub struct NewContent<'a> {
    /// The file as it was opened. All bytes come from this handle.
    pub source: &'a SourceFile,
    /// Decides whether lines are counted.
    pub kind: FileKind,
    /// Its changes.
    pub edits: Box<dyn Edits + 'a>,
    /// About how many bytes will be written.
    pub size: u64,
    /// Lines that another program has appended are written, too, also those that come while
    /// the file is written. Without it, and for a document, growth is [`Error::Changed`].
    pub may_grow: bool,
    /// Offsets in the old file, going up: the caller wants to know where these bytes are in
    /// the new one.
    pub wanted: &'a [u64],
}

/// How it is done.
pub struct SaveHow<'a> {
    /// Told how many bytes are written, and about how many there will be.
    pub progress: &'a mut dyn FnMut(u64, u64),
    /// Called once, after all that takes long: the last moment to refuse. From then on
    /// `cancel` is not looked at. It can wait for locks and hold them until the save returns;
    /// so the old file is looked at once more after it.
    pub last_moment: &'a mut dyn FnMut() -> Result<(), Error>,
    /// See [`SaveWatch`].
    pub watch: &'a dyn SaveWatch,
    /// Accepted until `last_moment` has returned.
    pub cancel: &'a Cancel,
}

/// The new file, which has its name now.
pub struct Written {
    /// Open, with its identity.
    pub source: SourceFile,
    /// For each of `wanted`: its new place. `None`: the byte is gone.
    pub places: Vec<Option<u64>>,
    /// Where each inserted record is now.
    pub records: Vec<(RecordId, u64)>,
    /// The index of its lines. `None` for a document.
    pub lines: Option<Counted>,
    /// How the old file was at the last look before the rename.
    pub last_look: LastLook,
    /// Somebody has written to the old file since then, or has changed something in it just
    /// before while it grew. Those bytes are not in the new one.
    pub is_late: bool,
}

/// The size and time of an open file at one moment. Not when its entry was changed: the
/// rename does that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastLook {
    /// In bytes, as the system says it now and not as it was opened.
    pub size: u64,
    /// The modification time.
    pub modified: std::time::SystemTime,
}

impl LastLook {
    /// Looks now.
    ///
    /// # Errors
    ///
    /// [`Error::Read`].
    pub fn at(source: &SourceFile) -> Result<Self, Error> {
        let facts = source.facts()?;
        Ok(Self {
            size: facts.size,
            modified: facts.modified,
        })
    }
}

/// Tells the watch each step before it is done, and stops there when nobody wants it any more.
#[derive(Clone, Copy)]
struct Steps<'a> {
    watch: &'a dyn SaveWatch,
    /// Named in errors.
    target: &'a Path,
    cancel: &'a Cancel,
}

impl Steps<'_> {
    fn begin(&self, step: SaveStep) -> Result<(), Error> {
        self.watch.before(step).map_err(|error| match step {
            // These look at the old file.
            SaveStep::Compare | SaveStep::Allow | SaveStep::CompareAgain | SaveStep::LastLook => {
                Error::Read(error)
            }
            _ => not_written(self.target, error),
        })?;
        self.go_on()
    }

    fn go_on(&self) -> Result<(), Error> {
        if self.cancel.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Writes the file with its changes into its own place. `path` is canonical: links in it
/// were followed. After an error the file is as before, and so is its folder.
///
/// There is one error after the rename: [`Error::Write`], when somebody has put another file
/// under the temporary name between the last look at it and the rename. Then the name leads
/// to that file.
///
/// Whoever opens the file by its name after the rename has the new one. A line that comes in
/// this way is not late, and [`Written::source`] finds it as growth.
///
/// What another program writes to the old file between the last look and the rename, or
/// later, is not in the new one. No call closes this gap. [`Written::is_late`] says it, as
/// far as it can be seen when this returns.
///
/// Nor does a call close the other gap in the same moment: a file that another program renames
/// into place between the last look and the rename vanishes, and nobody is told. No name leads to
/// it after that, and what is held open here is the one before it.
///
/// A line that comes in `last_moment` is saved, too. It moves the times, so they no longer
/// say whether something in the middle was changed with it. To read everything again before
/// the rename would take time in which more comes, so that is done after the rename:
/// [`Written::is_late`] then says that such a change is not in the new file.
///
/// Changes are found by the times of the file, and a system gives all changes within one
/// tick of its clock the same time: some milliseconds, or a whole second or two. So a save
/// of a file that was changed just now waits until that tick is over before it reads
/// anything, and once more before a second reading. After the last look it does not wait: a
/// change in the tick of the last growth is told only if it changes the size. On a network
/// drive whose clock is behind that of this computer the wait can be too short.
///
/// # Errors
///
/// [`Error::Changed`], [`Error::CannotReplace`], [`Error::TooLittleSpace`],
/// [`Error::NoSpace`], [`Error::Locked`], [`Error::Write`], [`Error::Read`],
/// [`Error::Cancelled`], those of `last_moment`, and [`Error::Fault`] when the changes or
/// the wanted places are not in order.
pub fn save(path: &Path, new: NewContent<'_>, how: SaveHow<'_>) -> Result<Written, Error> {
    save_with(path, new, how, System::default())
}

/// [`save`] with calls that a test lets fail.
fn save_with(
    path: &Path,
    new: NewContent<'_>,
    how: SaveHow<'_>,
    system: System,
) -> Result<Written, Error> {
    let source = new.source;
    let steps = Steps {
        watch: how.watch,
        target: path,
        cancel: how.cancel,
    };
    let looks = Looks::in_place(path, source, new.kind, new.may_grow, system);
    steps.begin(SaveStep::Compare)?;
    let mut state = looks.look(None)?.facts;
    steps.begin(SaveStep::Allow)?;
    let has_our_name = target::may_be_replaced(path)?;
    steps.begin(SaveStep::Clear)?;
    target::clear(path, system);
    if has_our_name {
        // The name that went was one of this file, and that has changed its entry.
        state = looks.look(None)?.facts;
    }
    steps.begin(SaveStep::Room)?;
    room(path, new.size, how.watch)?;
    // Opening the file for writing can copy it to another layer, which is a change of its
    // entry. So all that was before is looked at now, and what counts later is taken anew.
    // Nothing is copied yet: a change between these two looks is in the new file.
    looks.look(Some(&state))?;
    target::may_be_written(path, system)?;
    let state = looks.look(None)?.facts;
    looks.wait_for_the_clock(&state, &steps)?;
    let target = Target::in_place(path, system);
    Work {
        looks,
        state,
        steps,
        target,
        system,
        follows: true,
    }
    .write(new, how)
}

/// Writes it to another path, which must not be that of the file. Only the bytes that the
/// open handle has are asked for, so it also works when the file is gone from its path or
/// has grown.
///
/// Those are the bytes that the file had when it was opened: appended ones are left out,
/// whatever [`NewContent::may_grow`] says. A document that has grown is [`Error::Changed`].
///
/// # Errors
///
/// As [`save`]; [`Error::Exists`] when there is something and `overwrite` is false.
pub fn save_as(
    target: &Path,
    overwrite: bool,
    new: NewContent<'_>,
    how: SaveHow<'_>,
) -> Result<Written, Error> {
    save_as_with(target, overwrite, new, how, System::default())
}

/// [`save_as`] with calls that a test lets fail.
fn save_as_with(
    target: &Path,
    overwrite: bool,
    new: NewContent<'_>,
    how: SaveHow<'_>,
    system: System,
) -> Result<Written, Error> {
    let source = new.source;
    let steps = Steps {
        watch: how.watch,
        target,
        cancel: how.cancel,
    };
    let looks = Looks::at_handle(source, new.kind, system);
    steps.begin(SaveStep::Compare)?;
    let state = looks.look(None)?.facts;
    steps.begin(SaveStep::Allow)?;
    // Before the question whether something may be replaced: that would be no way out. On
    // Windows the caller compares the paths, because a file has no number there.
    let there = fs::metadata(target).ok().map(|there| Facts::of(&there));
    if let Some(there) = there.transpose()?
        && there.place.is_some()
        && there.place == state.place
    {
        let reason = saving::OWN_NAME.clone();
        return Err(Error::CannotReplace { reason });
    }
    let place = Target::look_at(target, overwrite)?.closed_like(&source.metadata()?);
    steps.begin(SaveStep::Clear)?;
    target::clear(target, system);
    steps.begin(SaveStep::Room)?;
    room(target, new.size, how.watch)?;
    looks.wait_for_the_clock(&state, &steps)?;
    Work {
        looks,
        state,
        steps,
        target: place,
        system,
        follows: false,
    }
    .write(new, how)
}

/// Refuses a file that does not fit on the disk. When the system does not say how much room
/// there is, the writing will show it.
fn room(target: &Path, needed: u64, watch: &dyn SaveWatch) -> Result<(), Error> {
    let free = watch
        .free_space()
        .or_else(|| fs4::available_space(target::folder_of(target)).ok());
    match free {
        Some(free) if free < needed => Err(Error::TooLittleSpace { needed, free }),
        _ => Ok(()),
    }
}

/// A save that may begin to write.
struct Work<'a> {
    looks: Looks<'a>,
    /// How the old file was before anything was copied.
    state: Facts,
    steps: Steps<'a>,
    target: Target<'a>,
    system: System,
    /// Whether the new file takes the place of the old one, with its rights and with the
    /// lines that come meanwhile.
    follows: bool,
}

impl Work<'_> {
    fn write(self, content: NewContent<'_>, how: SaveHow<'_>) -> Result<Written, Error> {
        let never = Cancel::new();
        let Self {
            looks,
            mut state,
            steps,
            target,
            system,
            follows,
        } = self;
        let NewContent {
            source,
            kind,
            edits,
            size,
            wanted,
            ..
        } = content;
        let SaveHow {
            progress,
            last_moment,
            watch,
            ..
        } = how;
        // A look at a file that may not grow says all: it is the same, or it has changed.
        let mut copy = Copying::new(source, edits, wanted, looks.can_excuse_a_time())?;
        steps.begin(SaveStep::Create)?;
        let made = target.begin().map_err(|error| match error {
            Error::Write { reason, .. } if follows && target::is_forbidden(&reason) => {
                target::is_closed_folder()
            }
            error => error,
        });
        let mut new = NewFile::new(made?, steps, progress, size);
        if kind == FileKind::Jsonl {
            new.count_lines();
        }
        copy.all(&mut new)?;
        if follows {
            // Lines that came before the copying began are no growth that has to be excused.
            copy.go_on(state.size, &mut new)?;
        }
        let rights = |temporary: &target::Temporary| {
            if follows {
                target.take_rights(temporary, &source.metadata()?)
            } else {
                target.take_bits(temporary)?;
                target.close_to_the_group(temporary, &source.metadata()?)
            }
        };
        let mut ready = new.bring_to_disk(rights, system.sync)?;

        let mut rounds = 0;
        loop {
            steps.begin(SaveStep::CompareAgain)?;
            let look = looks.look(Some(&state))?;
            if follows && look.facts.size > copy.at() && rounds < ROUNDS_MAX {
                rounds += 1;
                state = look.facts;
                copy.go_on(state.size, &mut new)?;
                ready = new.bring_to_disk(rights, system.sync)?;
                continue;
            }
            if rounds > 0 || look.what != What::Same {
                // Growth, and a new name, move the times. So these say nothing about the
                // bytes that are copied already. From here on they do again: this state is
                // from before the second reading.
                state = look.facts;
                looks.wait_for_the_clock(&state, &steps)?;
                copy.read_again(&mut new)?;
            }
            break;
        }

        last_moment()?;
        steps.go_on()?;
        let steps = Steps {
            cancel: &never,
            ..steps
        };
        new.steps = steps;
        steps.begin(SaveStep::LastLook)?;
        let look = looks.look(Some(&state))?;
        // A time that has moved before the size can be that of another change than the
        // growth. Growth alone is read again after the rename.
        if look.what == What::Renamed || (look.what == What::Grown && look.is_further) {
            copy.read_again(&mut new)?;
        }
        if follows && look.facts.size > copy.at() {
            copy.go_on(look.facts.size, &mut new)?;
            ready = new.bring_to_disk(rights, system.sync)?;
        }
        let last_look = LastLook {
            size: look.facts.size,
            modified: look.facts.modified,
        };
        let (places, records) = copy.finish();
        let (temporary, lines, size) = new.finish();

        // From here on nothing may fail that is not the rename itself.
        steps.begin(SaveStep::Rename)?;
        let sync_folder = || {
            if watch.before(SaveStep::SyncFolder).is_ok() {
                target.sync_folder();
            }
        };
        target
            .finish_then(temporary, size, sync_folder)
            .map_err(|error| {
                if target::is_held(&error) {
                    Error::Locked
                } else {
                    target.not_finished(error)
                }
            })?;
        // The lock of its writer is gone with the temporary name.
        ready.has_name(steps.target);
        // What came with the last growth is looked for only now: before the rename it would
        // have taken time in which more comes.
        let is_late = watch.before(SaveStep::LookBack).is_ok()
            && (LastLook::at(source).is_ok_and(|now| now != last_look)
                || (follows && look.what == What::Grown && copy.has_changed()));
        Ok(Written {
            source: ready,
            places,
            records,
            lines,
            last_look,
            is_late,
        })
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::cell::Cell;
    use std::cell::RefCell;
    #[cfg(unix)]
    use std::fs::TryLockError;
    use std::fs::{File, OpenOptions};
    use std::io::{Seek, SeekFrom, Write};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU32;
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{SystemTime, UNIX_EPOCH};

    use tempfile::TempDir;

    use super::*;
    use crate::overlay::Edit;
    use crate::source::since_1970;

    struct Nothing;

    impl Edits for Nothing {
        fn next(&mut self, _cancel: &Cancel) -> Result<Option<Edit>, Error> {
            Ok(None)
        }
    }

    fn some_file(content: &[u8]) -> (TempDir, PathBuf) {
        let folder = tempfile::tempdir().expect("a folder");
        let root = fs::canonicalize(folder.path()).expect("it is there");
        let path = root.join("a.jsonl");
        fs::write(&path, content).expect("it is written");
        (folder, path)
    }

    fn save_through(
        system: System,
        path: &Path,
        last_moment: &mut dyn FnMut() -> Result<(), Error>,
    ) -> Result<Written, Error> {
        let source = SourceFile::open(path).expect("it opens");
        let new = NewContent {
            source: &source,
            kind: FileKind::Jsonl,
            edits: Box::new(Nothing),
            size: 0,
            may_grow: true,
            wanted: &[],
        };
        let how = SaveHow {
            progress: &mut |_, _| (),
            last_moment,
            watch: &Unwatched,
            cancel: &Cancel::new(),
        };
        save_with(path, new, how, system)
    }

    fn count(folder: &TempDir) -> usize {
        fs::read_dir(folder.path()).expect("the folder").count()
    }

    /// Root can open every file, so the refusal is made here.
    #[test]
    fn a_file_that_the_system_does_not_open_is_refused() {
        type Open = fn(&Path) -> io::Result<File>;
        let refusals: [(Open, &str); 4] = [
            (
                |_| Err(io::ErrorKind::PermissionDenied.into()),
                "cannot_replace",
            ),
            (
                |_| Err(io::ErrorKind::ReadOnlyFilesystem.into()),
                "cannot_replace",
            ),
            (|_| Err(io::ErrorKind::NotFound.into()), "changed"),
            (|_| Err(io::ErrorKind::Other.into()), "write_failed"),
        ];
        for (open_to_append, code) in refusals {
            let (folder, path) = some_file(b"1\n");
            let system = System {
                open_to_append,
                ..System::default()
            };
            let result = save_through(system, &path, &mut || Ok(()));
            let error = result.map(drop).expect_err("it is refused");
            assert_eq!(error.code().as_str(), code);
            if code == "cannot_replace" {
                assert_eq!(error.to_string(), saving::NOT_WRITABLE.as_str());
            }
            assert_eq!(count(&folder), 1);
        }
    }

    /// Between the look at the path and the opening, another file takes the name.
    #[cfg(unix)]
    #[test]
    fn another_file_that_opens_for_writing_is_refused() {
        let (_folder, path) = some_file(b"1\n");
        let system = System {
            open_to_append: |path| {
                let other = path.with_file_name("other");
                fs::write(&other, "1\n")?;
                fs::rename(&other, path)?;
                OpenOptions::new().append(true).open(path)
            },
            ..System::default()
        };
        let result = save_through(system, &path, &mut || Ok(())).map(drop);
        assert!(matches!(result, Err(Error::Changed)), "{result:?}");
    }

    #[test]
    fn a_folder_that_goes() {
        let (folder, path) = some_file(b"1\n");
        /// The folder goes at the last moment before the file is made.
        struct Goes(PathBuf);
        impl SaveWatch for Goes {
            fn before(&self, step: SaveStep) -> io::Result<()> {
                if step == SaveStep::Create {
                    fs::remove_dir_all(&self.0)?;
                }
                Ok(())
            }
        }
        let source = SourceFile::open(&path).expect("it opens");
        let new = NewContent {
            source: &source,
            kind: FileKind::Jsonl,
            edits: Box::new(Nothing),
            size: 0,
            may_grow: true,
            wanted: &[],
        };
        let how = SaveHow {
            progress: &mut |_, _| (),
            last_moment: &mut || Ok(()),
            watch: &Goes(folder.path().to_owned()),
            cancel: &Cancel::new(),
        };
        let result = save(&path, new, how).map(drop);
        assert!(matches!(result, Err(Error::Write { .. })), "{result:?}");
    }

    /// Nobody may take it for "the same" that nothing was kept to compare with.
    #[test]
    fn a_second_reading_that_nobody_has_announced() {
        let (_folder, path) = some_file(b"1\n");
        let source = SourceFile::open(&path).expect("it opens");
        let steps = Steps {
            watch: &Unwatched,
            target: &path,
            cancel: &Cancel::new(),
        };
        let made = Target::in_place(&path, System::default()).begin();
        let progress = &mut |_, _| ();
        let mut new = NewFile::new(made.expect("a temporary file"), steps, progress, 0);
        for (is_read_again, is_there) in [(true, true), (false, false)] {
            let copy = Copying::new(&source, Box::new(Nothing), &[], is_read_again);
            let mut copy = copy.expect("they are in order");
            copy.all(&mut new).expect("it is copied");
            assert_eq!(copy.read_again(&mut new).is_ok(), is_there);
        }
    }

    /// Some network drives know no locks. Then nobody can tell whether a file is in use.
    /// On Windows no lock is asked for: a file in use cannot be opened there.
    #[cfg(unix)]
    #[test]
    fn a_lock_that_cannot_be_had() {
        let (folder, path) = some_file(b"1\n");
        let left = path.with_file_name(".a.jsonl.bigjson-0123456789abcdef.tmp");
        fs::write(&left, "left").expect("it is written");
        let system = System {
            try_lock: |_| Err(TryLockError::Error(io::ErrorKind::Unsupported.into())),
            ..System::default()
        };
        save_through(system, &path, &mut || Ok(())).expect("the save goes on");
        assert_eq!(count(&folder), 2);
        assert_eq!(fs::read(&left).expect("it stays"), b"left");
        save_through(System::default(), &path, &mut || Ok(())).expect("it is saved");
        assert_eq!(count(&folder), 1);
    }

    /// Whoever tears the plug out finds the old file or the whole new one. This holds only if
    /// all of it is on the disk before it gets the name.
    #[test]
    fn all_is_on_the_disk_before_the_name() {
        thread_local!(static SIZES: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) });
        let (folder, path) = some_file(b"1\n");
        let system = System {
            sync: |file| {
                let size = file.metadata()?.len();
                SIZES.with_borrow_mut(|sizes| sizes.push(size));
                Ok(())
            },
            ..System::default()
        };
        save_through(system, &path, &mut || {
            let mut file = OpenOptions::new().append(true).open(&path)?;
            Ok(file.write_all(b"22\n")?)
        })
        .expect("it is saved");
        // Once, and once more for the line that came at the last moment.
        assert_eq!(SIZES.take(), [2, 5]);

        // Some systems say only now that the disk is full.
        let system = System {
            sync: |_| Err(io::ErrorKind::StorageFull.into()),
            ..System::default()
        };
        let result = save_through(system, &path, &mut || Ok(())).map(drop);
        assert!(matches!(result, Err(Error::NoSpace { .. })), "{result:?}");
        assert_eq!(fs::read(&path).expect("a file"), b"1\n22\n");
        assert_eq!(count(&folder), 1);
    }

    #[cfg(unix)]
    #[test]
    fn the_owner_stays() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};

        let (_folder, path) = some_file(b"1\n");
        let facts = || fs::metadata(&path).expect("a file");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("a mode");
        if chown(&path, Some(1000), Some(1001)).is_err() {
            eprintln!("left out: only root gives a file away");
            return;
        }
        save_through(System::default(), &path, &mut || Ok(())).expect("it is saved");
        let now = facts();
        assert_eq!(
            (now.uid(), now.gid(), now.mode() & 0o7777),
            (1000, 1001, 0o640)
        );

        // A system that refuses it: saved all the same, and each is tried once.
        thread_local!(static CALLS: Cell<u32> = const { Cell::new(0) });
        let system = System {
            // The owner with the group, and then the group alone.
            give_owner: |_, owner, _| {
                assert_eq!(owner.is_some(), CALLS.get() == 0);
                CALLS.set(CALLS.get() + 1);
                Err(io::ErrorKind::PermissionDenied.into())
            },
            ..System::default()
        };
        save_through(system, &path, &mut || Ok(())).expect("it is saved");
        let now = facts();
        // It belongs to another group now, and what the old one had is not for that.
        assert_eq!((now.uid(), now.mode() & 0o7777, CALLS.get()), (0, 0o600, 2));
        // A file of root itself is given to nobody.
        chown(&path, Some(0), Some(0)).expect("root may");
        save_through(system, &path, &mut || Ok(())).expect("it is saved");
        assert_eq!(CALLS.get(), 2);
    }

    /// Runs this test once more as a user that is not root, who is in one group or in two.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_group_stays_or_loses_its_rights() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};

        const FILE: &str = "BIGJSON_TEST_SAVE_AS_SOMEBODY";
        if let Some(path) = std::env::var_os(FILE) {
            save_through(System::default(), Path::new(&path), &mut || Ok(())).expect("it is saved");
            return;
        }
        if fs::metadata("/proc/self").is_ok_and(|own| own.uid() != 0) {
            eprintln!("left out: only root can be somebody else");
            return;
        }
        for (groups, new) in [("1000", (1000, 0o600)), ("1000,2000", (2000, 0o640))] {
            let (folder, path) = some_file(b"1\n");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("a mode");
            for path in [folder.path(), &path] {
                chown(path, Some(1000), Some(2000)).expect("root may");
            }
            // The program can lie where only root can go.
            let program = path.with_file_name("program");
            // Another process writes it: a child that another test starts right now has a copy of
            // each open file of this process for an instant, and a file that is open for writing
            // cannot be started.
            let copied = std::process::Command::new("cp")
                .arg(std::env::current_exe().expect("this program"))
                .arg(&program)
                .status();
            assert!(copied.expect("cp starts").success());
            let run = std::process::Command::new("setpriv")
                .args(["--reuid=1000", "--regid=1000", "--groups", groups])
                .arg(&program)
                .args([
                    "--exact",
                    "save::replace::tests::the_group_stays_or_loses_its_rights",
                ])
                .env(FILE, &path)
                .output();
            let run = match run {
                Ok(run) => run,
                Err(error) => {
                    eprintln!("left out: there is no setpriv: {error}");
                    return;
                }
            };
            let said = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success() && said.contains("1 passed"), "{run:?}");
            let now = fs::metadata(&path).expect("a file");
            assert_eq!((now.gid(), now.mode() & 0o7777), new, "{groups}");
            assert_eq!(now.uid(), 1000);
        }
    }

    /// A clock that goes on every half second, as if the file system kept no more.
    #[cfg(unix)]
    const COARSE: Duration = Duration::from_millis(500);

    #[cfg(unix)]
    fn coarse() -> System {
        fn round(time: Duration) -> Duration {
            let more = time.subsec_nanos() % COARSE.subsec_nanos();
            time - Duration::from_nanos(more.into())
        }
        System {
            facts: |facts| {
                let entry = round(facts.last_change());
                let seconds = i64::try_from(entry.as_secs()).expect("it is small");
                Facts {
                    modified: UNIX_EPOCH + round(since_1970(facts.modified)),
                    entry_changed: Some((seconds, entry.subsec_nanos().into())),
                    ..facts
                }
            },
            tick: |_| COARSE + Duration::from_millis(20),
            ..System::default()
        }
    }

    /// Does something before the steps of a save.
    #[cfg(unix)]
    struct Acts<F>(F);

    #[cfg(unix)]
    impl<F: Fn(SaveStep) + Send + Sync> SaveWatch for Acts<F> {
        fn before(&self, step: SaveStep) -> io::Result<()> {
            (self.0)(step);
            Ok(())
        }
    }

    /// Bytes of the same length, and the time put back: only the time of the entry tells it.
    #[cfg(unix)]
    fn change_quietly(path: &Path, at: u64) {
        let mut file = OpenOptions::new().write(true).open(path).expect("a file");
        let time = file.metadata().and_then(|facts| facts.modified());
        file.seek(SeekFrom::Start(at)).expect("it goes there");
        file.write_all(b"theirs!").expect("it is written");
        file.set_modified(time.expect("a time")).expect("a time");
    }

    #[cfg(unix)]
    fn add_a_line(path: &Path) {
        let file = OpenOptions::new().append(true).open(path);
        let written = file.and_then(|mut file| file.write_all(b"2\n"));
        written.expect("it is written");
    }

    /// Another program has just written to the file, and does so again when a part of it is
    /// read, the first time or the second. Both can have the same time.
    #[cfg(unix)]
    #[test]
    fn a_change_in_the_same_tick_is_found() {
        let old = b"1234567\n".repeat(400_000);
        for (grows, is_save_as) in [(false, false), (false, true), (true, false), (true, true)] {
            let (_folder, path) = some_file(&old);
            let source = SourceFile::open(&path).expect("it opens");
            let watch = Acts(|step| match step {
                SaveStep::Write(1_048_576) if !grows => change_quietly(&path, 160_000),
                SaveStep::Reopen if grows => add_a_line(&path),
                _ => {}
            });
            let (mut last, mut is_changed) = (0, false);
            let new = NewContent {
                source: &source,
                kind: FileKind::Jsonl,
                edits: Box::new(Nothing),
                size: 0,
                may_grow: true,
                wanted: &[],
            };
            let how = SaveHow {
                // The same number once more: the first part was just read again.
                progress: &mut |bytes, _| {
                    if grows && bytes == last && !is_changed {
                        change_quietly(&path, 160_000);
                        is_changed = true;
                    }
                    last = bytes;
                },
                last_moment: &mut || Ok(()),
                watch: &watch,
                cancel: &Cancel::new(),
            };
            let result = if is_save_as {
                save_as_with(&path.with_file_name("b"), false, new, how, coarse())
            } else {
                save_with(&path, new, how, coarse())
            };
            let result = result.map(drop);
            assert!(
                matches!(result, Err(Error::Changed)),
                "{grows} {is_save_as}: {result:?}"
            );
            let left = fs::read(&path).expect("a file");
            assert_eq!(&left[160_000..160_007], b"theirs!");
        }
    }

    /// It is told in short parts, and whoever wants to stop is heard between them.
    #[test]
    fn the_wait_for_the_clock() {
        struct Waits {
            cancel: Cancel,
            stops_at: u32,
            count: AtomicU32,
        }
        impl SaveWatch for Waits {
            fn before(&self, _step: SaveStep) -> io::Result<()> {
                Ok(())
            }
            fn wait(&self, time: Duration) {
                assert!(time <= Duration::from_millis(20));
                if self.count.fetch_add(1, Relaxed) + 1 == self.stops_at {
                    self.cancel.cancel();
                }
            }
        }
        let (_folder, path) = some_file(b"1\n");
        let source = SourceFile::open(&path).expect("it opens");
        let waits = |time: Duration, stops_at| {
            let watch = Waits {
                cancel: Cancel::new(),
                stops_at,
                count: AtomicU32::new(0),
            };
            let steps = Steps {
                watch: &watch,
                target: &path,
                cancel: &watch.cancel,
            };
            let state = Facts {
                size: 2,
                modified: UNIX_EPOCH + time,
                place: None,
                entry_changed: None,
            };
            let looks = Looks::at_handle(&source, FileKind::Jsonl, System::default());
            let result = looks.wait_for_the_clock(&state, &steps);
            let is_stopped = matches!(result, Err(Error::Cancelled));
            (watch.count.load(Relaxed), is_stopped)
        };
        let second = Duration::from_secs(1);
        let now = Duration::from_secs(since_1970(SystemTime::now()).as_secs());
        // Long ago: nothing. A clock that is far ahead: one tick, and no more. It is a long
        // one when the time has no part of a second.
        assert_eq!(waits(now - 9 * second, 0), (0, false));
        assert_eq!(waits(now - 9 * second + second / 2, 0), (0, false));
        assert_eq!(waits(now + 900 * second, 0), (101, false));
        assert_eq!(waits(now + 900 * second + second / 2, 0), (1, false));
        assert_eq!(waits(now + 900 * second, 3), (3, true));
    }

    thread_local! {
        /// What happens to this file in the pause before a further look.
        static IN_THE_PAUSE: RefCell<Option<(PathBuf, u32)>> = const { RefCell::new(None) };
    }

    /// A system in which the pause adds a line, once, after some pauses.
    fn with_a_line_in_the_pause(path: &Path, after: u32) -> System {
        IN_THE_PAUSE.set(Some((path.to_owned(), after)));
        System {
            pause: |_| {
                IN_THE_PAUSE.with_borrow_mut(|waiting| {
                    if let Some((path, after)) = waiting {
                        if *after == 0 {
                            let file = OpenOptions::new().append(true).open(path);
                            let written = file.and_then(|mut file| file.write_all(b"2\n"));
                            written.expect("it is written");
                            *waiting = None;
                        } else {
                            *after -= 1;
                        }
                    }
                });
            },
            ..System::default()
        }
    }

    /// Only the time moves, as in the moment before a file grows.
    fn touch(path: &Path) {
        let file = OpenOptions::new().append(true).open(path);
        let touched = file.and_then(|file| file.set_modified(std::time::SystemTime::now()));
        touched.expect("a time");
    }

    #[test]
    fn a_time_that_moves_before_the_size() {
        // The line comes in one of the five pauses, or too late.
        for (after, is_saved) in [(0, true), (4, true), (5, false)] {
            let (folder, path) = some_file(b"1\n");
            let system = with_a_line_in_the_pause(&path, after);
            let result = save_through(system, &path, &mut || {
                touch(&path);
                Ok(())
            });
            assert_eq!(result.is_ok(), is_saved, "after {after}");
            let content = fs::read(&path).expect("a file");
            assert_eq!(content, if is_saved { &b"1\n2\n"[..] } else { b"1\n" });
            assert_eq!(count(&folder), 1);
        }
    }

    /// The change and the line come one after the other, so that no look sees the time of
    /// the change alone for long.
    #[test]
    fn a_rewrite_and_a_line_at_the_last_look() {
        let old = b"1234567\n".repeat(40_000);
        let (folder, path) = some_file(&old);
        let system = with_a_line_in_the_pause(&path, 1);
        let result = save_through(system, &path, &mut || {
            let mut file = OpenOptions::new().write(true).open(&path)?;
            file.seek(SeekFrom::Start(160_000))?;
            file.write_all(b"theirs!")?;
            Ok(())
        });
        assert!(matches!(result.map(drop), Err(Error::Changed)));
        let left = fs::read(&path).expect("a file");
        assert_eq!(&left[160_000..160_008], b"theirs!\n");
        assert_eq!(&left[old.len()..], b"2\n");
        assert_eq!(count(&folder), 1);
    }
}
