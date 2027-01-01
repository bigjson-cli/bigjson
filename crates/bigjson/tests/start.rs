//! How the server and the program start and end (design spec, sections 12 and
//! 13).

mod support;

use std::fs;
use std::io::Write;
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use bigjson::browse::shown_path;
use bigjson::server::StartError;
use bigjson::server::testing::{Gate, Hooks};
use bigjson_core::limits::{FIRST_PORT, LAST_PORT};
use bigjson_text::{copies, sessions, terminal};
use serde_json::{Value, json};
use support::http::send;
use support::program::{Program, read_link, tab_at};
use support::server::{OpenAtEnd, Place, Server, is_empty, numbered_lines, wait_until};
use support::session::{
    all_in, forge, hello_that, indexed, missing, names_in, only, open, state, state_in, state_of,
};
use support::tab::Tab;

#[test]
fn the_first_free_port_is_taken() {
    // Without `--port`, so it does not go through the helper that adds one.
    let first = TcpListener::bind(("127.0.0.1", FIRST_PORT));
    let server = Place::new()
        .try_start_as_given(&[], Hooks::default())
        .expect("a port is free");
    let port = server.address().port();
    if first.is_ok() {
        assert!((FIRST_PORT + 1..=LAST_PORT).contains(&port), "{port}");
        // Tests that run beside this one take none of these ports, but another
        // program can.
        if TcpListener::bind(("127.0.0.1", FIRST_PORT + 1)).is_ok() {
            panic!("the next port was free, but {port} was taken");
        }
    } else {
        eprintln!("port {FIRST_PORT} is in use: only the range is checked");
        assert!((FIRST_PORT..=LAST_PORT).contains(&port), "{port}");
    }
}

#[test]
fn a_port_in_use_is_named() {
    let used = TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
    let port = used.local_addr().expect("an address").port();
    let program = Program::start(Place::new(), &["--port", &port.to_string()]);
    let (code, out, errors) = program.end();
    assert_eq!((code, out.as_str()), (Some(1), ""));
    let wanted = format!("Port {port} is in use. Choose another with --port.");
    assert_eq!(errors.trim_end(), wanted);
}

#[test]
fn a_folder_opens_the_dialog() {
    let place = Place::new();
    place.write("a.json", "[1]");
    place.write("folder/b.json", "[1]");
    let server = place.start(&["folder/../folder", "a.json"]);
    let (_tab, hello) = server.greeted_tab();
    let folder = shown_path(&server.path("folder"));
    assert_eq!(hello["openDialog"], folder);
    assert_eq!(hello["files"][0]["name"], "a.json");
    assert_eq!(server.running().failures(), []);
}

#[test]
fn one_bad_file_does_not_stop_the_others() {
    let place = Place::new();
    place.write("a.json", "[1]");
    let server = place.start(&["a.json", "none.json"]);
    // What `run` prints.
    let failures = server.running().failures();
    assert_eq!(failures.len(), 1);
    assert!(failures[0].message().contains("none.json"));

    let (mut first, hello) = server.greeted_tab();
    let files = hello["files"].as_array().expect("a list");
    assert_eq!((files.len(), &files[0]["name"]), (1, &json!("a.json")));
    let error = first.event("error");
    assert_eq!(
        (&error["code"], &error["message"]),
        (&json!("not_found"), &json!(failures[0].message()))
    );
    for field in ["re", "view", "file"] {
        assert_eq!(error.get(field), None);
    }
    let (mut second, _) = server.greeted_tab();
    second.listen(Duration::from_millis(300));
    assert!(!second.names().contains(&"\"error\"".to_owned()));
}

#[test]
fn a_bad_file_is_named_in_the_terminal() {
    let place = Place::new();
    place.write("a.json", "[1]");
    let mut program = Program::start(place, &["--port", "0", "a.json", "none\u{1b}[2J.json"]);
    program.line();
    program.child.get_mut().kill().expect("it runs");
    let (_, _, errors) = program.end();
    assert!(
        errors.contains("No file at") && errors.contains("none"),
        "{errors}"
    );
    assert!(!errors.contains('\u{1b}'));
}

