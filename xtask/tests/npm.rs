//! `cargo xtask npm`: the folders that become the npm packages.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::TempDir;

/// Folder of each package, the binary in it, and npm's `os` and `cpu`.
const PLATFORMS: [(&str, &str, &str, &str); 5] = [
    ("darwin-arm64", "bigjson", "darwin", "arm64"),
    ("darwin-x64", "bigjson", "darwin", "x64"),
    ("linux-x64", "bigjson", "linux", "x64"),
    ("linux-arm64", "bigjson", "linux", "arm64"),
    ("win32-x64", "bigjson.exe", "win32", "x64"),
];

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// A temporary folder with `in/<platform>/<binary>` and the licences for these platforms.
fn binaries(platforms: &[&str]) -> TempDir {
    let folder = TempDir::new().unwrap();
    for (platform, binary, _, _) in PLATFORMS {
        if platforms.contains(&platform) {
            let into = folder.path().join("in").join(platform);
            fs::create_dir_all(&into).unwrap();
            fs::write(into.join(binary), format!("binary of {platform}\n")).unwrap();
            fs::write(
                into.join("THIRD-PARTY.txt"),
                format!("licences of {platform}\n"),
            )
            .unwrap();
        }
    }
    folder
}

fn all_binaries() -> TempDir {
    binaries(&PLATFORMS.map(|platform| platform.0))
}

fn xtask_npm(folder: &Path, more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("npm")
        .arg("--binaries")
        .arg(folder.join("in"))
        .arg("--out")
        .arg(folder.join("out"))
        .args(more)
        .output()
        .expect("xtask starts")
}

