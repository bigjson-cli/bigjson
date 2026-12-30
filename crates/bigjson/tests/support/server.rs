//! A server in the test process, with a folder of its own.

use std::fs::{self, OpenOptions};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bigjson::browse::shown_path;
use bigjson::cli::Options;
use bigjson::folders::Folders;
use bigjson::server::testing::{Gate, Hooks, PassGate, runtime, start_with};
use bigjson::server::{Running, StartError};
use bigjson_core::limits::{CACHED_INDEX_MIN_FILE_BYTES, CHUNK_BYTES};
use clap::Parser;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::runtime::Runtime;

use super::PATIENCE;
use super::http::{Answer, send};
use super::tab::Tab;

/// A temporary folder with `files` in it, where bigjson is started, and `data`
/// beside it.
pub struct Place {
    /// `None`: the folder belongs to somebody else.
    _folder: Option<TempDir>,
    /// Canonical, and as the server shows it: macOS has its temporary files behind a link,
    /// and Windows gives a short name for theirs.
    path: PathBuf,
}

impl Place {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder");
        Self {
            path: Self::made(folder.path()),
            _folder: Some(folder),
        }
    }

    /// In a folder that stays when this is dropped: for a server that is killed.
    pub fn within(folder: &Path) -> Self {
        Self {
            path: Self::made(folder),
            _folder: None,
        }
    }

    fn made(folder: &Path) -> PathBuf {
        fs::create_dir_all(folder.join("files")).expect("a folder");
        let path = fs::canonicalize(folder).expect("it is there");
        PathBuf::from(shown_path(&path))
    }

    pub fn folders(&self) -> Folders {
        Folders::under(&self.data(), &self.path.join("files"))
    }

    pub fn data(&self) -> PathBuf {
        self.path.join("data")
    }

    /// Canonical, below the folder in which bigjson is started.
    pub fn path(&self, name: &str) -> PathBuf {
        self.folders().start.join(name)
    }

    /// Writes a file and gives its path as the server shows it.
    pub fn write(&self, name: &str, content: impl AsRef<[u8]>) -> String {
        let path = self.path(name);
        fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        fs::write(&path, content).expect("the file is written");
        shown_path(&path)
    }

    pub fn start(self, args: &[&str]) -> Server {
        self.start_with(args, Hooks::default())
    }

    pub fn start_with(self, args: &[&str], hooks: Hooks) -> Server {
        self.try_start(args, hooks).expect("the server starts")
    }

    /// On any free port, so that tests do not meet, unless `args` names one.
    pub fn try_start(self, args: &[&str], hooks: Hooks) -> Result<Server, StartError> {
        let any = ["--port", "0"];
        let port = if args.contains(&"--port") {
            &[][..]
        } else {
            &any
        };
        self.try_start_as_given(&[port, args].concat(), hooks)
    }

    /// Save is on, also where the program has it switched off.
    pub fn try_start_as_given(self, args: &[&str], hooks: Hooks) -> Result<Server, StartError> {
        let hooks = Hooks {
            save_is_tried: hooks.save_is_tried.or(Some(true)),
            ..hooks
        };
        let all = [&["bigjson"], args].concat();
        let options = Options::try_parse_from(all).expect("the options are right");
        let runtime = runtime().expect("a runtime");
        let running = runtime.block_on(start_with(options, self.folders(), hooks))?;
        Ok(Server {
            running: Some(running),
            runtime: Some(runtime),
            place: self,
        })
    }
}

pub struct Server {
    running: Option<Running>,
    /// `None` when it has ended.
    runtime: Option<Runtime>,
    pub place: Place,
}

impl Server {
    /// Without files and options.
    pub fn new() -> Self {
        Place::new().start(&[])
    }

    /// Ends the server and gives its folder back, for the next run.
    pub fn stop(mut self) -> Place {
        std::mem::replace(&mut self.place, Place::new())
    }

    /// Ends the server as the program does, and leaves its runtime running. Gives what
    /// it says in the terminal.
    pub fn stop_running(&mut self) -> Vec<String> {
        let running = self.running.take();
        let told = running.map(|running| self.runtime().block_on(running.stop()));
        let told = told.into_iter().flatten();
        told.map(|failure| failure.message().to_owned()).collect()
    }

    /// The next sentence for the terminal after the start.
    pub fn notice(&mut self) -> String {
        let running = self.running.as_mut().expect("it runs");
        let notice = async { tokio::time::timeout(PATIENCE, running.notice()).await };
        let runtime = self.runtime.as_ref().expect("it runs until it is dropped");
        runtime.block_on(notice).expect("a sentence in time").into()
    }

    fn runtime(&self) -> &Runtime {
        self.runtime.as_ref().expect("it runs until it is dropped")
    }

    pub fn running(&self) -> &Running {
        self.running.as_ref().expect("it runs until it is dropped")
    }

    pub fn address(&self) -> SocketAddr {
        let mut address = self.running().address();
        if address.ip().is_unspecified() {
            address.set_ip([127, 0, 0, 1].into());
        }
        address
    }

    pub fn host(&self) -> String {
        self.address().to_string()
    }

    pub fn token(&self) -> String {
        let link = &self.running().urls()[0];
        link.split_once("?t=").expect("a token").1.to_owned()
    }

    /// The header with the right cookie for a request to `host`.
    pub fn cookie(&self, port: u16) -> String {
        format!("Cookie: other=1; bigjson_{port}={}", self.token())
    }

