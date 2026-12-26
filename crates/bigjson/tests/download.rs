//! Files that the page downloads (design spec, section 12, "Transport").
//!
//! The tests offer the files themselves: exports come later.

mod support;

use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use bigjson::cli::Options;
use bigjson::server::testing::{Hooks, offer_download, running_downloads, runtime, start_with};
use bigjson_text::exporting;
use clap::Parser;
use percent_encoding::percent_decode_str;
use support::http::{Answer, connect, read_head, write_head};
use support::server::{Place, Server, is_empty};

/// The folder in which files wait for their download.
fn folder(place: &Place) -> PathBuf {
    place.folders().downloads()
}

fn offer(server: &Server, bytes: &[u8], name: &str) -> String {
    offer_download(server.running(), bytes, name, None)
}

fn get(server: &Server, id: &str) -> Answer {
    server.get(&format!("/download/{id}"), &[&server.own_cookie()])
}

/// The same answer as for any other path that leads to nothing.
fn assert_nothing(server: &Server, answer: &Answer) {
    let nothing = server.get("/none", &[&server.own_cookie()]);
    assert_eq!(answer.status, 404);
    assert_eq!(answer.body, nothing.body);
    let names = |answer: &Answer| -> Vec<String> {
        answer
            .headers
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    };
    assert_eq!(names(answer), names(&nothing));
}

fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let until = Instant::now() + support::PATIENCE;
    while !is_so() {
        assert!(Instant::now() < until, "{what}: not in time");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_download_works_once() {
    let server = Server::new();
    let bytes: Vec<u8> = (0..1_000_000_u32).map(|n| (n % 251) as u8).collect();
    let id = offer(&server, &bytes, "a.filtered.jsonl");
    let other = offer(&server, b"", "b.jsonl");
    assert_eq!(id.len(), 32);
    assert_ne!(id, other);

    let answer = get(&server, &id);
    assert_eq!(answer.status, 200);
    assert!(answer.body == bytes);
    for (name, value) in [
        ("content-type", "application/octet-stream"),
        ("content-length", "1000000"),
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        (
            "content-disposition",
            "attachment; filename=\"a.filtered.jsonl\"; filename*=UTF-8''a.filtered.jsonl",
        ),
    ] {
        assert_eq!(answer.header(name), Some(value), "{name}");
    }
    assert!(answer.header("content-security-policy").is_some());

    assert_nothing(&server, &get(&server, &id));
    let empty = get(&server, &other);
    assert_eq!((empty.status, empty.body), (200, Vec::new()));
    wait_until("the files are deleted", || is_empty(&folder(&server.place)));
}

#[test]
fn a_download_ends_after_its_time() {
    let server = Server::new();
    let id = offer_download(server.running(), b"1", "a.json", Some(Duration::ZERO));
    assert_nothing(&server, &get(&server, &id));
    wait_until("the file is deleted", || is_empty(&folder(&server.place)));

    // Also when nobody asks for it.
    let soon = Some(Duration::from_millis(1));
    let _ = offer_download(server.running(), b"1", "a.json", soon);
    wait_until("the file is deleted", || is_empty(&folder(&server.place)));
}

#[test]
fn an_unknown_download() {
    let server = Server::new();
    let id = offer(&server, b"1", "a.json");
    let stored = fs::read_dir(folder(&server.place)).expect("the folder");
    let stored: Vec<String> = stored
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.into_string().expect("UTF-8"))
        .collect();
    assert_eq!(stored.len(), 1);
    for path in [
        "0".repeat(32),
        "..%2Fa".to_owned(),
        String::new(),
        id.to_uppercase() + "0",
        id[..31].to_owned(),
        format!("{id}/"),
        // The name on the disk is not the id.
        stored[0].clone(),
        format!("../download/{}", stored[0]),
    ] {
        assert_nothing(&server, &get(&server, &path));
    }
    assert_eq!(get(&server, &id).status, 200);
}

#[test]
fn other_methods_do_not_use_a_download_up() {
    let server = Server::new();
    let id = offer(&server, b"1", "a.json");
    let host = format!("Host: {}", server.host());
    let origin = format!("Origin: http://{}", server.host());
    for method in ["POST", "HEAD", "DELETE"] {
        let line = format!("{method} /download/{id} HTTP/1.1");
        let mut stream = connect(server.address());
        write_head(&mut stream, &[&line, &host, &origin, &server.own_cookie()]);
        assert_eq!(read_head(&mut stream).0, 405, "{method}");
    }
    assert_eq!(get(&server, &id).body, b"1");
}

