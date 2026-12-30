//! A browser tab: a small WebSocket client that keeps what it did not ask for.

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::PATIENCE;
use super::http::{connect, read_head};

const TEXT: u8 = 1;
const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;

pub struct Tab {
    stream: TcpStream,
    /// What a thread reads, until the connection ends. It waits without a limit: after a read
    /// that was given up, Windows does not say what state the socket is in, and it can fail.
    bytes: Receiver<io::Result<Vec<u8>>>,
    received: Vec<u8>,
    last_id: u64,
    /// How long it waits for one message. Reached only when something is wrong.
    pub patience: Duration,
    /// Messages that were read and not asked for yet, in their order.
    pub waiting: VecDeque<Value>,
}

impl Tab {
    /// Asks for the upgrade with these headers beside those of the WebSocket.
    pub fn upgrade(address: SocketAddr, lines: &[&str]) -> Result<Self, u16> {
        let mut stream = connect(address);
        let head = format!(
            "GET /ws HTTP/1.1\r\n{}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
            lines.join("\r\n")
        );
        stream.write_all(head.as_bytes()).expect("the head is sent");
        let (status, _) = read_head(&mut stream);
        if status != 101 {
            return Err(status);
        }
        stream.set_read_timeout(None).expect("a limit can be taken");
        let reader = stream.try_clone().expect("a second handle");
        // Nothing is read ahead of the test but one piece: some of them are slow tabs.
        let (tell, bytes) = sync_channel(0);
        thread::spawn(move || read_all(reader, &tell));
        Ok(Self {
            stream,
            bytes,
            received: Vec::new(),
            last_id: 0,
            patience: PATIENCE,
            waiting: VecDeque::new(),
        })
    }

    // ------------------------------------------------------------------ sends

    pub fn send_text(&mut self, text: &str) {
        self.send_frame(TEXT, text.as_bytes());
    }

    pub fn send_binary(&mut self, bytes: &[u8]) {
        self.send_frame(BINARY, bytes);
    }

    fn send_frame(&mut self, kind: u8, bytes: &[u8]) {
        // A page has to mask what it sends. With zeros the bytes stay.
        let mut frame = vec![0x80 | kind];
        match bytes.len() {
            length @ 0..126 => frame.push(0x80 | u8::try_from(length).expect("small")),
            length @ 126..=0xffff => {
                frame.push(0x80 | 126);
                frame.extend(u16::try_from(length).expect("small").to_be_bytes());
            }
            length => {
                frame.push(0x80 | 127);
                frame.extend((length as u64).to_be_bytes());
            }
        }
        frame.extend([0; 4]);
        frame.extend(bytes);
        self.stream.write_all(&frame).expect("the frame is sent");
    }

    /// Sends a request and gives its id.
    pub fn send(&mut self, op: &str, fields: Value) -> u64 {
        self.last_id += 1;
        let mut message = fields;
        message["id"] = self.last_id.into();
        message["op"] = op.into();
        self.send_text(&message.to_string());
        self.last_id
    }

    // --------------------------------------------------------------- receives

    /// The next message that `fits`. The others stay in line.
    pub fn next_that(&mut self, what: &str, fits: impl Fn(&Value) -> bool) -> Value {
        let until = Instant::now() + self.patience;
        let mut seen = 0;
        loop {
            if let Some(at) = (seen..self.waiting.len()).find(|&at| fits(&self.waiting[at])) {
                return self.waiting.remove(at).expect("it was just there");
            }
            seen = self.waiting.len();
            let left = until.saturating_duration_since(Instant::now());
            assert!(
                self.read(left),
                "no {what} came. In line: {:?}",
                self.names()
            );
        }
    }

    /// The names of what is in line, for messages of a test that failed.
    pub fn names(&self) -> Vec<String> {
        let name = |message: &Value| match message.get("ev") {
            Some(name) => format!("{name}"),
            None => format!("answer {}", message["re"]),
        };
        self.waiting.iter().map(name).collect()
    }

