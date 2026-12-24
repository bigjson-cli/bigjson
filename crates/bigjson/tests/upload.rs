//! Copies of dropped files.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use bigjson::browse::{Access, Browser, shown_name};
use bigjson::folders::Folders;
use bigjson::protocol::ErrorCode;
use bigjson_core::limits::COPY_NAME_MAX_BYTES;
use tempfile::TempDir;

const CONTENT: &[u8] = b"{\"a\":1}\n";

struct Place {
    _data: TempDir,
    folders: Folders,
    browser: Browser,
}

impl Place {
    fn new() -> Self {
        let data = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(data.path(), data.path());
        let access = Access::new(&[], &folders).expect("no roots");
        Self {
            _data: data,
            browser: Browser::new(folders.clone(), access),
            folders,
        }
    }

    /// Stores a copy under a name as it stands in the header.
    fn upload(&self, header: &str) -> PathBuf {
        let mut upload = self.browser.begin_upload(header).expect("a copy begins");
        upload.write(&CONTENT[..3]).expect("the first part");
        upload.write(&CONTENT[3..]).expect("the second part");
        upload.finish().expect("the copy is complete")
    }

    fn shown_name(&self, header: &str) -> String {
        shown_name(&self.folders, &self.upload(header))
    }

    fn files(&self) -> Vec<PathBuf> {
        fs::read_dir(&self.folders.copies)
            .expect("the folder is there")
            .map(|entry| entry.expect("an entry").path())
            .collect()
    }
}

fn name_file(copy: &Path) -> PathBuf {
    let mut path = copy.as_os_str().to_owned();
    path.push(".name");
    path.into()
}

