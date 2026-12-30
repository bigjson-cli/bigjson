//! Starts the program with folders of its own and speaks the protocol with it.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::Value;

/// How long the program may take to print its link, and to answer a request. More than the
/// minute that `large` gives a profile. Whoever has to wait longer uses `send` and `after`.
const ANSWER_TIME_MAX: Duration = Duration::from_secs(120);

/// How long it may take to end when it was asked to.
const END_TIME_MAX: Duration = Duration::from_secs(60);

/// How long a connection may be over before the program is. Then it is still running.
const LAST_WORDS_TIME_MAX: Duration = Duration::from_secs(1);

/// Between two looks at something that tells nobody when it changes.
const LOOK_AGAIN: Duration = Duration::from_millis(2);

/// How long a process may take until it is seen to run its program.
const SETTLE_TIME_MAX: Duration = Duration::from_secs(1);

/// How many of the last lines about problems are kept.
const PROBLEMS_MAX: usize = 20;

/// The kinds of frames of a WebSocket (RFC 6455, section 5.2).
const TEXT: u8 = 1;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// A running program and one connection. Dropped, it is killed.
pub struct Driven {
    process: Process,
    connection: TcpStream,
    /// Also the thread that reads writes: it answers a ping.
    writer: Arc<Mutex<TcpStream>>,
    inbox: Arc<Inbox>,
    /// One reads, the other parses.
    readers: Vec<JoinHandle<()>>,
    last_id: u64,
    /// The places of the messages that were given, in the order in which they were.
    given: Vec<usize>,
}

/// What went wrong, in a sentence.
#[derive(Debug)]
pub struct Failed(pub String);

impl Driven {
    /// `args` stand behind `--no-open --port 0`. `data` becomes `BIGJSON_DATA_DIR`.
    /// Opens the link, takes the cookie, connects and says `hello`: the server sends
    /// no event before that.
    ///
    /// The answer to `hello` is the message with `re` 1, and `after(0, …)` finds it.
    ///
    /// `program` must be the path of the program itself. A script around it, such as the
    /// launcher of npm, would have its own memory measured, and would leave the program
    /// running. On Linux one is refused; a compiled wrapper that starts another program is
    /// not noticed. `data` cannot be empty: the program would use the folders of the user.
    pub fn start(program: &Path, args: &[&OsStr], data: &Path) -> Result<Self, Failed> {
        Self::start_as(program, args, data, runs_instead)
    }

    /// As `start`, and takes a script. For tests that need one in place of the program.
    #[cfg(test)]
    #[allow(dead_code, reason = "used by tests/drive.rs")]
    pub fn start_script(script: &Path, args: &[&OsStr], data: &Path) -> Result<Self, Failed> {
        Self::start_as(script, args, data, |_, _| None)
    }

    fn start_as(
        program: &Path,
        args: &[&OsStr],
        data: &Path,
        instead: fn(&Path, u32) -> Option<PathBuf>,
    ) -> Result<Self, Failed> {
        if data.as_os_str().is_empty() {
            return Err(Failed("the folder for the data has no name".to_owned()));
        }
        let began = Instant::now();
        let mut process = Process::start(program, args, data)?;
        if let Some(runs) = instead(program, process.child.id()) {
            return Err(Failed(format!(
                "{} is not the program itself, but something that starts it: {} runs",
                program.display(),
                runs.display()
            )));
        }
        let link = process.link(ANSWER_TIME_MAX)?;
        let stream = connect(&link, ANSWER_TIME_MAX)?;
        let connection = stream.get_ref().try_clone();
        let writer = stream.get_ref().try_clone();
        let (connection, writer) = connection
            .and_then(|connection| Ok((connection, writer?)))
            .map_err(|error| Failed(format!("the connection cannot be used: {error}")))?;
        let writer = Arc::new(Mutex::new(writer));
        let inbox = Arc::new(Inbox::default());
        let (sender, frames) = channel();
        let readers = vec![
            thread::spawn({
                let (inbox, writer) = (Arc::clone(&inbox), Arc::clone(&writer));
                move || read_messages(stream, began, &inbox, &writer, &sender)
            }),
            thread::spawn({
                let inbox = Arc::clone(&inbox);
                move || parse_messages(&frames, &inbox)
            }),
        ];
        let mut driven = Self {
            process,
            connection,
            writer,
            inbox,
            readers,
            last_id: 0,
            given: Vec::new(),
        };
        driven.ask("hello", Value::Object(serde_json::Map::new()))?;
        Ok(driven)
    }

