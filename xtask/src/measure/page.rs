//! What `measure` and `large` do with the program: they speak with it as a page does.

use std::cell::RefCell;
use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::drive::{Driven, Failed, Memory, drop_from_memory};
use crate::generate::random::Rng;

/// The shipped program, in the folder that cargo builds into.
const SHIPPED: &str = "x86_64-unknown-linux-musl/release/bigjson";

/// The normal build there.
const NORMAL: &str = "release/bigjson";

/// How that one is made.
const HOW_TO_BUILD: &str = "\
Build it, the page first:
  (cd web && npm ci && npm run build)
  rustup target add x86_64-unknown-linux-musl
  cargo build --release -p bigjson --target x86_64-unknown-linux-musl
It needs a C compiler for that target, such as musl-tools of Ubuntu.
On other systems, and for another build, name the program with --program.";

/// How long an index, a count or an export may take. Reached only when something is wrong.
pub const LONG_WAIT: Duration = Duration::from_secs(1200);

/// Between two looks at something that tells nobody when it changes.
pub const LOOK_AGAIN: Duration = Duration::from_millis(10);

/// The first start of PowerShell on a computer can take many seconds.
const SHELL_TIME_MAX: Duration = Duration::from_secs(60);

/// How often the system is asked to forget a file. On a busy machine a page that somebody
/// has in hand at that moment stays.
const COOL_TRIES: usize = 20;

/// The most records that a page asks for at once.
pub const WINDOW: u64 = 200;

/// The program to measure: `given`, or the shipped one. It never is the normal build unless
/// that was named.
pub fn program(given: Option<&Path>) -> Result<PathBuf, Failed> {
    let program = given.map_or_else(|| target().join(SHIPPED), Path::to_owned);
    if program.is_file() {
        return Ok(program);
    }
    Err(Failed(match given {
        Some(_) => format!("{} is not there", program.display()),
        None => format!(
            "The shipped program is not built: {}\n{HOW_TO_BUILD}",
            program.display()
        ),
    }))
}

/// The normal build, when there is one.
pub fn normal_program() -> Option<PathBuf> {
    Some(target().join(NORMAL)).filter(|program| program.is_file())
}

/// The folder that cargo builds into, under the current folder as for `gen`.
fn target() -> PathBuf {
    env::var_os("CARGO_TARGET_DIR").map_or_else(|| PathBuf::from("target"), PathBuf::from)
}

/// Judges how a program has ended that was stopped.
fn ended(status: ExitStatus, was_asked: bool) -> Result<(), Failed> {
    if status.success() || !was_asked {
        return Ok(());
    }
    Err(Failed(format!("the program ended with {status}")))
}

/// A failure of the disk, with what was being done.
pub fn failed(what: &str) -> impl FnOnce(io::Error) -> Failed + '_ {
    move |error| Failed(format!("{what}: {error}"))
}

/// Takes a file out of memory, or says that this is not possible here.
pub fn cool(path: &Path) -> Result<(), Failed> {
    if is_done_at_last(|| drop_from_memory(path)) {
        return Ok(());
    }
    Err(Failed(
        "the system does not take the file out of memory".to_owned(),
    ))
}

fn is_done_at_last(mut ask: impl FnMut() -> bool) -> bool {
    (0..COOL_TRIES).any(|round| {
        if round > 0 {
            thread::sleep(LOOK_AGAIN);
        }
        ask()
    })
}

/// Reads a file, so that it is in memory if there is room.
pub fn warm(path: &Path) -> Result<(), Failed> {
    let why = "the file cannot be read";
    let mut file = File::open(path).map_err(failed(why))?;
    let mut part = vec![0; 1 << 20];
    while file.read(&mut part).map_err(failed(why))? > 0 {}
    Ok(())
}

/// The size of a file.
pub fn size_of(path: &Path) -> Result<u64, Failed> {
    let about = fs::metadata(path).map_err(failed("the file is not there"))?;
    Ok(about.len())
}

/// The bytes that are free on the disk of a folder. `None` where the system does not tell.
pub fn free_space(folder: &Path) -> Option<u64> {
    if cfg!(windows) {
        // A `df` of Git for Windows does not know paths that begin with `\\?\`.
        let drive = drive_of(&fs::canonicalize(folder).ok()?)?;
        // Its answer is a number in every language of the system.
        let ask = format!("[IO.DriveInfo]::new('{drive}').AvailableFreeSpace");
        let options = ["-NoProfile", "-NonInteractive", "-Command", &ask];
        let mut shell = Command::new("powershell.exe");
        let told = told_within(shell.args(options), SHELL_TIME_MAX)?;
        return told.trim().parse().ok();
    }
    let told = Command::new("df").arg("-Pk").arg(folder).output().ok()?;
    free_in(&String::from_utf8_lossy(&told.stdout))
}

