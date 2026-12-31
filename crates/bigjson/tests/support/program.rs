//! The program itself, started as a user starts it.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::SocketAddr;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::PATIENCE;
use super::server::Place;
use super::tab::Tab;

/// The program, with a folder of its own. It is ended when it is dropped.
pub struct Program {
    pub child: RefCell<Child>,
    out: Option<Receiver<String>>,
    errors: Option<Receiver<String>>,
    pub place: Arc<Place>,
}

impl Program {
    /// Without standard input, and without a browser.
    pub fn start(place: impl Into<Arc<Place>>, args: &[&str]) -> Self {
        Self::spawn(place, args, &mut Self::command(), Stdio::null())
    }

    /// With a pipe as standard input. It ends when it is dropped.
    pub fn piped(place: impl Into<Arc<Place>>, args: &[&str]) -> (Self, ChildStdin) {
        let mut program = Self::spawn(place, args, &mut Self::command(), Stdio::piped());
        let input = program.child.get_mut().stdin.take().expect("it is piped");
        (program, input)
    }

    /// With all of its standard input.
    pub fn fed(place: impl Into<Arc<Place>>, args: &[&str], input: &[u8]) -> Self {
        let (program, mut pipe) = Self::piped(place, args);
        // One that ends early reads no more.
        let _ = pipe.write_all(input);
        program
    }

    pub fn command() -> Command {
        Command::new(env!("CARGO_BIN_EXE_bigjson"))
    }

    /// The same for a copy of the program at this path. Another process writes it: a file that
    /// is open for writing cannot be started, and a program that another test starts at this
    /// moment would get hold of it.
    #[cfg(unix)]
    pub fn copied_to(path: &std::path::Path) -> Command {
        let program = Self::command();
        let copied = Command::new("cp")
            .arg(program.get_program())
            .arg(path)
            .status();
        assert!(copied.expect("cp is there").success());
        Command::new(path)
    }

    /// `command` is the program, or something that becomes it.
    pub fn spawn(
        place: impl Into<Arc<Place>>,
        args: &[&str],
        command: &mut Command,
        input: Stdio,
    ) -> Self {
        let place = place.into();
        let mut child = command
            .arg("--no-open")
            .args(args)
            .env("BIGJSON_DATA_DIR", place.data())
            .current_dir(place.folders().start)
            .stdin(input)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the program starts");
        Self {
            out: child.stdout.take().map(lines_of),
            errors: child.stderr.take().map(lines_of),
            child: RefCell::new(child),
            place,
        }
    }

    /// The next line that it prints.
    pub fn line(&self) -> String {
        let out = self.out.as_ref().expect("it was not read to its end");
        out.recv_timeout(PATIENCE)
            .unwrap_or_else(|error| panic!("no line: {error}. {}", self.last_words()))
    }

    /// How it has ended, if it has, and what it has said about problems, for a test that fails.
    fn last_words(&self) -> String {
        // It can have closed its output a moment before it ends.
        std::thread::sleep(Duration::from_millis(100));
        let status = match self.child.borrow_mut().try_wait() {
            Ok(Some(status)) => format!("It has ended: {status}"),
            Ok(None) => "It runs".to_owned(),
            Err(error) => format!("Nobody knows whether it runs: {error}"),
        };
        let errors = self.errors.iter().flat_map(Receiver::try_iter);
        let errors: Vec<String> = errors.collect();
        format!("{status}. On stderr: {errors:?}")
    }

    /// The next line about a problem.
    pub fn problem(&self) -> String {
        let errors = self.errors.as_ref().expect("it was not read to its end");
        errors
            .recv_timeout(PATIENCE)
            .unwrap_or_else(|error| panic!("no problem: {error}. {}", self.last_words()))
    }

    /// Reads the link that it prints, and opens it in a new tab. Gives also the
    /// answer to `hello`.
    pub fn greeted_tab(&self) -> (Tab, Value) {
        let mut tab = tab_at(&self.line());
        let hello = tab.ask("hello", json!({}));
        (tab, hello)
    }

    /// Waits for its end: the code, and the rest of what it printed.
    pub fn end(mut self) -> (Option<i32>, String, String) {
        let until = Instant::now() + PATIENCE;
        let code = loop {
            if let Some(status) = self.child.get_mut().try_wait().expect("it can be asked") {
                break status.code();
            }
            assert!(Instant::now() < until, "the program does not end");
            std::thread::sleep(Duration::from_millis(5));
        };
        // A program that it has started and left behind would hold them open.
        let rest = |lines: Option<Receiver<String>>| {
            let lines = lines.expect("it was not read to its end");
            let mut all = Vec::new();
            loop {
                match lines.recv_timeout(PATIENCE) {
                    Ok(line) => all.push(line),
                    Err(RecvTimeoutError::Disconnected) => return all.join("\n"),
                    Err(RecvTimeoutError::Timeout) => panic!("its output does not end: {all:?}"),
                }
            }
        };
        (code, rest(self.out.take()), rest(self.errors.take()))
    }

    #[cfg(unix)]
    pub fn interrupt(&self) {
        self.signal("INT");
    }

    /// Sends a signal, such as `INT`.
    #[cfg(unix)]
    pub fn signal(&self, name: &str) {
        let id = self.child.borrow().id().to_string();
        let sent = Command::new("kill").args(["-s", name, &id]).status();
        // It fails when the program has ended.
        sent.expect("kill is there");
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        // It fails when the program has ended.
        let _ = self.child.get_mut().kill();
        let _ = self.child.get_mut().wait();
    }
}

/// Reads on a thread, so that a wait for a line has an end.
fn lines_of(stream: impl Read + Send + 'static) -> Receiver<String> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            let _ = sender.send(line);
        }
    });
    receiver
}

/// `http://127.0.0.1:4190/?t=…` as an address and a token.
pub fn read_link(link: &str) -> (SocketAddr, String) {
    let rest = link.strip_prefix("http://").expect("a link");
    let (address, token) = rest.split_once("/?t=").expect("a token");
    (address.parse().expect("an address"), token.to_owned())
}

/// A tab that has said nothing yet.
pub fn tab_at(link: &str) -> Tab {
    let (address, token) = read_link(link);
    let host = format!("Host: {address}");
    let origin = format!("Origin: http://{address}");
    let cookie = format!("Cookie: bigjson_{}={token}", address.port());
    Tab::upgrade(address, &[&host, &origin, &cookie]).expect("the page may connect")
}
