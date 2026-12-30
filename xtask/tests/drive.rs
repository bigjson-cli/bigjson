//! The driver of the program: `src/drive.rs`.
//!
//! The tests with [`program`] start `target/release/bigjson` and are skipped when it is not
//! built, unless `BIGJSON_REQUIRE_PROGRAM` is set. The others have a small script in its
//! place, and are the server themselves.
#![cfg(unix)] // the scripts, and a program that is asked to end

// `xtask` has no library. The file has the first `allow` itself until `measure` uses all of
// it, and clippy does not want it twice.
#[allow(
    dead_code,
    clippy::duplicated_attributes,
    reason = "a part is enough here"
)]
#[path = "../src/drive.rs"]
mod drive;
#[allow(dead_code, reason = "a part is enough here")]
#[path = "../src/generate/random.rs"]
mod random;
mod generate {
    pub(crate) use super::random;
}
#[allow(dead_code, reason = "a part is enough here")]
#[path = "../src/measure/page.rs"]
mod page;

use std::cell::Cell;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use drive::{Driven, Failed};
use page::Page;
use serde_json::{Value, json};

/// How long a test waits for one thing. Reached only when something is wrong.
const PATIENCE: Duration = Duration::from_secs(60);

/// How long a whole test may take.
const TEST_TIME_MAX: Duration = Duration::from_secs(270);

const EXPECTED_END: &str = "the program has ended";

// ------------------------------------------------------------------- the stage

/// A folder, and in it a script that is started as the program.
struct Stage {
    folder: tempfile::TempDir,
}

impl Stage {
    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn start(&self) -> Result<Driven, Failed> {
        self.start_with(&[])
    }

    fn start_with(&self, args: &[&OsStr]) -> Result<Driven, Failed> {
        Driven::start_script(&self.path("program"), args, &self.path("data"))
    }

    /// The process that the script has become.
    fn pid(&self) -> String {
        let pid = fs::read_to_string(self.path("pid")).expect("the script has begun");
        pid.trim().to_owned()
    }

    fn is_running(&self) -> bool {
        self.signal("0")
    }