/// What a command prints, which is a few words. `None` when it does not end in time: then it is
/// killed.
fn told_within(command: &mut Command, patience: Duration) -> Option<String> {
    let begun = Instant::now();
    let streams = command.stdin(Stdio::null()).stderr(Stdio::null());
    let mut child = streams.stdout(Stdio::piped()).spawn().ok()?;
    while matches!(child.try_wait(), Ok(None)) {
        if begun.elapsed() >= patience {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(LOOK_AGAIN);
    }
    let told = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&told.stdout).into_owned())
}

/// The letter of the drive that a path of Windows begins with.
fn drive_of(path: &Path) -> Option<char> {
    match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(char::from(letter)),
            _ => None,
        },
        _ => None,
    }
}

/// The number before the share in the last line of `df -Pk`: both names around the numbers
/// can have blanks.
fn free_in(told: &str) -> Option<u64> {
    let words: Vec<_> = told.lines().last()?.split_whitespace().collect();
    let share = words.iter().rposition(|word| {
        word.strip_suffix('%')
            .is_some_and(|share| share.parse::<u8>().is_ok())
    })?;
    let kib: u64 = words.get(share.checked_sub(1)?)?.parse().ok()?;
    kib.checked_mul(1024)
}

/// Copies a file with `cp`, brings the copy to the disk, and gives the time of both. On
/// Linux it shares no blocks with the first one: that would be no copy.
pub fn copy_to_disk(from: &Path, to: &Path) -> Result<Duration, Failed> {
    let begun = Instant::now();
    let mut copy = Command::new("cp");
    if cfg!(target_os = "linux") {
        copy.arg("--reflink=never");
    }
    let status = copy.arg(from).arg(to).stdin(Stdio::null()).status();
    let status = status.map_err(failed("cp cannot start"))?;
    if !status.success() {
        return Err(Failed(format!("the file cannot be copied ({status})")));
    }
    File::options()
        .write(true)
        .open(to)
        .and_then(|file| file.sync_all())
        .map_err(failed("the copy cannot be brought to the disk"))?;
    Ok(begun.elapsed())
}

/// Whether a file has the name that a save gives to one that it has not finished.
pub fn is_unfinished(name: &str, target: &str) -> bool {
    name.strip_prefix('.')
        .and_then(|name| name.strip_prefix(target))
        .is_some_and(|rest| rest.starts_with(".bigjson-") && rest.ends_with(".tmp"))
}

/// What kind of disk has this folder, as far as Linux tells it.
pub fn disk(folder: &Path) -> &'static str {
    device(folder).map_or("unknown", |path| disk_of(&path.to_string_lossy()))
}

/// Where Linux lists the device of a folder.
#[cfg(target_os = "linux")]
fn device(folder: &Path) -> Option<PathBuf> {
    let number = std::os::unix::fs::MetadataExt::dev(&fs::metadata(folder).ok()?);
    let major = (number >> 8 & 0xfff) | (number >> 32 & !0xfff);
    let minor = (number & 0xff) | (number >> 12 & !0xff);
    fs::canonicalize(format!("/sys/dev/block/{major}:{minor}")).ok()
}

#[cfg(not(target_os = "linux"))]
fn device(_folder: &Path) -> Option<PathBuf> {
    None
}

fn disk_of(device: &str) -> &'static str {
    let kinds = [
        ("/virtio", "a virtual one"),
        ("/nvme", "NVMe"),
        ("/ata", "SATA"),
        ("/usb", "USB"),
    ];
    let found = kinds.iter().find(|(part, _)| device.contains(part));
    found.map_or("unknown", |(_, kind)| kind)
}

/// Shares between 0 and 1, the same ones each time.
pub struct Places {
    seed: u64,
    next: u64,
}

impl Places {
    pub fn new(seed: u64) -> Self {
        Self { seed, next: 0 }
    }
}

impl Iterator for Places {
    type Item = f64;

    fn next(&mut self) -> Option<f64> {
        self.next += 1;
        Some(Rng::new(self.seed, self.next, 0x2545_f491).float())
    }
}

/// Bytes as MB. No size here comes near the 53 bits of a float.
pub fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}

/// A share of a number, rounded down.
pub fn part(of: u64, share: f64) -> u64 {
    (of as f64 * share) as u64
}

/// Every look at an answer that a command has: what it says is not believed without them.
///
/// With `spoiled` each of them finds a fault, so that a test sees all that there are: one that
/// was taken out is missing then.
#[derive(Default)]
pub struct Looks {
    spoiled: bool,
    /// Added to a limit of time, so many times. 0, but for a test of a command.
    more_time: u32,
    wrong: RefCell<Vec<String>>,
}

impl Looks {
    pub fn new(spoiled: bool) -> Self {
        Self {
            spoiled,
            more_time: 0,
            wrong: RefCell::default(),
        }
    }

    /// With limits of time that are so many times as long.
    pub fn with_time(self, times: u32) -> Self {
        let more_time = times.saturating_sub(1);
        Self { more_time, ..self }
    }

    /// Whether something is as it has to be, and what is said when it is not.
    pub fn is_so(&self, is_right: bool, fault: &str) {
        if is_right == self.spoiled {
            self.wrong.borrow_mut().push(fault.to_owned());
        }
    }