#[test]
fn the_header_never_makes_a_path() {
    let place = Place::new();
    let long = "a".repeat(5_000);
    for header in [
        "..%2F..%2Fx.json",
        "%2Fetc%2Fx.json",
        "C%3A%5Cx.json",
        "CON.json",
        &long,
        "x%00y.json",
        "..",
        "",
    ] {
        let copy = place.upload(header);
        assert_eq!(copy.parent(), Some(place.folders.copies.as_path()));
        let stored = copy.file_stem().and_then(OsStr::to_str).expect("a name");
        assert_eq!(stored.len(), 32, "{header}: {stored}");
        assert!(stored.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(fs::read(&copy).expect("the copy is there"), CONTENT);
    }
    // Each has its name file, and nothing else was written.
    assert_eq!(place.files().len(), 16);
}

#[test]
fn the_extension_is_kept() {
    let place = Place::new();
    let long = format!("{}.json", "a".repeat(5_000));
    for (header, extension) in [
        ("a.b.JSONL", Some("jsonl")),
        ("noextension", None),
        ("x.exe%00.json", Some("json")),
        (&long, Some("json")),
        ("a.b%20c", None),
        ("a.%C3%A4", None),
        // It would look like a name file.
        ("a.name", None),
    ] {
        let copy = place.upload(header);
        assert_eq!(copy.extension(), extension.map(OsStr::new), "{header}");
    }
}

#[test]
fn two_uploads_do_not_meet() {
    let place = Place::new();
    let first = place.upload("a.json");
    let second = place.upload("a.json");
    assert_ne!(first, second);
    for copy in [first, second] {
        assert_eq!(fs::read(&copy).expect("the copy is there"), CONTENT);
        let name = fs::read_to_string(name_file(&copy)).expect("the name file is there");
        assert_eq!(name, "a.json");
    }
}

#[test]
fn the_name_is_kept_for_display() {
    let place = Place::new();
    assert_eq!(place.shown_name("%C3%A4%20b.json"), "ä b.json");
    assert_eq!(place.shown_name("a%2Fb.json"), "b.json");
    assert_eq!(place.shown_name("a%5Cb.json"), "b.json");
    assert_eq!(place.shown_name("a%0A%1Bb.json"), "ab.json");

    // One letter of one byte, then letters of two bytes: the limit falls into
    // the middle of one.
    let name = place.shown_name(&format!("a{}", "%C3%A4".repeat(4_999)));
    assert_eq!(name, format!("a{}", "ä".repeat(127)));
    assert!(name.len() <= COPY_NAME_MAX_BYTES);

    let copy = place.upload("a.json");
    let stored = copy.file_name().and_then(OsStr::to_str).expect("a name");
    fs::write(name_file(&copy), "").expect("the name file can be changed");
    assert_eq!(shown_name(&place.folders, &copy), stored);
    fs::remove_file(name_file(&copy)).expect("the name file is there");
    assert_eq!(shown_name(&place.folders, &copy), stored);
}

#[test]
fn a_name_file_elsewhere_is_not_read() {
    let place = Place::new();
    let folder = &place.folders.start;
    fs::write(folder.join("a.json.name"), "other").expect("a file");
    assert_eq!(shown_name(&place.folders, &folder.join("a.json")), "a.json");
}

#[test]
fn a_dropped_upload_leaves_nothing() {
    let place = Place::new();
    let mut upload = place.browser.begin_upload("a.json").expect("a copy begins");
    upload.write(CONTENT).expect("it can be written");
    assert_eq!(place.files().len(), 1);
    drop(upload);
    assert!(place.files().is_empty());
}

#[test]
fn a_name_that_cannot_be_decoded_is_refused() {
    let place = Place::new();
    for header in ["%FF", "%zz", "a%4"] {
        let failure = place
            .browser
            .begin_upload(header)
            .expect_err("this is no name");
        assert_eq!(failure.code, ErrorCode::Upload);
    }
    assert!(!place.folders.copies.exists());
}

#[test]
fn a_copy_that_cannot_be_created_is_reported() {
    let place = Place::new();
    let cache = place.folders.copies.parent().expect("the cache folder");
    fs::write(cache, "a file in the way").expect("a file");
    let failure = place
        .browser
        .begin_upload("a.json")
        .expect_err("no copy can be written");
    assert_eq!(failure.code, ErrorCode::Upload);
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_it() {
    use std::os::unix::fs::PermissionsExt;

    let place = Place::new();
    let bits = |path: &Path| {
        let facts = fs::metadata(path).expect("it is there");
        facts.permissions().mode() & 0o777
    };
    // Also when the folder was there before with other bits.
    fs::create_dir_all(&place.folders.copies).expect("a folder");
    fs::set_permissions(&place.folders.copies, fs::Permissions::from_mode(0o755))
        .expect("other bits");
    let copy = place.upload("a.json");
    assert_eq!(bits(&copy), 0o600);
    assert_eq!(bits(&name_file(&copy)), 0o600);
    assert_eq!(bits(&place.folders.copies), 0o700);
}

/// The folder of copies is a link to a folder of the user, or a file.
#[cfg(unix)]
#[test]
fn nothing_is_copied_behind_a_link() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let data = tempfile::tempdir().expect("a temporary folder");
    let home = tempfile::tempdir().expect("a temporary folder");
    let theirs = home.path().join("theirs");
    let missing = home.path().join("missing");
    let file = home.path().join("file");
    fs::create_dir(&theirs).expect("a folder");
    fs::set_permissions(&theirs, fs::Permissions::from_mode(0o755)).expect("a mode");
    fs::write(&file, "1").expect("a file");
    let cache = data.path().join("cache");
    fs::create_dir(&cache).expect("a folder");
    let copies = cache.join("copies");
    let assert_refused = |folders: &Folders| {
        let access = Access::new(&[], folders).expect("no roots");
        let browser = Browser::new(folders.clone(), access);
        let failure = browser.begin_upload("a.json").expect_err("it is refused");
        assert_eq!(failure.code, ErrorCode::Upload);
        assert!(
            failure
                .message
                .starts_with("The file could not be copied: ")
        );
        assert!(!failure.message.contains("theirs"), "{}", failure.message);
        assert_eq!(fs::read_dir(&theirs).expect("the folder").count(), 0);
        let mode = fs::metadata(&theirs).expect("it is there").permissions();
        assert_eq!(mode.mode() & 0o777, 0o755);
        assert!(!missing.exists());
    };
    // The link is made while bigjson runs, and is there before it starts.
    let before = Folders::under(data.path(), data.path());
    for target in [&theirs, &missing, &file] {
        symlink(target, &copies).expect("a link");
        assert_refused(&before);
        let linked = Folders::under(data.path(), data.path());
        assert_refused(&linked);
        fs::remove_file(&copies).expect("the link goes");
        // It still leads there, as far as this run knows.
        if target == &theirs {
            assert_refused(&linked);
        }
    }
    fs::write(&copies, "a file").expect("a file");
    assert_refused(&before);
}