    /// The answer to a request, or its error.
    pub fn answer(&mut self, id: u64) -> Value {
        self.next_that(&format!("answer to {id}"), |message| {
            message["re"] == id && message["ev"] != "view.records"
        })
    }

    pub fn event(&mut self, name: &str) -> Value {
        self.next_that(name, |message| message["ev"] == name)
    }

    /// Sends a request and waits for its answer.
    pub fn ask(&mut self, op: &str, fields: Value) -> Value {
        let id = self.send(op, fields);
        let answer = self.answer(id);
        assert!(answer.get("ev").is_none(), "{op} failed: {answer}");
        answer
    }

    /// Sends a request that has to fail, and gives the code of the error.
    pub fn refused(&mut self, op: &str, fields: Value) -> String {
        let id = self.send(op, fields);
        let error = self.answer(id);
        assert_eq!(error["ev"], "error", "{op} did not fail: {error}");
        assert_ne!(error["message"], "", "an error says something");
        error["code"].as_str().expect("a code").to_owned()
    }

    /// Reads whatever comes in this time.
    pub fn listen(&mut self, time: Duration) {
        let until = Instant::now() + time;
        while self.read(until.saturating_duration_since(Instant::now())) {}
    }

    /// Whether the server has ended the connection.
    pub fn is_closed(&mut self) -> bool {
        let until = Instant::now() + PATIENCE;
        loop {
            match self.frame(until.saturating_duration_since(Instant::now())) {
                Ok(Some((CLOSE, _))) | Err(_) => return true,
                Ok(Some(_)) => {}
                Ok(None) => return false,
            }
        }
    }

    /// Reads one message into the line. `false` when none came in time.
    fn read(&mut self, time: Duration) -> bool {
        let until = Instant::now() + time;
        loop {
            match self.frame(until.saturating_duration_since(Instant::now())) {
                Ok(Some((TEXT, bytes))) => {
                    let message = serde_json::from_slice(&bytes).expect("a message is JSON");
                    self.waiting.push_back(message);
                    return true;
                }
                Ok(Some((PING, _))) => {}
                Ok(Some((kind, _))) => panic!("a frame of the kind {kind}"),
                Ok(None) => return false,
                Err(end) => panic!("{end}"),
            }
        }
    }

    /// `None` when the time is over, and how the connection has ended.
    fn frame(&mut self, time: Duration) -> Result<Option<(u8, Vec<u8>)>, String> {
        let until = Instant::now() + time;
        loop {
            if let Some((kind, start, end)) = self.whole_frame() {
                let bytes = self.received[start..end].to_vec();
                self.received.drain(..end);
                return Ok(Some((kind, bytes)));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            match self.bytes.recv_timeout(left) {
                Ok(Ok(bytes)) => self.received.extend(bytes),
                Ok(Err(error)) => return Err(format!("the connection has failed: {error}")),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("the server ended the connection".to_owned());
                }
            }
        }
    }

    /// The kind of the first frame, and where its bytes start and end.
    fn whole_frame(&self) -> Option<(u8, usize, usize)> {
        let received = &self.received;
        let (&first, &second) = (received.first()?, received.get(1)?);
        assert_eq!(first & 0xf0, 0x80, "the server sends whole messages");
        assert_eq!(second & 0x80, 0, "a server does not mask");
        let (start, length) = match second {
            126 => {
                let bytes = received.get(2..4)?.try_into().expect("two bytes");
                (4, u64::from(u16::from_be_bytes(bytes)))
            }
            127 => {
                let bytes = received.get(2..10)?.try_into().expect("eight bytes");
                (10, u64::from_be_bytes(bytes))
            }
            length => (2, u64::from(length)),
        };
        let end = start + usize::try_from(length).expect("it fits into memory");
        (received.len() >= end).then_some((first & 0x0f, start, end))
    }

    // -------------------------------------------------------- common requests

    pub fn open(&mut self, path: &str) -> Value {
        self.ask("file.open", json!({ "path": path }))["file"].take()
    }