    /// A number that is known from elsewhere.
    pub fn is_known(&self, what: &str, found: &Value, known: u64) {
        let known = known + u64::from(self.spoiled);
        if found.as_u64() != Some(known) {
            let fault = format!("{what}: {found}, and it should be {known}");
            self.wrong.borrow_mut().push(fault);
        }
    }

    /// A time that a command does not accept, however busy the machine is.
    pub fn is_within(&self, what: &str, took: Duration, most: Duration) {
        let most = match self.spoiled {
            true => Duration::ZERO,
            false => most + most * self.more_time,
        };
        if took > most {
            let fault = format!("{what} took {:.1} ms", took.as_secs_f64() * 1e3);
            self.wrong.borrow_mut().push(fault);
        }
    }

    pub fn found_nothing(&self) -> bool {
        self.wrong.borrow().is_empty()
    }

    /// Everything that was wrong since the last time.
    pub fn take(&self) -> Option<String> {
        let wrong = self.wrong.take();
        (!wrong.is_empty()).then(|| wrong.join("; "))
    }
}

/// What a filter has found.
pub struct Count {
    pub matched: u64,
    pub checked: u64,
    /// The share that indexes on fields answered.
    pub from_index: f64,
    /// From sending `view.open` to the last `view.count`.
    pub took: Duration,
}

/// A filter that was opened and is counted meanwhile.
pub struct Counting {
    pub view: Value,
    /// The number of its `view.open`, for `cancel`.
    pub request: u64,
    text: String,
    sent: Duration,
    mark: usize,
}

/// A running program, as a page has it.
pub struct Page {
    pub driven: Driven,
    /// Just before the program was started: the zero of all times.
    zero: Instant,
    /// Its number, where the system tells.
    process: Option<u32>,
}

impl Page {
    /// Starts the program with folders of its own below `data`.
    pub fn start(program: &Path, args: &[&OsStr], data: &Path) -> Result<Self, Failed> {
        let zero = Instant::now();
        let driven = Driven::start(program, args, data)?;
        Ok(Self {
            driven,
            zero,
            process: child(program),
        })
    }

    /// Over a program of a test.
    #[cfg(test)]
    #[allow(dead_code, reason = "used by tests/drive.rs")]
    pub fn over(driven: Driven) -> Self {
        Self {
            driven,
            zero: Instant::now(),
            process: None,
        }
    }

    /// As `start`, without a cache, so that each start reads its files anew.
    pub fn start_plain(program: &Path, data: &Path) -> Result<Self, Failed> {
        Self::start(program, &[OsStr::new("--no-cache")], data)
    }

    /// Asks the program to end. Anything but the code 0 is then a failure. On Windows it
    /// cannot be asked, and is ended at once.
    pub fn stop(self) -> Result<(), Failed> {
        ended(self.driven.stop()?, cfg!(unix))
    }

    /// The time since the program was started, on the clock of `Driven::came`.
    pub fn now(&self) -> Duration {
        self.zero.elapsed()
    }

    /// The answer, and how long it took.
    pub fn ask(&mut self, op: &str, fields: Value) -> Result<(Value, Duration), Failed> {
        let sent = self.now();
        let answer = self.driven.ask(op, fields)?;
        let took = self.driven.came(&answer).saturating_sub(sent);
        Ok((answer, took))
    }

    /// The answer to `hello`, which the driver has sent.
    pub fn hello(&mut self) -> Result<Value, Failed> {
        self.driven
            .after(0, "the answer to hello", LONG_WAIT, |message| {
                message["re"] == 1
            })
    }

    /// Opens a file, and gives what the program says about it.
    pub fn open(&mut self, path: &Path) -> Result<Value, Failed> {
        let path = path.to_str();
        let path = path.ok_or_else(|| Failed("the path is no text".to_owned()))?;
        let (answer, _) = self.ask("file.open", json!({ "path": path }))?;
        Ok(answer["file"].clone())
    }

    /// The last `index.progress` of a container.
    pub fn wait_for_index(&mut self, file: &Value, container: &Value) -> Result<Value, Failed> {
        self.wait_for_index_within(file, container, LONG_WAIT)
    }

    fn wait_for_index_within(
        &mut self,
        file: &Value,
        container: &Value,
        patience: Duration,
    ) -> Result<Value, Failed> {
        let (file, container) = (file["id"].clone(), container.clone());
        // It can have ended before the answer to `file.open` was read.
        self.driven
            .after(0, "the end of the index", patience, move |message| {
                message["ev"] == "index.progress"
                    && message["file"] == file
                    && message["container"] == container
                    && message["done"] == true
            })
    }

    /// Opens a file and waits until its index is done.
    pub fn open_indexed(&mut self, path: &Path) -> Result<Value, Failed> {
        let file = self.open(path)?;
        self.wait_for_index(&file, &json!([]))?;
        Ok(file)
    }

