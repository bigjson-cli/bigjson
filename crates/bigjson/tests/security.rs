//! Who may ask the server, and what it lets them do (design spec, section 12,
//! "Access", "File access" and "Page safety").

mod support;

use std::fs;
use std::io::Write;
use std::process::Command;
use std::time::{Duration, Instant};

use bigjson::browse::shown_path;
use bigjson::server::testing::{Hooks, offer_download};
use serde_json::{Value, json};
use support::http::{Answer, connect, read_answer, send, write_head};
use support::server::{Place, Server, is_empty};
#[cfg(unix)]
use support::session::hello_that;
use support::session::{forge, missing, open, state_of};
use support::tab::Tab;

const NO_TOKEN: &str = "Open the link that bigjson printed in the terminal.";

fn assert_refused(answer: &Answer, status: u16) {
    assert_eq!(answer.status, status, "{}", answer.text());
    assert_eq!(answer.header("set-cookie"), None);
    let kind = answer.header("content-type").expect("a type");
    assert!(kind.starts_with("text/plain"), "{kind}");
}

#[test]
fn the_link_gives_the_page_and_the_cookie() {
    let server = Server::new();
    let answer = server.get(&format!("/?t={}", server.token()), &[]);
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("location"), None);
    let cookie = answer.header("set-cookie").expect("a cookie");
    let mut parts = cookie.split("; ");
    let port = server.address().port();
    assert_eq!(
        parts.next(),
        Some(format!("bigjson_{port}={}", server.token()).as_str())
    );
    let parts: Vec<_> = parts.collect();
    assert!(parts.contains(&"HttpOnly") && parts.contains(&"SameSite=Strict"));

    let page = server.get("/", &[&server.own_cookie()]);
    assert_eq!((page.status, page.body), (200, answer.body));
}

#[test]
fn no_token_is_refused() {
    let server = Server::new();
    let host = format!("Host: {}", server.host());
    let origin = format!("Origin: http://{}", server.host());
    let upload = server.post(&[&origin, "X-File-Name: a.json"], b"{}");
    for answer in [
        server.get("/", &[]),
        server.get("/ws", &[&origin]),
        server.get("/none", &[]),
        upload,
    ] {
        assert_refused(&answer, 401);
        assert_eq!(answer.text(), NO_TOKEN);
    }
    let refused = Tab::upgrade(server.address(), &[&host, &origin]);
    assert_eq!(refused.err(), Some(401));
    assert!(is_empty(&server.place.folders().copies));
}

#[test]
fn a_wrong_token_is_refused() {
    let server = Server::new();
    let token = server.token();
    let last = if token.ends_with('0') { '1' } else { '0' };
    let changed = format!("{}{last}", &token[..token.len() - 1]);
    let longer = format!("{token}0");
    for wrong in [changed.as_str(), "", &longer] {
        let answer = server.get(&format!("/?t={wrong}"), &[]);
        assert_refused(&answer, 401);
        let port = server.address().port();
        let cookie = format!("Cookie: bigjson_{port}={wrong}");
        assert_refused(&server.get("/", &[&cookie]), 401);
    }
    // The cookie of another port, and a wrong link in a tab with a cookie.
    assert_refused(&server.get("/", &[&server.cookie(1)]), 401);
    assert_refused(&server.get("/?t=0", &[&server.own_cookie()]), 401);
}

#[test]
fn the_link_works_again() {
    let server = Server::new();
    for _ in 0..2 {
        let answer = server.get(&format!("/?t={}", server.token()), &[]);
        assert_eq!(answer.status, 200);
    }
}

#[test]
fn static_files_need_no_cookie() {
    let server = Server::new();
    assert_eq!(server.get("/assets/none.js", &[]).status, 404);
    assert_eq!(server.get("/assets/../index.html", &[]).status, 404);
    let Some(page) = support::page::built() else {
        return;
    };
    let path = format!("/assets/{}", support::page::script(&page));
    let answer = server.get(&path, &[]);
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-type"), Some("text/javascript"));
    assert!(!answer.body.is_empty());
}

