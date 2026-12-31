//! What the program does around the server: it prints, opens the browser, and
//! ends on Ctrl+C.

use std::ffi::OsStr;
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::sync::mpsc;
#[cfg(target_env = "musl")]
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use bigjson_core::cond::STACK_BYTES;
use bigjson_core::save::{Left, delete_unfinished};
use bigjson_text::{Text, quitting, terminal};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::oneshot;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use super::{Running, StartError, list_sessions, start};
use crate::cli::Options;
use crate::failure::Failure;
use crate::files::{Changed, Loss};
use crate::folders::Folders;

/// How long the runtime waits for its threads at the end. One that hangs in a
/// network drive does not hold up the program.
pub(crate) const END_TIME_MAX: Duration = Duration::from_millis(200);

/// An interrupt that comes so soon after a question is the one that was asked about: without
/// a terminal the npm launcher passes on an interrupt that the program has got already.
const SAME_INTERRUPT_MAX: Duration = Duration::from_millis(500);

/// Files that a question in the terminal names. Of the others it says how many there are.
const NAMES_MAX: usize = 10;

/// How long the end waits for saves and exports that were stopped. What one of them has not
/// finished then is deleted, so only the rename of a file needs more. On Windows nobody can
/// delete a file that is being written.
const WRITERS_TIME_MAX: Duration = Duration::from_secs(if cfg!(windows) { 10 } else { 1 });

/// How long it waits for a file that is just getting its name. On a disk that hangs that
/// never ends.
const NAMING_TIME_MAX: Duration = Duration::from_secs(10);

/// How long it waits for the last line. Nobody may read it.
const SAY_TIME_MAX: Duration = Duration::from_millis(200);

pub(super) fn run(mut options: Options) -> ExitCode {
    // Before anything else is done, and never a wait for somebody who types.
    if options.sources.input().is_some() && io::stdin().is_terminal() {
        say_problem(&terminal::NOTHING_PIPED);
        return ExitCode::from(2);
    }
    if options.verbose {
        log_to_terminal();
    }
    hide_panics();

    let folders = match Folders::find() {
        Ok(folders) => folders,
        Err(failure) => return fail(failure.text()),
    };
    if options.clear_cache {
        let cleared = folders.clear_cache();
        let is_alone = options.sources.list.is_empty() && options.session.is_none();
        if is_alone && !options.sessions {
            return cleared.map_or_else(|failure| fail(failure.text()), |()| ExitCode::SUCCESS);
        }
        // The files can be opened all the same.
        if let Err(failure) = cleared {
            say_problem(failure.text());
        }
        options.clear_cache = false;
    }
    if options.sessions {
        let given = options.session_dir.as_deref();
        return match list_sessions(&folders, given) {
            Ok(lines) => {
                let mut out = io::stdout().lock(); // the sessions, one on a line
                for line in lines {
                    // Written by hand: a closed output is no fault.
                    let _ = writeln!(out, "{}", printable(&line));
                }
                ExitCode::SUCCESS
            }
            Err(error) => fail(&error.text()),
        };
    }
    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(error) => return fail(&terminal::cannot_start(error)),
    };
    let code = runtime.block_on(serve(options, folders));
    runtime.shutdown_timeout(END_TIME_MAX);
    code
}

/// The text of a panic can hold a part of a record, so only its place is printed.
pub(crate) fn hide_panics() {
    std::panic::set_hook(Box::new(|panic| {
        let place = panic.location().map(ToString::to_string);
        let place = place.map_or_else(|| terminal::UNKNOWN_PLACE.clone(), Text::data);
        say_problem(&terminal::fault_at(&place));
    }));
}

/// The runtime of the server, for the program and for tests. Its threads, those
/// for work that blocks included, have the stack that conditions need.
///
/// # Errors
///
/// The system gives no threads, or no way to wait for events.
pub fn runtime() -> io::Result<Runtime> {
    Builder::new_multi_thread()
        .thread_stack_size(STACK_BYTES)
        .enable_all()
        .build()
}