    /// Every record of a container.
    pub fn view_all(&mut self, file: &Value, container: &Value) -> Result<Value, Failed> {
        let fields = json!({ "file": file["id"], "container": container, "spec": null });
        let (answer, _) = self.ask("view.open", fields)?;
        Ok(answer["view"].clone())
    }

    /// Opens a list in a document, waits until its index is done, and gives the number of its
    /// records and when that was known. When the index is done before the answer is made, the
    /// answer says so, and no event follows it.
    pub fn open_list(
        &mut self,
        file: &Value,
        list: &Value,
        patience: Duration,
    ) -> Result<(Value, Duration), Failed> {
        let fields = json!({ "file": file["id"], "container": list, "spec": null });
        let (answer, _) = self.ask("view.open", fields)?;
        let records = &answer["view"]["records"];
        if records.is_u64() {
            return Ok((records.clone(), self.driven.came(&answer)));
        }
        let done = self.wait_for_index_within(file, list, patience)?;
        Ok((done["records"].clone(), self.driven.came(&done)))
    }

    /// A window of 200 records onwards from `from`, fewer only at the end. One that `from`
    /// names is not among them: a page that scrolls has it.
    pub fn window(&mut self, view: &Value, from: Value) -> Result<(Value, Duration), Failed> {
        let inclusive = from.get("id").is_none();
        self.window_from(view, from, inclusive)
    }

    pub fn window_from(
        &mut self,
        view: &Value,
        from: Value,
        inclusive: bool,
    ) -> Result<(Value, Duration), Failed> {
        let fields = json!({
            "view": view["id"], "from": from, "dir": 1, "count": WINDOW, "inclusive": inclusive,
        });
        let (answer, took) = self.ask("view.window", fields)?;
        if !is_full(&answer) {
            let records = answer["records"].as_array().map_or(0, Vec::len);
            return Err(Failed(format!("a window has only {records} records")));
        }
        Ok((answer, took))
    }

    /// Applies a filter. Its count runs on.
    pub fn filter(
        &mut self,
        file: &Value,
        container: &Value,
        spec: Value,
    ) -> Result<Counting, Failed> {
        let text = spec["text"].as_str().unwrap_or_default().to_owned();
        let mark = self.driven.mark();
        let sent = self.now();
        let fields = json!({ "file": file["id"], "container": container, "spec": spec });
        let (answer, _) = self.ask("view.open", fields)?;
        Ok(Counting {
            view: answer["view"].clone(),
            request: answer["re"].as_u64().unwrap_or_default(),
            text,
            sent,
            mark,
        })
    }

    /// The last message of a count: it is done, or was cancelled.
    pub fn last_count(&mut self, counting: &Counting, patience: Duration) -> Result<Value, Failed> {
        let id = counting.view["id"].clone();
        let what = format!("the end of the count of {}", counting.text);
        self.driven
            .after(counting.mark, &what, patience, move |message| {
                message["ev"] == "view.count"
                    && message["view"] == id
                    && (message["done"] == true || message["cancelled"] == true)
            })
    }

    /// Waits for a count, and sees that every record was tested.
    pub fn finish(&mut self, counting: &Counting) -> Result<Count, Failed> {
        let last = self.last_count(counting, LONG_WAIT)?;
        let took = self.driven.came(&last).saturating_sub(counting.sent);
        whole_count(&last, took).ok_or_else(|| {
            Failed(format!(
                "the count of {} did not test every record: {} of {}, {} too large",
                counting.text, last["checked"], last["total"], last["skipped"]
            ))
        })
    }

    /// Applies a filter, waits for its count and closes it.
    pub fn count(&mut self, file: &Value, container: &Value, text: &str) -> Result<Count, Failed> {
        let counting = self.filter(file, container, filter(text))?;
        let count = self.finish(&counting)?;
        self.close(&counting.view)?;
        Ok(count)
    }

    /// Asks for the field list, and gives the number of the request.
    pub fn ask_profile(&mut self, file: &Value) -> Result<u64, Failed> {
        let fields = json!({ "file": file["id"], "container": [] });
        self.driven.send("profile.get", fields)
    }

    /// The answer to a request that can take longer than `ask` waits.
    pub fn answer(&mut self, mark: usize, what: &str, id: u64) -> Result<Value, Failed> {
        let answer = self.driven.after(mark, what, LONG_WAIT, move |message| {
            message["re"] == id && message["ev"] != "view.records"
        })?;
        if answer["ev"] == "error" {
            return Err(Failed(format!("{what}: {}", answer["message"])));
        }
        Ok(answer)
    }

    /// Waits for the field list of a file.
    pub fn profile(&mut self, file: &Value) -> Result<Value, Failed> {
        let mark = self.driven.mark();
        let id = self.ask_profile(file)?;
        self.answer(mark, "the field list", id)
    }

