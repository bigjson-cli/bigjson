//! Copies of dropped files.

mod support;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use bigjson::browse::{Access, Browser, shown_name, shown_path};
use bigjson::folders::Folders;
use bigjson::protocol::ErrorCode;
use bigjson_core::limits::COPY_NAME_MAX_BYTES;
#[cfg(unix)]
use bigjson_text::copies;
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
        assert_eq!(failure.code(), ErrorCode::Upload);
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
    assert_eq!(failure.code(), ErrorCode::Upload);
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
        assert_eq!(failure.code(), ErrorCode::Upload);
        // What the system says follows.
        assert!(
            failure
                .message()
                .starts_with(copies::copy_failed("").as_str())
        );
        assert!(
            !failure.message().contains("theirs"),
            "{}",
            failure.message()
        );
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

/// While a session is open, a dropped file belongs to it.
#[test]
fn a_dropped_file_lands_in_the_session() {
    use serde_json::json;
    use support::session::{indexed, open, state_in};

    let place = support::server::Place::new();
    fs::create_dir(place.path("in")).expect("a folder");
    let root = place.path("in");
    let root = root.to_str().expect("a path");
    let server = place.start(&["--session", "a", "--root", root]);
    let folder = support::session::only(&server.place);
    let drop_file = |name: &str| {
        let answer = server.upload(name, b"{\"a\":1}\n{\"a\":2}\n");
        let answer: serde_json::Value =
            serde_json::from_str(&answer.text()).expect("an answer in JSON");
        let path = answer["path"].as_str().map(PathBuf::from);
        path.expect("a path")
    };
    let copy = drop_file("events.jsonl");
    assert_eq!(copy.parent(), Some(&*folder.join("copies")));
    assert_eq!(copy.extension(), Some(OsStr::new("jsonl")));
    let mut tab = server.tab();
    let file = tab.open(copy.to_str().expect("a path"));
    assert_eq!(file["name"], "events.jsonl");
    // One that nobody opens goes when the session is opened again.
    let unused = drop_file("unused.jsonl");

    tab.ask("session.open", json!({ "session": null }));
    let state = state_in(&folder);
    assert_eq!(state["files"][0]["origin"]["from"], "dropped");
    let cached = drop_file("b.json");
    let copies = shown_path(&server.place.folders().copies);
    assert_eq!(cached.parent(), Some(Path::new(&copies)));
    // The copies of a session that is not open are none of those that are allowed.
    let path = json!({ "path": copy });
    assert_eq!(tab.refused("file.open", path), "outside_root");
    drop(tab);

    let place = server.stop();
    fs::remove_dir_all(place.data().join("cache")).expect("the cache");
    let server = place.start(&["--session", "a", "--root", root]);
    let hello = indexed(&server);
    assert_eq!(open(&hello), ["events.jsonl"]);
    assert_eq!(hello["files"][0]["records"], 2);
    assert!(!unused.exists());
}

/// It would lie in a session that is not open any more.
#[test]
fn a_copy_ends_with_its_session() {
    use serde_json::json;
    use std::io::Write;

    let server = support::server::Place::new().start(&["--session", "a"]);
    let folder = support::session::only(&server.place).join("copies");
    let mut upload = support::http::connect(server.address());
    let head = format!(
        "POST /upload HTTP/1.1\r\nHost: {0}\r\nOrigin: http://{0}\r\n{1}\r\n\
         X-File-Name: a.json\r\nContent-Length: 3\r\n\r\n[1",
        server.host(),
        server.own_cookie()
    );
    upload.write_all(head.as_bytes()).expect("it is sent");
    support::server::wait_until("the copy", || !support::server::is_empty(&folder));
    let mut tab = server.tab();
    tab.ask("session.open", json!({ "session": null }));
    upload.write_all(b"]").expect("it is sent");
    let answer = support::http::read_answer(&mut upload);
    assert_eq!(answer.status, 500, "{}", answer.text());
    support::server::wait_until("its end", || support::server::is_empty(&folder));
}
