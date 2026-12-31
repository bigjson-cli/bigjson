//! Shows an open file in its folder: in the Finder, the Explorer, or what a Linux desktop has
//! for folders.
//!
//! No shell reads any of it. The path is one argument, or on Windows the one quoted part of a
//! line that the Explorer reads by its own rules.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use super::program::open_apart;
use crate::browse::without_prefix;
use crate::protocol::ShowsFile;

/// A program that fails tells it at once. Nobody waits longer for it, as in the crate `open`.
const FAILURE_TIME_MAX: Duration = Duration::from_millis(250);

/// The Explorer takes no path of so many UTF-16 units: with a longer one it opens another folder,
/// and does not tell it.
const EXPLORER_PATH_MAX: usize = 260;

/// How a system shows a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum System {
    MacOs,
    Windows {
        /// The whole path of the Explorer.
        explorer: String,
    },
    /// Linux, and what has the same desktops.
    Other,
}

impl System {
    pub(crate) fn shows(&self) -> ShowsFile {
        match self {
            Self::MacOs => ShowsFile::Finder,
            Self::Windows { .. } => ShowsFile::Explorer,
            Self::Other => ShowsFile::Folder,
        }
    }
}

/// What is started to show a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// A program with its arguments.
    Program {
        name: &'static str,
        args: Vec<OsString>,
    },
    /// A program that reads what stands behind its name by rules of its own.
    Line { name: String, rest: String },
    /// Whatever the desktop opens this folder with.
    Desktop(PathBuf),
}

/// Starts it. An error: the system has refused.
pub type StartProgram = dyn Fn(Start) -> io::Result<()> + Send + Sync;

/// How this run of bigjson shows a file.
#[derive(Clone)]
pub struct Shows {
    /// `None`: nothing here can show a folder.
    pub system: Option<System>,
    pub start: Arc<StartProgram>,
}

impl Shows {
    pub(super) fn here() -> Self {
        let variable = |name: &str| std::env::var_os(name);
        let is_file = |path: &str| Path::new(path).is_file();
        Self {
            system: find(std::env::consts::OS, variable, is_file),
            start: Arc::new(start),
        }
    }
}