#[test]
fn the_name_of_a_download_is_only_a_name() {
    let server = Server::new();
    let fallback = exporting::FILE_NAME.as_str();
    for (name, plain, read_back) in [
        (
            "a/b \"é\"\r\nX-Evil: 1; 100%.jsonl",
            "b ___X-Evil_ 1_ 100_.jsonl",
            "b \"é\"X-Evil: 1; 100%.jsonl",
        ),
        ("..\\..\\漢.json", "_.json", "漢.json"),
        ("a/", fallback, fallback),
        ("../..", fallback, fallback),
        ("", fallback, fallback),
    ] {
        let id = offer(&server, b"1", name);
        let answer = get(&server, &id);
        assert_eq!(answer.status, 200);
        assert_eq!(answer.header("x-evil"), None);
        // `header` fails when it is there twice.
        let value = answer.header("content-disposition").expect("a name");
        assert!(!value.chars().any(char::is_control));
        let (first, second) = value.split_once("; filename*=UTF-8''").expect("two forms");
        assert_eq!(first, format!("attachment; filename=\"{plain}\""));
        assert!(!second.contains(['"', ';', ' ', '/', '\\']), "{second}");
        let decoded = percent_decode_str(second).decode_utf8().expect("UTF-8");
        assert_eq!(decoded, read_back);
    }
}

#[test]
fn the_files_go_when_the_server_stops() {
    let place = Place::new();
    let options = Options::try_parse_from(["bigjson", "--port", "0"]).expect("options");
    let runtime = runtime().expect("a runtime");
    let server = runtime.block_on(start_with(options, place.folders(), Hooks::default()));
    let server = server.expect("the server starts");
    let _ = offer_download(&server, b"1", "a.json", None);
    assert!(!is_empty(&folder(&place)));
    runtime.block_on(server.stop());
    // The runtime still runs, and with it the timer of the offer. So it is the
    // end of the server that deletes, and not the end of everything.
    assert!(is_empty(&folder(&place)));
    drop(runtime);
}

/// Asks for a download and reads only the head of the answer.
fn begin(server: &Server, id: &str) -> (std::net::TcpStream, u64) {
    let mut stream = connect(server.address());
    let line = format!("GET /download/{id} HTTP/1.1");
    let host = format!("Host: {}", server.host());
    write_head(&mut stream, &[&line, &host, &server.own_cookie()]);
    let (status, headers) = read_head(&mut stream);
    assert_eq!(status, 200);
    let length = headers.iter().find(|(name, _)| name == "content-length");
    let length = length.expect("a length").1.parse().expect("a number");
    (stream, length)
}

/// More than the connection holds between the server and a client that does not
/// read.
const LARGE: usize = 200 * 1024 * 1024;

/// The memory of this process in bytes. Only Linux tells it.
fn memory() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?;
    let kib = line.trim().strip_suffix(" kB")?;
    Some(kib.parse::<u64>().expect("a number") * 1024)
}

#[test]
fn a_download_does_not_fill_the_memory() {
    let server = Server::new();
    let id = offer(&server, &vec![7; LARGE], "a.json");
    let before = memory();
    let most = |now: Option<u64>| {
        if let (Some(before), Some(now)) = (before, now) {
            let more = now.saturating_sub(before);
            // The other tests here need a part of it.
            assert!(more < LARGE as u64 * 3 / 4, "{more}");
        }
    };
    let (mut stream, length) = begin(&server, &id);
    assert_eq!(length, LARGE as u64);
    most(memory());
    let mut part = vec![0; 1024 * 1024];
    for _ in 0..length / part.len() as u64 {
        stream.read_exact(&mut part).expect("the next part");
        assert!(part.iter().all(|&byte| byte == 7));
        most(memory());
    }
    assert_eq!(stream.read(&mut part).expect("the end"), 0);
}

#[test]
fn a_download_that_breaks_off_leaves_no_file() {
    let server = Server::new();
    let id = offer(&server, &vec![7; LARGE / 20], "a.json");
    drop(begin(&server, &id));
    wait_until("the file is deleted", || is_empty(&folder(&server.place)));
    assert_nothing(&server, &get(&server, &id));
}