#[test]
fn a_foreign_host_is_refused() {
    let server = Server::new();
    let port = server.address().port();
    let cookies = [server.cookie(port), server.cookie(80)];
    for path in ["/", "/assets/x", "/ws"] {
        for host in [
            Some("Host: example.com".to_owned()),
            Some(format!("Host: example.com:{port}")),
            Some("Host: 127.0.0.1.example.com".to_owned()),
            None,
        ] {
            let headers: Vec<&str> = host.iter().chain(&cookies).map(String::as_str).collect();
            let answer = server.get_from(path, &headers);
            assert_refused(&answer, 403);
        }
    }
    let twice = [
        format!("Host: 127.0.0.1:{port}"),
        "Host: example.com".to_owned(),
        server.own_cookie(),
    ];
    let twice: Vec<&str> = twice.iter().map(String::as_str).collect();
    assert_eq!(server.get_from("/", &twice).status, 403);
}

#[test]
fn a_forwarded_port_is_accepted() {
    let server = Server::new();
    let link = format!("/?t={}", server.token());
    for host in ["localhost:9999", "[::1]:9999"] {
        let header = format!("Host: {host}");
        let answer = server.get_from(&link, &[&header]);
        assert_eq!(answer.status, 200);
        let cookie = answer.header("set-cookie").expect("a cookie");
        assert!(cookie.starts_with("bigjson_9999="), "{cookie}");
        let origin = format!("Origin: http://{host}");
        let tab = Tab::upgrade(server.address(), &[&header, &origin, &server.cookie(9999)]);
        assert!(tab.is_ok());
    }
}

#[test]
fn a_foreign_origin_is_refused() {
    let server = Server::new();
    let cookie = server.own_cookie();
    let host = format!("Host: {}", server.host());
    let own = format!("http://{}", server.host());
    for origin in [
        Some("http://example.com".to_owned()),
        Some("null".to_owned()),
        Some(format!("https://{}", server.host())),
        Some("http://127.0.0.1:1".to_owned()),
        Some(format!("{own}.example.com")),
        None,
    ] {
        let origin = origin.map(|origin| format!("Origin: {origin}"));
        let mut headers: Vec<&str> = vec![&cookie];
        headers.extend(origin.as_deref());
        let upload = server.post(&[&headers[..], &["X-File-Name: a.json"]].concat(), b"{}");
        assert_refused(&upload, 403);
        headers.push(&host);
        let refused = Tab::upgrade(server.address(), &headers);
        assert_eq!(refused.err(), Some(403), "{origin:?}");
    }
    assert!(is_empty(&server.place.folders().copies));
}

#[test]
fn a_download_needs_the_cookie() {
    let server = Server::new();
    let id = offer_download(server.running(), b"[1]", "a.json", None);
    let path = format!("/download/{id}");
    let port = server.address().port();
    let wrong = format!("Cookie: bigjson_{port}={}", "0".repeat(32));
    assert_refused(&server.get(&path, &[]), 401);
    assert_refused(&server.get(&path, &[&wrong]), 401);
    assert_refused(&server.get(&path, &[&server.cookie(1)]), 401);
    // The token of the link counts only for the page itself.
    let with_token = format!("{path}?t={}", server.token());
    assert_refused(&server.get(&with_token, &[]), 401);
    let foreign = format!("Host: example.com:{port}");
    let refused = server.get_from(&path, &[&foreign, &server.own_cookie()]);
    assert_refused(&refused, 403);
    // A form of another page.
    let host = format!("Host: {}", server.host());
    let line = format!("POST {path} HTTP/1.1");
    let lines = [
        line.as_str(),
        &host,
        "Origin: http://example.com",
        &server.own_cookie(),
    ];
    assert_refused(&send(server.address(), &lines, b""), 403);
    // An unknown one is refused in the same way, so nothing tells them apart.
    let unknown = format!("/download/{}", "0".repeat(32));
    let [known, unknown] = [&path, &unknown].map(|path| server.get(path, &[]));
    assert_refused(&unknown, 401);
    assert_eq!(known.body, unknown.body);

    let answer = server.get(&path, &[&server.own_cookie()]);
    assert_eq!((answer.status, answer.text()), (200, "[1]".to_owned()));
}