    /// The container that a member of a document is. It is there while the index is still
    /// inside it.
    pub fn member(&mut self, file: &Value, name: &str) -> Result<Value, Failed> {
        let view = self.view_all(file, &json!([]))?;
        let mark = self.driven.mark();
        let fields = json!({
            "view": view["id"], "from": { "fraction": 0 }, "dir": 1, "count": WINDOW,
            "inclusive": true,
        });
        let id = self.driven.send("view.window", fields)?;
        let find = |message: &Value| {
            let mut records = message["records"].as_array()?.iter();
            let record = records.find(|record| record["key"] == name)?;
            Some(record["id"].clone())
        };
        let what = format!("the member {name}");
        // In the answer, or in the records that follow it.
        let found = self.driven.after(mark, &what, LONG_WAIT, |message| {
            message["re"] == id && find(message).is_some()
        })?;
        self.close(&view)?;
        Ok(json!([find(&found)]))
    }

    /// Writes the records of a view as JSONL into a file that is not there yet.
    pub fn export(
        &mut self,
        view: &Value,
        target: &Path,
        query: Option<&str>,
    ) -> Result<(Value, Duration), Failed> {
        let mut fields = json!({
            "view": view["id"], "format": "jsonl", "path": target.to_str(), "overwrite": true,
        });
        if let Some(query) = query {
            fields["query"] = query.into();
        }
        let mark = self.driven.mark();
        let sent = self.now();
        let id = self.driven.send("export", fields)?;
        let answer = self.answer(mark, "the export", id)?;
        let took = self.driven.came(&answer).saturating_sub(sent);
        Ok((answer, took))
    }

    /// Adds a pending change, and gives the time of the answer.
    pub fn change(&mut self, file: &Value, change: Value) -> Result<Duration, Failed> {
        let fields = json!({ "file": file["id"], "change": change });
        Ok(self.ask("change.add", fields)?.1)
    }

    /// Adds a bulk change to the matches of a view: a new value for the member `path`.
    pub fn change_all(
        &mut self,
        file: &Value,
        view: &Value,
        path: &str,
        text: &str,
    ) -> Result<Duration, Failed> {
        let action = json!({ "op": "set", "path": path, "text": text });
        let change = json!({ "kind": "bulk", "view": view["id"], "action": action });
        self.change(file, change)
    }

    /// Changes `latency_ms` in the next record that has it at this share of the file, and gives the place
    /// and the length of the old value.
    pub fn change_one(
        &mut self,
        file: &Value,
        share: f64,
        text: &str,
    ) -> Result<(u64, u64), Failed> {
        let view = self.view_all(file, &json!([]))?;
        let (answer, _) = self.window(&view, json!({ "fraction": share }))?;
        let mut records = answer["records"].as_array().into_iter().flatten();
        let found = records.find_map(|record| {
            let (start, length) = latency_in(record["text"].as_str()?)?;
            Some((&record["id"], (record["at"].as_u64()? + start, length)))
        });
        let (id, place) = found.ok_or_else(|| Failed("no record has latency_ms".to_owned()))?;
        let change = json!({
            "kind": "set", "container": [], "id": id, "path": ["latency_ms"],
            "text": text,
        });
        self.change(file, change)?;
        // Not before: a change is made in a list that is open.
        self.close(&view)?;
        Ok(place)
    }

    /// Takes back or does again the last step.
    pub fn step(&mut self, op: &str, file: &Value) -> Result<Duration, Failed> {
        Ok(self.ask(op, json!({ "file": file["id"] }))?.1)
    }

    /// The next count of a view that has been counted: a change that is made from now on
    /// begins it.
    pub fn next_count(&self, counting: &Counting) -> Counting {
        Counting {
            view: counting.view.clone(),
            request: counting.request,
            text: counting.text.clone(),
            sent: self.now(),
            mark: self.driven.mark(),
        }
    }

    /// Saves, and gives the time of the answer.
    pub fn save(&mut self, file: &Value) -> Result<Duration, Failed> {
        let mark = self.driven.mark();
        let sent = self.now();
        let id = self.driven.send("save", json!({ "file": file["id"] }))?;
        let answer = self.answer(mark, "the save", id)?;
        Ok(self.driven.came(&answer).saturating_sub(sent))
    }

    /// Waits until the session has the index of where the records of a file are.
    pub fn wait_for_saved_index(&mut self, file: &Value) -> Result<(), Failed> {
        let begun = Instant::now();
        while begun.elapsed() < LONG_WAIT {
            let fields = json!({ "file": file["id"], "container": [] });
            let (indexes, _) = self.ask("index.list", fields)?;
            if indexes["records"]["builtAt"].is_number() {
                return Ok(());
            }
            thread::sleep(LOOK_AGAIN);
        }
        Err(Failed("the index of the file was not saved".to_owned()))
    }

    /// Waits until the index on a field is ready. It is no use to wait when it has failed.
    pub fn wait_for_field(&mut self, mark: usize, name: &str) -> Result<Value, Failed> {
        let what = format!("the index on {name}");
        let last = self.driven.after(mark, &what, LONG_WAIT, |message| {
            message["ev"] == "index.updated" && has_ended(message, name)
        })?;
        match state_of(&last, name) {
            Some((state, _)) if state == "ready" => Ok(last),
            other => Err(Failed(format!("{what} did not get ready: {other:?}"))),
        }
    }

