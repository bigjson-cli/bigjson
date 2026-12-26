//! What the program does around the server: it prints, opens the browser, and
//! ends on Ctrl+C.

use std::fmt::Display;
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::time::Duration;

use bigjson_core::cond::STACK_BYTES;
use bigjson_text::{Text, terminal};
use tokio::runtime::{Builder, Runtime};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use super::{Running, StartError, list_sessions, start};
use crate::cli::Options;
use crate::folders::Folders;

/// How long the runtime waits for its threads at the end. One that hangs in a
/// network drive does not hold up the program.
pub(crate) const END_TIME_MAX: Duration = Duration::from_millis(200);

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
        Err(failure) => return fail(&failure),
    };
    if options.clear_cache {
        let cleared = folders.clear_cache();
        let is_alone = options.sources.list.is_empty() && options.session.is_none();
        if is_alone && !options.sessions {
            return cleared.map_or_else(|failure| fail(&failure), |()| ExitCode::SUCCESS);
        }
        // The files can be opened all the same.
        if let Err(failure) = cleared {
            complain(failure);
        }
        options.clear_cache = false;
    }
    if options.sessions {
        let given = options.session_dir.as_deref();
        return match list_sessions(&folders, given) {
            Ok(lines) => {
                let mut out = io::stdout().lock();
                for line in lines {
                    // Written by hand: a closed output is no fault.
                    let _ = writeln!(out, "{}", printable(&line));
                }
                ExitCode::SUCCESS
            }
            Err(error) => fail(&error),
        };
    }
    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(error) => return fail(&format!("bigjson cannot start: {error}")),
    };
    let code = runtime.block_on(serve(options, folders));
    runtime.shutdown_timeout(END_TIME_MAX);
    code
}

/// The text of a panic can hold a part of a record, so only its place is printed.
pub(crate) fn hide_panics() {
    std::panic::set_hook(Box::new(|panic| {
        let place = panic.location().map(ToString::to_string);
        let place = place.unwrap_or_else(|| "an unknown place".to_owned());
        complain(format!("Something went wrong inside bigjson, at {place}."));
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
    // the program at once: without a terminal the npm launcher passes on an
    // interrupt that the program has got already, and the second one must not
    // cut off the clean end.
    let mut interrupted = match Interrupts::listen() {
        Ok(interrupts) => interrupts,
        Err(error) => return fail(&format!("bigjson cannot start: {error}")),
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
                failures.iter().for_each(complain);
            }
            complain(&error);
            return ExitCode::from(error.exit_code());
        }
    };
    running.failures().iter().for_each(complain);
    if is_open_host {
        complain(
            "Warning: anyone on the network who has the link can reach the files, \
             and the connection is not encrypted.",
        );
    }
    announce(&running, opens_browser);
    loop {
        tokio::select! {
            () = interrupted.next() => break,
            notice = running.notice() => complain(notice),
        }
    }
    running.stop().await.iter().for_each(complain);
    ExitCode::SUCCESS
}

fn announce(running: &Running, opens_browser: bool) {
    // Written by hand: a closed output is no reason to end.
    let mut out = io::stdout().lock();
    for url in running.urls() {
        let _ = writeln!(out, "{url}");
    }
    if out.is_terminal() {
        let _ = writeln!(out, "Press Ctrl+C to stop bigjson.");
    }
    let _ = out.flush();
    drop(out);

    let url = running.urls().first().filter(|_| opens_browser).cloned();
    if let Some(url) = url {
        // Starting a program can take a while. Nobody waits for it.
        std::thread::spawn(move || {
            if open_browser(&url).is_err() {
                let _ = writeln!(io::stdout(), "Open this link in your browser: {url}");
            }
        });
    }
}

#[cfg(not(target_env = "musl"))]
fn open_browser(url: &str) -> io::Result<()> {
    open::that_detached(url)
}

/// The allocator of the static program switches huge pages off for the whole process, and
/// each program that it starts would inherit that: also a browser, for as long as it runs.
/// So they are on while the browser is started. bigjson starts nothing else on Linux, and
/// what its other threads do in the meantime needs no huge pages and is not harmed by them.
///
/// Where the system refuses to tell or to change it, the browser is started all the same.
#[cfg(target_env = "musl")]
fn open_browser(url: &str) -> io::Result<()> {
    use rustix::thread::{disable_transparent_huge_pages, transparent_huge_pages_are_disabled};

    let is_off = transparent_huge_pages_are_disabled().unwrap_or(false);
    if is_off {
        let _ = disable_transparent_huge_pages(false);
    }
    // It has started the programs that it tries before it returns.
    let opened = open::that_detached(url);
    if is_off {
        let _ = disable_transparent_huge_pages(true);
    }
    opened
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

fn fail(reason: &impl Display) -> ExitCode {
    complain(reason);
    ExitCode::from(1)
}

/// Prints a line about a problem. A file name can hold control characters, which
/// could change what the terminal shows.
pub(crate) fn complain(text: impl Display) {
    let _ = writeln!(io::stderr(), "{}", printable(&text.to_string()));
}

/// The door for a text of the catalogue, on standard error. `complain` is the old one.
pub(crate) fn say_problem(text: &Text) {
    complain(for_terminal(text));
}

/// The signs that hold a name apart are for the page: `printable` would show them.
fn for_terminal(text: &Text) -> String {
    text.as_str().replace(['\u{2068}', '\u{2069}'], "")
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

    #[cfg(unix)]
    pub(crate) async fn next(&mut self) {
        let [interrupt, terminate, quit] = &mut self.signals;
        let hangup = async {
            match &mut self.hangup {
                Some(hangup) => hangup.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
            _ = quit.recv() => {}
            _ = hangup => {}
        }
    }

    #[cfg(windows)]
    pub(crate) async fn next(&mut self) {
        tokio::select! {
            _ = self.ctrl_c.recv() => {}
            _ = self.ctrl_break.recv() => {}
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

    use super::*;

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

    /// What the generator writes for `{name:apart}`. No message has such a place yet.
    #[test]
    fn a_name_held_apart_is_clean_in_the_terminal() {
        let name = "a\u{202e}b.json";
        let message = Text::data(format!("\u{2068}{name}\u{2069} was saved"));
        let shown = printable(&for_terminal(&message));
        // What the name itself has is still shown as a sign that cannot act.
        assert_eq!(shown, "a\u{fffd}b.json was saved");
        let message = Text::data("\u{2068}a.json\u{2069} was saved");
        assert_eq!(printable(&for_terminal(&message)), "a.json was saved");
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
