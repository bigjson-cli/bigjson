//! Measurements as a Markdown table, for `docs/measurements/`.
#![allow(dead_code, reason = "used by measure, large and fuzz")] // b takes it out

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

/// Written where something cannot be found out.
const UNKNOWN: &str = "unknown";

/// How many characters of the name of a commit are written.
const COMMIT_CHARS: &str = "--short=12";

/// A line of a table of `docs/measurements/`.
pub struct Row {
    pub what: String,
    /// As the spec writes it, such as `under 100 ms`. Empty for a line without one.
    pub goal: String,
    /// Every run, in the order in which it was made.
    pub runs: Vec<f64>,
    pub unit: &'static str,
    /// `None`: there is no goal.
    pub met: Option<bool>,
}

impl Row {
    /// Whether a higher number is the better one: for speeds, and for whatever is no time
    /// and no size and has a goal that begins with `at least`.
    fn more_is_better(&self) -> bool {
        const LESS_IS_BETTER: [&str; 12] = [
            "ns", "µs", "ms", "s", "min", "B", "KB", "MB", "GB", "KiB", "MiB", "GiB",
        ];
        self.unit.ends_with("/s")
            || (self.goal.starts_with("at least") && !LESS_IS_BETTER.contains(&self.unit))
    }

    /// The runs, the best one first.
    fn sorted(&self) -> Vec<f64> {
        let mut runs = self.runs.clone();
        runs.sort_by(f64::total_cmp);
        if self.more_is_better() {
            runs.reverse();
        }
        runs
    }

    /// Appends the line of the table.
    fn write(&self, out: &mut String) {
        let runs = self.sorted();
        let shown = |run: Option<&f64>| {
            run.map_or_else(
                || "–".to_owned(),
                |&run| {
                    format!("{} {}", number(run), self.unit)
                        .trim_end()
                        .to_owned()
                },
            )
        };
        // Of two in the middle the worse one: a run that was made, and never too good.
        let middle = shown(runs.get(runs.len() / 2));
        let (best, worst) = (shown(runs.first()), shown(runs.last()));
        let met = match self.met {
            Some(true) => "yes",
            Some(false) => "**no**",
            None => "",
        };
        let (what, goal, count) = (cell(&self.what), cell(&self.goal), runs.len());
        // Writing to a String cannot fail.
        let _ = writeln!(
            out,
            "| {what} | {goal} | {middle} | {best} | {worst} | {count} | {met} |"
        );
    }
}

/// The title, the day, the commit, the machine and the build, then the rows. The commit has
/// `+` behind it when files are changed. It names no user, no host and no path.
pub fn table(title: &str, program: &Path, rows: &[Row]) -> String {
    let mut out = head(title, Some(program));
    out.push_str("\n| What | Goal | Middle | Best | Worst | Runs | Met |\n");
    out.push_str("|---|---|---|---|---|---|---|\n");
    for row in rows {
        row.write(&mut out);
    }
    out
}

/// What stands above a table: the title, the day, the commit, the machine, and the build
/// when there is a `program`. The commit is that of the files here: whoever measures an
/// older program has to say so.
pub fn head(title: &str, program: Option<&Path>) -> String {
    let mut out = format!(
        "# {}\n\n- Day: {}\n- Commit: {}\n- Machine: {}\n",
        line(title),
        today(),
        commit(root()),
        machine(),
    );
    if let Some(program) = program {
        let _ = writeln!(out, "- Build: {}", build(program));
    }
    out
}

/// The root of the repository.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lies in the root of the repository")
}

