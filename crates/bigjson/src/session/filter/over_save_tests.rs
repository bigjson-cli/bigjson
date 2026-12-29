//! What a save leaves alone: exports, with their passes and the file that they read. The save
//! itself is not there yet, so the test does what it will do.

use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use clap::Parser;
use serde_json::{Value, json};

use crate::cli::Options;
use crate::files::File;
use crate::folders::Folders;
use crate::protocol::ContainerPath;
use crate::server::App;
use crate::server::testing::{Hooks, PassGate, app, runtime, start_with};
use crate::session::requests::Reader;
use crate::session::tab::Tab;

/// After this time a test ends, whatever it waits for.
const PATIENCE: Duration = Duration::from_secs(20);

struct Page {
    reader: Reader,
    tab: Arc<Tab>,
    last_id: u64,
    waiting: Vec<Value>,
}

impl Page {
    async fn send(&mut self, op: &str, mut fields: Value) -> u64 {
        self.last_id += 1;
        (fields["id"], fields["op"]) = (self.last_id.into(), op.into());
        self.reader.receive(fields.to_string().into()).await;
        self.last_id
    }

    async fn answer(&mut self, id: u64) -> Value {
        loop {
            if let Some(at) = self.waiting.iter().position(|one| one["re"] == id) {
                return self.waiting.remove(at);
            }
            let next = tokio::time::timeout(PATIENCE, self.tab.next()).await;
            let text = next.unwrap_or_else(|_| panic!("no answer to {id}"));
            let text = text.expect("the tab is open");
            self.tab.sent(text.len());
            self.waiting
                .push(serde_json::from_str(&text).expect("JSON"));
        }
    }

    async fn ask(&mut self, op: &str, fields: Value) -> Value {
        let id = self.send(op, fields).await;
        self.answer(id).await
    }
}

async fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let wait = async {
        while !is_so() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    let waited = tokio::time::timeout(PATIENCE, wait).await;
    waited.unwrap_or_else(|_| panic!("{what}: not in time"));
}

/// Lines with these numbers, so long that a few of them fill a chunk.
fn lines(numbers: std::ops::Range<u64>) -> String {
    let blanks = " ".repeat(500_000);
    numbers
        .map(|n| format!("{{\"n\":{n}}}{blanks}\n"))
        .collect()
}

/// As a save does it: the new file takes the name of the old one, which stays open.
fn save(app: &App, path: &Path, content: &str) -> Weak<File> {
    let new = path.with_extension("new");
    std::fs::write(&new, content).expect("it is written");
    std::fs::rename(&new, path).expect("it takes the name");
    let files = &app.files;
    let old = files.hub().files()[0].clone();
    let read = files.read_again(old.id(), None, &Cancel::new());
    let read = read.expect("it is read").file;
    read.goes_on_after(&old);
    let gone = files.hub().replace_saved(Arc::clone(&read));
    files.let_go_of_saved(gone.expect("it is open"));
    files.start(&read);
    Arc::downgrade(&old)
}

