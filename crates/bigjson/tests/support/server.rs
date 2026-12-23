//! A server in the test process, with a folder of its own.

use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use bigjson::browse::shown_path;
use bigjson::cli::Options;
use bigjson::folders::Folders;
use bigjson::server::testing::{Gate, Hooks, runtime, start_with};
use bigjson::server::{Running, StartError};
use clap::Parser;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::runtime::Runtime;

use super::http::{Answer, send};
use super::tab::Tab;

/// A temporary folder with `files` in it, where bigjson is started, and `data`
/// beside it.
pub struct Place {
    folder: TempDir,
}

impl Place {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder");
        fs::create_dir(folder.path().join("files")).expect("a folder");
        Self { folder }
    }

    pub fn folders(&self) -> Folders {
        Folders::under(&self.data(), &self.folder.path().join("files"))
    }

    pub fn data(&self) -> PathBuf {
        self.folder.path().join("data")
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

    pub fn try_start_as_given(self, args: &[&str], hooks: Hooks) -> Result<Server, StartError> {
        let all = [&["bigjson"], args].concat();
        let options = Options::try_parse_from(all).expect("the options are right");
        let runtime = runtime().expect("a runtime");
        let running = runtime.block_on(start_with(options, self.folders(), hooks))?;
        Ok(Server {
            running: Some(running),
            runtime,
            place: self,
        })
    }
}

pub struct Server {
    running: Option<Running>,
    runtime: Runtime,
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
    fn drop(&mut self) {
        if let Some(running) = self.running.take() {
            self.runtime.block_on(running.stop());
        }
    }
}

/// Lines such as `{"n":1}`, from 1 on.
pub fn numbered_lines(count: u64) -> String {
    (1..=count).map(|n| format!("{{\"n\":{n}}}\n")).collect()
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
