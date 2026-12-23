//! `fs.locate`: finds the place of a file that was dropped on the page. A
//! browser tells its name, size and time, but not where it lies.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use bigjson_core::limits::{
    IDENTITY_PART_BYTES, LOCATE_DEPTH_START_FOLDER, LOCATE_DEPTH_USER_FOLDERS, LOCATE_TIME_MAX,
};
use sha2::{Digest, Sha256};

use super::paths::{modified_ms, shown_path};
use super::{Access, Browser};
use crate::protocol::{FsLocate, FsLocateAnswer, LocatedFile};

/// Most threads that one search starts for folders. When there are more
/// folders, a thread takes the next one after it is done. This is far above the
/// number of recent files, so normally each folder has its own.
const SEARCH_THREADS_MAX: usize = 32;

/// Something in a folder.
struct Item {
    path: PathBuf,
    /// A folder itself, not a link to one.
    is_folder: bool,
}

/// Reads one folder. A test puts a slow one in its place.
type ReadFolder = dyn Fn(&Path) -> io::Result<Vec<Item>> + Send + Sync;

/// A folder to search, and how many levels. A file directly in it is at level 1.
type Place = (PathBuf, usize);

/// The searches of a [`Browser`] that run now: what each one searches, and when
/// its time is over. One that runs longer hangs in a folder that does not
/// answer.
#[derive(Clone, Debug, Default)]
pub(super) struct Running(Arc<Mutex<Vec<(Place, Instant)>>>);