    /// The answer to a request. An `error` with this `re` is `Err`.
    ///
    /// It is the whole message, so that `came` knows it, and `Err` has the sentence of the
    /// server alone. Waits for two minutes at most.
    pub fn ask(&mut self, op: &str, fields: Value) -> Result<Value, Failed> {
        let mark = self.mark();
        let id = self.send(op, fields)?;
        let what = format!("the answer to {op}");
        // Late records of a window carry its number, and are no answer.
        let answer = self.after(mark, &what, ANSWER_TIME_MAX, |message| {
            message["re"] == id && message["ev"] != "view.records"
        })?;
        if answer["ev"] == "error" {
            let words = answer["message"].as_str();
            return Err(Failed(words.map_or_else(
                || format!("{op} was refused without a word"),
                str::to_owned,
            )));
        }
        Ok(answer)
    }

    /// Sends and does not wait: for `cancel`, and for windows while a count runs. Gives the
    /// `id` of the request, which its answer has in `re`.
    pub fn send(&mut self, op: &str, fields: Value) -> Result<u64, Failed> {
        let Value::Object(mut message) = fields else {
            return Err(Failed(format!("the fields of {op} are no object")));
        };
        let id = self.last_id + 1;
        message.insert("id".to_owned(), id.into());
        message.insert("op".to_owned(), op.into());
        let text = Value::Object(message).to_string();
        self.last_id = id;
        if let Err(error) = write_frame(&self.writer, TEXT, text.as_bytes()) {
            let state = self.process.last_words();
            return Err(Failed(format!("{op} cannot be sent ({error}); {state}")));
        }
        Ok(id)
    }

    /// The first message after `mark` that fits, one that has come or one to come.
    /// `Err` names `what` when `patience` is over, and at once when the connection or the
    /// program ends.
    pub fn after(
        &mut self,
        mark: usize,
        what: &str,
        patience: Duration,
        fits: impl Fn(&Value) -> bool,
    ) -> Result<Value, Failed> {
        let begun = Instant::now();
        let mut at = mark;
        let mut received = lock(&self.inbox.received);
        let why = loop {
            while let Some((_, message)) = received.messages.get(at) {
                if fits(message) {
                    self.given.push(at);
                    return Ok(message.clone());
                }
                at += 1;
            }
            if let Some(why) = received.ended {
                break Some(why);
            }
            // Not `until - now`: a patience without an end would be too much for a clock.
            let left = patience.saturating_sub(begun.elapsed());
            if left.is_zero() {
                break None;
            }
            let waited = self.inbox.changed.wait_timeout(received, left);
            received = waited.unwrap_or_else(PoisonError::into_inner).0;
        };
        drop(received);
        Err(Failed(match why {
            Some(why) => format!("{what} did not come: {why}; {}", self.process.last_words()),
            None => format!(
                "{what} did not come within {patience:?}{}",
                self.process.problems()
            ),
        }))
    }

    /// How many messages have come so far, for `after`. One that is still being parsed counts.
    pub fn mark(&self) -> usize {
        self.inbox.arrived.load(Ordering::Acquire)
    }

