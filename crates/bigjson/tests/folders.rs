//! Where bigjson keeps its own files, and how they are deleted.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, SystemTime};

use bigjson::folders::Folders;
use bigjson::protocol::ErrorCode;
use tempfile::TempDir;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A folder for bigjson's files, with all three folders in it.
fn made() -> (TempDir, Folders) {
    let data = tempfile::tempdir().expect("a temporary folder");
    let folders = Folders::under(data.path(), data.path());
    for folder in [&folders.index, &folders.copies, &folders.config] {
        fs::create_dir_all(folder).expect("a folder");
    }
    (data, folders)
}

fn aged(path: &Path, time: SystemTime) {
    let file = File::create(path).expect("a file");
    file.set_modified(time).expect("a time");
}

fn names(folder: &Path) -> Vec<PathBuf> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .expect("the folder is there")
        .map(|entry| entry.expect("an entry").file_name().into())
        .collect();
    names.sort();
    names
}

#[test]
fn under_puts_everything_below_one_folder() {
    let data = tempfile::tempdir().expect("a temporary folder");
    let start = tempfile::tempdir().expect("a temporary folder");
    let folders = Folders::under(data.path(), start.path());
    let real = fs::canonicalize(data.path()).expect("it exists");

    assert_eq!(
        folders,
        Folders {
            index: data.path().join("cache").join("index"),
            copies: real.join("cache").join("copies"),
            config: data.path().join("config"),
            start: fs::canonicalize(start.path()).expect("it exists"),
            data: data.path().to_owned(),
            sessions: data.path().join("sessions"),
            user: Vec::new(),
            spotlight: false,
        }
    );
}

#[test]
fn clearing_empties_the_cache() {
    let (_data, folders) = made();
    fs::write(folders.index.join("a"), "1").expect("a file");
    fs::create_dir(folders.index.join("b")).expect("a folder");
    fs::write(folders.index.join("b").join("c"), "1").expect("a file");
    fs::write(folders.copies.join("d.json"), "1").expect("a file");
    // Exports that nobody has fetched.
    let downloads = folders.downloads();
    assert_eq!(downloads, folders.index.with_file_name("downloads"));
    fs::create_dir(&downloads).expect("a folder");
    fs::write(downloads.join("f"), "1").expect("a file");
    fs::write(folders.config.join("e.json"), "1").expect("a file");

    assert_eq!(folders.clear_cache(), Ok(()));
    assert!(names(&folders.index).is_empty());
    assert!(names(&folders.copies).is_empty());
    assert!(names(&downloads).is_empty());
    assert_eq!(names(&folders.config), [PathBuf::from("e.json")]);

    assert_eq!(folders.clear_cache(), Ok(()));
    fs::remove_dir(&folders.index).expect("it is empty");
    assert_eq!(folders.clear_cache(), Ok(()));
}

#[test]
fn only_old_copies_are_removed() {
    let (_data, folders) = made();
    let now = SystemTime::UNIX_EPOCH + DAY * 20_000;
    for days in [6, 7, 8] {
        aged(
            &folders.copies.join(format!("{days}.json")),
            now - DAY * days,
        );
    }

    assert_eq!(folders.remove_old_copies(now), 2);
    assert_eq!(names(&folders.copies), [PathBuf::from("6.json")]);
}

#[test]
fn a_name_file_goes_with_its_copy() {
    let (_data, folders) = made();
    let now = SystemTime::UNIX_EPOCH + DAY * 20_000;
    aged(&folders.copies.join("a.json"), now - DAY * 8);
    // The name file is younger: the age of the copy decides.
    aged(&folders.copies.join("a.json.name"), now - DAY);

    assert_eq!(folders.remove_old_copies(now), 1);
    assert!(names(&folders.copies).is_empty());
}

#[test]
fn no_folder_of_copies_is_no_error() {
    let data = tempfile::tempdir().expect("a temporary folder");
    let folders = Folders::under(data.path(), data.path());
    assert_eq!(folders.remove_old_copies(SystemTime::now()), 0);
}

#[test]
fn the_secret_is_made_once() {
    let place = tempfile::tempdir().expect("a temporary folder");
    // The race is short, so there are many.
    for round in 0..50 {
        let data = place.path().join(round.to_string()).join("data");
        let start = Barrier::new(4);
        let sealed: Vec<_> = thread::scope(|scope| {
            // Two of the threads share their `Folders`.
            let shared = Arc::new(Folders::under(&data, place.path()));
            let threads: Vec<_> = (0..4)
                .map(|number| {
                    let (start, data, place) = (&start, &data, &place);
                    let folders = if number < 2 {
                        Arc::clone(&shared)
                    } else {
                        Arc::new(Folders::under(data, place.path()))
                    };
                    scope.spawn(move || {
                        start.wait();
                        folders.seal().map(|seal| seal.of(b"content"))
                    })
                })
                .collect();
            let ended = threads.into_iter().map(|thread| thread.join());
            ended.map(|seal| seal.expect("no panic")).collect()
        });
        assert!(sealed[0].is_ok(), "{sealed:?}");
        assert!(sealed.iter().all(|seal| *seal == sealed[0]), "{sealed:?}");

        // Nothing is left beside it.
        assert_eq!(names(&data), [PathBuf::from("key")]);
        let key = fs::metadata(data.join("key")).expect("the secret");
        assert_eq!(key.len(), 32);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(key.permissions().mode() & 0o777, 0o600);
        }
        let later = Folders::under(&data, place.path()).seal();
        assert_eq!(later.map(|seal| seal.of(b"content")), sealed[0]);
    }
    let secrets: Vec<_> = ["0", "1"]
        .map(|round| fs::read(place.path().join(round).join("data/key")).expect("the secret"))
        .into();
    assert_ne!(secrets[0], secrets[1]);
}