async fn serve(options: Options, folders: Folders) -> ExitCode {
    // Listens before the first link is printed. From then on a signal never ends
    // the program by itself: the clean end must not be cut off, and pending changes
    // are asked about first.
    let mut interrupted = match Interrupts::listen() {
        Ok(interrupts) => interrupts,
        Err(error) => return fail(&terminal::cannot_start(error)),
    };
    let opens_browser = !options.no_open;
    let is_open_host = options.host.is_some_and(|host| !host.is_loopback());
    let started = tokio::select! {
        started = start(options, folders) => started,
        () = interrupted.next() => return ExitCode::SUCCESS,
    };
    let mut running = match started {
        Ok(running) => running,
        Err(error) => {
            if let StartError::NoFileOpened(failures) = &error {
                failures.iter().map(Failure::text).for_each(say_problem);
            }
            say_problem(&error.text());
            return ExitCode::from(error.exit_code());
        }
    };
    running
        .failures()
        .iter()
        .map(Failure::text)
        .for_each(say_problem);
    if is_open_host {
        say_problem(&terminal::OPEN_TO_NETWORK);
    }
    announce(&running, opens_browser);
    let speaker = Speaker::start();
    let begun = Instant::now();
    let mut ending = Ending::default();
    loop {
        tokio::select! {
            interrupt = interrupted.heard() => {
                match ending.hear(interrupt, begun.elapsed(), running.changes_at_risk()) {
                    Next::End => break,
                    Next::GoOn => {}
                    Next::Ask(question) => speaker.say(question.for_terminal()),
                }
            }
            notice = running.notice() => speaker.say(notice),
        }
    }
    let told = end(running).await;
    for failure in told {
        speaker.say(failure.text().clone());
    }
    speaker.end().await;
    ExitCode::SUCCESS
}

/// The end of the server, with no unfinished file left. For the program: this is about all
/// files of the process. Gives what to say in the terminal.
async fn end(running: Running) -> Vec<Failure> {
    let told = running.stop_within(WRITERS_TIME_MAX).await;
    after_naming(delete_unfinished, NAMING_TIME_MAX).await;
    told
}

/// Waits for a file that is just getting its name. `look` deletes what is unfinished, and says
/// what it has found.
async fn after_naming(mut look: impl FnMut() -> Left, most: Duration) {
    let until = Instant::now() + most;
    while look() == Left::Finishing && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Prints about problems on a thread of its own. A terminal that takes nothing, or a pipe that
/// nobody reads, must not keep the program from hearing the next interrupt.
struct Speaker {
    lines: mpsc::Sender<Text>,
    /// Ends when all of them are printed.
    has_ended: oneshot::Receiver<()>,
}

impl Speaker {
    fn start() -> Self {
        let (lines, line) = mpsc::channel::<Text>();
        let (ends, has_ended) = oneshot::channel::<()>();
        std::thread::spawn(move || {
            line.iter().for_each(|text| say_problem(&text));
            drop(ends);
        });
        Self { lines, has_ended }
    }

    fn say(&self, line: Text) {
        // The thread ends only with this.
        let _ = self.lines.send(line);
    }

    async fn end(self) {
        drop(self.lines);
        let _ = tokio::time::timeout(SAY_TIME_MAX, self.has_ended).await;
    }
}

/// What asks the program to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Interrupt {
    /// Somebody at the keyboard: Ctrl+C, or Ctrl+\ on Linux and macOS.
    Key,
    /// The system, or a terminal that closes. Nobody is there to answer.
    System,
}

/// What follows an interrupt.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    End,
    GoOn,
    Ask(Text),
}

/// When an interrupt ends the program (design spec, section 13). It knows no clock and no
/// signal, so a test can turn both.
#[derive(Default)]
struct Ending {
    /// The last question, and when it was asked.
    asked: Option<(Duration, Loss)>,
}

impl Ending {
    /// `now` is the time since any moment that is always the same, and `loss` what would be lost
    /// now.
    fn hear(&mut self, interrupt: Interrupt, now: Duration, loss: Loss) -> Next {
        if interrupt == Interrupt::System || loss.is_nothing() {
            return Next::End;
        }
        if let Some((at, known)) = &self.asked {
            if now.saturating_sub(*at) <= SAME_INTERRUPT_MAX {
                return Next::GoOn;
            }
            if known.covers(&loss) {
                return Next::End;
            }
        }
        let question = question_about(&loss);
        self.asked = Some((now, loss));
        Next::Ask(question)
    }
}

