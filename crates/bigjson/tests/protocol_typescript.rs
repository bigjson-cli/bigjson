//! The TypeScript types in `web/src/protocol/` are generated from the Rust
//! protocol types. `cargo protocol-types` writes them. The test here fails when
//! they are out of date.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use bigjson::protocol::{
    AnswerMessage, Answers, ClientRequest, Empty, RequestMessage, ServerEvent,
};
use ts_rs::{Config, TS, TypeVisitor};

const NOTE: &str = "// Generated from the Rust types in crates/bigjson/src/protocol/.\n\
                    // Do not edit. To write this file again: cargo protocol-types\n";

/// Collects the declaration of every type that is visited, and of the types it
/// uses, sorted by name.
struct Declarations<'a> {
    config: &'a Config,
    found: BTreeMap<String, String>,
}

impl TypeVisitor for Declarations<'_> {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        // A built-in type such as `string` has no path, and nothing to declare.
        if T::output_path().is_none() {
            return;
        }
        let name = T::ident(self.config);
        if self.found.contains_key(&name) {
            return;
        }
        let docs = T::docs().unwrap_or_default();
        let declaration = format!("{docs}export {}\n", T::decl(self.config));
        self.found.insert(name, declaration);
        T::visit_dependencies(self);
    }
}

/// Everything that belongs into the folder: file name to content.
fn wanted(config: &Config) -> BTreeMap<String, String> {
    let mut types = Declarations {
        config,
        found: BTreeMap::new(),
    };
    types.visit::<RequestMessage>();
    types.visit::<ClientRequest>();
    types.visit::<AnswerMessage<Empty>>();
    types.visit::<Answers>();
    types.visit::<ServerEvent>();
    let declarations: Vec<String> = types.found.into_values().collect();
    let text = format!("{NOTE}\n{}", declarations.join("\n"));
    BTreeMap::from([("index.ts".to_owned(), text)])
}

/// Everything that is in the folder now. A missing folder is an empty one.
fn present(folder: &Path) -> BTreeMap<String, String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return BTreeMap::new();
    };
    entries
        .map(|entry| {
            let path = entry.expect("the folder can be read").path();
            let name = path.file_name().expect("an entry has a name");
            let bytes = fs::read(&path).expect("the folder holds only files");
            (
                name.to_string_lossy().into_owned(),
                String::from_utf8_lossy(&bytes).into_owned(),
            )
        })
        .collect()
}

/// The settings are in `.cargo/config.toml`, so they are only there when cargo
/// is started inside the repository.
fn config() -> Config {
    let config = Config::from_env();
    assert!(
        config.out_dir().is_absolute() && config.large_int() == "number",
        "TS_RS_EXPORT_DIR and TS_RS_LARGE_INT are not set: run cargo inside the repository"
    );
    config
}

#[test]
fn typescript_types_are_up_to_date() {
    let config = config();
    let (wanted, present) = (wanted(&config), present(config.out_dir()));
    let stale: BTreeSet<&String> = wanted
        .keys()
        .chain(present.keys())
        .filter(|name| wanted.get(*name) != present.get(*name))
        .collect();
    assert!(
        stale.is_empty(),
        "out of date in web/src/protocol/: {stale:?}. Run `cargo protocol-types` and commit the result"
    );
}

#[test]
#[ignore = "writes files: run it with `cargo protocol-types`"]
fn write_typescript_types() {
    let config = config();
    let folder = config.out_dir();
    let wanted = wanted(&config);
    fs::create_dir_all(folder).expect("the folder can be created");
    for name in present(folder).keys() {
        if !wanted.contains_key(name) {
            fs::remove_file(folder.join(name)).expect("an old file can be removed");
        }
    }
    for (name, text) in &wanted {
        fs::write(folder.join(name), text).expect("a file can be written");
    }
}