/// How the system `os` shows a file, by the variables of the environment. Starts nothing.
fn find(
    os: &str,
    variable: impl Fn(&str) -> Option<OsString>,
    is_file: impl Fn(&str) -> bool,
) -> Option<System> {
    let given = |name| variable(name).filter(|value| !value.is_empty());
    // Started over SSH: the user sits at another computer, and the page comes through a tunnel,
    // so its connection looks like one from here.
    if given("SSH_CONNECTION").is_some() {
        return None;
    }
    match os {
        "macos" => Some(System::MacOs),
        "windows" => {
            // Never the bare name: a program of that name beside bigjson, as in a folder of
            // downloads, would be started in its place. Whoever can change the environment of
            // bigjson can start programs anyway.
            let root = given("SystemRoot")?.into_string().ok()?;
            let explorer = format!(r"{}\explorer.exe", root.trim_end_matches(['\\', '/']));
            // A drive and its top folder: looked at as text, so that each system can test it.
            let is_whole = matches!(
                root.as_bytes(),
                [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic()
            );
            (is_whole && is_file(&explorer)).then_some(System::Windows { explorer })
        }
        _ => {
            given("DISPLAY").or_else(|| given("WAYLAND_DISPLAY"))?;
            let folders = given("PATH")?;
            let programs = open::commands("/");
            let is_there = |folder: PathBuf| {
                let mut names = programs.iter().map(Command::get_program);
                names.any(|name| folder.join(name).is_file())
            };
            let mut folders = std::env::split_paths(&folders);
            folders.any(is_there).then_some(System::Other)
        }
    }
}

/// What shows `file`, which lies in `folder`. When it is not there any more, only the folder is
/// shown. `None` for a path that cannot be handed over safely.
pub(crate) fn start_for(
    system: &System,
    file: &Path,
    folder: &Path,
    is_there: bool,
) -> Option<Start> {
    let begins_at_root = |path: &Path| path.as_os_str().as_encoded_bytes().starts_with(b"/");
    match system {
        System::MacOs => {
            let select = |path: &Path| vec!["-R".into(), path.into()];
            let args = if is_there {
                select(file)
            } else if folder.extension().is_some() {
                // Opened, a folder such as `a.app` would be started as a program.
                select(folder)
            } else {
                vec![folder.into()]
            };
            begins_at_root(folder).then_some(Start::Program {
                name: "/usr/bin/open",
                args,
            })
        }
        System::Windows { explorer } => {
            let fits = |path: &String| path.encode_utf16().count() < EXPLORER_PATH_MAX;
            let selected = if is_there {
                Some(for_explorer(file)?).filter(fits)
            } else {
                None
            };
            let rest = match selected {
                Some(file) => format!("/select,\"{file}\""), // not a text: an option of the Explorer
                None => in_quotes(&Some(for_explorer(folder)?).filter(fits)?),
            };
            Some(Start::Line {
                name: explorer.clone(),
                rest,
            })
        }
        System::Other => begins_at_root(folder).then(|| Start::Desktop(folder.to_owned())),
    }
}

/// The Explorer does not know the prefix `\\?\`. No file of Windows has a quote or a control
/// character in its name.
fn for_explorer(path: &Path) -> Option<String> {
    let path = without_prefix(path.to_str()?);
    let ends_quotes = |character: char| character == '"' || character.is_control();
    (!path.contains(ends_quotes)).then_some(path)
}

/// Between quotes a blank or a comma ends nothing. But a backslash before the last quote could be
/// read as one that belongs to it. Only the top folder of a drive needs its backslash, and it has
/// nothing to quote.
fn in_quotes(folder: &str) -> String {
    if folder.len() == 3 && folder.ends_with(r":\") {
        return folder.to_owned();
    }
    format!("\"{}\"", folder.trim_end_matches('\\'))
}

/// Starts the program and leaves it alone.
fn start(what: Start) -> io::Result<()> {
    match what {
        Start::Desktop(folder) => open_apart(folder.as_os_str()),
        Start::Program { name, args } => launch(Command::new(name).args(args), true),
        Start::Line { name, rest } => {
            // The Explorer ends with 1 also when all went well.
            launch(with_line(&mut Command::new(name), OsStr::new(&rest)), false)
        }
    }
}

#[cfg(windows)]
fn with_line<'a>(command: &'a mut Command, rest: &OsStr) -> &'a mut Command {
    use std::os::windows::process::CommandExt;
    command.raw_arg(rest)
}

/// Only Windows gives a program a line. Elsewhere this is one argument, and never used.
#[cfg(not(windows))]
fn with_line<'a>(command: &'a mut Command, rest: &OsStr) -> &'a mut Command {
    command.arg(rest)
}