    pub fn close(&mut self, view: &Value) -> Result<(), Failed> {
        self.ask("view.close", json!({ "view": view["id"] }))?;
        Ok(())
    }

    /// The peak begins anew. Gives what the program holds now, and `None` where the system
    /// does not tell.
    pub fn forget_peak(&self) -> Result<Option<Memory>, Failed> {
        if self.driven.memory().is_none() {
            return Ok(None);
        }
        let failed = || Failed("the peak of the memory cannot be set back".to_owned());
        if !self.driven.forget_peak() {
            return Err(failed());
        }
        let memory = self.driven.memory().ok_or_else(failed)?;
        // A second source, because a peak that stays the old one would be believed.
        match self.process.and_then(resident) {
            Some(resident) if !is_set_back(memory.peak, resident) => Err(failed()),
            _ => Ok(Some(memory)),
        }
    }

    /// What the program has read from the disk so far. `None` where the system does not tell.
    pub fn read_from_disk(&self) -> Option<u64> {
        let io = fs::read_to_string(format!("/proc/{}/io", self.process?)).ok()?;
        number_after(&io, "read_bytes:")
    }

    /// Sees that the reads since `before` came from the disk, or that they did not. `bytes`
    /// is what was read of the file.
    pub fn check_reads(&self, before: Option<u64>, bytes: u64, cold: bool) -> Result<(), Failed> {
        let (Some(before), Some(now)) = (before, self.read_from_disk()) else {
            // It was read just before, so it is in memory if there is room. Nothing has
            // taken it out of memory on a system that does not tell.
            return if cold {
                Err(Failed("the system does not tell what was read".to_owned()))
            } else {
                Ok(())
            };
        };
        came_from(now.saturating_sub(before), bytes, cold)
    }
}

/// Where the value of `latency_ms` begins in an event, and its length.
fn latency_in(record: &str) -> Option<(u64, u64)> {
    const NAME: &str = r#""latency_ms":"#;
    let start = record.find(NAME)? + NAME.len();
    let length = record[start..].find(',')?;
    Some((start as u64, length as u64))
}

/// A last `view.count` as numbers, when it tested every record.
fn whole_count(last: &Value, took: Duration) -> Option<Count> {
    let number = |name: &str| last[name].as_u64();
    let is_whole = last["cancelled"] != true
        && number("checked") == number("total")
        && number("skipped") == Some(0);
    is_whole.then_some(Count {
        matched: number("matched")?,
        checked: number("checked")?,
        from_index: last["fromIndex"].as_f64().unwrap_or(0.0),
        took,
    })
}

/// Whether a peak begins at what the program holds, which can have become less since.
fn is_set_back(peak: u64, resident: u64) -> bool {
    peak <= resident + resident / 4 + (8 << 20)
}

/// The state of a field in an `index.updated`, and why it has failed.
fn state_of(message: &Value, name: &str) -> Option<(String, Value)> {
    let mut fields = message["fields"].as_array()?.iter();
    let field = fields.find(|field| field["path"] == name)?;
    Some((
        field["state"].as_str()?.to_owned(),
        field["message"].clone(),
    ))
}

/// Whether the building of an index is over, well or not.
fn has_ended(message: &Value, name: &str) -> bool {
    state_of(message, name).is_some_and(|(state, _)| state != "building")
}

/// Whether a window has all the records that were asked for, or the last ones.
fn is_full(answer: &Value) -> bool {
    let records = answer["records"].as_array().map_or(0, Vec::len) as u64;
    records >= WINDOW || (records > 0 && answer["end"] == "end")
}

/// Whether the bytes that came from the disk fit a file that was in memory, or was not.
pub fn came_from(disk: u64, bytes: u64, cold: bool) -> Result<(), Failed> {
    let is_right = if cold {
        disk >= part(bytes, 0.9)
    } else {
        disk <= part(bytes, 0.01)
    };
    if is_right {
        return Ok(());
    }
    let state = if cold { "out of" } else { "in" };
    Err(Failed(format!(
        "the file was not {state} memory: {:.0} MB of {:.0} came from the disk",
        mb(disk),
        mb(bytes)
    )))
}

/// The spec of a filter over all records.
pub fn filter(text: &str) -> Value {
    json!({ "mode": "filter", "text": text })
}

/// The number of this command's own child that runs `program`: the driver keeps it to
/// itself.
fn child(program: &Path) -> Option<u32> {
    let program = fs::canonicalize(program).ok()?;
    let own = std::process::id().to_string();
    fs::read_dir("/proc").ok()?.flatten().find_map(|entry| {
        let id: u32 = entry.file_name().to_str()?.parse().ok()?;
        let status = fs::read_to_string(entry.path().join("status")).ok()?;
        let parent = status.lines().find_map(|line| line.strip_prefix("PPid:"))?;
        let runs = fs::read_link(entry.path().join("exe")).ok()?;
        (parent.trim() == own && runs == program).then_some(id)
    })
}