#[test]
fn only_bad_files_end_the_program() {
    let (code, out, errors) = Program::start(Place::new(), &["none.json"]).end();
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(errors.contains("none.json"), "{errors}");
    assert!(
        errors.contains(terminal::NO_FILE_OPENED.as_str()),
        "{errors}"
    );
}

#[test]
fn clear_cache_alone_ends() {
    let place = Place::new();
    let copy = place.folders().copies.join("a.json");
    fs::create_dir_all(&place.folders().copies).expect("the folder");
    fs::write(&copy, "1").expect("a copy");
    let (code, out, errors) = Program::start(place, &["--clear-cache"]).end();
    assert_eq!((code, out.as_str(), errors.as_str()), (Some(0), "", ""));
    assert!(!copy.exists());
}

/// Asked of the socket, and not of the links: they could name another address.
#[test]
fn without_a_host_only_this_computer_is_served() {
    let bound = |args: &[&str]| Place::new().start(args).running().address().ip();
    assert_eq!(bound(&[]), IpAddr::from([127, 0, 0, 1]));
    // It is the address that is bound.
    assert_eq!(bound(&["--host", "0.0.0.0"]), IpAddr::from([0, 0, 0, 0]));
}

#[test]
fn an_open_host_prints_a_warning() {
    let mut addresses: Vec<IpAddr> = Vec::new();
    for interface in if_addrs::get_if_addrs().expect("the interfaces") {
        let address = interface.addr.ip();
        if address.is_ipv4() && !addresses.contains(&address) {
            addresses.push(address);
        }
    }
    let mut program = Program::start(Place::new(), &["--port", "0", "--host", "0.0.0.0"]);
    let links: Vec<String> = addresses.iter().map(|_| program.line()).collect();
    let mut linked = Vec::new();
    let mut last = None;
    for link in &links {
        let (address, token) = read_link(link);
        linked.push(address.ip());
        last = Some((address.port(), token));
    }
    let (port, token) = last.expect("a computer has an address");
    addresses.sort();
    linked.sort();
    assert_eq!(linked, addresses);

    let here = SocketAddr::from(([127, 0, 0, 1], port));
    let line = format!("GET /?t={token} HTTP/1.1");
    let status = |host: &str| send(here, &[&line, &format!("Host: {host}")], b"").status;
    for address in addresses {
        assert_eq!(status(&format!("{address}:{port}")), 200, "{address}");
    }
    assert_eq!(status("localhost:9999"), 200);
    assert_eq!(status("example.com"), 403);
    program.child.get_mut().kill().expect("it runs");
    let (_, out, errors) = program.end();
    assert_eq!(out, "", "there is one link for each address");
    assert!(
        errors.starts_with(terminal::OPEN_TO_NETWORK.as_str()),
        "{errors}"
    );
}

#[cfg(unix)]
#[test]
fn an_interrupt_ends_the_program() {
    let place = Place::new();
    place.write("a.jsonl", "1\n2\n");
    let program = Program::start(place, &["--port", "0", "a.jsonl"]);
    let (address, token) = read_link(&program.line());
    // A tab that stays.
    let host = format!("Host: {address}");
    let origin = format!("Origin: http://{address}");
    let cookie = format!("Cookie: bigjson_{}={token}", address.port());
    let mut tab = Tab::upgrade(address, &[&host, &origin, &cookie]).expect("a tab");
    tab.ask("hello", json!({}));
    let begun = Instant::now();
    program.interrupt();
    let (code, _, errors) = program.end();
    assert!(begun.elapsed() < Duration::from_secs(2));
    assert_eq!(code, Some(0), "{errors}");
    assert!(tab.is_closed());
}

/// Without a terminal the npm launcher passes on an interrupt that the program
/// has got already.
#[cfg(unix)]
#[test]
fn a_second_interrupt_changes_nothing() {
    let program = Program::start(Place::new(), &["--port", "0"]);
    program.line();
    program.interrupt();
    program.interrupt();
    assert_eq!(program.end().0, Some(0));
}