fn assembled(folder: &Path, more: &[&str]) {
    let output = xtask_npm(folder, more);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn entries(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = match fs::read_dir(folder) {
        Ok(entries) => entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn manifest(folder: &Path, package: &str) -> Value {
    read_json(&folder.join("out").join(package).join("package.json"))
}

/// The package name and the platform scope of `npm/names.json`, the one place
/// that has them.
fn names() -> (String, String) {
    let names = read_json(&root().join("npm/names.json"));
    let text = |key: &str| names[key].as_str().expect("a name").to_owned();
    (text("package"), text("platformScope"))
}

fn five_names(scope: &str) -> Value {
    let names = PLATFORMS.map(|platform| (format!("{scope}/{}", platform.0), json!(VERSION)));
    Value::Object(names.into_iter().collect())
}

#[test]
fn six_packages_are_written() {
    let folder = all_binaries();
    assembled(folder.path(), &[]);
    assert_eq!(
        entries(&folder.path().join("out")),
        [
            "bigjson",
            "darwin-arm64",
            "darwin-x64",
            "linux-arm64",
            "linux-x64",
            "win32-x64"
        ]
    );
    for package in entries(&folder.path().join("out")) {
        let manifest = manifest(folder.path(), &package);
        assert_eq!(manifest["version"], VERSION);
        assert_eq!(manifest["license"], "MIT");
        assert_eq!(
            manifest["repository"],
            json!({"type": "git", "url": "git+https://github.com/bigjson-cli/bigjson.git"})
        );
    }
}

#[test]
fn a_platform_package_holds_its_binary_and_the_licences() {
    let folder = all_binaries();
    assembled(folder.path(), &[]);
    let (_, scope) = names();
    for (platform, binary, os, cpu) in PLATFORMS {
        let package = folder.path().join("out").join(platform);
        let mut expected = ["LICENSE", "THIRD-PARTY.txt", binary, "package.json"];
        expected.sort_unstable();
        assert_eq!(entries(&package), expected);
        let manifest = manifest(folder.path(), platform);
        assert_eq!(manifest["name"], format!("{scope}/{platform}"));
        assert_eq!(manifest["os"], json!([os]));
        assert_eq!(manifest["cpu"], json!([cpu]));
        assert_eq!(
            fs::read_to_string(package.join(binary)).unwrap(),
            format!("binary of {platform}\n")
        );
        assert_eq!(
            fs::read_to_string(package.join("THIRD-PARTY.txt")).unwrap(),
            format!("licences of {platform}\n")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(package.join(binary)).unwrap().permissions();
            assert_eq!(mode.mode() & 0o777, 0o755, "{platform}");
        }
    }
}

#[test]
fn the_main_package_names_the_others() {
    let folder = all_binaries();
    assembled(folder.path(), &[]);
    let main = manifest(folder.path(), "bigjson");
    let (package, scope) = names();
    assert_eq!(main["name"], package);
    assert_eq!(main["optionalDependencies"], five_names(&scope));
    assert_eq!(main["bin"], json!({"bigjson": "bin/bigjson.js"}));
    assert_eq!(main["engines"]["node"], ">=18");
    assert!(main.get("scripts").is_none());
    let package = folder.path().join("out").join("bigjson");
    assert_eq!(
        entries(&package),
        ["LICENSE", "README.md", "bin", "package.json"]
    );
    assert_eq!(
        fs::read(package.join("bin").join("bigjson.js")).unwrap(),
        fs::read(root().join("npm/launcher/bin/bigjson.js")).unwrap()
    );
}

#[test]
fn the_package_has_the_texts_of_its_launcher() {
    let folder = all_binaries();
    assembled(folder.path(), &[]);
    let bin = folder.path().join("out").join("bigjson").join("bin");
    assert_eq!(entries(&bin), ["bigjson.js", "texts.js"]);
    assert_eq!(
        fs::read(bin.join("texts.js")).unwrap(),
        fs::read(root().join("npm/launcher/bin/texts.js")).unwrap()
    );
}

#[test]
fn the_names_come_from_one_file() {
    let folder = all_binaries();
    let names = folder.path().join("names.json");
    fs::write(
        &names,
        r#"{"package": "@example/bigjson", "platformScope": "@example"}"#,
    )
    .unwrap();
    assembled(folder.path(), &["--names", names.to_str().unwrap()]);
    let main = manifest(folder.path(), "bigjson");
    assert_eq!(main["name"], "@example/bigjson");
    assert_eq!(main["optionalDependencies"], five_names("@example"));
    assert_eq!(main["bin"], json!({"bigjson": "bin/bigjson.js"}));
    assert_eq!(
        manifest(folder.path(), "linux-x64")["name"],
        "@example/linux-x64"
    );
}

#[test]
fn a_missing_binary_is_named() {
    let folder = binaries(&["darwin-arm64", "darwin-x64", "linux-x64", "win32-x64"]);
    let output = xtask_npm(folder.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("linux-arm64"), "{message}");
    assert!(entries(&folder.path().join("out")).is_empty());
}

#[test]
fn missing_licences_are_named() {
    let folder = all_binaries();
    fs::remove_file(folder.path().join("in/win32-x64/THIRD-PARTY.txt")).unwrap();
    let output = xtask_npm(folder.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("win32-x64"), "{message}");
    assert!(message.contains("--write-licences"), "{message}");
    assert!(entries(&folder.path().join("out")).is_empty());
}

#[test]
fn one_platform_is_enough_to_try() {
    let folder = binaries(&["linux-x64"]);
    assembled(folder.path(), &["--only", "linux-x64"]);
    assert_eq!(
        entries(&folder.path().join("out")),
        ["bigjson", "linux-x64"]
    );
    let main = manifest(folder.path(), "bigjson");
    let (_, scope) = names();
    assert_eq!(main["optionalDependencies"], five_names(&scope));
}

#[test]
fn all_versions_are_the_same() {
    let cargo = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let workspace = cargo
        .lines()
        .skip_while(|line| *line != "[workspace.package]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix("version = "))
        .expect("the workspace has a version")
        .trim_matches('"');
    assert_eq!(workspace, VERSION);
    let package = read_json(&root().join("web/package.json"));
    assert_eq!(package["version"], workspace);
    let lock = read_json(&root().join("web/package-lock.json"));
    assert_eq!(lock["version"], workspace);
    assert_eq!(lock["packages"][""]["version"], workspace);
}

#[test]
fn a_folder_of_something_else_is_not_replaced() {
    let folder = all_binaries();
    let foreign = folder.path().join("out").join("bigjson");
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("notes.txt"), "mine").unwrap();
    let output = xtask_npm(folder.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(entries(&foreign), ["notes.txt"]);
    assert_eq!(entries(&folder.path().join("out")), ["bigjson"]);
}

#[test]
fn a_second_run_replaces_the_packages_of_the_first() {
    let folder = all_binaries();
    assembled(folder.path(), &[]);
    assembled(folder.path(), &["--only", "linux-x64"]);
    assert_eq!(
        entries(&folder.path().join("out")),
        ["bigjson", "linux-x64"]
    );
}

#[test]
fn wrong_options_end_with_2() {
    let folder = all_binaries();
    let output = xtask_npm(folder.path(), &["--only", "linux-mips"]);
    assert_eq!(output.status.code(), Some(2));
}