/// Two saves come while exports read the file as it was: one of all records that match,
/// one of all there are.
#[test]
fn an_export_goes_on_over_a_save() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("a.jsonl");
    let first = lines(0..60);
    std::fs::write(&path, &first).expect("it is written");
    let options = Options::try_parse_from(["bigjson", "--port", "0"]);
    let options = options.expect("the options are right");
    let folders = Folders::under(&folder.path().join("data"), folder.path());
    let (gate, flush) = (PassGate::new(), crate::server::testing::Gate::new());
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        flush_gate: Some(flush.clone()),
        no_watcher: true,
        ..Hooks::default()
    };
    runtime().expect("a runtime").block_on(async {
        let server = start_with(options, folders, hooks).await;
        let server = server.expect("it starts");
        let app = app(&server);
        let tab = app.files.hub().add_tab().expect("it runs");
        let file = app.files.open(&path, None).expect("it opens").id();
        let mut page = Page {
            reader: Reader::new(Arc::clone(&app), Arc::clone(&tab)),
            tab,
            last_id: 0,
            waiting: Vec::new(),
        };
        let spec = json!({ "mode": "filter", "text": "n >= 10" });
        let mut views = Vec::new();
        for spec in [spec, Value::Null] {
            let fields = json!({ "file": file, "container": [], "spec": spec });
            views.push(page.ask("view.open", fields).await["view"]["id"].clone());
        }
        let mut exports = Vec::new();
        for (view, name) in views.iter().zip(["some.jsonl", "all.jsonl"]) {
            let to = folder.path().join(name);
            let fields = json!({ "view": view, "format": "jsonl", "path": to });
            exports.push(page.send("export", fields).await);
        }
        // A window waits for the pass, too, and belongs to its view.
        let window = json!({ "view": views[0], "from": { "number": 1 }, "dir": 1,
            "count": 9, "inclusive": true });
        let window = page.send("view.window", window).await;
        assert_eq!(page.answer(window).await["end"], "pending");
        // Both have their records and write, as far as they come.
        let unfinished = || {
            let names = std::fs::read_dir(folder.path()).expect("the folder");
            let names = names.map(|entry| entry.expect("an entry").file_name());
            let is_unfinished = |name: &std::ffi::OsString| {
                let name = name.to_string_lossy();
                name.starts_with('.') && name.ends_with(".tmp")
            };
            names.filter(is_unfinished).count()
        };
        wait_until("the exports", || unfinished() == 2).await;
        wait_until("the pass", || gate.waiting() > 0).await;

        let old = save(&app, &path, "{\"n\":1000}\n");
        assert_eq!(page.answer(window).await["code"], "not_open");
        // Nor does a request that was on its way open something on the old state.
        let before = old.upgrade().expect("the exports read it");
        let late = app.files.hub().new_view(&page.tab, &before);
        assert!(late.is_err(), "a view of a file that nobody shows");
        drop(before);
        let hint = json!({ "view": views[1], "anchor": null });
        assert_eq!(page.ask("view.hint", hint).await["code"], "not_open");
        let older = save(&app, &path, "{\"n\":1001}\n");
        wait_until("the end of the state between", || older.strong_count() == 0).await;
        assert!(old.strong_count() > 0, "the exports have lost their file");
        assert!(app.files.hub().has_export());

        gate.open();
        flush.open();
        for export in exports {
            let done = page.answer(export).await;
            assert_eq!(done["ev"], Value::Null, "{done}");
        }
        let written =
            |name: &str| std::fs::read_to_string(folder.path().join(name)).expect("an export");
        assert!(
            written("all.jsonl") == first,
            "other bytes than at the start"
        );
        assert!(
            written("some.jsonl") == lines(10..60),
            "other bytes than at the start"
        );
        wait_until("the end of the old file", || old.strong_count() == 0).await;
        drop(page);
        server.stop().await;
    });
}

/// Nobody reads the old state any more, so nobody needs the rest of its index.
#[test]
fn the_index_of_the_old_file_ends_with_the_save() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("a.jsonl");
    std::fs::write(&path, "1\n2\n").expect("it is written");
    let options = Options::try_parse_from(["bigjson", "--port", "0"]);
    let options = options.expect("the options are right");
    let folders = Folders::under(&folder.path().join("data"), folder.path());
    let gate = crate::server::testing::Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        no_watcher: true,
        ..Hooks::default()
    };
    runtime().expect("a runtime").block_on(async {
        let server = start_with(options, folders, hooks).await;
        let server = server.expect("it starts");
        let app = app(&server);
        let tab = app.files.hub().add_tab().expect("it runs");
        let file = app.files.open(&path, None).expect("it opens");
        let mut page = Page {
            reader: Reader::new(Arc::clone(&app), Arc::clone(&tab)),
            tab,
            last_id: 0,
            waiting: Vec::new(),
        };
        let spec = json!({ "mode": "filter", "text": ". > 1" });
        let fields = json!({ "file": file.id(), "container": [], "spec": spec });
        page.ask("view.open", fields).await;
        let root = file.track(&ContainerPath(Vec::new()), &Cancel::new());
        let job = Arc::clone(root.expect("the file itself").job());
        drop(file);
        wait_until("the index", || gate.waiting() > 0).await;
        assert!(job.is_being_indexed());
        let old = save(&app, &path, "3\n");
        wait_until("the end of the old index", || !job.is_being_indexed()).await;
        wait_until("the end of the old file", || old.strong_count() == 0).await;
        gate.open();
        server.stop().await;
    });
}