#[test]
fn verbose_never_logs_a_record() {
    let place = Place::new();
    place.write("a.jsonl", "{\"a\":\"secret-value\"}\nsecret-value\n");
    let mut program = Program::start(place, &["-v", "--port", "0", "a.jsonl"]);
    let (address, token) = read_link(&program.line());
    let host = format!("Host: {address}");
    let origin = format!("Origin: http://{address}");
    let cookie = format!("Cookie: bigjson_{}={token}", address.port());
    let page = send(address, &[&format!("GET /?t={token} HTTP/1.1"), &host], b"");
    assert_eq!(page.status, 200);
    let mut tab = Tab::upgrade(address, &[&host, &origin, &cookie]).expect("a tab");
    let mut hello = tab.ask("hello", json!({}));
    let view = tab.view(&hello["files"][0].take());
    let answer = tab.window(&view, json!({ "fraction": 0 }), 1, 9);
    assert_eq!(answer["records"].as_array().expect("records").len(), 2);
    // A message that cannot be read, with the text in it.
    tab.refused("secret-value", json!({ "secret-value": "secret-value" }));
    drop(tab);
    std::thread::sleep(Duration::from_millis(100));
    program.child.get_mut().kill().expect("it runs");
    let (_, _, log) = program.end();
    assert!(log.contains("Opened") && log.contains("GET"), "{log}");
    assert!(!log.contains("secret-value"), "{log}");
    assert!(!log.contains(&token), "{log}");
}

#[cfg(unix)]
#[test]
fn a_link_in_the_cache_is_named_once_in_the_terminal() {
    let place = Place::new();
    let home = place.path("home");
    let cache = place.data().join("cache");
    fs::create_dir_all(&home).expect("a folder");
    fs::create_dir_all(cache.join("index")).expect("a folder");
    for name in ["copies", "downloads"] {
        std::os::unix::fs::symlink(&home, cache.join(name)).expect("a link");
    }
    let program = Program::start(place, &["--port", "0"]);
    program.line();
    program.interrupt();
    let (code, _, errors) = program.end();
    assert_eq!(code, Some(0));
    let lines: Vec<&str> = errors.lines().collect();
    assert_eq!(lines.len(), 2, "{errors}");
    for (line, name, effect) in [
        (lines[0], "copies", &terminal::NO_COPIES),
        (lines[1], "downloads", &terminal::NO_DOWNLOADS),
    ] {
        let path = cache.join(name).display().to_string();
        assert!(line.starts_with(&path), "{line}");
        assert!(
            line.contains(terminal::A_LINK.as_str()) && line.contains(effect.as_str()),
            "{line}"
        );
    }

    // Without one there is nothing to say.
    let program = Program::start(Place::new(), &["--port", "0"]);
    program.line();
    program.interrupt();
    assert_eq!(program.end().2, "");
}

// ------------------------------------------------------------------ sessions

/// A path of a state as the user sees it.
fn shown(path: &Value) -> Value {
    json!(shown_path(Path::new(path.as_str().expect("a path"))))
}

#[test]
fn a_session_is_made_and_found_again() {
    let place = Place::new();
    let path = place.write("f.jsonl", "1\n2\n");
    let server = place.start(&["--session", "a", "f.jsonl"]);
    let (_tab, hello) = server.greeted_tab();
    let session = &hello["session"];
    assert_eq!(
        (&session["name"], open(&hello)),
        (&json!("a"), vec!["f.jsonl".to_owned()])
    );
    assert_eq!(session["view"]["active"], path);
    assert_eq!(
        (session.get("folder"), &session["missing"]),
        (None, &json!([]))
    );
    let id = session["id"].clone();

    // In any case of the letters, and with its first name.
    let place = server.stop();
    let server = place.start(&["--session", "A"]);
    let (_tab, hello) = server.greeted_tab();
    let session = &hello["session"];
    assert_eq!((&session["name"], &session["id"]), (&json!("a"), &id));
    assert_eq!(open(&hello), ["f.jsonl"]);
    let place = server.stop();

    // Another folder, which is made. A relative path counts from where bigjson starts.
    let server = place.start(&["--session-dir", "in/here", "--session", "a", "f.jsonl"]);
    let (_tab, hello) = server.greeted_tab();
    let folder = server.path("in/here");
    assert_ne!(hello["session"]["id"], id);
    assert_eq!(hello["session"]["folder"], shown_path(&folder));
    assert_eq!(all_in(&folder).len(), 1);
    // The project around it can be moved.
    let kept = state_in(&all_in(&folder)[0])["files"][0]["path"].clone();
    assert_eq!(shown(&kept), path);
    // Without a name it only says where they are.
    let server = server.stop().start(&["--session-dir", "new"]);
    assert!(server.path("new").is_dir());
    assert_eq!(server.greeted_tab().1.get("session"), None);
}

