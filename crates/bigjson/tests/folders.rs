//! Where bigjson keeps its own files, and how they are deleted.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use bigjson::folders::Folders;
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
    // Beside the copies: exports that nobody has fetched.
    let downloads = folders.copies.with_file_name("downloads");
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