    pub fn own_cookie(&self) -> String {
        self.cookie(self.address().port())
    }

    /// `GET` with the right `Host` and these headers.
    pub fn get(&self, path: &str, headers: &[&str]) -> Answer {
        let host = format!("Host: {}", self.host());
        self.get_from(path, &[&[host.as_str()], headers].concat())
    }

    /// `GET` with exactly these headers.
    pub fn get_from(&self, path: &str, headers: &[&str]) -> Answer {
        let line = format!("GET {path} HTTP/1.1");
        send(self.address(), &[&[line.as_str()], headers].concat(), b"")
    }

    /// `POST /upload` as the page sends it.
    pub fn upload(&self, name: &str, body: &[u8]) -> Answer {
        let origin = format!("Origin: http://{}", self.host());
        let name = format!("X-File-Name: {name}");
        self.post(&[&origin, &name, &self.own_cookie()], body)
    }

    pub fn post(&self, headers: &[&str], body: &[u8]) -> Answer {
        let host = format!("Host: {}", self.host());
        let length = format!("Content-Length: {}", body.len());
        let first = ["POST /upload HTTP/1.1", host.as_str(), length.as_str()];
        send(self.address(), &[&first[..], headers].concat(), body)
    }

    /// A tab that has said `hello`.
    pub fn tab(&self) -> Tab {
        self.greeted_tab().0
    }

    /// A new tab and the answer to its `hello`.
    pub fn greeted_tab(&self) -> (Tab, Value) {
        let mut tab = self.silent_tab();
        let hello = tab.ask("hello", json!({}));
        (tab, hello)
    }

    /// A tab that has said nothing yet.
    pub fn silent_tab(&self) -> Tab {
        let host = format!("Host: {}", self.host());
        let origin = format!("Origin: http://{}", self.host());
        Tab::upgrade(self.address(), &[&host, &origin, &self.own_cookie()])
            .expect("the page may connect")
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.place.path(name)
    }

    pub fn write(&self, name: &str, content: impl AsRef<[u8]>) -> String {
        self.place.write(name, content)
    }
}

impl Drop for Server {
    /// A thread that never ends would hold the test for ever: the runtime waits for all.
    fn drop(&mut self) {
        self.stop_running();
        let Some(runtime) = self.runtime.take() else {
            return;
        };
        let begun = Instant::now();
        runtime.shutdown_timeout(PATIENCE);
        if !std::thread::panicking() {
            assert!(begun.elapsed() < PATIENCE, "a thread of the server is left");
        }
    }
}

/// Lines such as `{"n":1}`, from 1 on.
pub fn numbered_lines(count: u64) -> String {
    (1..=count).map(|n| format!("{{\"n\":{n}}}\n")).collect()
}

/// So many chunks of a pass (`CHUNK_BYTES`) with `LINES_PER_CHUNK` lines each:
/// `{"n":1}` with blanks behind it, so that all lines have the same length.
pub fn chunks_of_lines(chunks: usize) -> Vec<u8> {
    let size = CHUNK_BYTES as usize / LINES_PER_CHUNK;
    let mut text = vec![b' '; chunks * CHUNK_BYTES as usize];
    for (line, n) in text.chunks_mut(size).zip(1..) {
        let record = format!("{{\"n\":{n}}}");
        line[..record.len()].copy_from_slice(record.as_bytes());
        line[size - 1] = b'\n';
    }
    text
}

pub const LINES_PER_CHUNK: usize = 8;

/// A file of the smallest size whose index is saved. Its first and last 64 KiB,
/// which the identity covers, are always the same: lines of 64 bytes. Between
/// them the lines have `length` bytes.
pub fn saved_file(length: usize) -> Vec<u8> {
    let end = [&[b'1'; 63][..], b"\n"].concat().repeat(1024);
    let size = usize::try_from(CACHED_INDEX_MIN_FILE_BYTES).expect("it fits");
    let line = [&vec![b'2'; length - 1][..], b"\n"].concat();
    let mut middle = line.repeat(size / length);
    middle.truncate(size - 2 * end.len());
    *middle.last_mut().expect("it is not empty") = b'\n';
    [&end[..], &middle, &end].concat()
}

/// Replaces the text of a file so that its identity stays the same.
pub fn replace_unnoticed(server: &Place, content: &[u8]) {
    let path = server.path("a.jsonl");
    let time = fs::metadata(&path).and_then(|facts| facts.modified());
    let time = time.expect("the time of the file");
    fs::write(&path, content).expect("it is written");
    let file = OpenOptions::new().write(true).open(&path);
    let file = file.expect("the file is there");
    file.set_modified(time).expect("the time is set");
}

/// Waits until something is so. A test that waits in vain says for what.
pub fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let until = Instant::now() + PATIENCE;
    while !is_so() {
        assert!(Instant::now() < until, "{what}: not in time");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Whether a folder holds nothing, or is not there.
pub fn is_empty(folder: &Path) -> bool {
    fs::read_dir(folder).map_or(true, |mut entries| entries.next().is_none())
}

/// Opens a gate when the test ends, also by a failure: the end of the server
/// waits for the threads that it holds.
pub struct OpenAtEnd(pub Gate);

impl Drop for OpenAtEnd {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// The same for the gate of the passes.
pub struct OpenPassesAtEnd(pub PassGate);

impl Drop for OpenPassesAtEnd {
    fn drop(&mut self) {
        self.0.open();
    }
}