#[test]
fn files_are_added_once() {
    let place = Place::new();
    place.write("d/f.jsonl", "1\n");
    let args = ["--session", "a", "d/f.jsonl", "d/../d/f.jsonl"];
    #[cfg(unix)]
    let args = {
        std::os::unix::fs::symlink("d/f.jsonl", place.path("link.jsonl")).expect("a link");
        [&args[..], &["link.jsonl"]].concat()
    };
    let mut place = place;
    for _ in 0..2 {
        let server = place.start(&args);
        assert_eq!(open(&server.greeted_tab().1), ["f.jsonl"]);
        place = server.stop();
        assert_eq!(names_in(&state(&place)), ["f.jsonl"]);
    }
}

#[test]
fn sources_go_into_the_session() {
    let mut place = Place::new();
    for name in ["m/1.json", "m/2.json", "d/3.jsonl", "4.json"] {
        place.write(name, "[1]");
    }
    let manifest = place.write("m/list.json", "[\"1.json\", \"2.json\"]");
    let folder = shown_path(&place.path("d"));
    // The last one is not the last of the session the second time.
    for last in ["4.json", "m/1.json"] {
        let args = [
            "--session",
            "a",
            "--from-file",
            "m/list.json",
            "--from-dir",
            "d",
            last,
        ];
        let server = place.start(&args);
        let hello = server.greeted_tab().1;
        assert_eq!(open(&hello), ["1.json", "2.json", "3.jsonl", "4.json"]);
        let active = shown_path(&server.path(last));
        assert_eq!(hello["session"]["view"]["active"], active);
        place = server.stop();
        let state = state(&place);
        let origins: Vec<_> = (0..4)
            .map(|at| {
                let mut origin = state["files"][at]["origin"].clone();
                if let Some(path) = origin.get_mut("path") {
                    *path = shown(path);
                }
                origin
            })
            .collect();
        let named = json!({ "from": "manifest", "path": manifest });
        let wanted = [
            named.clone(),
            named,
            json!({ "from": "folder", "path": folder }),
            json!({ "from": "named" }),
        ];
        assert_eq!(origins, wanted);
    }

    let place = Place::new();
    for number in 0..151 {
        place.write(&format!("d/{number}.json"), "1");
    }
    let place = Arc::new(place);
    let args = ["--port", "0", "--session", "a", "--from-dir", "d"];
    let program = Program::start(Arc::clone(&place), &args);
    assert_eq!(program.end().0, Some(2));
    assert!(!place.folders().sessions.exists(), "a session was made");
    let program = Program::start(Arc::clone(&place), &[&args[..], &["--yes"]].concat());
    assert_eq!(open(&program.greeted_tab().1).len(), 151);
}

#[test]
fn a_file_that_does_not_open_is_missing() {
    let mut place = Place::new();
    for _ in 0..2 {
        // With only bad files the program goes on.
        let server = place.start(&["--session", "a", "none.json"]);
        let (mut tab, hello) = server.greeted_tab();
        let row = ("none.json".to_owned(), "not_found".to_owned());
        assert_eq!(missing(&hello["session"]), [row]);
        // The terminal says it once, and the page only in the list.
        assert_eq!(server.running().failures().len(), 1);
        tab.settle();
        assert!(!tab.names().contains(&"\"error\"".to_owned()));
        place = server.stop();
        assert_eq!(names_in(&state(&place)), ["none.json"]);
    }
    place.write("none.json", "[1]");
    let server = place.start(&["--session", "a"]);
    assert_eq!(open(&server.greeted_tab().1), ["none.json"]);
}