    /// When this message came, from the start of the program.
    ///
    /// That is when its last byte was here, whatever was done meanwhile. The clock begins
    /// just before the program is started. Of equal messages it is the one that `ask` or
    /// `after` gave last.
    ///
    /// # Panics
    ///
    /// The message is none that `ask` or `after` gave. Any time would be a wrong one.
    pub fn came(&self, message: &Value) -> Duration {
        let received = lock(&self.inbox.received);
        let mut given = self.given.iter().rev().map(|&at| &received.messages[at]);
        let found = given.find(|(_, other)| other == message);
        found.expect("a message that was given, as it was").0
    }

    /// `None` on systems that do not tell.
    pub fn memory(&self) -> Option<Memory> {
        let path = format!("/proc/{}/status", self.process.child.id());
        memory_of(&fs::read_to_string(path).ok()?)
    }

    /// The peak begins anew, at what the program holds now. `false` where the system does
    /// not do that, and when the program has ended: the peak is then still the old one.
    #[must_use = "the peak can still be the old one"]
    pub fn forget_peak(&self) -> bool {
        let path = format!("/proc/{}/clear_refs", self.process.child.id());
        // The system takes it for a program that has ended, too.
        fs::write(path, "5").is_ok() && self.memory().is_some()
    }

    /// Asks it to end, and waits for that. When it had ended already, this tells how.
    ///
    /// On Windows nothing can be asked: it is ended at once there.
    pub fn stop(mut self) -> Result<ExitStatus, Failed> {
        self.process.stop(END_TIME_MAX)
    }

    /// Ends it at once, as a crash does.
    pub fn kill(self) {
        drop(self);
    }
}

impl Drop for Driven {
    fn drop(&mut self) {
        self.process.kill();
        // The threads go on until then.
        let _ = self.connection.shutdown(Shutdown::Both);
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
    }
}

/// In bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    /// `VmHWM`: the highest resident memory since the last `forget_peak`.
    pub peak: u64,
    /// `RssAnon`: what it holds now, without files.
    pub own: u64,
}

/// The memory from `/proc/<pid>/status`.
fn memory_of(status: &str) -> Option<Memory> {
    let bytes = |name: &str| {
        let value = status.lines().find_map(|line| line.strip_prefix(name))?;
        let kib: u64 = value.trim().strip_suffix("kB")?.trim().parse().ok()?;
        Some(kib * 1024)
    };
    Some(Memory {
        peak: bytes("VmHWM:")?,
        own: bytes("RssAnon:")?,
    })
}

/// Takes a file out of the memory of the system.
///
/// `true`: the system was asked, and then a byte at up to 16 places of the file, spread
/// over all of it, was seen to come from the disk. After that the system was asked again,
/// because these reads had brought some pages back. The places between them are not looked at.
///
/// `false`: that was not seen, so the file must be taken to be in memory. So it is for a
/// file system in memory, on systems other than Linux, and where the system does not count
/// what a thread reads from the disk.
///
/// The user must be allowed to write to the file, which stays as it is.
#[must_use = "the file can still be in memory"]
pub fn drop_from_memory(path: &Path) -> bool {
    ask_to_drop(path) && comes_from_disk(path).unwrap_or(false) && ask_to_drop(path)
}