/// The program gets neither the input nor the output of bigjson, and no Ctrl+C of its terminal. A
/// thread waits for its end, so that nothing of it is left behind.
fn launch(command: &mut Command, tells_failure: bool) -> io::Result<()> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    let (children, child) = mpsc::channel::<std::process::Child>();
    let (ends, end) = mpsc::channel();
    // Before the program: when there is no thread, nothing was started.
    std::thread::Builder::new().spawn(move || {
        if let Ok(mut child) = child.recv() {
            let _ = ends.send(child.wait());
        }
    })?;
    let _ = children.send(command.spawn()?);
    match end.recv_timeout(FAILURE_TIME_MAX) {
        Ok(Ok(status)) if tells_failure && !status.success() => {
            Err(io::Error::other(status.to_string()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(args: &[&str]) -> Option<Start> {
        Some(Start::Program {
            name: "/usr/bin/open",
            args: args.iter().map(OsString::from).collect(),
        })
    }

    fn line(rest: &str) -> Option<Start> {
        Some(Start::Line {
            name: EXPLORER.to_owned(),
            rest: rest.to_owned(),
        })
    }

    const EXPLORER: &str = r"C:\Windows\explorer.exe";

    fn windows() -> System {
        System::Windows {
            explorer: EXPLORER.to_owned(),
        }
    }

    /// Names that a shell, or a program that reads options, would take for something else.
    const NAMES: [&str; 8] = [
        "a b, c.json",
        "-R",
        "--help",
        "it's \"$HOME\".json",
        "$(touch x); `id` & | %PATH%",
        "a\nb.json",
        "数据 ä é.jsonl",
        "*?[a]~#.json",
    ];

    #[test]
    fn on_macos_the_path_is_one_argument() {
        for name in NAMES {
            for folder in ["/data", "/my files, new", "/-x", "/"] {
                let folder = Path::new(folder);
                // Not `join`: on Windows that writes another sign.
                let file = format!("{}/{name}", folder.display()).replace("//", "/");
                let start = start_for(&System::MacOs, Path::new(&file), folder, true);
                assert_eq!(start, program(&["-R", &file]));
            }
        }
    }

    #[test]
    fn on_macos_a_file_that_is_gone_shows_its_folder() {
        let gone =
            |file, folder| start_for(&System::MacOs, Path::new(file), Path::new(folder), false);
        assert_eq!(gone("/my data/a", "/my data"), program(&["/my data"]));
        // `open` alone would start it.
        assert_eq!(gone("/x/b.app/a", "/x/b.app"), program(&["-R", "/x/b.app"]));
    }

    #[test]
    fn on_linux_the_folder_is_opened() {
        for name in NAMES {
            for is_there in [true, false] {
                let folder = PathBuf::from(format!("/data/{name}"));
                let start = start_for(&System::Other, &folder.join("a.json"), &folder, is_there);
                assert_eq!(start, Some(Start::Desktop(folder)));
            }
        }
    }

    #[test]
    fn a_path_that_does_not_begin_at_the_root_is_not_handed_over() {
        for system in [System::MacOs, System::Other] {
            for is_there in [true, false] {
                let start = start_for(&system, Path::new("-a/b"), Path::new("-a"), is_there);
                assert_eq!(start, None, "{system:?}");
            }
        }
    }

    #[test]
    fn on_windows_the_path_is_quoted() {
        for (folder, name, shown) in [
            (r"C:\data", "a.json", r"C:\data\a.json"),
            (
                r"C:\my files, new",
                "a b,c.json",
                r"C:\my files, new\a b,c.json",
            ),
            (r"\\?\C:\data", "-a.json", r"C:\data\-a.json"),
            (
                r"\\?\C:\data",
                "it's $x; %PATH% & 数据.json",
                r"C:\data\it's $x; %PATH% & 数据.json",
            ),
            (
                r"\\?\UNC\server\a share",
                "ä.json",
                r"\\server\a share\ä.json",
            ),
            (r"\\server\share", "a.json", r"\\server\share\a.json"),
            (r"\\?\Volume{1}", "a.json", r"\\?\Volume{1}\a.json"),
        ] {
            let file = format!(r"{folder}\{name}");
            let start = |is_there| {
                let (file, folder) = (Path::new(&file), Path::new(folder));
                start_for(&windows(), file, folder, is_there)
            };
            assert_eq!(start(true), line(&format!(r#"/select,"{shown}""#)));
            let shown = shown
                .strip_suffix(&format!(r"\{name}"))
                .expect("its folder");
            assert_eq!(start(false), line(&format!(r#""{shown}""#)));
        }
    }

    /// Windows has no such names. One from elsewhere must not end the quotes.
    #[test]
    fn on_windows_nothing_can_end_the_quotes() {
        for name in ["a\" /e,\"b.json", "a\nb.json", "a\0.json"] {
            let file = format!(r"C:\data\{name}");
            let start = start_for(&windows(), Path::new(&file), Path::new(r"C:\data"), true);
            assert_eq!(start, None, "{name:?}");
        }
    }

    /// Written without quotes: `C:\"` could be read as an escaped quote.
    #[test]
    fn on_windows_no_backslash_stands_before_the_last_quote() {
        for (folder, rest) in [
            (r"C:\", r"C:\"),
            (r"\\?\C:\", r"C:\"),
            (r"\\server\a share\", r#""\\server\a share""#),
        ] {
            let file = format!("{folder}a.json");
            let start = start_for(&windows(), Path::new(&file), Path::new(folder), false);
            assert_eq!(start, line(rest), "{folder}");
        }
    }

    /// The Explorer would open another folder and tell nobody.
    #[test]
    fn on_windows_a_path_that_is_too_long_is_not_handed_over() {
        // `ä` is two bytes and one unit; the sign behind it is two units.
        let path = |units: usize| format!(r"C:\ä𝄞{}", "x".repeat(units - 6));
        let start = |file: &str, folder: &str, is_there| {
            let prefixed = |path: &str| format!(r"\\?\{path}");
            let (file, folder) = (prefixed(file), prefixed(folder));
            start_for(&windows(), Path::new(&file), Path::new(&folder), is_there)
        };
        let select = |file: &str| line(&format!(r#"/select,"{file}""#));
        let open = |folder: &str| line(&format!(r#""{folder}""#));
        let folder = path(250);
        let [longest, too_long] = [8, 9].map(|more| format!(r"{folder}\{}", "y".repeat(more)));
        assert_eq!(start(&longest, &folder, true), select(&longest));
        assert_eq!(start(&too_long, &folder, true), open(&folder));
        let [folder, too_long] = [path(259), path(260)];
        for is_there in [true, false] {
            let start = |folder: &str| start(&format!(r"{folder}\a.json"), folder, is_there);
            assert_eq!(start(&folder), open(&folder));
            assert_eq!(start(&too_long), None);
        }
    }

    fn found(os: &str, set: &[(&str, &OsStr)], files: &[&str]) -> Option<System> {
        let variable = |name: &str| {
            let found = set.iter().find(|(set, _)| *set == name);
            found.map(|(_, value)| OsString::from(value))
        };
        find(os, variable, |path| files.contains(&path))
    }

    fn root(folder: &str) -> [(&str, &OsStr); 1] {
        [("SystemRoot", OsStr::new(folder))]
    }

    #[test]
    fn macos_has_the_finder() {
        let system = found("macos", &[], &[]);
        assert_eq!(system, Some(System::MacOs));
    }

    /// The bare name could be a program that lies beside bigjson.
    #[test]
    fn the_explorer_is_started_by_its_whole_path() {
        for folder in [r"C:\Windows", r"C:\Windows\"] {
            let system = found("windows", &root(folder), &[EXPLORER]);
            assert_eq!(system, Some(windows()), "{folder}");
        }
    }

    #[test]
    fn without_the_explorer_of_the_system_nothing_is_offered() {
        assert_eq!(
            found("windows", &[], &["explorer.exe", r"\explorer.exe"]),
            None
        );
        for folder in ["", "Windows", r"\Windows", "C:Windows", r"..\Windows", "."] {
            // It is there, and still not taken.
            let beside = format!(r"{folder}\explorer.exe");
            assert_eq!(
                found("windows", &root(folder), &[&beside]),
                None,
                "{folder}"
            );
        }
        assert_eq!(found("windows", &root(r"C:\Windows"), &[]), None);
    }

    /// The page comes through a tunnel then, and looks like one of this computer.
    #[test]
    fn nothing_is_offered_over_ssh() {
        let ssh = ("SSH_CONNECTION", OsStr::new("192.0.2.7 50000 192.0.2.8 22"));
        let [root] = root(r"C:\Windows");
        for os in ["macos", "windows"] {
            assert_eq!(found(os, &[ssh, root], &[EXPLORER]), None, "{os}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_needs_a_screen_and_an_opener() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = std::env::join_paths([Path::new("/none"), folder.path()]).expect("a path");
        let path = ("PATH", path.as_os_str());
        let [screen, wayland] = ["DISPLAY", "WAYLAND_DISPLAY"].map(|name| (name, OsStr::new(":0")));
        assert_eq!(found("linux", &[screen, path], &[]), None);
        std::fs::write(folder.path().join("gio"), "").expect("it is written");
        for screen in [screen, wayland] {
            let offer = found("linux", &[screen, path], &[]);
            assert_eq!(offer, Some(System::Other));
        }
        assert_eq!(found("linux", &[path], &[]), None);
        let none = ("DISPLAY", OsStr::new(""));
        assert_eq!(found("linux", &[none, path], &[]), None);
    }

    /// The states of the children of this process that have this name.
    #[cfg(target_os = "linux")]
    fn children(name: &str) -> Vec<String> {
        let own = std::process::id().to_string();
        let all = std::fs::read_dir("/proc").expect("the processes").flatten();
        let facts = all.filter_map(|each| std::fs::read_to_string(each.path().join("stat")).ok());
        let states = facts.filter_map(|facts| {
            // `7 (name) S 1 …`
            let (before, after) = facts.rsplit_once(')')?;
            let mut after = after.split_whitespace();
            let (state, parent) = (after.next()?, after.next()?);
            (before.ends_with(&format!("({name}")) && parent == own).then(|| state.to_owned())
        });
        states.collect()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_that_was_started_is_left_alone_and_leaves_nothing_behind() {
        use std::os::unix::fs::PermissionsExt;

        let folder = tempfile::tempdir().expect("a folder");
        // It ends with this folder, also when the test fails.
        // A name of its own, to tell it from what other tests start.
        let (tool, go) = (folder.path().join("show-a-file"), folder.path().join("go"));
        let told = folder.path().join("told");
        // Copied by another process: a file that is open for writing cannot be started, and
        // what another test starts at this moment would get hold of it.
        let copied = Command::new("cp").arg("/bin/sh").arg(&tool).status();
        assert!(copied.expect("cp is there").success());
        std::fs::set_permissions(&tool, PermissionsExt::from_mode(0o755)).expect("it is ours");
        let script = r#"all=$(readlink /proc/$$/fd/0 /proc/$$/fd/1 /proc/$$/fd/2)
            [ "$(cut -d ' ' -f 5 /proc/$$/stat)" = $$ ] && all="$all, a group of its own"
            printf %s "$all" > "$1.new"
            mv "$1.new" "$1"; while [ -e "$1" ] && [ ! -e "$2" ]; do sleep 0.01; done; exit 1"#;
        let mut command = Command::new(&tool);
        command.args(["-c", script, "sh"]).arg(&told).arg(&go);
        launch(&mut command, true).expect("it runs, and nobody waits for its end");
        let until = std::time::Instant::now() + Duration::from_secs(20);
        let wait_until = |what: &str, is_so: &dyn Fn() -> bool| {
            while !is_so() {
                assert!(
                    std::time::Instant::now() < until,
                    "waited in vain for {what}"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait_until("the program", &|| told.exists());
        let told = std::fs::read_to_string(told).expect("it is there");
        assert_eq!(told, "/dev/null\n/dev/null\n/dev/null, a group of its own");
        assert_eq!(children("show-a-file").len(), 1);
        std::fs::write(go, "").expect("it is written");
        wait_until("the end of the child", &|| {
            children("show-a-file").is_empty()
        });
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_fails_at_once_is_a_failure() {
        let run = |name: &str, tells| launch(&mut Command::new(name), tells).is_ok();
        assert!(run("true", true));
        assert!(!run("false", true));
        // As the Explorer, which says so always.
        assert!(run("false", false));
        assert!(!run("/no/such/program", false));
    }
}