#[test]
fn the_kind_of_a_manifest_comes_back() {
    let place = Place::new();
    place.write("one.log", "{\"a\":1}\n");
    place.write("m.json", "[{\"path\": \"one.log\", \"as\": \"jsonl\"}]");
    let kind = |server: &Server| server.greeted_tab().1["files"][0]["kind"].clone();
    let server = place.start(&["--session", "a", "--from-file", "m.json"]);
    assert_eq!(kind(&server), "jsonl");
    let server = server.stop().start(&["--session", "a"]);
    assert_eq!(kind(&server), "jsonl");
    // What the user says now counts, also for a file that is in the session.
    let server = server
        .stop()
        .start(&["--session", "a", "--as", "json", "one.log"]);
    assert_eq!(kind(&server), "json");
    let server = server.stop().start(&["--session", "a"]);
    assert_eq!(kind(&server), "json");
}

#[test]
fn sessions_are_listed() {
    let place = Arc::new(Place::new());
    let list = || {
        let (code, out, errors) = Program::start(Arc::clone(&place), &["--sessions"]).end();
        assert_eq!((code, errors.as_str()), (Some(0), ""));
        out
    };
    assert!(list().starts_with(sessions::none_in("").as_str()));
    assert!(!place.folders().sessions.exists());

    let sessions = place.folders().sessions;
    let paths = [
        "/x/a\u{1b}[2J.json",
        "/x/\u{202e}b\u{61c}.json",
        "/x/c",
        "/x/d",
    ];
    let mut first = state_of("first", &paths);
    first["usedAt"] = 5.into();
    forge(&sessions, "first-12345678", &first);
    forge(
        &sessions,
        "second-12345678",
        &state_of("second", &["/x/e.json"]),
    );
    forge(
        &sessions,
        "broken-12345678",
        &json!({ "format": 1, "usedAt": 0 }),
    );
    let out = list();
    let lines: Vec<&str> = out.lines().collect();
    let names = "a\u{fffd}[2J.json, \u{fffd}b\u{fffd}.json, c, …";
    let start = format!("first  {} ({names})  ", sessions::file_count(4));
    assert!(lines[0].starts_with(&start), "{out}");
    let days_ago = sessions::days_ago(2);
    let days_ago = days_ago.as_str().trim_start_matches('2');
    assert!(lines[0].ends_with(days_ago), "{out}");
    let second = format!("second  {} (e.json)  ", sessions::file_count(1));
    assert!(lines[1].starts_with(&second), "{out}");
    assert!(lines[2].starts_with("broken-12345678  "), "{out}");
    let damaged = format!("  {}", sessions::WORD_DAMAGED);
    assert!(lines[2].ends_with(&damaged), "{out}");
    assert_eq!(lines.len(), 3);
}

#[test]
fn a_busy_session_ends_the_program() {
    let place = Place::new();
    let folder = shown_path(&place.path("s"));
    let args = ["--session-dir", &folder, "--session", "a b"];
    let server = place.start(&args);
    let (code, out, errors) = Program::start(Place::new(), &args).end();
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert_eq!(errors, sessions::open_elsewhere("a b").as_str());
    let (_, out, _) = Program::start(Place::new(), &["--session-dir", &folder, "--sessions"]).end();
    let elsewhere = format!("  {}", sessions::WORD_ELSEWHERE);
    assert!(out.ends_with(&elsewhere), "{out}");
    // Its end gives it back.
    let _place = server.stop();
    let program = Program::start(Place::new(), &[&["--port", "0"], &args[..]].concat());
    assert_eq!(program.greeted_tab().1["session"]["name"], "a b");
}

#[test]
fn a_session_that_cannot_be_read_ends_the_program() {
    let place = Arc::new(Place::new());
    let sessions = place.folders().sessions;
    let mut newer = state_of("new", &[]);
    newer["format"] = 2.into();
    forge(&sessions, "new-12345678", &newer);
    let program = Program::start(Arc::clone(&place), &["--session", "new"]);
    let (code, _, errors) = program.end();
    assert_eq!(code, Some(1));
    let newer = sessions::NEWER_VERSION.as_str();
    assert!(errors.contains(newer), "{errors}");
    // A folder that cannot be one.
    let file = place.write("file", "");
    let program = Program::start(Arc::clone(&place), &["--session-dir", &file]);
    let (code, _, errors) = program.end();
    assert_eq!(code, Some(1));
    // The folder, and what the system says about it, stand in two places of the message.
    let around = sessions::folder_unusable("#", "#");
    let part = around.as_str().split('#').nth(1).expect("a part");
    assert!(errors.contains(part.trim_end_matches(": ")), "{errors}");
}