fn ask_to_drop(path: &Path) -> bool {
    // `dd` would make a file that is not there.
    if !path.is_file() {
        return false;
    }
    let mut output = OsStr::new("of=").to_owned();
    output.push(path);
    let asked = Command::new("dd")
        .arg(output)
        .args(["oflag=nocache", "conv=notrunc,fdatasync"])
        .args(["count=0", "status=none"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .status();
    asked.is_ok_and(|status| status.success())
}

/// Whether each read at some places of the file goes to the disk. `None`: that is not known.
fn comes_from_disk(path: &Path) -> Option<bool> {
    const PLACES_MAX: u64 = 16;
    // The system reads ahead. The next place must lie behind that.
    const APART: u64 = 16 << 20;
    // What this thread has made the disk read.
    let read_so_far = || -> Option<u64> {
        let numbers = fs::read_to_string("/proc/thread-self/io").ok()?;
        let mut lines = numbers.lines();
        let bytes = lines.find_map(|line| line.strip_prefix("read_bytes: "))?;
        bytes.parse().ok()
    };
    let mut file = fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let places = size.div_ceil(APART).min(PLACES_MAX);
    for place in 0..places {
        let before = read_so_far()?;
        file.seek(SeekFrom::Start(size / places * place)).ok()?;
        file.read_exact(&mut [0]).ok()?;
        if read_so_far()? == before {
            return Some(false);
        }
    }
    Some(true)
}

// ------------------------------------------------------------------ the process

/// Ends a program when this command is gone, however it ended: one that was killed cannot
/// do that itself. A shell reads from a pipe whose other end is here. The system closes
/// that end with this command, and the shell then kills the program.
///
/// Not on Windows, which has no such shell.
struct Guard(Option<Child>);

impl Guard {
    /// Without a shell nobody guards the program. That is no reason not to work with it.
    fn of(process: u32) -> Self {
        // What Ctrl+C sends goes to the shell, too, and must not end it first.
        const LINES: &str = r#"trap '' HUP INT QUIT TERM; read -r _ || kill -s KILL "$1""#;
        if !cfg!(unix) {
            return Self(None);
        }
        let shell = Command::new("sh")
            .args(["-c", LINES, "sh", &process.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        Self(shell.ok())
    }
}

impl Drop for Guard {
    /// The program has ended. A line lets the shell end without a kill: the number can be
    /// that of another process by now.
    fn drop(&mut self) {
        if let Some(mut shell) = self.0.take() {
            let told = shell.stdin.take().map(|mut pipe| pipe.write_all(b"\n"));
            if !matches!(told, Some(Ok(()))) {
                let _ = shell.kill();
            }
            let _ = shell.wait();
        }
    }
}

/// The program. Dropped, it is killed.
struct Process {
    child: Child,
    /// Let go behind the kill.
    _guard: Guard,
    /// The lines that it prints.
    out: Receiver<String>,
    /// The last lines that it wrote about problems.
    problems: Arc<Mutex<VecDeque<String>>>,
    problems_reader: Option<JoinHandle<()>>,
}

impl Process {
    fn start(program: &Path, args: &[&OsStr], data: &Path) -> Result<Self, Failed> {
        let mut child = Command::new(program)
            .args(["--no-open", "--port", "0"])
            .args(args)
            .env("BIGJSON_DATA_DIR", data)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| Failed(format!("{} cannot start: {error}", program.display())))?;
        let guard = Guard::of(child.id());
        let (sender, out) = channel();
        if let Some(stream) = child.stdout.take() {
            // Read to its end, also when nobody wants a line any more.
            thread::spawn(move || {
                each_line(stream, |line| {
                    let _ = sender.send(line);
                });
            });
        }
        let problems = Arc::new(Mutex::new(VecDeque::new()));
        let problems_reader = child.stderr.take().map(|stream| {
            let problems = Arc::clone(&problems);
            thread::spawn(move || {
                each_line(stream, |line| {
                    let mut problems = lock(&problems);
                    if problems.len() == PROBLEMS_MAX {
                        problems.pop_front();
                    }
                    problems.push_back(line);
                });
            })
        });
        Ok(Self {
            child,
            _guard: guard,
            out,
            problems,
            problems_reader,
        })
    }

    /// The first link that it prints.
    fn link(&mut self, patience: Duration) -> Result<String, Failed> {
        match next_link(&self.out, patience) {
            Ok(link) => Ok(link),
            Err(RecvTimeoutError::Timeout) => Err(Failed(format!(
                "the program printed no link within {patience:?}{}",
                self.problems()
            ))),
            Err(RecvTimeoutError::Disconnected) => Err(Failed(format!(
                "the program printed no link; {}",
                self.last_words()
            ))),
        }
    }

    /// Whether it has ended, and what it wrote about problems. For when its connection or
    /// its output has ended, which can be a moment before it is over itself.
    fn last_words(&mut self) -> String {
        let begun = Instant::now();
        let mut status = None;
        while begun.elapsed() < LAST_WORDS_TIME_MAX {
            if status.is_none() {
                status = self.child.try_wait().ok().flatten();
            }
            let has_read_all = self
                .problems_reader
                .as_ref()
                .is_none_or(JoinHandle::is_finished);
            if status.is_some() && has_read_all {
                break;
            }
            thread::sleep(LOOK_AGAIN);
        }
        let state = status.map_or_else(
            || "the program is still running".to_owned(),
            |status| format!("the program has ended ({status})"),
        );
        state + &self.problems()
    }

    /// The end of a sentence with what it wrote about problems, or nothing.
    fn problems(&self) -> String {
        let problems = lock(&self.problems);
        if problems.is_empty() {
            return String::new();
        }
        let lines: Vec<&str> = problems.iter().map(String::as_str).collect();
        format!(". It said: {}", lines.join(" / "))
    }

    fn stop(&mut self, patience: Duration) -> Result<ExitStatus, Failed> {
        let begun = Instant::now();
        let mut was_asked = false;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return Ok(status),
                Ok(None) => {}
                Err(error) => return Err(Failed(format!("the program cannot be asked: {error}"))),
            }
            if !was_asked {
                interrupt(&mut self.child)?;
                was_asked = true;
            }
            if begun.elapsed() >= patience {
                self.kill();
                return Err(Failed(format!(
                    "the program did not end within {patience:?}, so it was killed{}",
                    self.problems()
                )));
            }
            thread::sleep(LOOK_AGAIN);
        }
    }

    fn kill(&mut self) {
        // Both fail when it has ended.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.kill();
    }
}

/// What the process runs when that is not this very file. For a script it is the shell.
/// `None` where the system does not tell, and for one that had ended before the first look.
///
/// One look is not enough: on one of the machines of GitHub the first one found something
/// else once. A script stays one, however often it is looked at, and it was one when it ends
/// meanwhile: what it has started in the background goes on.
fn runs_instead(program: &Path, process: u32) -> Option<PathBuf> {
    let begun = Instant::now();
    let mut seen = None;
    loop {
        let Ok(runs) = fs::read_link(format!("/proc/{process}/exe")) else {
            return seen;
        };
        if fs::canonicalize(program).is_ok_and(|program| program == runs) {
            return None;
        }
        if begun.elapsed() > SETTLE_TIME_MAX {
            return Some(runs);
        }
        seen = Some(runs);
        thread::sleep(LOOK_AGAIN);
    }
}

/// Sends what `Ctrl+C` sends. Through the shell, which has `kill` everywhere: the standard
/// library can only end a program at once.
#[cfg(unix)]
fn interrupt(child: &mut Child) -> Result<(), Failed> {
    let id = child.id().to_string();
    let sent = Command::new("sh")
        .args(["-c", r#"kill -s INT "$1""#, "sh", &id])
        .stderr(Stdio::null())
        .status();
    // It has not been waited for, so its number is still its own, also when it has ended.
    match sent {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(Failed(format!(
            "the program cannot be asked to end ({status})"
        ))),
        Err(error) => Err(Failed(format!(
            "the program cannot be asked to end: {error}"
        ))),
    }
}

#[cfg(not(unix))]
fn interrupt(child: &mut Child) -> Result<(), Failed> {
    child
        .kill()
        .map_err(|error| Failed(format!("the program cannot be ended: {error}")))
}

/// Reads to the end, so that the other side never waits for room.
fn each_line(stream: impl Read, mut take: impl FnMut(String)) {
    let mut lines = BufReader::new(stream);
    let mut line = Vec::new();
    while matches!(lines.read_until(b'\n', &mut line), Ok(1..)) {
        take(String::from_utf8_lossy(&line).trim_end().to_owned());
        line.clear();
    }
}

/// The first link among the lines.
fn next_link(lines: &Receiver<String>, patience: Duration) -> Result<String, RecvTimeoutError> {
    let begun = Instant::now();
    loop {
        let line = lines.recv_timeout(patience.saturating_sub(begun.elapsed()))?;
        if line.starts_with("http://") && line.contains("/?t=") {
            return Ok(line);
        }
    }
}

// --------------------------------------------------------------- the connection

#[derive(Default)]
struct Inbox {
    /// How many messages have come, those included that are not parsed yet.
    arrived: AtomicUsize,
    received: Mutex<Received>,
    changed: Condvar,
}

#[derive(Default)]
struct Received {
    /// Every message that was parsed, and when it came.
    messages: Vec<(Duration, Value)>,
    /// Why no more will come.
    ended: Option<&'static str>,
}

const ENDED: &str = "the connection has ended";
const UNREADABLE: &str = "a message cannot be read";

/// Opens the link as a browser does, and then the WebSocket with the cookie from it.
fn connect(link: &str, patience: Duration) -> Result<BufReader<TcpStream>, Failed> {
    let refused = |what: &str| Failed(format!("the server refused {what}"));
    let failed = |error: io::Error| Failed(format!("the server does not answer: {error}"));
    let (address, query) = link
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(host, query)| Some((host.parse::<SocketAddr>().ok()?, query)))
        .ok_or_else(|| Failed("the link of the program cannot be read".to_owned()))?;

    let page = format!("GET /{query} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    let (status, headers, _) = exchange(address, &page, patience).map_err(failed)?;
    if status != 200 {
        return Err(refused(&format!("the link ({status})")));
    }
    // The cookie is named after the port. It is sent back as it is given.
    let cookie = headers.iter().find(|(name, _)| name == "set-cookie");
    let cookie = cookie.and_then(|(_, value)| value.split(';').next());
    let cookie = cookie.ok_or_else(|| refused("a cookie"))?;

    let upgrade = format!(
        "GET /ws HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: {cookie}\r\n\
         Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    let (status, _, stream) = exchange(address, &upgrade, patience).map_err(failed)?;
    if status != 101 {
        return Err(refused(&format!("the connection ({status})")));
    }
    // From here on a thread waits for whatever comes, however long that takes.
    stream.get_ref().set_read_timeout(None).map_err(failed)?;
    Ok(stream)
}

type Headers = Vec<(String, String)>;

/// Sends a request on a connection of its own and reads the head of the answer: its status,
/// its headers with their names in lower case, and the connection behind them.
fn exchange(
    address: SocketAddr,
    request: &str,
    patience: Duration,
) -> io::Result<(u16, Headers, BufReader<TcpStream>)> {
    let mut stream = TcpStream::connect_timeout(&address, patience)?;
    // Requests are small, and none may wait for the next one.
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(patience))?;
    stream.set_write_timeout(Some(patience))?;
    stream.write_all(request.as_bytes())?;
    let mut stream = BufReader::with_capacity(1 << 16, stream);
    let mut line = || {
        let mut line = String::new();
        if stream.read_line(&mut line)? == 0 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        Ok(line.trim_end().to_owned())
    };
    let status = line()?;
    let status = status.split(' ').nth(1).and_then(|code| code.parse().ok());
    let status = status.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    let mut headers = Vec::new();
    loop {
        let line = line()?;
        if line.is_empty() {
            return Ok((status, headers, stream));
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
}

/// What the thread that reads hands to the one that parses.
enum Frame {
    /// A message, and when its last byte was here.
    Message(Duration, Vec<u8>),
    /// Nothing more will come, for this reason.
    End(&'static str),
}

/// Reads until no more can come. It notes the times, so it never waits for a parser or for
/// the lock of the messages: `after` holds that while it looks at them.
fn read_messages(
    mut stream: BufReader<TcpStream>,
    began: Instant,
    inbox: &Inbox,
    writer: &Mutex<TcpStream>,
    frames: &Sender<Frame>,
) {
    let why = loop {
        let Ok((first, bytes)) = read_frame(&mut stream) else {
            break ENDED;
        };
        let came = began.elapsed();
        // The bit in front says that this is the last part of a message. bigjson sends
        // each message in one.
        match (first & 0x80 != 0, first & 0x0f) {
            (true, TEXT) => {
                inbox.arrived.fetch_add(1, Ordering::Release);
                if frames.send(Frame::Message(came, bytes)).is_err() {
                    return;
                }
            }
            (true, PING) => {
                if write_frame(writer, PONG, &bytes).is_err() {
                    break ENDED;
                }
            }
            (true, PONG) => {}
            (true, CLOSE) => break ENDED,
            _ => break UNREADABLE,
        }
    };
    let _ = frames.send(Frame::End(why));
}

/// Puts every message into the inbox, and at last why no more will come.
fn parse_messages(frames: &Receiver<Frame>, inbox: &Inbox) {
    let why = loop {
        match frames.recv() {
            Ok(Frame::Message(came, bytes)) => {
                let Ok(message) = serde_json::from_slice(&bytes) else {
                    break UNREADABLE;
                };
                lock(&inbox.received).messages.push((came, message));
                inbox.changed.notify_all();
            }
            Ok(Frame::End(why)) => break why,
            Err(_) => break ENDED,
        }
    };
    lock(&inbox.received).ended = Some(why);
    inbox.changed.notify_all();
}

/// The first byte of a frame, and what it holds. A server masks nothing.
fn read_frame(stream: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut head = [0; 2];
    stream.read_exact(&mut head)?;
    let length = match head[1] {
        126 => {
            let mut length = [0; 2];
            stream.read_exact(&mut length)?;
            u64::from(u16::from_be_bytes(length))
        }
        127 => {
            let mut length = [0; 8];
            stream.read_exact(&mut length)?;
            u64::from_be_bytes(length)
        }
        length => u64::from(length),
    };
    let mut bytes = Vec::new();
    // Not all of the room at once: the length may be a wrong one.
    if stream.take(length).read_to_end(&mut bytes)? as u64 != length {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok((head[0], bytes))
}

fn write_frame(writer: &Mutex<TcpStream>, kind: u8, bytes: &[u8]) -> io::Result<()> {
    let mut frame = Vec::with_capacity(bytes.len() + 14);
    frame.push(0x80 | kind);
    // A client has to mask what it sends. With zeros the bytes stay as they are.
    if let Ok(length @ 0..126) = u8::try_from(bytes.len()) {
        frame.push(0x80 | length);
    } else if let Ok(length) = u16::try_from(bytes.len()) {
        frame.push(0x80 | 126);
        frame.extend(length.to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend((bytes.len() as u64).to_be_bytes());
    }
    frame.extend([0; 4]);
    frame.extend(bytes);
    lock(writer).write_all(&frame)
}

/// A thread that panicked while it held the lock has left nothing half done.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The limits that a test from outside would have to wait for. `tests/drive.rs` has the
/// others.
#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    const SHORT: Duration = Duration::from_millis(20);

    #[test]
    fn a_link_is_not_waited_for_without_end() {
        let (sender, lines) = channel();
        sender
            .send("Press Ctrl+C to stop bigjson".to_owned())
            .unwrap();
        assert_eq!(next_link(&lines, SHORT), Err(RecvTimeoutError::Timeout));
        let link = "http://127.0.0.1:4191/?t=00";
        sender.send(link.to_owned()).unwrap();
        assert_eq!(next_link(&lines, SHORT).as_deref(), Ok(link));
    }

    #[test]
    fn a_silent_server_is_not_waited_for_without_end() {
        // The system takes the connection, and nobody answers.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let link = format!("http://{}/?t=00", listener.local_addr().unwrap());
        // On a thread, so that the test itself has an end.
        let (sender, result) = channel();
        thread::spawn(move || sender.send(connect(&link, SHORT).map(drop)));
        let result = result.recv_timeout(Duration::from_secs(20));
        let Failed(words) = result.expect("an end").unwrap_err();
        assert!(words.contains("does not answer"), "{words}");
    }

    #[test]
    fn a_connection_may_be_silent_for_any_time() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let link = format!("http://{}/?t=00", listener.local_addr().unwrap());
        // Both are answered before they are asked: the system keeps what was written.
        let server = thread::spawn(move || {
            for answer in [
                "HTTP/1.1 200 OK\r\nset-cookie: a=b\r\n\r\n",
                "HTTP/1.1 101 Switching Protocols\r\n\r\n",
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                stream.write_all(answer.as_bytes()).unwrap();
                // Until the other side has gone.
                let _ = stream.read_to_end(&mut Vec::new());
            }
        });
        let stream = connect(&link, Duration::from_secs(20)).unwrap();
        assert_eq!(stream.get_ref().read_timeout().unwrap(), None);
        drop(stream);
        server.join().unwrap();
    }

    #[cfg(unix)]
    fn shell(lines: &str) -> Child {
        let mut child = Command::new("sh");
        child.args(["-c", lines]).stdout(Stdio::piped());
        child.spawn().unwrap()
    }

    #[test]
    #[cfg(unix)]
    fn the_last_words_are_waited_for() {
        let problems = Arc::new(Mutex::new(VecDeque::new()));
        let said = Arc::clone(&problems);
        // The program is over before all of its words have been read.
        let late = thread::spawn(move || {
            thread::sleep(SHORT);
            lock(&said).push_back("no room".to_owned());
        });
        let mut child = shell("exit 3");
        child.wait().unwrap();
        let mut process = Process {
            child,
            _guard: Guard(None),
            out: channel().1,
            problems,
            problems_reader: Some(late),
        };
        let words = process.last_words();
        assert!(words.contains("has ended"), "{words}");
        assert!(words.ends_with("It said: no room"), "{words}");
    }

    #[test]
    #[cfg(unix)]
    fn a_program_that_does_not_end_is_killed() {
        let deaf = "trap '' INT; echo deaf; i=0; \
                    while [ $i -lt 200 ]; do sleep 0.1; i=$((i + 1)); done";
        let mut child = shell(deaf);
        let out = BufReader::new(child.stdout.take().unwrap());
        assert_eq!(out.lines().next().unwrap().unwrap(), "deaf");
        let mut process = Process {
            child,
            _guard: Guard(None),
            out: channel().1,
            problems: Arc::default(),
            problems_reader: None,
        };
        let Failed(words) = process.stop(SHORT).unwrap_err();
        assert!(words.contains("did not end"), "{words}");
        assert!(process.child.try_wait().unwrap().is_some());
    }

    /// Its number can be that of another process by then.
    #[test]
    #[cfg(unix)]
    fn a_guard_that_is_let_go_kills_nothing() {
        let mut child =
            shell("echo runs; i=0; while [ $i -lt 200 ]; do sleep 0.1; i=$((i + 1)); done");
        let out = BufReader::new(child.stdout.take().unwrap());
        assert_eq!(out.lines().next().unwrap().unwrap(), "runs");
        // The shell has ended when this returns.
        drop(Guard::of(child.id()));
        let ended = child.try_wait().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(ended.is_none(), "{ended:?}");
    }

    #[test]
    fn memory_is_read_from_the_status() {
        let status = "Name:\tbigjson\nVmHWM:\t   12 kB\nVmRSS:\t 11 kB\nRssAnon:\t    3 kB\n";
        let memory = Memory {
            peak: 12 << 10,
            own: 3 << 10,
        };
        assert_eq!(memory_of(status), Some(memory));
        // One that has ended has no memory.
        assert_eq!(memory_of("Name:\tbigjson\nState:\tZ (zombie)\n"), None);
    }
}