/// What to say in the terminal before changes are lost.
fn question_about(loss: &Loss) -> Text {
    let facts = [
        of_files(
            &loss.saving,
            |name| quitting::is_saved(name),
            quitting::are_saved,
        ),
        of_files(
            &loss.changed,
            |name| quitting::has_changes(name),
            quitting::have_changes,
        ),
    ];
    let mut facts = facts.into_iter().flatten();
    let (first, second) = (facts.next(), facts.next());
    let (before, last) = match (first, second, loss.is_changing) {
        (Some(first), None, false) => {
            let how = if loss.saving.is_empty() {
                &quitting::END_WITHOUT_SAVING
            } else {
                &quitting::STOP_SAVE_AND_END
            };
            return quitting::in_terminal(how, &first);
        }
        (None, ..) => {
            return quitting::in_terminal(&quitting::END_WITHOUT_CHANGE, &quitting::CHANGE_RUNS);
        }
        (Some(first), Some(second), false) => (first, second),
        (Some(first), None, true) => (first, quitting::A_CHANGE_RUNS.clone()),
        (Some(first), Some(second), true) => (
            quitting::listed(first, &second),
            quitting::A_CHANGE_RUNS.clone(),
        ),
    };
    let lost = quitting::and_last(before, &last);
    quitting::in_terminal(&quitting::END_AND_LOSE_ALL, &lost)
}

/// `None` without files.
fn of_files(
    files: &[Changed],
    one: impl Fn(&str) -> Text,
    more: impl Fn(&Text) -> Text,
) -> Option<Text> {
    let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
    let (last, before) = names.split_last()?;
    if before.is_empty() {
        return Some(one(last));
    }
    let names = if names.len() > NAMES_MAX {
        let others = (names.len() - NAMES_MAX) as u64;
        quitting::names_and_more(names[..NAMES_MAX].join(", "), others)
    } else {
        quitting::names(before.join(", "), last)
    };
    Some(more(&names))
}

fn announce(running: &Running, opens_browser: bool) {
    // Written by hand: a closed output is no reason to end.
    let mut out = io::stdout().lock(); // the links
    for url in running.urls() {
        let _ = writeln!(out, "{url}");
    }
    if out.is_terminal() {
        let _ = writeln!(out, "{}", terminal::PRESS_TO_STOP);
    }
    let _ = out.flush();
    drop(out);

    let url = running.urls().first().filter(|_| opens_browser).cloned();
    if let Some(url) = url {
        // Starting a program can take a while. Nobody waits for it.
        std::thread::spawn(move || {
            if open_apart(url.as_ref()).is_err() {
                let _ = writeln!(io::stdout(), "{}", terminal::open_the_link(url));
            }
        });
    }
}

/// Opens a link or a folder with the program that the system has for it.
pub(super) fn open_apart(what: &OsStr) -> io::Result<()> {
    // It has started the programs that it tries before it returns.
    with_huge_pages(|| open::that_detached(what))
}

#[cfg(not(target_env = "musl"))]
fn with_huge_pages<T>(start: impl FnOnce() -> T) -> T {
    start()
}

/// The allocator of the static program switches huge pages off for the whole process, and
/// each program that it starts would inherit that: also a browser, for as long as it runs.
/// So they are on while the program is started. On Linux bigjson starts programs only here, one
/// after the other, and what its other threads do in the meantime needs no huge pages and is not
/// harmed by them.
///
/// Where the system refuses to tell or to change it, the program is started all the same.
#[cfg(target_env = "musl")]
fn with_huge_pages<T>(start: impl FnOnce() -> T) -> T {
    use rustix::thread::{disable_transparent_huge_pages, transparent_huge_pages_are_disabled};

    // Two at once would each take the change of the other for the state from before.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let is_off = transparent_huge_pages_are_disabled().unwrap_or(false);
    if is_off {
        let _ = disable_transparent_huge_pages(false);
    }
    let started = start();
    if is_off {
        let _ = disable_transparent_huge_pages(true);
    }
    started
}

/// Only what bigjson itself says. Other crates would log the messages that they
/// carry, and with them records and the token.
fn log_to_terminal() {
    let lines = tracing_subscriber::fmt::layer()
        .with_writer(io::stderr)
        .with_ansi(io::stderr().is_terminal());
    let own = Targets::new().with_target("bigjson", LevelFilter::DEBUG);
    // Fails only when a log is there already.
    let _ = tracing_subscriber::registry()
        .with(lines)
        .with(own)
        .try_init();
}

fn fail(reason: &Text) -> ExitCode {
    say_problem(reason);
    ExitCode::from(1)
}