#[test]
fn a_download_that_nobody_reads_is_ended() {
    let hooks = Hooks {
        download_pause_max: Some(Duration::from_millis(100)),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let id = offer(&server, &vec![7; LARGE / 4], "a.json");
    let (mut stream, length) = begin(&server, &id);
    // The client is still there, and reads nothing.
    wait_until("the download is ended", || {
        running_downloads(server.running()) == 0
    });
    assert!(is_empty(&folder(&server.place)));
    // The server closes the connection by itself. A client that still reads
    // nothing learns it when it writes.
    wait_until("the connection is closed", || {
        (&stream).write_all(b"x").is_err()
    });
    let mut rest = Vec::new();
    // The connection may also be reset.
    let _ = stream.read_to_end(&mut rest);
    assert!((rest.len() as u64) < length);
}

#[test]
fn the_end_of_the_server_ends_a_download() {
    let server = Server::new();
    let id = offer(&server, &vec![7; LARGE / 4], "a.json");
    let (mut stream, length) = begin(&server, &id);
    let place = server.stop();
    assert!(is_empty(&folder(&place)));
    let mut rest = Vec::new();
    // The connection may also be reset.
    let _ = stream.read_to_end(&mut rest);
    assert!((rest.len() as u64) < length);
}

#[test]
fn files_of_an_earlier_run_are_deleted() {
    let place = Place::new();
    let folder = folder(&place);
    fs::create_dir_all(&folder).expect("a folder");
    let now = SystemTime::now();
    let day = Duration::from_secs(24 * 60 * 60);
    let hour = Duration::from_secs(60 * 60);
    let [now_, today, yesterday] = ["0", "a", "f"].map(|digit| digit.repeat(32));
    // What an export that was cut off leaves.
    let unfinished = format!(".{yesterday}.bigjson-0123456789abcdef.tmp");
    // Not a name that bigjson gives.
    let theirs = "old.pdf".to_owned();
    for (name, age) in [
        (&now_, Duration::ZERO),
        (&today, day - hour),
        (&yesterday, day + hour),
        (&unfinished, day + hour),
        (&theirs, day * 30),
    ] {
        let file = fs::File::create(folder.join(name)).expect("a file");
        file.set_modified(now - age).expect("a time");
    }
    let server = place.start(&[]);
    let mut left: Vec<_> = fs::read_dir(&folder)
        .expect("the folder")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    left.sort();
    assert_eq!(left, [now_.as_str(), &today, &theirs]);
    // Another run may still need them.
    drop(server.stop());
}

/// A start deletes old files, and only in a folder of its own.
#[cfg(unix)]
#[test]
fn a_start_deletes_nothing_behind_a_link() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    // Behind a link not even a name such as bigjson gives makes a file its own.
    let like_ours = "a".repeat(32);

    for (link, theirs) in [
        // The folder itself, and one beside a folder that is a link.
        ("downloads", "home/downloads"),
        ("copies", "home/copies"),
    ] {
        let place = Place::new();
        let home = place.path("home");
        for folder in ["copies", "downloads"] {
            fs::create_dir_all(home.join(folder)).expect("a folder");
            let mode = fs::Permissions::from_mode(0o755);
            fs::set_permissions(home.join(folder), mode).expect("a mode");
            for name in ["old.pdf", &like_ours] {
                let file = fs::File::create(home.join(folder).join(name)).expect("a file");
                let month = Duration::from_secs(30 * 24 * 60 * 60);
                file.set_modified(SystemTime::now() - month)
                    .expect("a time");
            }
        }
        fs::create_dir_all(place.data().join("cache")).expect("a folder");
        symlink(place.path(theirs), place.data().join("cache").join(link)).expect("a link");
        let server = place.start(&["--clear-cache"]);
        if link == "copies" {
            offer(&server, b"1", "a.json");
        }
        let place = server.stop();
        let server = place.start(&[]);
        for folder in ["copies", "downloads"] {
            let folder = server.path("home").join(folder);
            for name in ["old.pdf", &like_ours] {
                assert!(folder.join(name).exists(), "{link}: {folder:?}, {name}");
            }
            let mode = fs::metadata(&folder).expect("it is there").permissions();
            assert_eq!(mode.mode() & 0o777, 0o755, "{link}: {folder:?}");
        }
    }
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_the_folder() {
    use std::os::unix::fs::PermissionsExt;

    let server = Server::new();
    let folder = folder(&server.place);
    let mode = || {
        let facts = fs::metadata(&folder).expect("the folder");
        facts.permissions().mode() & 0o777
    };
    offer(&server, b"1", "a.json");
    assert_eq!(mode(), 0o700);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).expect("a mode");
    offer(&server, b"1", "a.json");
    assert_eq!(mode(), 0o700);
}