/// The memory that a process holds now, files included.
fn resident(process: u32) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{process}/status")).ok()?;
    Some(number_after(&status, "VmRSS:")? * 1024)
}

/// The number in the line that begins with `name`.
fn number_after(text: &str, name: &str) -> Option<u64> {
    let rest = text.lines().find_map(|line| line.strip_prefix(name))?;
    rest.trim().trim_end_matches(" kB").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_code_counts_where_the_program_was_asked_to_end() {
        let ends_with = |code: &str| {
            let mut shell = std::process::Command::new(if cfg!(windows) { "cmd" } else { "sh" });
            shell.args([if cfg!(windows) { "/C" } else { "-c" }, code]);
            shell.status().expect("a shell runs")
        };
        let (well, badly) = (ends_with("exit 0"), ends_with("exit 1"));
        assert!(ended(well, true).is_ok());
        let said = ended(badly, true).unwrap_err().0;
        assert!(said.starts_with("the program ended with "), "{said}");
        // Ended at once, as on Windows: the code is that of the end, not of the program.
        assert!(ended(badly, false).is_ok());
        assert!(ended(well, false).is_ok());
    }

    #[test]
    fn a_look_finds_what_is_wrong() {
        let at = Duration::from_millis;
        let see = |looks: &Looks| {
            looks.is_so(true, "it is so");
            looks.is_known("a number", &json!(3), 3);
            looks.is_within("it", at(300), at(300));
        };
        let looks = Looks::new(false);
        see(&looks);
        assert!(looks.found_nothing());
        assert_eq!(looks.take(), None);
        looks.is_so(false, "it is not so");
        looks.is_known("a number", &json!(4), 3);
        looks.is_known("no number", &json!(null), 0);
        looks.is_within("it", at(301), at(300));
        assert!(!looks.found_nothing());
        let all = "it is not so; a number: 4, and it should be 3; \
                   no number: null, and it should be 0; it took 301.0 ms";
        assert_eq!(looks.take().as_deref(), Some(all));
        assert_eq!(looks.take(), None);

        // Only the times get longer.
        let looks = Looks::new(false).with_time(20);
        looks.is_within("it", at(6_000), at(300));
        assert!(looks.found_nothing());
        looks.is_within("it", at(6_001), at(300));
        looks.is_known("a number", &json!(4), 3);
        let all = "it took 6001.0 ms; a number: 4, and it should be 3";
        assert_eq!(looks.take().as_deref(), Some(all));

        // Each one is seen, and nothing is right.
        let spoiled = Looks::new(true);
        see(&spoiled);
        let all = "it is so; a number: 3, and it should be 4; it took 300.0 ms";
        assert_eq!(spoiled.take().as_deref(), Some(all));
    }

    #[test]
    fn places_are_the_same_each_time() {
        let of = |seed| Places::new(seed).take(200).collect::<Vec<_>>();
        assert_eq!(of(1), of(1));
        assert_ne!(of(1), of(2));
        assert!(of(1).iter().all(|place| (0.0..1.0).contains(place)));
        // Spread over the whole file.
        assert!(of(1).iter().any(|&place| place < 0.1));
        assert!(of(1).iter().any(|&place| place > 0.9));
    }

    #[test]
    fn where_a_file_was_is_seen_from_the_disk() {
        assert!(came_from(1000, 1000, true).is_ok());
        assert!(came_from(500, 1000, true).is_err());
        assert!(came_from(0, 1000, false).is_ok());
        assert!(came_from(500, 1000, false).is_err());
    }

    #[test]
    fn a_count_has_tested_every_record() {
        let of = |change: Value| {
            let mut last = json!({
                "matched": 3, "checked": 9, "total": 9, "skipped": 0, "done": true,
            });
            for (name, value) in change.as_object().unwrap() {
                last[name] = value.clone();
            }
            whole_count(&last, Duration::ZERO)
        };
        let count = of(json!({ "fromIndex": 0.5 })).unwrap();
        assert_eq!((count.matched, count.checked), (3, 9));
        assert!((count.from_index - 0.5).abs() < 1e-9);
        assert!(of(json!({ "checked": 8 })).is_none());
        assert!(of(json!({ "total": null })).is_none());
        assert!(of(json!({ "cancelled": true })).is_none());
        assert!(of(json!({ "skipped": 1 })).is_none());
    }

    #[test]
    fn a_peak_that_stays_is_not_believed() {
        assert!(is_set_back(20 << 20, 20 << 20));
        assert!(is_set_back(24 << 20, 20 << 20));
        assert!(!is_set_back(200 << 20, 20 << 20));
    }

    #[test]
    fn an_index_that_failed_is_not_waited_for() {
        let of = |state| json!({ "fields": [{ "path": "a", "state": state }] });
        assert!(!has_ended(&of("building"), "a"));
        assert!(!has_ended(&of("ready"), "b"));
        for state in ["ready", "failed", "stopped"] {
            assert!(has_ended(&of(state), "a"), "{state}");
        }
    }

    #[test]
    fn a_file_that_cannot_leave_the_memory_is_told() {
        assert!(cool(Path::new("no/such/file")).is_err());
    }

    #[test]
    fn a_busy_system_is_asked_again() {
        let after = |refusals: usize| {
            let mut asked = 0;
            let is_done = is_done_at_last(|| {
                asked += 1;
                asked > refusals
            });
            (is_done, asked)
        };
        assert_eq!(after(0), (true, 1));
        assert_eq!(after(3), (true, 4));
        assert_eq!(after(COOL_TRIES), (false, COOL_TRIES));
    }

    #[test]
    fn a_window_that_is_cut_short_is_refused() {
        let of = |records: u64, end: Value| {
            let records: Vec<_> = (0..records).collect();
            is_full(&json!({ "records": records, "end": end }))
        };
        assert!(of(WINDOW, json!(null)));
        assert!(!of(WINDOW - 1, json!(null)));
        assert!(!of(WINDOW - 1, json!("pending")));
        // The last records of the file.
        assert!(of(1, json!("end")));
        assert!(!of(0, json!("end")));
        assert!(!is_full(&json!({})));
    }

    #[test]
    fn a_program_that_was_named_is_never_replaced() {
        let Failed(words) = program(Some(Path::new("no/such/program"))).unwrap_err();
        assert!(words.contains("no/such/program"), "{words}");
        assert!(!words.contains("musl"), "{words}");
    }

    #[test]
    fn a_disk_is_told_by_its_kind_alone() {
        let virtual_one = "/sys/devices/pci0000:00/0000:00:01.0/virtio0/block/vda";
        assert_eq!(disk_of(virtual_one), "a virtual one");
        let nvme = "/sys/devices/pci0000:00/0000:01:00.0/nvme/nvme0/nvme0n1/nvme0n1p2";
        assert_eq!(disk_of(nvme), "NVMe");
        assert_eq!(disk_of("/sys/devices/virtual/block/dm-0"), "unknown");
    }

    #[test]
    fn the_free_space_is_told() {
        let head = "Filesystem 1024-blocks Used Available Capacity Mounted on\n";
        let of = |line: &str| free_in(&format!("{head}{line}\n"));
        assert_eq!(of("/dev/vda 300 100 200 34% /"), Some(200 << 10));
        assert_eq!(of("a disk 9 1 8 12% /my 5% disk"), None);
        assert_eq!(of("a disk 9 1 8 12% /my disk"), Some(8 << 10));
        assert_eq!(free_in(head), None);
        assert_eq!(free_in(""), None);
        assert!(free_space(&env::temp_dir()).is_some());
    }

    #[test]
    fn a_command_that_hangs_tells_nothing() {
        // Each is the program itself: a shell around it would be killed alone.
        let (mut says, mut hangs);
        if cfg!(windows) {
            says = Command::new("cmd");
            says.args(["/C", "echo 7"]);
            hangs = Command::new("ping");
            hangs.args(["-n", "60", "127.0.0.1"]);
        } else {
            says = Command::new("echo");
            says.arg("7");
            hangs = Command::new("sleep");
            hangs.arg("60");
        }
        let told = told_within(&mut says, Duration::from_secs(60));
        assert_eq!(told.as_deref().map(str::trim), Some("7"));
        let begun = Instant::now();
        assert_eq!(told_within(&mut hangs, Duration::from_millis(100)), None);
        assert!(begun.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn the_changed_value_is_found_in_its_record() {
        let record = r#"{"status":200,"latency_ms":"17","bytes":3}"#;
        assert_eq!(latency_in(record), Some((27, 4)));
        assert_eq!(&record[27..31], r#""17""#);
        assert_eq!(latency_in("{}"), None);
    }

    /// As in the design spec, section 11: `.<name>.bigjson-<random>.tmp`.
    #[test]
    fn an_unfinished_file_is_known_by_its_name() {
        let of = |name| is_unfinished(name, "edited.jsonl");
        assert!(of(".edited.jsonl.bigjson-0123456789abcdef.tmp"));
        for other in [
            "edited.jsonl",
            ".events.jsonl.bigjson-0123456789abcdef.tmp",
            ".edited.jsonl.bigjson-0123456789abcdef",
            ".edited.jsonl.tmp",
        ] {
            assert!(!of(other), "{other}");
        }
    }

    #[test]
    fn a_copy_that_fails_is_told() {
        // The old copy is there: only `cp` knows that this is no copy.
        let folder = tempfile::tempdir().unwrap();
        let copy = folder.path().join("copy");
        fs::write(&copy, "old").unwrap();
        assert!(copy_to_disk(Path::new("no/such/file"), &copy).is_err());
    }

    #[test]
    fn numbers_are_read_from_the_system() {
        let io = "rchar: 1\nread_bytes: 4096\nwrite_bytes: 0\n";
        assert_eq!(number_after(io, "read_bytes:"), Some(4096));
        assert_eq!(number_after("VmRSS:\t  12 kB\n", "VmRSS:"), Some(12));
        assert_eq!(number_after(io, "VmRSS:"), None);
    }
}