/// `text` on one line.
fn line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` for a cell of a table: a filter can have a `|`, which would end the cell.
fn cell(text: &str) -> String {
    line(text).replace('|', "\\|")
}

/// A number with three places that count, and no fewer than its whole part has.
fn number(value: f64) -> String {
    let mut decimals = 2;
    let mut bound = 10.0;
    while decimals > 0 && value.abs() >= bound {
        decimals -= 1;
        bound *= 10.0;
    }
    bound = 1.0;
    while decimals < 6 && value != 0.0 && value.abs() < bound {
        decimals += 1;
        bound /= 10.0;
    }
    format!("{value:.decimals$}")
}

// ------------------------------------------------------------------- the commit

/// The commit of the repository at `root`.
fn commit(root: &Path) -> String {
    let name = git(root, &["rev-parse", COMMIT_CHARS, "HEAD"]);
    // A result that was just written changes nothing that is measured.
    let changed = git(
        root,
        &[
            "status",
            "--porcelain",
            "--",
            ".",
            ":(exclude)docs/measurements",
        ],
    );
    commit_text(name.as_deref(), changed.as_deref())
}

/// The commit from the answers of git: its name, and the list of changed files.
fn commit_text(name: Option<&str>, changed: Option<&str>) -> String {
    match (name.map(str::trim), changed.map(str::trim)) {
        (Some(name), Some("")) if !name.is_empty() => name.to_owned(),
        (Some(name), Some(_)) if !name.is_empty() => format!("{name}+"),
        _ => UNKNOWN.to_owned(),
    }
}

/// What git prints, or `None` when it does not end well.
fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

// ------------------------------------------------------------------ the machine

/// The processor, the cores that the program may use, the memory and the system.
fn machine() -> String {
    let read = |path| fs::read_to_string(path).unwrap_or_default();
    machine_text(
        &read("/proc/cpuinfo"),
        thread::available_parallelism().ok().map(usize::from),
        &read("/proc/meminfo"),
        &read("/proc/sys/kernel/osrelease"),
    )
}

/// The machine from what the system says about it. An empty text says nothing.
fn machine_text(cpuinfo: &str, cores: Option<usize>, meminfo: &str, release: &str) -> String {
    let processor = field(cpuinfo, "model name").unwrap_or("unknown processor");
    let cores = cores.map_or_else(|| UNKNOWN.to_owned(), |cores| cores.to_string());
    let memory = field(meminfo, "MemTotal")
        .and_then(|size| size.strip_suffix("kB")?.trim().parse::<u32>().ok())
        .map_or_else(
            || UNKNOWN.to_owned(),
            |kib| format!("{:.1} GiB", f64::from(kib) / f64::from(1 << 20)),
        );
    // Behind the numbers can stand a name that somebody gave.
    let numbers = release.find(|c: char| !c.is_ascii_digit() && c != '.');
    let release = &release[..numbers.unwrap_or(release.len())];
    let system = format!("{} {release}", std::env::consts::OS);
    format!(
        "{}, cores: {cores}, memory: {memory}, system: {} {}",
        line(processor),
        system.trim_end(),
        std::env::consts::ARCH,
    )
}

/// The value of the first line `name : value`.
fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(found, _)| found.trim() == name)
        .map(|(_, value)| value.trim())
        .filter(|value| !value.is_empty())
}

// -------------------------------------------------------------------- the build

/// Which build of bigjson this is. The path is not asked: it can be a copy.
fn build(program: &Path) -> &'static str {
    match fs::read(program) {
        Ok(bytes) => build_of(&bytes),
        Err(_) => UNKNOWN,
    }
}

/// A Linux program that is static names no loader. That is the shipped one.
fn build_of(program: &[u8]) -> &'static str {
    match names_a_loader(program) {
        Some(false) => "shipped (static Linux program)",
        Some(true) => "normal (not the static one that is shipped)",
        None => "not a Linux program of 64 bits",
    }
}

/// Whether an ELF file has a program header `PT_INTERP`. `None` when it is no ELF file of
/// 64 bits, little endian: bigjson has no others for Linux.
fn names_a_loader(program: &[u8]) -> Option<bool> {
    const PT_INTERP: u32 = 3;
    let short = |at: usize| {
        let bytes = program.get(at..at.checked_add(2)?)?;
        Some(usize::from(u16::from_le_bytes(bytes.try_into().ok()?)))
    };
    if !program.starts_with(b"\x7fELF\x02\x01") {
        return None;
    }
    let first = u64::from_le_bytes(program.get(0x20..0x28)?.try_into().ok()?);
    let (size, count) = (short(0x36)?, short(0x38)?);
    let mut found = false;
    for index in 0..count {
        let at = usize::try_from(first).ok()?.checked_add(index * size)?;
        let kind = program.get(at..at.checked_add(4)?)?;
        found |= u32::from_le_bytes(kind.try_into().ok()?) == PT_INTERP;
    }
    Some(found)
}

// ---------------------------------------------------------------------- the day

/// The day in UTC.
fn today() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or_else(|_| UNKNOWN.to_owned(), |past| date(past.as_secs() / 86_400))
}

/// The date that is `days` days after 1970-01-01.
fn date(mut days: u64) -> String {
    let mut year = 1970;
    let leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let february = 28 + u64::from(leap(year));
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    format!("{year}-{month:02}-{:02}", days + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(goal: &str, unit: &'static str, runs: &[f64]) -> Row {
        Row {
            what: "a jump".to_owned(),
            goal: goal.to_owned(),
            runs: runs.to_vec(),
            unit,
            met: None,
        }
    }

    fn written(row: &Row) -> String {
        let mut out = String::new();
        row.write(&mut out);
        out
    }

    /// The least of an ELF file with program headers of these kinds.
    fn elf(kinds: &[u32]) -> Vec<u8> {
        let mut file = vec![0; 64];
        file[..6].copy_from_slice(b"\x7fELF\x02\x01");
        file[0x20] = 64;
        file[0x36] = 56;
        file[0x38] = u8::try_from(kinds.len()).unwrap();
        for kind in kinds {
            file.extend(kind.to_le_bytes());
            file.extend([0; 52]);
        }
        file
    }

    #[test]
    fn a_table_names_no_user() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("ada-lovelace");
        fs::write(&program, elf(&[1])).unwrap();
        let text = table("Targets", &program, &[row("under 200 ms", "ms", &[1.5])]);
        assert!(!text.contains("ada-lovelace"), "{text}");
        assert!(!text.contains(folder.path().to_str().unwrap()), "{text}");
        assert!(!text.contains(root().to_str().unwrap()), "{text}");
        // Nothing else has got in: each line is one of these.
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 10, "{text}");
        assert_eq!(lines[..2], ["# Targets", ""]);
        for (line, name) in lines[2..].iter().zip(["Day", "Commit", "Machine", "Build"]) {
            assert!(line.starts_with(&format!("- {name}: ")), "{text}");
        }
        assert_eq!(
            lines[5..],
            [
                "- Build: shipped (static Linux program)",
                "",
                "| What | Goal | Middle | Best | Worst | Runs | Met |",
                "|---|---|---|---|---|---|---|",
                "| a jump | under 200 ms | 1.50 ms | 1.50 ms | 1.50 ms | 1 |  |",
            ]
        );
    }

    #[test]
    fn the_machine_is_read_from_its_files() {
        let cpuinfo = "processor\t: 0\nmodel name\t: Some  Processor @ 2.10GHz\nflags\t\t: a b\n";
        let meminfo = "MemTotal:       16473140 kB\nMemFree:        16048128 kB\n";
        let system = format!("{} 6.8.0 {}", std::env::consts::OS, std::env::consts::ARCH);
        // Whoever builds a system can put their name behind the numbers.
        assert_eq!(
            machine_text(cpuinfo, Some(4), meminfo, "6.8.0-ada-laptop\n"),
            format!("Some Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: {system}")
        );
        let system = system.replace(" 6.8.0", "");
        assert_eq!(
            machine_text("model name\t:\n", None, "", ""),
            format!("unknown processor, cores: unknown, memory: unknown, system: {system}")
        );
    }

    #[test]
    fn a_row_shows_best_middle_and_worst() {
        // A time: the lowest is the best, whatever the goal says.
        for goal in ["under 200 ms", "", "at least twice as fast"] {
            assert_eq!(
                written(&row(goal, "ms", &[5.9, 1.5, 2.0])),
                format!("| a jump | {goal} | 2.00 ms | 1.50 ms | 5.90 ms | 3 |  |\n")
            );
        }
        // A speed: the highest.
        assert_eq!(
            written(&row("", "MB/s", &[395.0, 450.0, 412.4])),
            "| a jump |  | 412 MB/s | 450 MB/s | 395 MB/s | 3 |  |\n"
        );
        // Without a unit the goal decides.
        assert_eq!(
            written(&row("at least 0.5", "", &[0.6, 0.8, 0.7])),
            "| a jump | at least 0.5 | 0.700 | 0.800 | 0.600 | 3 |  |\n"
        );
        // Of two in the middle the worse one, also of a speed.
        assert_eq!(
            written(&row("", "ms", &[4.0, 1.0, 3.0, 2.0])),
            "| a jump |  | 3.00 ms | 1.00 ms | 4.00 ms | 4 |  |\n"
        );
        assert_eq!(
            written(&row("", "GB/s", &[4.0, 1.0, 3.0, 2.0])),
            "| a jump |  | 2.00 GB/s | 4.00 GB/s | 1.00 GB/s | 4 |  |\n"
        );
        assert_eq!(
            written(&row("", "ms", &[])),
            "| a jump |  | – | – | – | 0 |  |\n"
        );
    }

    #[test]
    fn a_goal_is_met_or_not() {
        let mut row = row("under 1 s", "s", &[2.0]);
        row.met = Some(false);
        assert!(written(&row).ends_with("| 1 | **no** |\n"));
        row.met = Some(true);
        assert!(written(&row).ends_with("| 1 | yes |\n"));
    }

    #[test]
    fn a_bar_does_not_end_a_cell() {
        let mut row = row("", "s", &[1.0]);
        row.what = "msg matches /a|b/\nor  $line > 1".to_owned();
        assert!(written(&row).starts_with("| msg matches /a\\|b/ or $line > 1 |  |"));
        assert!(head("Two\nlines", None).starts_with("# Two lines\n\n- Day: "));
    }

    #[test]
    fn numbers_have_three_places() {
        for (value, text) in [
            (0.0, "0.00"),
            (0.0043, "0.00430"),
            (0.43, "0.430"),
            (1.0, "1.00"),
            (18.04, "18.0"),
            (100.0, "100"),
            (355_554.0, "355554"),
            (-18.04, "-18.0"),
            (1e-9, "0.000000"),
        ] {
            assert_eq!(number(value), text);
        }
    }

    #[test]
    fn a_changed_tree_is_marked() {
        let name = Some("0123456789ab\n");
        assert_eq!(commit_text(name, Some("")), "0123456789ab");
        assert_eq!(commit_text(name, Some(" M Cargo.toml\n")), "0123456789ab+");
        // Without an answer nothing is said that could be wrong.
        assert_eq!(commit_text(name, None), "unknown");
        assert_eq!(commit_text(None, Some("")), "unknown");
        assert_eq!(commit_text(Some("\n"), Some("")), "unknown");
    }

    #[test]
    fn a_written_result_is_no_change() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        assert_eq!(commit(root), "unknown");
        // Not an empty list, which would say that nothing is changed.
        assert_eq!(git(root, &["status", "--porcelain"]), None);
        let run = |args: &[&str]| assert!(git(root, args).is_some(), "git {args:?}");
        run(&["init", "--quiet"]);
        let user = ["-c", "user.name=test", "-c", "user.email=test@example.com"];
        let first = [
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "one",
        ];
        run(&[&user[..], &first[..]].concat());
        let clean = commit(root);
        assert_eq!(clean.len(), 12, "{clean}");

        fs::create_dir_all(root.join("docs/measurements")).unwrap();
        fs::write(root.join("docs/measurements/targets.md"), "").unwrap();
        assert_eq!(commit(root), clean);
        fs::write(root.join("docs/guide.md"), "").unwrap();
        assert_eq!(commit(root), format!("{clean}+"));
    }

    #[test]
    fn the_build_is_read_from_the_program() {
        let shipped = "shipped (static Linux program)";
        assert_eq!(build_of(&elf(&[1, 2])), shipped);
        let normal = "normal (not the static one that is shipped)";
        assert_eq!(build_of(&elf(&[1, 3])), normal);
        // The loader need not be the last one.
        assert_eq!(build_of(&elf(&[3, 1])), normal);
        let other = "not a Linux program of 64 bits";
        assert_eq!(build_of(b"MZ"), other);
        assert_eq!(build_of(&[0; 100]), other);
        // Cut in its header, and in the list behind it.
        assert_eq!(build_of(&elf(&[1])[..50]), other);
        assert_eq!(build_of(&elf(&[1, 3])[..100]), other);
        assert_eq!(build(Path::new("no/such/program")), "unknown");
    }

    #[test]
    fn a_head_without_a_program_names_no_build() {
        let text = head("Fuzzing", None);
        assert_eq!(text.lines().count(), 5, "{text}");
        assert!(!text.contains("Build"), "{text}");
    }

    #[test]
    fn a_day_is_written_as_a_date() {
        for (days, text) in [
            (0, "1970-01-01"),
            (58, "1970-02-28"),
            (59, "1970-03-01"),
            (364, "1970-12-31"),
            (365, "1971-01-01"),
            (789, "1972-02-29"),
            (11_016, "2000-02-29"),
            (20_813, "2026-12-26"),
            (47_541, "2100-03-01"),
        ] {
            assert_eq!(date(days), text);
        }
    }
}