#[test]
fn the_last_of_several_with_one_name_is_opened() {
    let place = Place::new();
    let sessions = place.folders().sessions;
    for (id, used_at) in [("a-11111111", 5), ("a-22222222", 7), ("a-33333333", 6)] {
        let mut state = state_of("a", &[]);
        state["usedAt"] = used_at.into();
        forge(&sessions, id, &state);
    }
    let server = place.start(&["--session", "a"]);
    assert_eq!(server.greeted_tab().1["session"]["id"], "a-22222222");
    let said = &server.running().failures()[0].message();
    assert!(said.starts_with("3 sessions have the name a."), "{said}");
}

#[test]
fn a_name_that_is_not_allowed() {
    let place = Arc::new(Place::new());
    let (code, _, errors) = Program::start(Arc::clone(&place), &["--session", "a/b"]).end();
    assert_eq!(code, Some(2));
    let wrong = sessions::name_length(64);
    assert!(errors.contains(wrong.as_str()), "{errors}");
    assert!(!place.data().exists());
}

#[test]
fn without_the_option_nothing_is_made() {
    let place = Place::new();
    let path = place.write("a.jsonl", "1\n");
    let server = place.start(&[]);
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.ask("prefs.set", json!({ "key": "historyUse", "value": "a" }));
    tab.ask("file.close", json!({ "file": file["id"] }));
    let place = server.stop();
    assert!(!place.folders().sessions.exists());
    assert!(!place.data().join("key").exists());
}

#[test]
fn the_cache_options_leave_sessions_alone() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(200_000));
    let server = place.start(&["--session", "a", "--no-cache", "a.jsonl"]);
    indexed(&server);
    let place = Arc::new(server.stop());
    // Alone, it ends the program. With a session, it does not.
    let (code, _, errors) = Program::start(Arc::clone(&place), &["--clear-cache"]).end();
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    let args = ["--port", "0", "--clear-cache", "--session", "a"];
    let program = Program::start(Arc::clone(&place), &args);
    assert_eq!(open(&program.greeted_tab().1), ["a.jsonl"]);
    drop(program);
    let place = Arc::into_inner(place).expect("nobody else has it");
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let _open = OpenAtEnd(gate);
    let server = place.start_with(&["--no-cache", "--clear-cache", "--session", "a"], hooks);
    assert_eq!(server.greeted_tab().1["files"][0]["records"], 200_000);
    assert!(is_empty(&server.place.folders().index));
}

// ------------------------------------------- standard input in a session

/// The names of what lies in the folder of copies of a session, with `copy` for the 32
/// digits.
fn copies(session: &Path) -> Vec<String> {
    let entries = fs::read_dir(session.join("copies")).into_iter().flatten();
    let names = entries.flatten().map(|entry| entry.file_name());
    let mut names: Vec<_> = names
        .map(|name| name.into_string().expect("text"))
        .map(|name| match name.split_once('.') {
            Some((_, end)) => format!("copy.{end}"),
            None => "copy".to_owned(),
        })
        .collect();
    names.sort();
    names
}

/// The one open file, which can come after the page.
fn piped(tab: &mut Tab, hello: &Value) -> Value {
    let is_input = |file: &&Value| file["name"] == copies::STDIN_NAME.as_str();
    let files = hello["files"].as_array().expect("a list");
    if let Some(file) = files.iter().find(is_input) {
        return file.clone();
    }
    let updated = tab.next_that("the file", |message| {
        let files = message["files"].as_array();
        files.is_some_and(|files| {
            files
                .iter()
                .any(|file| file["name"] == copies::STDIN_NAME.as_str())
        })
    });
    let files = updated["files"].as_array().expect("a list");
    files.iter().find(is_input).expect("it is there").clone()
}