    /// `false` when there is no such process.
    fn signal(&self, signal: &str) -> bool {
        let sent = Command::new("sh")
            .args(["-c", r#"kill -s "$1" "$2" 2>/dev/null"#, "sh"])
            .args([signal, &self.pid()])
            .status();
        sent.unwrap().success()
    }
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_str().unwrap().replace('\'', r"'\''"))
}

/// Runs a test with a script of these lines as the program. A test that does not end
/// fails, and the program is ended then.
fn with_script(lines: &str, test: impl FnOnce(&Stage) + Send + 'static) {
    let folder = tempfile::tempdir().unwrap();
    let stage = Stage { folder };
    let pid = quoted(&stage.path("pid"));
    let script = format!("#!/bin/sh\necho $$ > {pid}\n{lines}\n");
    // Another process writes it: a file that is open for writing cannot be started, and a
    // program that another test starts at this moment would get hold of it.
    let written = Command::new("sh")
        .args(["-c", r#"printf %s "$1" > "$2" && chmod +x "$2""#, "sh"])
        .arg(script)
        .arg(stage.path("program"))
        .status();
    assert!(written.unwrap().success());

    let (sender, ended) = channel();
    let shared = Arc::new(stage);
    let stage = Arc::clone(&shared);
    let run = thread::spawn(move || {
        test(&stage);
        let _ = sender.send(());
    });
    if let Err(RecvTimeoutError::Timeout) = ended.recv_timeout(TEST_TIME_MAX) {
        shared.signal("KILL");
        panic!("the test does not end");
    }
    if let Err(panic) = run.join() {
        std::panic::resume_unwind(panic);
    }
}

fn release_program() -> PathBuf {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
    target.join("release").join("bigjson")
}

/// Runs a test with the real program, or says that it is skipped.
fn with_program(test: impl FnOnce(&Stage) + Send + 'static) {
    let program = release_program();
    if program.is_file() {
        return with_script(&format!("exec {} \"$@\"", quoted(&program)), test);
    }
    let how = "cargo build --release -p bigjson";
    assert!(
        std::env::var_os("BIGJSON_REQUIRE_PROGRAM").is_none(),
        "there is no program: {how}"
    );
    skip(&format!("there is no program ({how})"));
}

/// Not with `eprintln!`: what that prints is hidden when a test passes.
fn skip(why: &str) {
    let _ = writeln!(io::stderr(), "skipped: {why}");
}

/// The words of the failure.
fn refused<T>(result: Result<T, Failed>) -> String {
    match result {
        Ok(_) => panic!("it did not fail"),
        Err(Failed(why)) => why,
    }
}

fn is_event(name: &str) -> impl Fn(&Value) -> bool {
    move |message| message["ev"] == name
}

fn open(driven: &mut Driven, path: &Path) -> Value {
    let answer = driven.ask("file.open", json!({ "path": path }));
    answer.unwrap()["file"].take()
}

/// Opens a view on all records, or on those of a filter.
fn view(driven: &mut Driven, file: &Value, filter: Option<&str>) -> Value {
    let spec = filter.map(|text| json!({ "mode": "filter", "text": text }));
    let fields = json!({ "file": file["id"], "container": [], "spec": spec });
    driven.ask("view.open", fields).unwrap()["view"].take()
}

fn a_thousand_lines(stage: &Stage) -> PathBuf {
    let lines: String = (0..1_000).map(|n| format!("{{\"n\":{n}}}\n")).collect();
    stage.write("lines.jsonl", &lines)
}

// ------------------------------------------------------------ the real program

#[test]
fn a_file_is_opened_and_read() {
    with_program(|stage| {
        let path = a_thousand_lines(stage);
        let mut driven = stage.start().unwrap();
        let hello = |message: &Value| message["re"] == 1;
        let hello = driven.after(0, "hello", PATIENCE, hello).unwrap();
        assert_eq!(hello["files"], json!([]), "{hello}");

        let file = open(&mut driven, &path);
        let view = view(&mut driven, &file, None);
        let fields = json!({
            "view": view["id"], "from": { "fraction": 0.0 }, "dir": 1, "count": 200, "inclusive": true,
        });
        let window = driven.ask("view.window", fields).unwrap();
        let records = window["records"].as_array().unwrap();
        assert_eq!(records.len(), 200);
        assert!(driven.stop().unwrap().success());
        // What it keeps is in the folder that it was given.
        assert!(stage.path("data").is_dir());
    });
}

#[test]
fn arguments_are_passed_on() {
    with_program(|stage| {
        let path = a_thousand_lines(stage);
        let args = ["--session", "mine"].map(OsStr::new);
        let args = [args[0], args[1], path.as_os_str()];
        let mut driven = stage.start_with(&args).unwrap();
        let hello = |message: &Value| message["re"] == 1;
        let hello = driven.after(0, "hello", PATIENCE, hello).unwrap();
        assert_eq!(hello["session"]["name"], "mine");
        assert_eq!(hello["files"][0]["name"], "lines.jsonl");
    });
}

#[test]
fn events_come_after_hello() {
    with_program(|stage| {
        let path = a_thousand_lines(stage);
        let mut driven = stage.start().unwrap();
        let mark = driven.mark();
        let file = open(&mut driven, &path);
        let id = file["id"].clone();
        let is_done = move |message: &Value| {
            message["ev"] == "index.progress" && message["file"] == id && message["done"] == true
        };
        let done = driven.after(mark, "index.progress with done", PATIENCE, &is_done);
        let done = done.unwrap();
        assert_eq!(done["records"], 1_000);
        // It has come now, and is found again from the same mark.
        assert!(driven.mark() > mark);
        let again = driven.after(mark, "the same", Duration::ZERO, &is_done);
        assert_eq!(again.unwrap(), done);
        // Behind it there is none.
        let end = driven.mark();
        refused(driven.after(end, "a second one", Duration::ZERO, &is_done));
    });
}

#[test]
fn a_refusal_is_told_with_its_words() {
    with_program(|stage| {
        let mut driven = stage.start().unwrap();
        let mark = driven.mark();
        let fields = json!({ "path": stage.path("nothing.jsonl") });
        let words = refused(driven.ask("file.open", fields));
        // The message itself has them.
        let error = driven.after(mark, "the error", PATIENCE, is_event("error"));
        assert_eq!(error.unwrap()["message"], words.as_str());
        assert!(words.contains("nothing.jsonl"), "{words}");
        // The next request is answered as if nothing had been.
        open(&mut driven, &a_thousand_lines(stage));
    });
}

#[test]
fn a_wait_ends() {
    with_program(|stage| {
        let mut driven = stage.start().unwrap();
        let begun = Instant::now();
        let patience = Duration::from_millis(100);
        let words = refused(driven.after(0, "an event of nobody", patience, |_| false));
        assert!(begun.elapsed() >= patience);
        assert!(words.contains("an event of nobody"), "{words}");
        assert!(!words.contains(EXPECTED_END), "{words}");
    });
}

#[test]
fn a_program_that_ends_ends_the_wait() {
    with_program(|stage| {
        let mut driven = stage.start().unwrap();
        // The first message that is looked at ends the program, so it is waited for then.
        let is_first = Cell::new(true);
        let kill = |_: &Value| {
            if is_first.replace(false) {
                assert!(stage.signal("KILL"));
            }
            false
        };
        let words = refused(driven.after(0, "a sign", TEST_TIME_MAX * 2, kill));
        assert!(words.contains(EXPECTED_END), "{words}");
        assert!(words.contains("a sign"), "{words}");
        // And so does every further request.
        refused(driven.ask("fs.recent", json!({})));
    });
}

#[test]
#[cfg(target_os = "linux")]
fn the_peak_can_be_forgotten() {
    const LONG: usize = 40 << 20;
    with_program(|stage| {
        // So long that the program gives the memory back when it has read the record.
        let record = format!(
            "{{\"level\":\"error\",\"text\":\"{}\"}}\n",
            "x".repeat(LONG)
        );
        let path = stage.write("long.jsonl", &record);
        let mut driven = stage.start().unwrap();
        let file = open(&mut driven, &path);
        let mark = driven.mark();
        view(&mut driven, &file, Some(r#"level == "error""#));
        let is_counted = |message: &Value| message["ev"] == "view.count" && message["done"] == true;
        let count = driven.after(mark, "the count", PATIENCE, is_counted);
        assert_eq!(count.unwrap()["matched"], 1);

        let first = driven.memory().unwrap();
        assert!(first.peak >= LONG as u64, "{first:?}");
        assert!(first.own > 0, "{first:?}");
        // The profile may still have the record in its hands, and take a little more: a peak
        // above the first one is wrong only when it stays.
        let until = Instant::now() + PATIENCE;
        loop {
            assert!(driven.forget_peak());
            let second = driven.memory().unwrap();
            if second.peak < first.peak - LONG as u64 / 2 {
                break;
            }
            assert!(Instant::now() < until, "still {second:?} after {first:?}");
            thread::sleep(Duration::from_millis(5));
        }
    });
}

#[test]
#[cfg(target_os = "linux")]
fn a_peak_that_is_not_forgotten_is_told() {
    with_program(|stage| {
        let driven = stage.start().unwrap();
        assert!(driven.forget_peak());
        assert!(stage.signal("KILL"));
        let until = Instant::now() + PATIENCE;
        while driven.memory().is_some() {
            assert!(Instant::now() < until, "it does not end");
            thread::sleep(Duration::from_millis(2));
        }
        assert!(!driven.forget_peak());
    });
}

#[test]
fn the_program_itself_is_started() {
    with_program(|stage| {
        // Also through a link to it.
        let link = stage.path("link");
        std::os::unix::fs::symlink(release_program(), &link).unwrap();
        for program in [release_program(), link] {
            let driven = Driven::start(&program, &[], &stage.path("data")).unwrap();
            assert!(driven.stop().unwrap().success());
        }
    });
}

/// Its memory would be measured, and the program would go on without it.
#[test]
#[cfg(target_os = "linux")]
fn a_script_around_it_is_refused() {
    with_script("exec sleep 600", |stage| {
        let program = stage.path("program");
        let refused = Driven::start(&program, &[], &stage.path("data"));
        let Err(Failed(why)) = refused else {
            panic!("it was started");
        };
        assert!(why.contains("something that starts it: /"), "{why}");
        // It says what runs in its place, and leaves nothing behind.
        assert!(why.ends_with(" runs"), "{why}");
        assert!(!stage.is_running());
    });
}

/// It ends before the last look, and what it has started goes on.
#[test]
#[cfg(target_os = "linux")]
fn a_script_that_ends_is_refused() {
    // The file names what stays, so that it can be ended here. The script lives long enough to
    // be seen once.
    let lines = r#"sleep 600 & echo $! > "${0%/*}/pid"; sleep 0.3"#;
    with_script(lines, |stage| {
        let program = stage.path("program");
        let refused = Driven::start(&program, &[], &stage.path("data"));
        // Before anything here can fail: nothing is left behind.
        assert!(stage.signal("KILL"), "it was not running");
        let Err(Failed(why)) = refused else {
            panic!("it was started");
        };
        assert!(why.contains("something that starts it: /"), "{why}");
    });
}

#[test]
fn nothing_stays_behind() {
    with_program(|stage| {
        let driven = stage.start().unwrap();
        assert!(stage.is_running());
        drop(driven);
        assert!(!stage.is_running());

        let driven = stage.start().unwrap();
        assert!(stage.is_running());
        driven.kill();
        assert!(!stage.is_running());
    });
}

#[test]
fn a_program_that_is_asked_to_ends() {
    with_program(|stage| {
        // It ends well, which one that was killed does not.
        let status = stage.start().unwrap().stop().unwrap();
        assert_eq!(status.code(), Some(0));
        assert!(!stage.is_running());

        // One that has ended already says how.
        let driven = stage.start().unwrap();
        assert!(stage.signal("KILL"));
        assert_eq!(driven.stop().unwrap().code(), None);
    });
}

// ----------------------------------------------------------- a server of the test

const TEXT: u8 = 1;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// What a script does that has printed the link to `listener`: it goes on until it is ended.
fn link_to(listener: &TcpListener) -> String {
    let address = listener.local_addr().unwrap();
    format!("echo 'http://{address}/?t=secret'\nexec sleep 600")
}

/// The next connection, and the lines of what it asks for.
fn request(listener: &TcpListener) -> (TcpStream, Vec<String>) {
    let (mut stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap();
    (stream, head.trim_end().lines().map(str::to_owned).collect())
}

/// Answers the link and the upgrade as bigjson does, then `hello`.
fn greet(listener: &TcpListener) -> TcpStream {
    let address = listener.local_addr().unwrap();
    let host = format!("Host: {address}");
    let (mut page, head) = request(listener);
    assert_eq!(head[0], "GET /?t=secret HTTP/1.1");
    assert!(head.contains(&host), "{head:?}");
    // Another name than that of bigjson: it is taken as it is given.
    let answer = "HTTP/1.1 200 OK\r\nset-cookie: a_1=b; Path=/; HttpOnly\r\n\
                  content-length: 4\r\n\r\npage";
    page.write_all(answer.as_bytes()).unwrap();

    let (mut stream, head) = request(listener);
    assert_eq!(head[0], "GET /ws HTTP/1.1");
    let origin = format!("Origin: http://{address}");
    for line in [&host, &origin, "Cookie: a_1=b"] {
        assert!(head.iter().any(|other| other == line), "{head:?}");
    }
    let answer = "HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\n\r\n";
    stream.write_all(answer.as_bytes()).unwrap();
    let hello = message(&mut stream);
    assert_eq!(hello, json!({ "id": 1, "op": "hello" }));
    say(&mut stream, &json!({ "re": 1 }));
    stream
}

fn message(stream: &mut TcpStream) -> Value {
    let (kind, bytes) = frame(stream);
    assert_eq!(kind, TEXT);
    serde_json::from_slice(&bytes).unwrap()
}

/// A frame of the driver, which has to be masked, and its length written the shortest way.
fn frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
    let mut read = |count: usize| {
        let mut bytes = vec![0; count];
        stream.read_exact(&mut bytes).unwrap();
        bytes
    };
    let head = read(2);
    assert_eq!(head[0] & 0xf0, 0x80, "a whole message");
    assert_eq!(head[1] & 0x80, 0x80, "it is masked");
    let length = match head[1] & 0x7f {
        126 => {
            let length = usize::from(u16::from_be_bytes(read(2).try_into().unwrap()));
            assert!(length > 125);
            length
        }
        127 => {
            let length = u64::from_be_bytes(read(8).try_into().unwrap());
            assert!(length > 0xffff);
            usize::try_from(length).unwrap()
        }
        length => usize::from(length),
    };
    let mask = read(4);
    let mut bytes = read(length);
    for (byte, mask) in bytes.iter_mut().zip(mask.iter().cycle()) {
        *byte ^= mask;
    }
    (head[0] & 0x0f, bytes)
}

fn say(stream: &mut TcpStream, message: &Value) {
    say_frame(stream, TEXT, message.to_string().as_bytes());
}

fn say_frame(stream: &mut TcpStream, kind: u8, bytes: &[u8]) {
    let mut frame = vec![0x80 | kind];
    if let Ok(length @ 0..126) = u8::try_from(bytes.len()) {
        frame.push(length);
    } else if let Ok(length) = u16::try_from(bytes.len()) {
        frame.push(126);
        frame.extend(length.to_be_bytes());
    } else {
        frame.push(127);
        frame.extend((bytes.len() as u64).to_be_bytes());
    }
    frame.extend(bytes);
    stream.write_all(&frame).unwrap();
}

/// Runs a test with a server that does `play` once it has said hello.
fn with_server(
    play: impl FnOnce(TcpStream) + Send + 'static,
    test: impl FnOnce(&Stage) + Send + 'static,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let script = link_to(&listener);
    // If this panics, the connection ends and the driver fails.
    thread::spawn(move || play(greet(&listener)));
    with_script(&script, test);
}

/// Before each answer comes the same event.
fn tick_and_answer(mut stream: TcpStream) {
    for id in 2..=3 {
        assert_eq!(message(&mut stream)["id"], id);
        say(&mut stream, &json!({ "ev": "tick" }));
        say(&mut stream, &json!({ "re": id }));
    }
    let _ = stream.read(&mut [0]);
}

#[test]
fn a_ping_is_answered() {
    let play = |mut stream: TcpStream| {
        say_frame(&mut stream, PING, b"are you there");
        assert_eq!(frame(&mut stream), (PONG, b"are you there".to_vec()));
        say(&mut stream, &json!({ "ev": "answered" }));
        let _ = stream.read(&mut [0]);
    };
    with_server(play, |stage| {
        let mut driven = stage.start().unwrap();
        let answered = driven.after(0, "answered", PATIENCE, is_event("answered"));
        answered.unwrap();
        // A ping is no message.
        assert_eq!(driven.mark(), 2);
    });
}

#[test]
fn a_long_message_is_read() {
    // The length of a frame is written in three ways: up to 125, up to 65,535, and above.
    let lengths = || (90..=130).chain(65_490..=65_540).chain([3_000_000]);
    let play = move |mut stream: TcpStream| {
        for _ in lengths() {
            let mut said = message(&mut stream);
            said["re"] = said["id"].take();
            say(&mut stream, &said);
        }
        let _ = stream.read(&mut [0]);
    };
    with_server(play, move |stage| {
        let mut driven = stage.start().unwrap();
        for length in lengths() {
            let text = "x".repeat(length);
            let answer = driven.ask("echo", json!({ "text": text })).unwrap();
            assert!(answer["text"] == text, "{length}");
        }
    });
}

#[test]
fn only_the_answer_answers() {
    let play = |mut stream: TcpStream| {
        message(&mut stream);
        // An event that goes with the request, and an error of something else.
        say(&mut stream, &json!({ "ev": "view.records", "re": 2 }));
        say(&mut stream, &json!({ "ev": "error", "message": "no" }));
        say(&mut stream, &json!({ "re": 1, "late": true }));
        say(&mut stream, &json!({ "re": 2, "records": [] }));
        let _ = stream.read(&mut [0]);
    };
    with_server(play, |stage| {
        let mut driven = stage.start().unwrap();
        let answer = driven.ask("view.window", json!({})).unwrap();
        assert_eq!(answer, json!({ "re": 2, "records": [] }));
    });
}

#[test]
fn a_message_that_is_sent_is_not_waited_for() {
    let play = |mut stream: TcpStream| {
        let said = [message(&mut stream), message(&mut stream)];
        for message in said {
            say(&mut stream, &json!({ "ev": "got", "it": message }));
        }
        let _ = stream.read(&mut [0]);
    };
    with_server(play, |stage| {
        let mut driven = stage.start().unwrap();
        assert_eq!(driven.send("cancel", json!({ "target": 7 })).unwrap(), 2);
        assert_eq!(driven.send("cancel", json!({ "target": 8 })).unwrap(), 3);
        let is_second = |message: &Value| message["it"]["id"] == 3;
        let second = driven.after(0, "the second", PATIENCE, is_second).unwrap();
        assert_eq!(
            second["it"],
            json!({ "id": 3, "op": "cancel", "target": 8 })
        );
    });
}

#[test]
fn the_time_is_that_of_the_message() {
    with_server(tick_and_answer, |stage| {
        let before = Instant::now();
        let mut driven = stage.start().unwrap();
        let answer = driven.ask("a", json!({})).unwrap();
        // It was there before the answer, and is asked for behind it.
        let tick = driven.after(0, "tick", PATIENCE, is_event("tick")).unwrap();
        assert!(driven.came(&tick) <= driven.came(&answer));
        assert!(driven.came(&answer) <= before.elapsed());
        assert!(driven.came(&tick) > Duration::ZERO);
    });
}

#[test]
fn the_clock_begins_before_the_program() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    // The program itself takes so long, at the least, before it prints its link.
    let script = format!("sleep 0.3\n{}", link_to(&listener));
    thread::spawn(move || tick_and_answer(greet(&listener)));
    with_script(&script, |stage| {
        let mut driven = stage.start().unwrap();
        let answer = driven.ask("a", json!({})).unwrap();
        assert!(driven.came(&answer) >= Duration::from_millis(300));
    });
}

/// Nothing that is done with a message makes the next one late: neither the parsing of a
/// long one, nor `fits`, during which no message can be added.
#[test]
fn a_message_is_not_late_behind_another() {
    let (go, wait) = channel();
    let (tell, here) = channel();
    let play = move |mut stream: TcpStream| {
        wait.recv().unwrap();
        say(
            &mut stream,
            &json!({ "ev": "long", "text": "x".repeat(1 << 20) }),
        );
        say(&mut stream, &json!({ "ev": "short" }));
        // Answered by the thread that reads: then both have come.
        say_frame(&mut stream, PING, b"");
        assert_eq!(frame(&mut stream).0, PONG);
        tell.send(()).unwrap();
        let _ = stream.read(&mut [0]);
    };
    with_server(play, move |stage| {
        let begun = Instant::now();
        let mut driven = stage.start().unwrap();
        let looked_until = Cell::new(None);
        let hello = driven.after(0, "hello", PATIENCE, |_| {
            go.send(()).unwrap();
            let both = here.recv_timeout(PATIENCE);
            both.expect("they come while a message is looked at");
            looked_until.set(Some(begun.elapsed()));
            true
        });
        hello.unwrap();
        // They have come, whether they are parsed or not.
        assert_eq!(driven.mark(), 3);
        let short = driven.after(0, "short", PATIENCE, is_event("short"));
        assert!(driven.came(&short.unwrap()) <= looked_until.get().unwrap());
    });
}

#[test]
fn equal_messages_have_their_own_times() {
    with_server(tick_and_answer, |stage| {
        let mut driven = stage.start().unwrap();
        let first_answer = driven.ask("a", json!({})).unwrap();
        let mark = driven.mark();
        let second_answer = driven.ask("b", json!({})).unwrap();
        let tick = |driven: &mut Driven, mark| {
            let tick = driven.after(mark, "tick", PATIENCE, is_event("tick"));
            driven.came(&tick.unwrap())
        };
        let (second, first) = (tick(&mut driven, mark), tick(&mut driven, 0));
        assert!(first <= driven.came(&first_answer));
        assert!(driven.came(&first_answer) < second);
        assert!(second <= driven.came(&second_answer));
    });
}

#[test]
fn a_closed_connection_ends_the_wait() {
    // Closed, broken off in the middle of a message, and with a last word: then the server
    // waits for the driver, which has to end its own side.
    let plays: [fn(TcpStream, Receiver<()>); 3] = [
        |stream, _| drop(stream),
        |mut stream, _| stream.write_all(&[0x80 | TEXT, 9, b'{', b'}']).unwrap(),
        |mut stream, over| {
            say_frame(&mut stream, CLOSE, b"");
            let _ = over.recv();
        },
    ];
    for play in plays {
        let (over, wait) = channel::<()>();
        with_server(
            move |stream| play(stream, wait),
            move |stage| {
                let mut driven = stage.start().unwrap();
                let words = refused(driven.after(0, "a sign", PATIENCE, |_| false));
                assert!(words.contains("the connection has ended"), "{words}");
                assert!(stage.is_running(), "the program itself goes on");
                assert_eq!(driven.mark(), 1, "a part of a message is none");
                drop(driven);
                assert!(!stage.is_running());
                drop(over);
            },
        );
    }
}

#[test]
fn a_server_that_goes_on_does_not_hold_up_the_end() {
    let (over, wait) = channel::<()>();
    let play = move |_stream: TcpStream| {
        let _ = wait.recv();
    };
    with_server(play, move |stage| {
        drop(stage.start().unwrap());
        // Only now the server lets go of its side.
        drop(over);
    });
}

#[test]
fn a_refusal_without_words_is_told() {
    let play = |mut stream: TcpStream| {
        message(&mut stream);
        say(&mut stream, &json!({ "ev": "error", "re": 2 }));
        let _ = stream.read(&mut [0]);
    };
    with_server(play, |stage| {
        let words = refused(stage.start().unwrap().ask("file.open", json!({})));
        assert!(words.contains("file.open"), "{words}");
    });
}

#[test]
fn a_message_that_cannot_be_read_ends_the_wait() {
    let no_json = |mut stream: TcpStream| {
        say_frame(&mut stream, TEXT, b"{");
        let _ = stream.read(&mut [0]);
    };
    // The first part of a message in two: bigjson sends none.
    let a_part = |mut stream: TcpStream| {
        stream.write_all(&[TEXT, 2, b'{', b'}']).unwrap();
        let _ = stream.read(&mut [0]);
    };
    for play in [no_json, a_part] {
        with_server(play, |stage| {
            let mut driven = stage.start().unwrap();
            let words = refused(driven.after(0, "a sign", TEST_TIME_MAX * 2, |_| false));
            assert!(words.contains("cannot be read"), "{words}");
        });
    }
}

#[test]
fn fields_have_to_be_an_object() {
    with_server(tick_and_answer, |stage| {
        let mut driven = stage.start().unwrap();
        for fields in [json!([1]), json!("text"), json!(null)] {
            refused(driven.ask("a", fields));
        }
        // Nothing was sent, and no number was used.
        driven.ask("a", json!({})).unwrap();
    });
}

// ------------------------------------------------------------- a start that fails

#[test]
fn a_program_without_a_link_is_no_start() {
    with_script("echo 'there is no room' >&2\nexit 3", |stage| {
        let words = refused(stage.start());
        assert!(words.contains(EXPECTED_END), "{words}");
        assert!(words.contains('3'), "{words}");
        assert!(words.contains("there is no room"), "{words}");
    });
    // Of many words the last ones are told.
    let many = "i=0; while [ $i -lt 100 ]; do echo \"word $i.\" >&2; i=$((i + 1)); done";
    with_script(many, |stage| {
        let words = refused(stage.start());
        assert!(words.contains("word 99."), "{words}");
        assert!(!words.contains("word 9."), "{words}");
    });
    // It goes on, and can say no more.
    with_script("echo hello\nexec sleep 600 >&-", |stage| {
        let words = refused(stage.start());
        assert!(words.contains("no link"), "{words}");
        assert!(!stage.is_running());
    });
}

#[test]
fn a_refused_link_is_no_start() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let script = link_to(&listener);
    thread::spawn(move || {
        let (mut page, _) = request(&listener);
        let answer = "HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\n\r\n";
        page.write_all(answer.as_bytes()).unwrap();
    });
    with_script(&script, |stage| {
        let words = refused(stage.start());
        assert!(words.contains("401"), "{words}");
        assert!(!stage.is_running());
    });
}

#[test]
fn a_refused_connection_is_no_start() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let script = link_to(&listener);
    thread::spawn(move || {
        let (mut page, _) = request(&listener);
        let answer = "HTTP/1.1 200 OK\r\nSet-Cookie: a=b\r\ncontent-length: 0\r\n\r\n";
        page.write_all(answer.as_bytes()).unwrap();
        let (mut socket, _) = request(&listener);
        let answer = "HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\n\r\n";
        socket.write_all(answer.as_bytes()).unwrap();
    });
    with_script(&script, |stage| {
        let words = refused(stage.start());
        assert!(words.contains("403"), "{words}");
        assert!(!stage.is_running());
    });
}

#[test]
fn a_program_that_is_not_there_is_no_start() {
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("nobody");
    let words = refused(Driven::start(&program, &[], &folder.path().join("data")));
    assert!(words.contains("nobody"), "{words}");
}

#[test]
fn a_folder_without_a_name_is_no_start() {
    // The program would take it as none, and use the folders of the user.
    with_script("exit 3", |stage| {
        let words = refused(Driven::start(&stage.path("program"), &[], Path::new("")));
        assert!(words.contains("folder"), "{words}");
        assert!(!stage.path("pid").exists(), "nothing was started");
    });
}

#[test]
#[cfg(target_os = "linux")]
fn a_wrapper_is_no_start() {
    with_script("exec sleep 600", |stage| {
        let program = stage.path("program");
        let words = refused(Driven::start(&program, &[], &stage.path("data")));
        assert!(words.contains("not the program itself"), "{words}");
    });
}

// -------------------------------------------------------------- files in memory

#[test]
#[cfg(target_os = "linux")]
fn a_file_leaves_the_memory() {
    const SIZE: u64 = 16 << 20;
    // Not in the folder for temporary files, which can be in memory itself.
    let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = folder.path().join("it's = a file");
    fs::write(&path, vec![b'x'; usize::try_from(SIZE).unwrap()]).unwrap();
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    // How many bytes a read of the file has taken from the disk.
    let read = || {
        let from_disk = || {
            let numbers = fs::read_to_string("/proc/thread-self/io").ok()?;
            let line = numbers.lines().find_map(|l| l.strip_prefix("read_bytes: "));
            line?.parse::<u64>().ok()
        };
        let before = from_disk()?;
        let bytes = fs::read(&path).unwrap();
        assert!(bytes.len() as u64 == SIZE && bytes.iter().all(|&byte| byte == b'x'));
        Some(from_disk()? - before)
    };
    let Some(first) = read() else {
        return skip("this system does not count what is read");
    };
    assert_eq!(first, 0, "it was just written");
    assert!(drive::drop_from_memory(&path));
    assert!(read().unwrap() >= SIZE);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);

    let nothing = folder.path().join("nothing");
    assert!(!drive::drop_from_memory(&nothing));
    assert!(!nothing.exists(), "no file is made");

    // Nothing of an empty one can be in memory.
    fs::write(&nothing, "").unwrap();
    assert!(drive::drop_from_memory(&nothing));
}

#[test]
#[cfg(target_os = "linux")]
fn a_file_that_stays_in_memory_is_told() {
    let Ok(folder) = tempfile::tempdir_in("/dev/shm") else {
        return skip("there is no file system in memory");
    };
    let path = folder.path().join("file");
    fs::write(&path, "x").unwrap();
    assert!(!drive::drop_from_memory(&path));
}

// ------------------------------------------- answers that `measure` does not believe

/// A page over a server that gives the first of these after the first request, and so on, each
/// with the number of its request.
fn with_answers(answers: Vec<Value>, test: impl FnOnce(&mut Page) + Send + 'static) {
    let play = move |mut stream: TcpStream| {
        for mut answer in answers {
            answer["re"] = message(&mut stream)["id"].take();
            say(&mut stream, &answer);
        }
        let _ = stream.read(&mut [0]);
    };
    with_server(play, |stage| test(&mut Page::over(stage.start().unwrap())));
}

/// Fewer records are read faster.
#[test]
fn a_window_with_too_few_records_is_no_window() {
    let records = |count: u64| json!({ "records": (0..count).collect::<Vec<_>>(), "end": null });
    with_answers(vec![records(3), records(200)], |page| {
        let view = json!({ "id": 1 });
        let said = refused(page.window(&view, json!({ "fraction": 0 })));
        assert_eq!(said, "a window has only 3 records");
        assert!(page.window(&view, json!({ "fraction": 0 })).is_ok());
    });
}

#[test]
fn a_count_of_a_part_is_no_count() {
    for (last, is_whole) in [
        (json!({ "checked": 9, "total": 9, "skipped": 0 }), true),
        (json!({ "checked": 8, "total": 9, "skipped": 0 }), false),
        (json!({ "checked": 9, "total": 9, "skipped": 1 }), false),
    ] {
        let play = move |mut stream: TcpStream| {
            let id = message(&mut stream)["id"].take();
            say(&mut stream, &json!({ "re": id, "view": { "id": 7 } }));
            let mut count = json!({ "ev": "view.count", "view": 7, "matched": 3, "done": true });
            for (name, value) in last.as_object().unwrap() {
                count[name] = value.clone();
            }
            say(&mut stream, &count);
            let _ = stream.read(&mut [0]);
        };
        with_server(play, move |stage| {
            let mut page = Page::over(stage.start().unwrap());
            let file = json!({ "id": 1 });
            let counting = page.filter(&file, &json!([]), page::filter("a == 1"));
            assert_eq!(page.finish(&counting.unwrap()).is_ok(), is_whole);
        });
    }
}

/// `measure` waits for these itself, and not with `ask`.
/// The program tells the end of an index once: in the answer when it is done by then, else in
/// an event. A small list can be done in either way.
#[test]
fn a_list_that_is_indexed_already_is_not_waited_for() {
    for is_done in [true, false] {
        let play = move |mut stream: TcpStream| {
            let id = message(&mut stream)["id"].take();
            let records = if is_done { json!(5) } else { json!(null) };
            let view = json!({ "id": 2, "kind": "list", "records": records });
            say(&mut stream, &json!({ "re": id, "view": view }));
            if !is_done {
                let done = json!({
                    "ev": "index.progress", "file": 1, "container": ["7"], "records": 5,
                    "done": true,
                });
                say(&mut stream, &done);
            }
            let _ = stream.read(&mut [0]);
        };
        with_server(play, move |stage| {
            let mut page = Page::over(stage.start().unwrap());
            let (file, list) = (json!({ "id": 1 }), json!(["7"]));
            let (records, _) = page.open_list(&file, &list, PATIENCE).unwrap();
            assert_eq!(records, 5, "{is_done}");
        });
    }
}

#[test]
fn a_refused_export_is_no_export() {
    let refusal = json!({ "ev": "error", "code": "write_failed", "message": "The disk is full." });
    with_answers(vec![refusal], |page| {
        let said = refused(page.export(&json!({ "id": 1 }), Path::new("out"), None));
        assert!(said.contains("The disk is full."), "{said}");
    });
}

#[test]
fn an_index_that_failed_is_no_index() {
    for (state, is_ready) in [("ready", true), ("failed", false), ("stopped", false)] {
        let play = move |mut stream: TcpStream| {
            let fields = json!([{ "path": "a", "state": state, "message": "no" }]);
            say(
                &mut stream,
                &json!({ "ev": "index.updated", "fields": fields }),
            );
            let _ = stream.read(&mut [0]);
        };
        with_server(play, move |stage| {
            let mut page = Page::over(stage.start().unwrap());
            assert_eq!(page.wait_for_field(0, "a").is_ok(), is_ready, "{state}");
        });
    }
}

#[test]
fn a_program_that_ends_badly_is_told() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let mut stream = greet(&listener);
        let _ = stream.read(&mut [0]);
    });
    let script = format!(
        "trap 'exit 3' INT TERM\necho 'http://{address}/?t=secret'\nwhile :; do sleep 0.05; done"
    );
    with_script(&script, |stage| {
        let page = Page::over(stage.start().unwrap());
        let said = refused(page.stop());
        assert!(said.starts_with("the program ended with "), "{said}");
    });
}