#[test]
fn every_answer_has_the_safety_headers() {
    let server = Server::new();
    let cookie = server.own_cookie();
    let mut answers = vec![
        (200, server.get("/", &[&cookie])),
        (401, server.get("/", &[])),
        (403, server.post(&[&cookie], b"")),
        (404, server.get("/none", &[&cookie])),
        (404, server.get("/assets/none.js", &[])),
    ];
    if let Some(page) = support::page::built() {
        let path = format!("/assets/{}", support::page::script(&page));
        answers.push((200, server.get(&path, &[])));
    }
    let policy = format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; connect-src 'self' ws://{}; base-uri 'none'; form-action 'none'; \
         frame-ancestors 'none'",
        server.host()
    );
    for (status, answer) in answers {
        assert_eq!(answer.status, status);
        assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(answer.header("referrer-policy"), Some("no-referrer"));
        assert_eq!(
            answer.header("content-security-policy"),
            Some(policy.as_str())
        );
    }
    // A `Host` that was refused is not repeated.
    let foreign = server.get_from("/", &["Host: example.com"]);
    let policy = foreign.header("content-security-policy").expect("a policy");
    assert!(policy.contains("connect-src 'self';"), "{policy}");
}

#[test]
fn an_upload_is_not_limited_to_2_mb() {
    let server = Server::new();
    let copies = server.place.folders().copies;
    let body: Vec<u8> = (0..5 * 1024 * 1024_u32).map(|n| (n % 251) as u8).collect();
    let answer = server.upload("a.json", &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer: serde_json::Value = serde_json::from_slice(&answer.body).expect("JSON");
    let path = answer["path"].as_str().expect("a path");
    assert!(fs::read(path).expect("the copy") == body);
    let before = fs::read_dir(&copies).expect("the folder").count();

    let failed = server.upload("%zz", b"{}");
    assert_eq!(failed.status, 500);
    let failed: serde_json::Value = serde_json::from_slice(&failed.body).expect("JSON");
    assert_eq!(failed["code"], "upload");
    assert_ne!(failed["message"], "");

    // Without the header nothing is copied. An empty name is as good as none to
    // show: the copy has its stored name then.
    let origin = format!("Origin: http://{}", server.host());
    let unnamed = server.post(&[&origin, &server.own_cookie()], b"{}");
    assert_eq!(unnamed.status, 500);
    assert_eq!(server.upload("", b"{}").status, 200);
    let before = before + 2;

    // Half of the body, and then the connection breaks.
    let mut stream = connect(server.address());
    let lines = [
        "POST /upload HTTP/1.1".to_owned(),
        format!("Host: {}", server.host()),
        format!("Origin: http://{}", server.host()),
        format!("Content-Length: {}", body.len()),
        "X-File-Name: half.json".to_owned(),
        server.own_cookie(),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    write_head(&mut stream, &lines);
    stream
        .write_all(&body[..body.len() / 2])
        .expect("half is sent");
    let files = || fs::read_dir(&copies).expect("the folder").count();
    wait_until("the copy begins", || files() > before);
    drop(stream);
    wait_until("the copy is deleted", || files() == before);
}

#[test]
fn an_upload_that_sends_nothing_is_ended() {
    let hooks = Hooks {
        upload_pause_max: Some(Duration::from_millis(500)),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let copies = server.place.folders().copies;
    let lines = [
        "POST /upload HTTP/1.1".to_owned(),
        format!("Host: {}", server.host()),
        format!("Origin: http://{}", server.host()),
        "Content-Length: 1000".to_owned(),
        "X-File-Name: a.json".to_owned(),
        server.own_cookie(),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    // More than the server copies at the same time. One byte each, then nothing.
    let mut stalled: Vec<_> = (0..20)
        .map(|_| {
            let mut stream = connect(server.address());
            write_head(&mut stream, &lines);
            stream.write_all(b"1").expect("a byte is sent");
            stream
        })
        .collect();
    // One that sends has its turn all the same.
    assert_eq!(server.upload("b.json", b"[1]").status, 200);
    for stream in &mut stalled {
        let answer = read_answer(stream);
        assert_eq!(answer.status, 500);
        let failure: serde_json::Value = serde_json::from_slice(&answer.body).expect("JSON");
        assert_eq!(failure["code"], "upload");
    }
    // The copy of `b.json` and its name file.
    let files = || fs::read_dir(&copies).expect("the folder").count();
    wait_until("the other copies are deleted", || files() == 2);
}

fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let until = Instant::now() + support::PATIENCE;
    while !is_so() {
        assert!(Instant::now() < until, "{what}: not in time");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_path_outside_the_root_is_refused() {
    let place = Place::new();
    let inside = place.write("in/a.json", "[1]");
    let outside = place.write("out/a.json", "[1]");
    let server = place.start(&["--root", "in"]);
    let (mut tab, hello) = server.greeted_tab();
    let root = inside.trim_end_matches("a.json");
    let root = &root[..root.len() - 1];
    assert_eq!(hello["roots"], json!([root]));
    tab.open(&inside);

    let folder = outside.trim_end_matches("a.json").to_owned();
    let mut files = vec![outside, "in/../out/a.json".to_owned()];
    let mut folders = vec![folder, "in/../out".to_owned(), "..".to_owned()];
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(server.path("out"), server.path("in/link")).expect("a link");
        symlink(server.path("out/a.json"), server.path("in/b.json")).expect("a link");
        files.extend(["in/link/a.json".to_owned(), "in/b.json".to_owned()]);
        folders.push("in/link".to_owned());
    }
    #[cfg(not(unix))]
    let _ = (&mut files, &mut folders);
    for path in files {
        assert_eq!(
            tab.refused("file.open", json!({ "path": path })),
            "outside_root"
        );
    }
    for path in folders {
        let fields = json!({ "path": path, "all": true });
        assert_eq!(tab.refused("fs.list", fields), "outside_root");
    }
}

#[test]
fn changes_are_refused_in_read_only_mode() {
    let requests = [
        (
            "change.add",
            json!({ "file": 1, "change": { "kind": "delete", "container": [], "id": "0" } }),
        ),
        ("change.undo", json!({ "file": 1 })),
        ("change.redo", json!({ "file": 1 })),
        ("change.discard", json!({ "file": 1 })),
        ("change.revert", json!({ "file": 1, "seq": 1 })),
        ("change.list", json!({ "file": 1 })),
        ("save", json!({ "file": 1 })),
        ("save.as", json!({ "file": 1, "path": "b.json" })),
        // Nothing else is looked at before.
        ("change.undo", json!({})),
    ];
    let server = Place::new().start(&["--read-only"]);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(hello["readOnly"], true);
    for (op, fields) in requests {
        assert_eq!(tab.refused(op, fields), "read_only", "{op}");
    }
}

#[test]
fn a_file_outside_the_root_on_the_command_line() {
    let place = Place::new();
    place.write("in/b.json", "[1]");
    place.write("out/a.json", "[1]");
    let output = Command::new(env!("CARGO_BIN_EXE_bigjson"))
        .args(["--no-open", "--port", "0", "--root", "in", "out/a.json"])
        .env("BIGJSON_DATA_DIR", place.data())
        .current_dir(place.folders().start)
        .output()
        .expect("the program ends");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("out/a.json is outside"), "{errors}");
}

/// A server on the folder `in` with a file of three lines, a tab, and a view on
/// the last two of them.
fn filtered(args: &[&str]) -> (Server, Tab, Value) {
    let place = Place::new();
    let path = place.write("in/a.jsonl", "{\"n\":1}\n{\"n\":2}\n{\"n\":3}\n");
    place.write("out/old.jsonl", "old");
    let server = place.start(args);
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.filter(&file, "n > 1");
    (server, tab, view)
}

#[test]
fn an_export_in_read_only_mode() {
    let (server, mut tab, view) = filtered(&["--read-only"]);
    for path in ["in/new.jsonl", "out/old.jsonl", "", "no/new.jsonl"] {
        let fields = json!({
            "view": view["id"], "format": "jsonl", "path": path, "overwrite": true,
        });
        assert_eq!(tab.refused("export", fields), "read_only", "{path}");
    }
    assert!(!server.path("in/new.jsonl").exists());
    let old = std::fs::read(server.path("out/old.jsonl"));
    assert_eq!(old.expect("the file"), b"old");
    let answer = tab.ask("export", json!({ "view": view["id"], "format": "jsonl" }));
    let id = answer["download"].as_str().expect("an id");
    let download = server.get(&format!("/download/{id}"), &[&server.own_cookie()]);
    assert_eq!(download.text(), "{\"n\":2}\n{\"n\":3}\n");
}

#[test]
fn an_export_outside_the_root() {
    let (server, mut tab, view) = filtered(&["--root", "in"]);
    let mut paths = vec!["out/new.jsonl", "out/old.jsonl", "in/../out/new.jsonl"];
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(server.path("out"), server.path("in/link")).expect("a link");
        symlink(server.path("out/old.jsonl"), server.path("in/old.jsonl")).expect("a link");
        symlink(server.path("out/new.jsonl"), server.path("in/new.jsonl")).expect("a link");
        paths.extend(["in/link/new.jsonl", "in/old.jsonl", "in/new.jsonl"]);
    }
    #[cfg(not(unix))]
    let _ = &mut paths;
    for path in paths {
        let fields = json!({
            "view": view["id"], "format": "jsonl", "path": path, "overwrite": true,
        });
        assert_eq!(tab.refused("export", fields), "outside_root", "{path}");
    }
    let entries = std::fs::read_dir(server.path("out")).expect("a folder");
    assert_eq!(entries.count(), 1);
    let old = std::fs::read(server.path("out/old.jsonl"));
    assert_eq!(old.expect("the file"), b"old");
    let fields = json!({ "view": view["id"], "format": "jsonl", "path": "in/b.jsonl" });
    assert_eq!(tab.ask("export", fields)["records"], 2);
}

/// Whoever wrote the session: its paths are checked as those of a page are.
#[test]
fn the_root_holds_for_a_session() {
    let place = Place::new();
    place.write("in/a.json", "[1]");
    let there = place.write("out/there.json", "[1]");
    let root = shown_path(&place.path("in"));
    let gone = shown_path(&place.path("out/gone.json"));
    let up = |name: &str| format!("{root}/../out/{name}.json");
    let (up_there, up_gone) = (up("there"), up("gone"));
    let mut paths = vec![&*there, &*gone, &*up_there, &*up_gone];
    let links = [format!("{root}/link.json"), format!("{root}/nowhere.json")];
    #[cfg(unix)]
    for (to, link) in [&there, &gone].into_iter().zip(&links) {
        std::os::unix::fs::symlink(to, link).expect("a link");
        paths.push(link);
    }
    #[cfg(not(unix))]
    let _ = links;
    let inside = shown_path(&place.path("in/a.json"));
    paths.push(&inside);

    // One that this user has made, so that nothing is held.
    let args = ["--session", "a", "--root", &root];
    let sessions = place.folders().sessions;
    forge(&sessions, "a-12345678", &state_of("a", &paths));
    let server = place.start(&args);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(hello["files"], json!([]));
    let all = |session: &Value| {
        let wrong = missing(session);
        let codes = wrong.iter().map(|(_, why)| why.as_str());
        (codes.collect::<Vec<_>>().join(" "), wrong.len())
    };
    let wanted = (
        ["outside_root"].repeat(paths.len() - 1).join(" "),
        paths.len() - 1,
    );
    let say_nothing = |session: &Value| {
        for row in session["missing"].as_array().expect("a list") {
            let path = row["path"].as_str().expect("a path");
            let message = format!("{path} is outside the folders given with --root");
            assert_eq!(row["message"], message);
        }
    };
    tab.ask("session.mend", json!({ "files": paths, "how": "open" }));
    let session = tab.event("session.updated")["session"].take();
    assert_eq!(all(&session), wanted);
    say_nothing(&session);
    // The way of a file that is moved.
    let to = |path: &str| json!({ "files": [there], "how": "move", "path": path });
    for path in [
        &gone,
        &up_there,
        &up_gone,
        "../out/there.json",
        "../out/gone.json",
    ] {
        tab.ask("session.mend", to(path));
        let session = tab.event("session.updated")["session"].take();
        assert_eq!(all(&session), wanted, "{path}");
    }
    drop(tab);
    // And at the next start, when the session is the user's own.
    let server = server.stop().start(&args);
    let hello = server.greeted_tab().1;
    assert_eq!(open(&hello), ["a.json"]);
    assert_eq!(all(&hello["session"]), wanted);
    say_nothing(&hello["session"]);
    // One of the command line: it is missing, and nothing is said about it.
    let server = server
        .stop()
        .start(&[&args[..], &["../files/out/none.json"]].concat());
    let session = &server.greeted_tab().1["session"];
    let last = session["missing"].as_array().expect("a list").last();
    assert_eq!(last.expect("a row")["why"], "outside_root");
}

/// The folder of the open session need not lie in a root, and that of another one is
/// not allowed.
#[cfg(unix)]
#[test]
fn only_the_copies_of_the_open_session_are_allowed() {
    use support::program::Program;
    let place = std::sync::Arc::new(Place::new());
    place.write("in/a.json", "[1]");
    let root = shown_path(&place.path("in"));
    let mut copies = Vec::new();
    for name in ["a", "b"] {
        let args = [
            "--port",
            "0",
            "--session",
            name,
            "--root",
            &root,
            "--from-pipe",
        ];
        let program = Program::fed(std::sync::Arc::clone(&place), &args, b"1\n2\n");
        let mut tab = program.greeted_tab().0;
        let hello = hello_that(&mut tab, "the end of the input", |hello| {
            hello["files"][0]["input"] == "ended"
        });
        let files = &hello["files"];
        copies.push(files[0]["path"].as_str().expect("a path").to_owned());
        program.interrupt();
        assert_eq!(program.end().0, Some(0));
    }
    let place = std::sync::Arc::into_inner(place).expect("nobody else has it");
    let server = place.start(&["--session", "a", "--root", &root]);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(hello["files"][0]["path"], copies[0]);
    let open = |tab: &mut Tab, path: &str| tab.refused("file.open", json!({ "path": path }));
    assert_eq!(open(&mut tab, &copies[1]), "outside_root");
    drop(tab);
    let server = server.stop().start(&["--root", &root]);
    assert_eq!(open(&mut server.tab(), &copies[0]), "outside_root");
}

/// The name of a session's folder comes from the page. It is no path.
#[test]
fn an_id_is_a_folder_name() {
    let place = Place::new();
    // A session at each place to which such a name would lead.
    let sessions = place.folders().sessions;
    let there = place.path("there-12345678");
    let at = [
        sessions.join("a").join("b-12345678"),
        sessions.parent().expect("a folder").join("up-12345678"),
        there.clone(),
    ];
    for folder in &at {
        let (around, name) = (folder.parent(), folder.file_name());
        let name = name.and_then(|name| name.to_str()).expect("a name");
        forge(around.expect("a folder"), name, &state_of("x", &[]));
    }
    let server = place.start(&["--session", "own"]);
    let mut tab = server.tab();
    let everything = || {
        let mut all = Vec::new();
        let mut waiting = vec![server.place.data(), there.clone()];
        while let Some(folder) = waiting.pop() {
            for entry in std::fs::read_dir(folder).expect("a folder").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    waiting.push(path.clone());
                }
                let content = std::fs::read(&path).unwrap_or_default();
                all.push((path, content));
            }
        }
        all.sort();
        all
    };
    // The first writes of the start are over.
    tab.ask("session.list", json!({}));
    let before = everything();
    let absolute = there.to_str().expect("a path").to_owned();
    for id in [
        "../..",
        &absolute,
        "a/b-12345678",
        "a\\b-12345678",
        "../up-12345678",
        "C:x",
        "",
        ".",
        "nobody-12345678",
    ] {
        for (op, fields) in [
            ("open", json!({ "session": id })),
            ("open", json!({ "session": id, "force": true })),
            ("rename", json!({ "session": id, "name": "b" })),
            ("duplicate", json!({ "session": id, "name": "b" })),
            ("delete", json!({ "session": id })),
        ] {
            let code = tab.refused(&format!("session.{op}"), fields);
            assert_eq!(code, "not_found", "{op} of {id:?}");
        }
    }
    assert!(before == everything(), "something on the disk has changed");
}