/// Ends the program as a kill does, once its state on the disk `is_right`.
fn end_when(program: Program, is_right: impl Fn(&Value) -> bool) {
    let folder = only(&program.place);
    wait_until("the state on the disk", || is_right(&state_in(&folder)));
    drop(program);
}

#[test]
fn a_pipe_goes_into_the_session() {
    for (input, args, kind, records) in [
        (numbered_lines(200_000), &[][..], "jsonl", 200_000),
        ("Starting server\n{\"a\":1}\n".to_owned(), &[], "jsonl", 2),
        ("{\"a\":1}".to_owned(), &["--as", "jsonl"], "jsonl", 1),
        ("[1,2,3]".to_owned(), &[], "json", 3),
    ] {
        let place = Arc::new(Place::new());
        let all = [&["--port", "0", "--session", "a", "--from-pipe"], args].concat();
        let program = Program::fed(Arc::clone(&place), &all, input.as_bytes());
        let (mut tab, hello) = program.greeted_tab();
        let file = piped(&mut tab, &hello);
        assert_eq!(file["kind"], kind);
        // All of it is here, and indexed.
        hello_that(&mut tab, "the end of the input", |hello| {
            let file = &hello["files"][0];
            file["input"] == "ended" && file["records"] == records
        });
        let folder = only(&place);
        assert_eq!(copies(&folder), ["copy", "copy.name"]);
        assert!(is_empty(&place.folders().copies));
        end_when(program, |state| state["files"][0]["copy"].is_string());
        assert_eq!(copies(&folder), ["copy", "copy.name"]);
        let state = state_in(&folder);
        assert_eq!(state["files"][0]["origin"]["from"], "pipe");
        assert_eq!(state["files"][0]["kind"], kind);

        let place = Arc::into_inner(place).expect("nobody else has it");
        let server = place.start(&["--session", "a"]);
        let hello = indexed(&server);
        let file = &hello["files"][0];
        assert_eq!(
            (&file["name"], &file["input"]),
            (&json!(copies::STDIN_NAME.as_str()), &json!("ended"))
        );
        assert_eq!(
            (&file["kind"], &file["records"]),
            (&json!(kind), &json!(records))
        );
        // Two ends leave it, too.
        let place = server.stop();
        assert_eq!(copies(&only(&place)), ["copy", "copy.name"]);
    }
}

/// Ctrl+C while the data still comes: what has arrived stays.
#[cfg(unix)]
#[test]
fn a_pipe_that_is_cut_off_stays_in_the_session() {
    let place = Arc::new(Place::new());
    let args = ["--port", "0", "--session", "a", "--from-pipe"];
    let (program, mut input) = Program::piped(Arc::clone(&place), &args);
    input.write_all(b"one\ntwo\n").expect("somebody reads");
    let (mut tab, hello) = program.greeted_tab();
    assert_eq!(piped(&mut tab, &hello)["input"], "arriving");
    program.interrupt();
    assert_eq!(program.end().0, Some(0));
    assert_eq!(copies(&only(&place)), ["copy", "copy.name"]);
    let place = Arc::into_inner(place).expect("nobody else has it");
    let hello = indexed(&place.start(&["--session", "a"]));
    assert_eq!(
        (&hello["files"][0]["records"], &hello["files"][0]["input"]),
        (&json!(2), &json!("ended"))
    );
}

#[test]
fn two_pipes_in_one_session() {
    let place = Arc::new(Place::new());
    let args = ["--port", "0", "--session", "a", "--from-pipe"];
    let program = Program::fed(Arc::clone(&place), &args, b"1\n2\n");
    let (mut tab, hello) = program.greeted_tab();
    piped(&mut tab, &hello);
    end_when(program, |state| state["files"][0].is_object());

    let (program, mut input) = Program::piped(Arc::clone(&place), &args);
    input.write_all(b"3\n4\n").expect("somebody reads");
    let mut tab = tab_at(&program.line());
    let hello = hello_that(&mut tab, "the second file", |hello| {
        hello["files"][1].is_object()
    });
    let files = &hello["files"];
    assert_eq!(
        (&files[0]["input"], &files[1]["input"]),
        (&json!("ended"), &json!("arriving"))
    );
    let folder = only(&place);
    assert_eq!(copies(&folder).len(), 4);
    tab.ask("file.close", json!({ "file": files[0]["id"] }));
    // The copy goes first, and then the file with its name.
    wait_until("the end of the first copy and of its name", || {
        copies(&folder) == ["copy", "copy.name"]
    });
    assert!(Path::new(files[1]["path"].as_str().expect("a path")).exists());
    assert_eq!(names_in(&state_in(&folder)), ["copy"]);
    // The one that is read goes in the same way.
    tab.ask("file.close", json!({ "file": files[1]["id"] }));
    wait_until("the end of the copy", || copies(&folder).is_empty());
}