    /// Opens a view on the whole file.
    pub fn view(&mut self, file: &Value) -> Value {
        self.view_in(file, json!([]))
    }

    pub fn view_in(&mut self, file: &Value, container: Value) -> Value {
        let fields = json!({ "file": file["id"], "container": container, "spec": null });
        self.ask("view.open", fields)["view"].take()
    }

    /// Opens a view on the whole file with a filter.
    pub fn filter(&mut self, file: &Value, text: &str) -> Value {
        self.filter_in(file, json!([]), text)
    }

    pub fn filter_in(&mut self, file: &Value, container: Value, text: &str) -> Value {
        self.ask("view.open", with_filter(file, container, text))["view"].take()
    }

    /// The next `view.count` of a view that `fits`. Those before it are dropped.
    pub fn count_that(&mut self, view: &Value, what: &str, fits: impl Fn(&Value) -> bool) -> Value {
        let id = view["id"].clone();
        loop {
            let count = self.next_that(what, |message| {
                message["ev"] == "view.count" && message["view"] == id
            });
            if fits(&count) {
                return count;
            }
        }
    }

    /// The count of a view when every record was tested.
    pub fn counted(&mut self, view: &Value) -> Value {
        self.count_that(view, "view.count with done", |count| count["done"] == true)
    }

    /// The records of a window up to its last part, and that part. The answer
    /// was not read yet.
    pub fn whole_window(&mut self, id: u64) -> (Vec<Value>, Value) {
        let mut part = self.answer(id);
        assert_ne!(part["ev"], "error", "{part}");
        let mut all = Vec::new();
        loop {
            all.extend(part["records"].as_array().expect("a list").clone());
            if part["end"] != "pending" {
                return (all, part);
            }
            part = self.late(id);
        }
    }

    /// The next `view.records` of a window, or its error.
    pub fn late(&mut self, id: u64) -> Value {
        self.next_that(&format!("late records of {id}"), |message| {
            message["re"] == id && message.get("ev").is_some()
        })
    }

    /// Waits for the answer to a further request. What the server had to say
    /// before it is in line then.
    pub fn settle(&mut self) {
        self.ask("fs.recent", json!({}));
    }

    pub fn window(&mut self, view: &Value, from: Value, dir: i32, count: u64) -> Value {
        self.ask("view.window", window(view, from, dir, count))
    }

    /// The last `index.progress` of a file's own container.
    pub fn indexed(&mut self, file: &Value) -> Value {
        let id = file["id"].clone();
        self.next_that("index.progress with done", move |message| {
            message["ev"] == "index.progress"
                && message["file"] == id
                && message["container"] == json!([])
                && message["done"] == true
        })
    }
}

/// The fields of a `view.window` whose first record is wanted, too.
pub fn window(view: &Value, from: Value, dir: i32, count: u64) -> Value {
    json!({
        "view": view["id"], "from": from, "dir": dir, "count": count, "inclusive": true,
    })
}

/// One field of all records of an answer.
pub fn each(answer: &Value, field: &str) -> Vec<Value> {
    let records = answer["records"].as_array().expect("a list of records");
    records.iter().map(|record| record[field].clone()).collect()
}

/// The fields of a `view.open` with a filter.
pub fn with_filter(file: &Value, container: Value, text: &str) -> Value {
    json!({
        "file": file["id"],
        "container": container,
        "spec": { "mode": "filter", "text": text },
    })
}

impl Drop for Tab {
    fn drop(&mut self) {
        // The thread that reads has a handle of its own.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Reads until the connection ends or nobody listens any more.
fn read_all(mut stream: TcpStream, tell: &SyncSender<io::Result<Vec<u8>>>) {
    loop {
        let mut buffer = vec![0; 1 << 16];
        let read = match stream.read(&mut buffer) {
            Ok(0) => return,
            Ok(count) => {
                buffer.truncate(count);
                Ok(buffer)
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => Err(error),
        };
        let is_last = read.is_err();
        if tell.send(read).is_err() || is_last {
            return;
        }
    }
}