impl Running {
    /// Runs a search, unless an earlier one still hangs in the same place.
    /// Otherwise each dropped file would leave one more thread there.
    fn run(&self, place: &Place, deadline: Instant, search: impl FnOnce()) {
        {
            let mut running = self.lock();
            let now = Instant::now();
            if running
                .iter()
                .any(|(other, deadline)| other == place && *deadline <= now)
            {
                return;
            }
            running.push((place.clone(), deadline));
        }
        search();
        let mut running = self.lock();
        let own = (place.clone(), deadline);
        if let Some(at) = running.iter().position(|other| *other == own) {
            running.swap_remove(at);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(Place, Instant)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Browser {
    /// `fs.locate`. `near` are the paths of recent and open files; their
    /// folders come first in the answer. All places are searched at the same
    /// time, except one in which an earlier search still hangs. Returns after [`LOCATE_TIME_MAX`] at the
    /// latest, with what was found, also when a folder does not answer.
    #[must_use]
    pub fn locate(&self, request: &FsLocate, near: &[PathBuf]) -> FsLocateAnswer {
        self.locate_with(request, near, Arc::new(read_folder))
    }

    fn locate_with(
        &self,
        request: &FsLocate,
        near: &[PathBuf],
        read: Arc<ReadFolder>,
    ) -> FsLocateAnswer {
        let search = Arc::new(Search {
            request: request.clone(),
            access: self.access.clone(),
            start: self.folders.start.clone(),
            read,
            deadline: Instant::now() + LOCATE_TIME_MAX,
        });

        // What is searched, in the order of the answer.
        let mut near_places: Vec<Place> = Vec::new();
        for folder in near.iter().filter_map(|path| path.parent()) {
            let place = (folder.to_path_buf(), 1);
            if !near_places.contains(&place) {
                near_places.push(place);
            }
        }
        let start = (self.folders.start.clone(), LOCATE_DEPTH_START_FOLDER);
        let user = self.folders.user.iter();
        let user = user.map(|folder| (folder.clone(), LOCATE_DEPTH_USER_FOLDERS));
        let near_count = near_places.len();
        let mut places: VecDeque<(usize, Place)> = near_places
            .into_iter()
            .chain([start])
            .chain(user)
            .enumerate()
            .collect();
        let spotlight_at = places.len();
        // Each has its own thread: a folder that does not answer, such as one on
        // a lost network drive, then does not hide the others. If there are too
        // many, the `near` folders wait for each other, and not the rest for them.
        places.rotate_left(near_count);
        let threads = places.len().min(SEARCH_THREADS_MAX);
        let places = Arc::new(Mutex::new(places));

        let (sender, receiver) = mpsc::channel();
        for _ in 0..threads {
            let search = Arc::clone(&search);
            let places = Arc::clone(&places);
            let running = self.running.clone();
            let sender = sender.clone();
            thread::spawn(move || {
                let next = || {
                    let mut places = places.lock().unwrap_or_else(PoisonError::into_inner);
                    places.pop_front()
                };
                while let Some((source, place)) = next() {
                    if search.time_left().is_zero() {
                        return;
                    }
                    running.run(&place, search.deadline, || {
                        search.walk(&place, &mut |path| {
                            // Nobody listens any more when the time is over.
                            let _ = sender.send((source, path));
                        });
                    });
                }
            });
        }
        if self.folders.spotlight {
            let search = Arc::clone(&search);
            let sender = sender.clone();
            thread::spawn(move || {
                for path in answer_of(mdfind(&search.request.name), search.deadline) {
                    if let Some(path) = search.check(&path) {
                        let _ = sender.send((spotlight_at, path));
                    }
                }
            });
        }
        // The channel ends when the last thread is done.
        drop(sender);

        let mut found: Vec<(usize, PathBuf)> = Vec::new();
        while let Ok((source, path)) = receiver.recv_timeout(search.time_left()) {
            match found.iter_mut().find(|(_, other)| *other == path) {
                Some((first, _)) => *first = source.min(*first),
                None => found.push((source, path)),
            }
        }
        found.sort_by_key(|(source, _)| *source);

        FsLocateAnswer {
            matches: found
                .into_iter()
                .map(|(_, path)| LocatedFile {
                    path: shown_path(&path),
                })
                .collect(),
            sure: request.head.is_some() && request.tail.is_some(),
        }
    }
}

struct Search {
    request: FsLocate,
    access: Access,
    /// Where relative paths start.
    start: PathBuf,
    read: Arc<ReadFolder>,
    deadline: Instant,
}

impl Search {
    fn time_left(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    /// Searches a folder, higher levels first. Links to folders are not
    /// followed: they can lead in a circle.
    fn walk(&self, (folder, depth): &Place, found: &mut dyn FnMut(PathBuf)) {
        let Ok(folder) = fs::canonicalize(self.start.join(folder)) else {
            return;
        };
        let mut waiting = VecDeque::from([(folder, *depth)]);
        while let Some((folder, depth)) = waiting.pop_front() {
            if self.time_left().is_zero() {
                return;
            }
            if !self.access.reaches_into(&folder) {
                continue;
            }
            for item in (self.read)(&folder).unwrap_or_default() {
                if !item.is_folder {
                    if let Some(path) = self.check(&item.path) {
                        found(path);
                    }
                } else if depth > 1 {
                    waiting.push_back((item.path, depth - 1));
                }
            }
        }
    }

    /// The canonical path, if this is the file that was dropped and it may be
    /// used.
    fn check(&self, path: &Path) -> Option<PathBuf> {
        if path.file_name()? != self.request.name.as_str() {
            return None;
        }
        let path = self.access.resolve(path).ok()?;
        // A message cannot name another path.
        path.to_str()?;
        let facts = fs::metadata(&path).ok()?;
        let fits = facts.is_file()
            && facts.len() == self.request.size
            && modified_ms(&facts) == Some(self.request.mtime);
        (fits && self.has_the_hashes(&path).ok()?).then_some(path)
    }

    /// Compares the hashes that the page sent.
    fn has_the_hashes(&self, path: &Path) -> io::Result<bool> {
        let FsLocate {
            size, head, tail, ..
        } = &self.request;
        if head.is_none() && tail.is_none() {
            return Ok(true);
        }
        let mut file = File::open(path)?;
        let from = size.saturating_sub(IDENTITY_PART_BYTES);
        for (expected, from) in [(head, 0), (tail, from)] {
            if let Some(expected) = expected
                && *expected != hash_part(&mut file, from)?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// SHA-256 of [`IDENTITY_PART_BYTES`] from an offset, or of fewer at the end of
/// the file, as lower-case hex digits.
fn hash_part(file: &mut File, from: u64) -> io::Result<String> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(from))?;
    file.take(IDENTITY_PART_BYTES).read_to_end(&mut bytes)?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn read_folder(folder: &Path) -> io::Result<Vec<Item>> {
    Ok(fs::read_dir(folder)?
        .flatten()
        .map(|entry| Item {
            path: entry.path(),
            is_folder: entry.file_type().is_ok_and(|kind| kind.is_dir()),
        })
        .collect())
}

/// Asks the Spotlight index of macOS. By name only: it also gives names that
/// only contain this one, and [`Search::check`] compares everything.
fn mdfind(name: &str) -> Command {
    let mut command = Command::new("/usr/bin/mdfind");
    command.args(["-0", "-name", name]);
    command
}

/// The paths that a command prints, each with a zero byte after it. None when
/// it cannot be started or is not done in time; it is then stopped.
fn answer_of(mut command: Command, deadline: Instant) -> Vec<PathBuf> {
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return Vec::new();
    };
    let (sender, receiver) = mpsc::channel();
    if let Some(mut output) = child.stdout.take() {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if output.read_to_end(&mut bytes).is_ok() {
                let _ = sender.send(bytes);
            }
        });
    }
    let time_left = deadline.saturating_duration_since(Instant::now());
    let bytes = receiver.recv_timeout(time_left).unwrap_or_default();
    // Without effect when it has ended. `wait` lets the system forget it.
    let _ = child.kill();
    let _ = child.wait();

    // macOS keeps every path as UTF-8.
    String::from_utf8_lossy(&bytes)
        .split_terminator('\0')
        .map(PathBuf::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::folders::Folders;

    const HANGS: Duration = Duration::from_secs(10);
    const AT_THE_LATEST: Duration = Duration::from_millis(2_500);

    /// A browser with the file `start/a.json`, the folder `near`, and the
    /// request for that file.
    fn made() -> (tempfile::TempDir, Browser, FsLocate) {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let start = folder.path().join("start");
        fs::create_dir(&start).expect("a folder");
        fs::create_dir(folder.path().join("near")).expect("a folder");
        fs::write(start.join("a.json"), "{}").expect("a file");
        let facts = fs::metadata(start.join("a.json")).expect("the file is there");
        let request = FsLocate {
            name: "a.json".to_owned(),
            size: facts.len(),
            mtime: modified_ms(&facts).expect("the file has a time"),
            head: None,
            tail: None,
        };
        let folders = Folders::under(&folder.path().join("data"), &start);
        let access = Access::new(&[], &folders).expect("no roots");
        (folder, Browser::new(folders, access), request)
    }

    #[test]
    fn the_time_is_kept() {
        let (_folder, browser, request) = made();
        let began = Instant::now();
        let answer = browser.locate_with(
            &request,
            &[],
            Arc::new(|_| {
                thread::sleep(HANGS);
                Ok(Vec::new())
            }),
        );
        assert!(began.elapsed() <= AT_THE_LATEST);
        assert!(answer.matches.is_empty());
    }

    #[test]
    fn a_folder_that_hangs_does_not_hide_the_others() {
        let (folder, browser, request) = made();
        let near = [folder.path().join("near").join("b.json")];
        let began = Instant::now();
        let answer = browser.locate_with(
            &request,
            &near,
            Arc::new(|folder| {
                if folder.ends_with("near") {
                    thread::sleep(HANGS);
                }
                read_folder(folder)
            }),
        );
        assert!(began.elapsed() <= AT_THE_LATEST);
        assert_eq!(answer.matches.len(), 1);
    }

    #[test]
    fn a_near_folder_that_hangs_does_not_hide_the_other_near_folders() {
        let (folder, browser, request) = made();
        let far = folder.path().join("far");
        fs::create_dir(&far).expect("a folder");
        fs::rename(folder.path().join("start/a.json"), far.join("a.json")).expect("it moves");
        let near = [
            folder.path().join("near").join("b.json"),
            far.join("b.json"),
        ];
        let hung = Arc::new(AtomicUsize::new(0));
        let read: Arc<ReadFolder> = Arc::new({
            let hung = Arc::clone(&hung);
            move |folder| {
                if folder.ends_with("near") {
                    hung.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(HANGS);
                }
                read_folder(folder)
            }
        });
        let began = Instant::now();
        let answer = browser.locate_with(&request, &near, Arc::clone(&read));
        assert!(began.elapsed() <= AT_THE_LATEST);
        assert_eq!(answer.matches.len(), 1);

        // The next search leaves out the folder that still hangs, so threads
        // do not pile up in it.
        let began = Instant::now();
        let answer = browser.locate_with(&request, &near, read);
        assert!(began.elapsed() < Duration::from_secs(1));
        assert_eq!(answer.matches.len(), 1);
        assert_eq!(hung.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_number_of_threads_has_a_limit() {
        let (folder, browser, request) = made();
        let near: Vec<_> = (0..100)
            .map(|number| {
                let near = folder.path().join(format!("near{number}"));
                fs::create_dir(&near).expect("a folder");
                near.join("b.json")
            })
            .collect();
        let hung = Arc::new(AtomicUsize::new(0));
        let read = Arc::new({
            let hung = Arc::clone(&hung);
            move |folder: &Path| {
                if folder.ends_with("start") {
                    return read_folder(folder);
                }
                hung.fetch_add(1, Ordering::SeqCst);
                thread::sleep(HANGS);
                Ok(Vec::new())
            }
        });
        // The start folder comes first, and its thread then takes one more.
        let answer = browser.locate_with(&request, &near, read);
        assert_eq!(answer.matches.len(), 1);
        assert_eq!(hung.load(Ordering::SeqCst), SEARCH_THREADS_MAX);
    }

    #[cfg(unix)]
    #[test]
    fn the_answer_of_mdfind_is_read() {
        let shell = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            command
        };
        let began = Instant::now();
        assert_eq!(
            answer_of(shell(r"printf '/a b\0/c\nd\0'"), began + HANGS),
            [PathBuf::from("/a b"), PathBuf::from("/c\nd")]
        );
        let soon = Instant::now() + Duration::from_millis(200);
        assert!(answer_of(shell("exec sleep 10"), soon).is_empty());
        assert!(answer_of(Command::new("/no/such/program"), soon).is_empty());
        assert!(began.elapsed() < HANGS);
    }
}
