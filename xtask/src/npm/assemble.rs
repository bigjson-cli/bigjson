//! Writes the package folders.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::Args;
use super::names::Names;
use super::platform::Platform;

/// The folder of the main package, also when its name has a scope.
const MAIN_FOLDER: &str = "bigjson";

/// The licences of what is in a program, written by `npm/check.mjs`.
const LICENCES: &str = "THIRD-PARTY.txt";

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Returns the folders that were written. Everything that can be checked is
/// checked before the first file is written, and when writing fails, the
/// folders of this run are deleted again.
pub fn assemble(args: &Args) -> Result<Vec<PathBuf>, String> {
    let names = match &args.names {
        Some(file) => Names::read(file)?,
        None => Names::read(&super::root().join("npm/names.json"))?,
    };
    let platforms = match args.only {
        Some(platform) => vec![platform],
        None => Platform::ALL.to_vec(),
    };

    let missing: Vec<String> = platforms
        .iter()
        .map(|&platform| binary_in(&args.binaries, platform))
        .filter(|path| !path.is_file())
        .map(|path| path.display().to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!("Missing binary: {}", missing.join(", ")));
    }

    let missing: Vec<String> = platforms
        .iter()
        .map(|&platform| licences_in(&args.binaries, platform))
        .filter(|path| !path.is_file())
        .map(|path| path.display().to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "Missing licences of others: {}. This writes them: node npm/check.mjs --write-licences {}",
            missing.join(", "),
            args.binaries.display()
        ));
    }

    remove_old(&args.out, &names)?;
    let written = write(args, &names, &platforms);
    if written.is_err() {
        // The first error is the one to report.
        let _ = remove_old(&args.out, &names);
    }
    written
}

fn binary_in(binaries: &Path, platform: Platform) -> PathBuf {
    binaries.join(platform.name()).join(platform.binary())
}

fn licences_in(binaries: &Path, platform: Platform) -> PathBuf {
    binaries.join(platform.name()).join(LICENCES)
}

/// Deletes the package folders of an earlier run. A folder with one of these
/// names that holds something else is left alone, and is an error.
fn remove_old(out: &Path, names: &Names) -> Result<(), String> {
    let mut folders = vec![(MAIN_FOLDER, names.package.clone())];
    folders.extend(Platform::ALL.map(|platform| (platform.name(), names.of(platform))));

    let mut old = Vec::new();
    for (folder, name) in folders {
        let folder = out.join(folder);
        if !folder.exists() {
            continue;
        }
        let manifest = fs::read_to_string(folder.join("package.json")).ok();
        let manifest = manifest.and_then(|text| serde_json::from_str::<Value>(&text).ok());
        if manifest.is_none_or(|manifest| manifest["name"] != name.as_str()) {
            return Err(format!(
                "{} is there already and is not the package {name}. Delete it or choose another --out.",
                folder.display()
            ));
        }
        old.push(folder);
    }
    for folder in old {
        fs::remove_dir_all(&folder)
            .map_err(|e| format!("Cannot delete {}: {e}", folder.display()))?;
    }
    Ok(())
}

fn write(args: &Args, names: &Names, platforms: &[Platform]) -> Result<Vec<PathBuf>, String> {
    let launcher = super::root().join("npm/launcher");
    let licence = super::root().join("LICENSE");
    let mut written = Vec::new();

    // The manifest comes first in every folder: `remove_old` knows a folder of
    // ours by it, also one that is only half written.
    let main = args.out.join(MAIN_FOLDER);
    create(&main.join("bin"))?;
    write_manifest(&main, main_manifest(names))?;
    copy(
        &launcher.join("bin/bigjson.js"),
        &main.join("bin/bigjson.js"),
    )?;
    executable(&main.join("bin/bigjson.js"))?;
    // The launcher reads its texts from the file beside it.
    copy(&launcher.join("bin/texts.js"), &main.join("bin/texts.js"))?;
    copy(&launcher.join("README.md"), &main.join("README.md"))?;
    copy(&licence, &main.join("LICENSE"))?;
    written.push(main);

    for &platform in platforms {
        let folder = args.out.join(platform.name());
        create(&folder)?;
        write_manifest(&folder, platform_manifest(names, platform))?;
        copy(&licence, &folder.join("LICENSE"))?;
        copy(
            &licences_in(&args.binaries, platform),
            &folder.join(LICENCES),
        )?;
        let binary = folder.join(platform.binary());
        copy(&binary_in(&args.binaries, platform), &binary)?;
        executable(&binary)?;
        written.push(folder);
    }
    Ok(written)
}

/// The fields that all packages have.
fn manifest(name: String, description: String) -> Map<String, Value> {
    let Value::Object(map) = json!({
        "name": name,
        "version": VERSION,
        "description": description,
        "license": env!("CARGO_PKG_LICENSE"),
        "repository": {
            "type": "git",
            "url": format!("git+{}.git", env!("CARGO_PKG_REPOSITORY")),
        },
        // Without it, npm refuses to publish a new package under a scope.
        "publishConfig": { "access": "public" },
    }) else {
        unreachable!("an object was written");
    };
    map
}

fn main_manifest(names: &Names) -> Map<String, Value> {
    let mut map = manifest(
        names.package.clone(),
        "Open, filter, edit and export very large JSON and JSONL files in the browser.".to_owned(),
    );
    let optional: Map<String, Value> = Platform::ALL
        .iter()
        .map(|&platform| (names.of(platform), VERSION.into()))
        .collect();
    map.insert("bin".to_owned(), json!({ "bigjson": "bin/bigjson.js" }));
    map.insert("engines".to_owned(), json!({ "node": ">=18" }));
    map.insert("optionalDependencies".to_owned(), optional.into());
    map
}

fn platform_manifest(names: &Names, platform: Platform) -> Map<String, Value> {
    let mut map = manifest(
        names.of(platform),
        format!("The bigjson program for {}.", platform.name()),
    );
    map.insert("os".to_owned(), json!([platform.os()]));
    map.insert("cpu".to_owned(), json!([platform.cpu()]));
    map
}

fn create(folder: &Path) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|e| format!("Cannot create {}: {e}", folder.display()))
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to)
        .map(drop)
        .map_err(|e| format!("Cannot copy {} to {}: {e}", from.display(), to.display()))
}

fn write_manifest(folder: &Path, manifest: Map<String, Value>) -> Result<(), String> {
    let file = folder.join("package.json");
    let text = format!("{:#}\n", Value::Object(manifest));
    fs::write(&file, text).map_err(|e| format!("Cannot write {}: {e}", file.display()))
}

/// Permission bits 755. Windows has none.
#[cfg(unix)]
fn executable(file: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(file, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("Cannot set the permissions of {}: {e}", file.display()))
}

#[cfg(not(unix))]
fn executable(_file: &Path) -> Result<(), String> {
    Ok(())
}