#[test]
fn what_a_crash_left_of_the_secret_goes() {
    let data = tempfile::tempdir().expect("a temporary folder");
    let folders = Folders::under(data.path(), data.path());
    let content = || {
        let seal = folders.seal().map(|seal| seal.of(b"content"));
        seal.expect("a secret")
    };
    // An empty file: the name was taken, and nothing was written yet.
    fs::write(data.path().join("key"), "").expect("a file");
    let made = content();
    assert_eq!(
        fs::read(data.path().join("key"))
            .expect("it is there")
            .len(),
        32
    );

    // The same secret under the name that it had first.
    let first = data.path().join(format!("key.{}", "0a".repeat(16)));
    fs::hard_link(data.path().join("key"), &first).expect("a name");
    for mine in ["key.old", "key.0a0a", "other"] {
        fs::write(data.path().join(mine), "mine").expect("a file");
    }
    assert_eq!(content(), made);
    let left = names(data.path());
    assert_eq!(
        left,
        ["key", "key.0a0a", "key.old", "other"].map(PathBuf::from)
    );
}

#[test]
fn a_damaged_secret_is_not_replaced() {
    for length in [1, 31, 33] {
        let data = tempfile::tempdir().expect("a temporary folder");
        let key = data.path().join("key");
        fs::write(&key, vec![7; length]).expect("a file");
        let folders = Folders::under(data.path(), data.path());
        let failure = folders.seal().err().expect("it is damaged");
        assert_eq!(failure.code(), ErrorCode::Internal);
        assert!(
            failure.message().contains(&key.display().to_string()),
            "{}",
            failure.message()
        );
        assert_eq!(fs::read(&key).expect("it is there"), vec![7; length]);
        assert_eq!(names(data.path()), [PathBuf::from("key")]);
    }
}

/// The user has put a link in the place of one of the three folders in the
/// cache. What lies behind it is the user's.
///
/// A cache folder that is a link as a whole is another thing: it is followed,
/// because that is how a user moves the cache to another disk. The three folders
/// in it are then bigjson's as before.
#[cfg(unix)]
mod links {
    use std::os::unix::fs::symlink;

    use super::*;

    /// A folder of the user with an old file, and a folder in it with another.
    fn home() -> TempDir {
        let home = tempfile::tempdir().expect("a temporary folder");
        fs::create_dir(home.path().join("sub")).expect("a folder");
        for name in ["old.pdf", "sub/old.pdf"] {
            aged(&home.path().join(name), SystemTime::now() - DAY * 30);
        }
        home
    }

    fn assert_untouched(home: &TempDir) {
        assert_eq!(
            names(home.path()),
            [PathBuf::from("old.pdf"), PathBuf::from("sub")]
        );
        assert_eq!(names(&home.path().join("sub")), [PathBuf::from("old.pdf")]);
    }

    #[test]
    fn a_link_in_the_cache_is_not_followed() {
        for name in ["index", "copies", "downloads"] {
            let home = home();
            let data = tempfile::tempdir().expect("a temporary folder");
            let cache = data.path().join("cache");
            fs::create_dir(&cache).expect("a folder");
            symlink(home.path(), cache.join(name)).expect("a link");
            for other in ["index", "copies", "downloads"] {
                if other != name {
                    fs::create_dir(cache.join(other)).expect("a folder");
                    fs::write(cache.join(other).join("a"), "1").expect("a file");
                }
            }
            // As in the program: the link is there before.
            let folders = Folders::under(data.path(), data.path());
            let failure = folders.clear_cache().expect_err("something is left");
            assert!(failure.message().contains(name), "{}", failure.message());
            assert_untouched(&home);
            // The others are emptied all the same.
            for other in ["index", "copies", "downloads"] {
                if other != name {
                    assert!(names(&cache.join(other)).is_empty(), "{other}");
                }
            }
            assert_eq!(folders.remove_old_copies(SystemTime::now()), 0);
            assert_untouched(&home);
        }
    }

    #[test]
    fn a_neighbour_of_a_linked_folder_is_not_ours() {
        // The user keeps the copies on another disk, beside folders of their
        // own, and one of these is called `downloads`.
        let home = tempfile::tempdir().expect("a temporary folder");
        fs::create_dir(home.path().join("copies")).expect("a folder");
        let theirs = home.path().join("downloads");
        fs::create_dir(&theirs).expect("a folder");
        aged(&theirs.join("old.pdf"), SystemTime::now() - DAY * 30);
        let data = tempfile::tempdir().expect("a temporary folder");
        let cache = data.path().join("cache");
        fs::create_dir(&cache).expect("a folder");
        symlink(home.path().join("copies"), cache.join("copies")).expect("a link");

        let folders = Folders::under(data.path(), data.path());
        assert_eq!(folders.downloads(), cache.join("downloads"));
        let _ = folders.clear_cache();
        assert_eq!(names(&theirs), [PathBuf::from("old.pdf")]);
    }
}