/// The door to the terminal: a line about a problem, on standard error. A file name can hold
/// control characters, which could change what the terminal shows.
pub(crate) fn say_problem(text: &Text) {
    let _ = writeln!(io::stderr(), "{}", printable(text.as_str()));
}

/// The text without what a terminal acts on, or what turns the direction of the text
/// around: with that, a name can look like another one.
pub(crate) fn printable(text: &str) -> String {
    let acts = |character: char| {
        character.is_control()
            || matches!(character, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let shown = text.chars().map(|character| {
        if acts(character) {
            char::REPLACEMENT_CHARACTER
        } else {
            character
        }
    });
    shown.collect()
}

/// Ctrl+C, and what else asks a program to end.
pub(crate) struct Interrupts {
    #[cfg(unix)]
    signals: [tokio::signal::unix::Signal; 3],
    /// The terminal closes. `None`: that is ignored.
    #[cfg(unix)]
    hangup: Option<tokio::signal::unix::Signal>,
    #[cfg(windows)]
    ctrl_c: tokio::signal::windows::CtrlC,
    #[cfg(windows)]
    ctrl_break: tokio::signal::windows::CtrlBreak,
}

impl Interrupts {
    /// Whether the program was started so that it goes on when its terminal closes, as
    /// `nohup` does. To be asked before anything listens: that takes the place of what
    /// `nohup` has set.
    ///
    /// Only Linux tells it without `unsafe`. Elsewhere the program ends with its terminal.
    pub(crate) fn is_hangup_ignored() -> bool {
        // The name of the program is in it, which can be any bytes.
        cfg!(target_os = "linux")
            && std::fs::read("/proc/self/status")
                .is_ok_and(|facts| ignores_hangup(&String::from_utf8_lossy(&facts)))
    }

    pub(crate) fn listen() -> io::Result<Self> {
        Self::listen_to(true)
    }

    /// Without `hangup` nothing is changed about that signal: one that is ignored stays so.
    #[cfg(unix)]
    pub(crate) fn listen_to(hangup: bool) -> io::Result<Self> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(Self {
            signals: [
                signal(SignalKind::interrupt())?,
                signal(SignalKind::terminate())?,
                // Ctrl+\ in a terminal.
                signal(SignalKind::quit())?,
            ],
            hangup: hangup.then(|| signal(SignalKind::hangup())).transpose()?,
        })
    }

    /// Windows has no such signal.
    #[cfg(windows)]
    pub(crate) fn listen_to(_hangup: bool) -> io::Result<Self> {
        Ok(Self {
            ctrl_c: tokio::signal::windows::ctrl_c()?,
            ctrl_break: tokio::signal::windows::ctrl_break()?,
        })
    }

    /// Any of them.
    pub(crate) async fn next(&mut self) {
        self.heard().await;
    }

    #[cfg(unix)]
    async fn heard(&mut self) -> Interrupt {
        let [interrupt, terminate, quit] = &mut self.signals;
        let hangup = async {
            match &mut self.hangup {
                Some(hangup) => hangup.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            // When both have come, nobody is there to answer.
            biased;
            _ = terminate.recv() => Interrupt::System,
            _ = hangup => Interrupt::System,
            _ = interrupt.recv() => Interrupt::Key,
            _ = quit.recv() => Interrupt::Key,
        }
    }

    #[cfg(windows)]
    async fn heard(&mut self) -> Interrupt {
        tokio::select! {
            biased;
            _ = self.ctrl_break.recv() => Interrupt::System,
            _ = self.ctrl_c.recv() => Interrupt::Key,
        }
    }
}

/// `facts` is `/proc/<id>/status`. Its line `SigIgn` has a bit for each signal that is
/// ignored, in hexadecimal digits, and the lowest one is that of `SIGHUP`.
fn ignores_hangup(facts: &str) -> bool {
    let mask = facts.lines().find_map(|line| line.strip_prefix("SigIgn:"));
    let mask = mask.and_then(|mask| u128::from_str_radix(mask.trim(), 16).ok());
    mask.is_some_and(|mask| mask & 1 == 1)
}

#[cfg(test)]
pub(super) mod tests {
    use std::hint::black_box;
    use std::sync::Arc;

    use bigjson_core::cancel::Cancel;
    use bigjson_core::save::{SaveStep, SaveWatch};
    use clap::Parser;

    use super::*;
    use crate::files::pending::pretend;
    use crate::protocol::FileId;
    use crate::server::testing::{Gate, Hooks};

    /// Calls itself until so much of the stack is in use. More than a thread has
    /// that nobody asked for. A stack that is too small ends the test program.
    #[inline(never)]
    pub fn use_the_stack(from: Option<usize>) -> usize {
        let frame = black_box([0_u8; 4_096]);
        let here = frame.as_ptr() as usize;
        let from = from.unwrap_or(here);
        let used = from.abs_diff(here);
        if used >= STACK_BYTES / 4 * 3 {
            return used;
        }
        // The frame is needed after the call, so it stays.
        use_the_stack(Some(from)).max(usize::from(frame[0]))
    }

    fn files(names: &[&str]) -> Vec<Changed> {
        let file = |(id, name): (u64, &&str)| Changed {
            id: FileId(id),
            rev: 1,
            is_changed: true,
            name: (*name).to_owned(),
        };
        (1..).zip(names).map(file).collect()
    }

    fn changed(names: &[&str]) -> Loss {
        Loss {
            changed: files(names),
            ..Loss::default()
        }
    }

    fn at(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    /// What is asked, without the signs that a terminal would act on.
    fn asked(next: &Next) -> String {
        match next {
            Next::Ask(question) => printable(question.for_terminal().as_str()),
            other => panic!("nothing is asked: {other:?}"),
        }
    }

    const KEY: Interrupt = Interrupt::Key;

    #[test]
    fn without_changes_one_interrupt_ends() {
        let mut ending = Ending::default();
        assert_eq!(ending.hear(KEY, at(0), Loss::default()), Next::End);
    }

    #[test]
    fn the_second_interrupt_ends() {
        let mut ending = Ending::default();
        let question = asked(&ending.hear(KEY, at(7), changed(&["a.jsonl"])));
        assert_eq!(
            question,
            "a.jsonl has pending changes. Press Ctrl+C again to end bigjson without saving them."
        );
        assert_eq!(
            ending.hear(KEY, at(9_000), changed(&["a.jsonl"])),
            Next::End
        );
    }

    #[test]
    fn one_interrupt_that_comes_twice_is_one() {
        let mut ending = Ending::default();
        asked(&ending.hear(KEY, at(1_000), changed(&["a.jsonl"])));
        // None of them makes the pause longer.
        for now in [1_000, 1_250, 1_500] {
            let next = ending.hear(KEY, at(now), changed(&["a.jsonl"]));
            assert_eq!(next, Next::GoOn, "{now}");
        }
        assert_eq!(
            ending.hear(KEY, at(1_501), changed(&["a.jsonl"])),
            Next::End
        );
    }

    #[test]
    fn after_the_changes_are_gone_one_is_enough() {
        for now in [1, 5_000] {
            let mut ending = Ending::default();
            asked(&ending.hear(KEY, at(0), changed(&["a.jsonl"])));
            assert_eq!(ending.hear(KEY, at(now), Loss::default()), Next::End);
        }
    }

    /// Of something else there is a new question, with a pause of its own.
    #[test]
    fn a_yes_is_for_the_question_that_was_asked() {
        let more = |rev| {
            let mut loss = changed(&["a.jsonl"]);
            loss.changed[0].rev = rev;
            loss
        };
        let saving = Loss {
            saving: files(&["a.jsonl"]),
            ..Loss::default()
        };
        let on_its_way = Loss {
            is_changing: true,
            ..more(1)
        };
        for other in [more(2), changed(&["a.jsonl", "b"]), saving, on_its_way] {
            let mut ending = Ending::default();
            asked(&ending.hear(KEY, at(0), more(1)));
            assert_eq!(ending.hear(KEY, at(500), other.clone()), Next::GoOn);
            asked(&ending.hear(KEY, at(501), other.clone()));
            assert_eq!(ending.hear(KEY, at(1_001), other.clone()), Next::GoOn);
            assert_eq!(ending.hear(KEY, at(1_002), other), Next::End);
        }
    }

    #[test]
    fn a_system_that_asks_is_obeyed() {
        let mut ending = Ending::default();
        let system = Interrupt::System;
        assert_eq!(ending.hear(system, at(0), changed(&["a"])), Next::End);
        asked(&ending.hear(KEY, at(0), changed(&["a"])));
        assert_eq!(ending.hear(system, at(1), changed(&["a", "b"])), Next::End);
    }

    /// A rename that hangs cannot be brought about here, so its end is told.
    #[test]
    fn a_file_that_gets_its_name_is_waited_for() {
        let runtime = runtime().expect("a runtime");
        let mut left = vec![Left::Finished, Left::Finishing, Left::Finishing];
        let look = || left.pop().expect("nobody looks after the end");
        runtime.block_on(after_naming(look, Duration::from_secs(20)));
        assert!(left.is_empty(), "nobody has waited");
        // And not for ever.
        let ended = async {
            let hangs = after_naming(|| Left::Finishing, Duration::from_millis(20));
            tokio::time::timeout(Duration::from_secs(20), hangs).await
        };
        assert!(runtime.block_on(ended).is_ok());
    }

    /// Holds a save as a disk that does not answer.
    struct Hangs(SaveStep, Gate);

    impl SaveWatch for Hangs {
        fn before(&self, step: SaveStep) -> io::Result<()> {
            if step == self.0 {
                self.1.wait(&Cancel::new());
            }
            Ok(())
        }
    }

    /// Also when the test fails: the runtime waits for the thread.
    struct OpenAtEnd(Gate);

    impl Drop for OpenAtEnd {
        fn drop(&mut self) {
            self.0.open();
        }
    }

    /// The program does not wait for such a disk, and leaves nothing on it. In a process of its
    /// own: the others have unfinished files too.
    #[test]
    fn what_a_slow_disk_holds_is_deleted() {
        const OWN_PROCESS: &str = "BIGJSON_TEST_NO_FILE_IS_LEFT";
        if std::env::var_os(OWN_PROCESS).is_none() {
            let name = "server::program::tests::what_a_slow_disk_holds_is_deleted";
            let program = std::env::current_exe().expect("this program");
            let run = std::process::Command::new(program)
                .args(["--exact", name])
                .env(OWN_PROCESS, "1")
                .output()
                .expect("it starts");
            let said = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success() && said.contains("1 passed"), "{said}");
            return;
        }
        // Before the last one nobody can stop a save any more.
        for step in [SaveStep::Sync, SaveStep::Rename] {
            ends_while_a_save_hangs(step);
        }
    }

    fn ends_while_a_save_hangs(step: SaveStep) {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let start = folder.path().join("files");
        std::fs::create_dir(&start).expect("a folder");
        let path = start.join("a.jsonl");
        std::fs::write(&path, "1\n").expect("a file");
        let files_there = || std::fs::read_dir(&start).expect("the folder").count();
        let gate = Gate::new();
        let hooks = Hooks {
            save_watch: Some(Arc::new(Hangs(step, gate.clone()))),
            save_is_tried: Some(true),
            ..Hooks::default()
        };
        let arguments = ["bigjson", "--port", "0", "a.jsonl"];
        let options = Options::try_parse_from(arguments).expect("the options are right");
        let folders = Folders::under(&folder.path().join("data"), &start);
        let runtime = runtime().expect("a runtime");
        let _open = OpenAtEnd(gate.clone());
        let running = runtime.block_on(super::super::start_with(options, folders, hooks));
        let running = running.expect("it starts");
        let app = Arc::clone(&running.app);
        let id = app.files.list()[0].id;
        pretend(&app.files.get(id).expect("it is open"), 1, 1);
        let work = app.work.clone();
        let saves = Arc::clone(&work.saves);
        runtime.spawn(async move {
            let save = move || {
                let cancel = Cancel::new();
                app.files.save_file(id, false, || (), |_| (), &cancel);
            };
            work.run(&saves, save).await
        });
        let until = Instant::now() + Duration::from_secs(20);
        while gate.waiting() == 0 {
            assert!(Instant::now() < until, "the save does not begin");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(running.changes_at_risk().saving.len() == 1 && files_there() == 2);
        runtime.block_on(end(running));
        // It still hangs there.
        assert_eq!(gate.waiting(), 1);
        // On Windows nobody can delete a file that is being written.
        let is_left = cfg!(windows) && files_there() == 2;
        assert!(is_left || files_there() == 1, "{step:?}");
        assert_eq!(std::fs::read(&path).expect("a file"), b"1\n");
    }

    #[test]
    fn many_and_odd_names() {
        let names: Vec<String> = (1..=12).map(|name| name.to_string()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let question = |loss: &Loss| {
            let next = Next::Ask(question_about(loss));
            let question = asked(&next);
            assert!(!question.contains(char::is_control));
            question
        };
        let how = "Press Ctrl+C again to end bigjson without saving them.";
        for (count, begins) in [
            (2, "1 and 2"),
            (3, "1, 2 and 3"),
            (10, "1, 2, 3, 4, 5, 6, 7, 8, 9 and 10"),
            (11, "1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 1 more"),
            (12, "1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more"),
        ] {
            assert_eq!(
                question(&changed(&names[..count])),
                format!("{begins} have pending changes. {how}")
            );
        }
        let odd = question(&changed(&["a\nb", "c\u{202e}d", "e\u{1b}[2Jf"]));
        assert_eq!(
            odd,
            format!("a\u{fffd}b, c\u{fffd}d and e\u{fffd}[2Jf have pending changes. {how}")
        );
        // Several things at once.
        let stop = "Press Ctrl+C again to stop the save and end bigjson.";
        let all = "Press Ctrl+C again to end bigjson and lose all of it.";
        let loss = |saving: &[&str], names: &[&str], is_changing| Loss {
            saving: files(saving),
            is_changing,
            ..changed(names)
        };
        let mut unchanged = loss(&["a", "b"], &[], false);
        for file in &mut unchanged.saving {
            file.is_changed = false;
        }
        for (loss, expected) in [
            (unchanged, format!("a and b are being saved. {stop}")),
            (
                loss(&["a"], &[], false),
                format!("a is being saved. {stop}"),
            ),
            (
                loss(&["a", "b"], &[], false),
                format!("a and b are being saved. {stop}"),
            ),
            (
                loss(&["a"], &["b"], false),
                format!("a is being saved, and b has pending changes. {all}"),
            ),
            (
                loss(&[], &["b"], true),
                format!("b has pending changes, and a change is being made. {all}"),
            ),
            (
                loss(&["a"], &["b", "c"], true),
                format!(
                    "a is being saved, b and c have pending changes, and a change is being made. \
                     {all}"
                ),
            ),
            (
                loss(&[], &[], true),
                "A change is being made. Press Ctrl+C again to end bigjson without it.".to_owned(),
            ),
        ] {
            assert_eq!(question(&loss), expected);
        }
    }

    /// What the generator writes for `{name:apart}`. No message has such a place yet.
    #[test]
    fn a_name_held_apart_is_clean_in_the_terminal() {
        let name = "a\u{202e}b.json";
        let message = Text::data(format!("\u{2068}{name}\u{2069} was saved"));
        let shown = printable(message.for_terminal().as_str());
        // What the name itself has is still shown as a sign that cannot act.
        assert_eq!(shown, "a\u{fffd}b.json was saved");
        let message = Text::data("\u{2068}a.json\u{2069} was saved");
        assert_eq!(
            printable(message.for_terminal().as_str()),
            "a.json was saved"
        );
    }

    #[test]
    fn an_ignored_hangup_is_seen() {
        let facts = |mask: &str| {
            format!(
                "Name:\tSigIgn: 1\nSigQ:\t1/2\nSigBlk:\t0000000000000001\n\
                 SigIgn:\t{mask}\nSigCgt:\t0000000000000001\n"
            )
        };
        for (mask, is_ignored) in [
            ("0000000000000000", false),
            ("0000000000000001", true),
            // `SIGPIPE`, as in every Rust program.
            ("0000000000001000", false),
            ("0000000000001001", true),
            // `SIGINT` and `SIGQUIT`, as a shell sets them for `&`.
            ("0000000000000006", false),
            ("fffffffffffffffe", false),
            ("ffffffffffffffff", true),
            // Some processors have 128 signals.
            ("80000000000000000000000000000001", true),
            ("", false),
            ("x", false),
        ] {
            assert_eq!(ignores_hangup(&facts(mask)), is_ignored, "{mask:?}");
        }
        assert!(!ignores_hangup(""));
    }

    #[test]
    fn threads_have_the_stack_of_conditions() {
        let runtime = runtime().expect("a runtime");
        let (answers, blocks) = runtime.block_on(async {
            let answers = tokio::spawn(async { use_the_stack(None) });
            let blocks = tokio::task::spawn_blocking(|| use_the_stack(None));
            (
                answers.await.expect("it ends"),
                blocks.await.expect("it ends"),
            )
        });
        assert!(answers.min(blocks) >= STACK_BYTES / 4 * 3);
    }
}