#[test]
fn a_copy_in_a_session_has_no_lock_file() {
    for (session, wanted) in [
        (&["--session", "a"][..], &["copy", "copy.name"][..]),
        (&[], &["copy", "copy.lock", "copy.name"]),
    ] {
        let args = [&["--port", "0", "--from-pipe"], session].concat();
        let (program, mut input) = Program::piped(Place::new(), &args);
        input.write_all(b"one\ntwo\n").expect("somebody reads");
        let (mut tab, hello) = program.greeted_tab();
        assert_eq!(piped(&mut tab, &hello)["input"], "arriving");
        let folder = if session.is_empty() {
            program.place.data().join("cache")
        } else {
            only(&program.place)
        };
        assert_eq!(copies(&folder), wanted);
    }
}

#[test]
fn copies_that_nobody_names_go() {
    // A document that is cut off, and input that is no text.
    #[cfg(unix)]
    {
        let place = Arc::new(Place::new());
        let args = ["--port", "0", "--session", "a", "--from-pipe"];
        let (program, mut input) = Program::piped(Arc::clone(&place), &args);
        input.write_all(b"{\n\"a\": [1,\n").expect("somebody reads");
        let (_tab, hello) = program.greeted_tab();
        assert_eq!(hello["files"], json!([]));
        assert_eq!(copies(&only(&place)), ["copy", "copy.name"]);
        program.interrupt();
        assert_eq!(program.end().0, Some(0));
        assert_eq!(copies(&only(&place)), [""; 0]);
    }
    let args = ["--port", "0", "--session", "b", "--from-pipe"];
    let program = Program::fed(Place::new(), &args, b"\xff\xfe{\0}\0");
    let (mut tab, _) = program.greeted_tab();
    // Without another file, the program goes on.
    assert_eq!(tab.event("error")["code"], "encoding");
    assert_eq!(copies(&only(&program.place)), [""; 0]);
    drop(program);

    // What a crash has left.
    let place = Place::new();
    let mut state = state_of("a", &["/x"]);
    let named = "0123456789abcdef0123456789abcdef.jsonl";
    let file = &mut state["files"][0];
    file.as_object_mut().expect("an object").remove("path");
    file["copy"] = named.into();
    file["origin"]["from"] = "dropped".into();
    let sessions = place.folders().sessions;
    forge(&sessions, "a-12345678", &state);
    let copies = sessions.join("a-12345678/copies");
    fs::create_dir(&copies).expect("a folder");
    let other = "f".repeat(32);
    for name in [
        named.to_owned(),
        format!("{named}.name"),
        format!("{named}.lock"),
        other.clone(),
        format!("{other}.name"),
    ] {
        fs::write(copies.join(name), "1\n").expect("a file");
    }
    let outside = place.write("outside.json", "1");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, copies.join("link")).expect("a link");
    let server = place.start(&["--session", "a"]);
    let mut left: Vec<_> = fs::read_dir(&copies)
        .expect("the folder")
        .map(|entry| entry.expect("an entry").file_name().into_string())
        .collect::<Result<_, _>>()
        .expect("text");
    left.sort();
    assert_eq!(left, [named.to_owned(), format!("{named}.name")]);
    assert!(Path::new(&outside).exists(), "a link was followed");
    drop(server);
}

#[test]
fn no_free_port_names_the_first_and_the_last() {
    let sentence = terminal::no_free_port(u64::from(FIRST_PORT), u64::from(LAST_PORT));
    assert_eq!(StartError::NoFreePort.to_string(), sentence.as_str());
}
