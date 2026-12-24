//! How the server and the program start and end (design spec, sections 12 and
//! 13).

mod support;

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use bigjson::browse::shown_path;
use bigjson::server::testing::Hooks;
use bigjson_core::limits::{FIRST_PORT, LAST_PORT};
use serde_json::json;
use support::PATIENCE;
use support::http::send;
use support::server::Place;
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

/// The program itself, with a folder of its own. It is ended when it is
/// dropped.
struct Program {
    child: Child,
    out: Option<Receiver<String>>,
    errors: Option<ChildStderr>,
    _place: Place,
}

impl Program {
    fn start(place: Place, args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bigjson"))
            .args(["--no-open"])
            .args(args)
            .env("BIGJSON_DATA_DIR", place.data())
            .current_dir(place.folders().start)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the program starts");
        let out = BufReader::new(child.stdout.take().expect("it is piped"));
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = sender.send(line);
            }
        });
        Self {
            errors: child.stderr.take(),
            child,
            out: Some(receiver),
            _place: place,
        }
    }

    /// The next line that it prints.
    fn line(&self) -> String {
        let out = self.out.as_ref().expect("it was not read to its end");
        out.recv_timeout(PATIENCE).expect("a line in time")
    }

    /// Waits for its end: the code, and the rest of what it printed.
    fn end(mut self) -> (Option<i32>, String, String) {
        let until = Instant::now() + PATIENCE;
        let code = loop {
            if let Some(status) = self.child.try_wait().expect("it can be asked") {
                break status.code();
            }
            assert!(Instant::now() < until, "the program does not end");
            std::thread::sleep(Duration::from_millis(5));
        };
        let out = self.out.take().expect("it was not read to its end");
        let mut errors = String::new();
        let mut stream = self.errors.take().expect("it was not read");
        stream.read_to_string(&mut errors).expect("text");
        let out: Vec<String> = out.iter().collect();
        (code, out.join("\n"), errors)
    }

    #[cfg(unix)]
    fn interrupt(&self) {
        let id = self.child.id().to_string();
        let sent = Command::new("kill").args(["-INT", &id]).status();
        // It fails when the program has ended.
        sent.expect("kill is there");
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        // It fails when the program has ended.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `http://127.0.0.1:4190/?t=…` as an address and a token.
fn read_link(link: &str) -> (SocketAddr, String) {
    let rest = link.strip_prefix("http://").expect("a link");
    let (address, token) = rest.split_once("/?t=").expect("a token");
    (address.parse().expect("an address"), token.to_owned())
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
    assert!(failures[0].message.contains("none.json"));

    let (mut first, hello) = server.greeted_tab();
    let files = hello["files"].as_array().expect("a list");
    assert_eq!((files.len(), &files[0]["name"]), (1, &json!("a.json")));
    let error = first.event("error");
    assert_eq!(
        (&error["code"], &error["message"]),
        (&json!("not_found"), &json!(failures[0].message))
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
    program.child.kill().expect("it runs");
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
        errors.contains("None of the files can be opened."),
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
    program.child.kill().expect("it runs");
    let (_, out, errors) = program.end();
    assert_eq!(out, "", "there is one link for each address");
    assert!(
        errors.starts_with("Warning: anyone on the network"),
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
    program.child.kill().expect("it runs");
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
        (lines[0], "copies", "dropped files cannot be copied"),
        (lines[1], "downloads", "exports cannot be downloaded"),
    ] {
        let path = cache.join(name).display().to_string();
        assert!(line.starts_with(&path), "{line}");
        assert!(
            line.contains("is a link") && line.contains(effect),
            "{line}"
        );
    }

    // Without one there is nothing to say.
    let program = Program::start(Place::new(), &["--port", "0"]);
    program.line();
    program.interrupt();
    assert_eq!(program.end().2, "");
}
