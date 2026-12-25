//! `stages.*`: the trees of stages (design spec, section 8b).
//!
//! A tree is changed under the lock of the hub, and the answer and the event are put in line
//! under the same one: so all tabs see the changes in one order.

use std::sync::{Arc, MutexGuard};

use bigjson_core::cond::{self, ChainError, Link, joined_text};

use super::chain::Chain;
use super::requests::Context;
use super::tab::{Call, Event, Kind, Tab};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::files::{File, Files, Hub};
use crate::prefs::FILTER_MAX_BYTES;
use crate::protocol::{
    ContainerPath, ErrorCode, ServerEvent, StageChange, StageFilter, StagesAnswer, StagesChange,
    StagesGet, StagesText, StagesTextAnswer, StagesUpdated,
};
use crate::server::work::Work;
use crate::stages::filter_of;

/// `stages.get`.
pub(super) async fn get(context: &Context, request: StagesGet) -> Result<(), Failure> {
    tell_tree(&context.app.files, &context.tab, &context.call, &request).await
}

/// A list that the file does not have is one without stages.
async fn tell_tree(
    files: &Files,
    tab: &Tab,
    call: &Call,
    request: &StagesGet,
) -> Result<(), Failure> {
    let StagesGet { file, container } = request;
    // The answer can be large, and the tab may read none.
    let _turn = tab.turn(Kind::Record).await;
    loop {
        if let Some(hub) = hub_with_tree(files, &files.get(*file)?, container)? {
            let stages = hub.trees.get(*file, container).unwrap_or_default().to_vec();
            let stage = None;
            tab.answer(call, &StagesAnswer { stage, stages });
            return Ok(());
        }
    }
}

/// `stages.change`.
pub(super) async fn change(context: &Context, request: StagesChange) -> Result<(), Failure> {
    let app = &context.app;
    change_tree(&app.files, &app.work, &context.tab, &context.call, request).await
}

async fn change_tree(
    files: &Files,
    work: &Work,
    tab: &Tab,
    call: &Call,
    request: StagesChange,
) -> Result<(), Failure> {
    if let StageChange::Add { text, .. } | StageChange::Edit { text, .. } = &request.change {
        // Nothing is compiled for a file that is closed.
        files.get(request.file)?;
        filter_of(text)?;
        // As it was sent, so that the place of an error is right. Only to look at it: many
        // stages are never shown.
        drop(work.compile(text.clone()).await?);
    }
    let _turn = tab.turn(Kind::Record).await;
    loop {
        let file = files.get(request.file)?;
        let there = is_there(files, work, call, &file, &request.container).await;
        // What the file of before says is of no use when it was read again meanwhile.
        let is_same = Arc::ptr_eq(&file, &files.get(request.file)?);
        if is_same {
            there?;
            if change_in(files, tab, call, &file, &request)? {
                return Ok(());
            }
        }
    }
}

/// Whether the file has this list.
///
/// # Errors
///
/// As for `view.open`: `container_gone` when it has not.
async fn is_there(
    files: &Files,
    work: &Work,
    call: &Call,
    file: &Arc<File>,
    container: &ContainerPath,
) -> Result<(), Failure> {
    if container.0.is_empty() {
        return Ok(());
    }
    let (of, path) = (Arc::clone(file), container.clone());
    let cancel = call.cancel.clone();
    let track = work.run(&work.records, move || of.track(&path, &cancel).map(drop));
    let track = track.await?;
    if let Err(failure) = &track
        && failure.code == ErrorCode::Changed
    {
        files.check(file);
    }
    track
}

/// `false`: the file was read again, and nothing was done.
fn change_in(
    files: &Files,
    tab: &Tab,
    call: &Call,
    file: &Arc<File>,
    request: &StagesChange,
) -> Result<bool, Failure> {
    let StagesChange {
        file: id,
        container,
        change,
    } = request;
    let Some(mut hub) = hub_with_tree(files, file, container)? else {
        return Ok(false);
    };
    let changed = hub.trees.change(*id, container, change.clone())?;
    let stages = hub.trees.get(*id, container).unwrap_or_default().to_vec();
    let answer = StagesAnswer {
        stage: changed.stage,
        stages,
    };
    tab.answer(call, &answer);
    if changed.is_changed {
        let event = Event::new(ServerEvent::StagesUpdated(StagesUpdated {
            file: *id,
            container: container.clone(),
            stages: answer.stages,
        }));
        hub.tell_all_but(&event, &[tab.id]);
    }
    Ok(true)
}

/// Locks the hub, which knows the tree of the container by then, if there is one: also that
/// of the open session. `None`: the file was read again, or the session is another one.
///
/// # Errors
///
/// `not_open`.
fn hub_with_tree<'a>(
    files: &'a Files,
    file: &Arc<File>,
    container: &ContainerPath,
) -> Result<Option<MutexGuard<'a, Hub>>, Failure> {
    let id = file.id();
    {
        let hub = files.hub();
        if !Arc::ptr_eq(&hub.file(id)?, file) {
            return Ok(None);
        }
        if hub.trees.is_known(id, container) {
            return Ok(Some(hub));
        }
    }
    let Some(session) = files.current() else {
        let hub = files.hub();
        let is_same = Arc::ptr_eq(&hub.file(id)?, file);
        return Ok(is_same.then_some(hub));
    };
    // Until the hub has them: a file that is read again in between would have its lists at
    // other paths, and a save could bring others.
    let _turn = session.trees_turn();
    // The state can be large: not under the hub, and once for all lists of the file.
    let known = session.trees_of(&shown_path(file.path()));
    let mut hub = files.hub();
    // It can have been closed meanwhile: then nothing may stay behind.
    let is_same = Arc::ptr_eq(&hub.file(id)?, file);
    let is_open = files.current().is_some_and(|it| Arc::ptr_eq(&it, &session));
    if !is_same || !is_open {
        return Ok(None);
    }
    for (list, tree) in known {
        hub.trees.begin(id, &list, tree);
    }
    hub.trees.is_state_read(id);
    Ok(Some(hub))
}

/// `stages.text`.
pub(super) async fn text(context: &Context, request: StagesText) -> Result<(), Failure> {
    tell_copy(&context.app.work, &context.tab, &context.call, request).await
}

async fn tell_copy(
    work: &Work,
    tab: &Tab,
    call: &Call,
    request: StagesText,
) -> Result<(), Failure> {
    let _turn = tab.turn(Kind::Record).await;
    // Writing the text needs the stack of those threads, too.
    let text = work.read(|| copy_of(request.within)).await??;
    tab.answer(call, &StagesTextAnswer { text });
    Ok(())
}

/// A chain as one filter that a filter bar takes.
fn copy_of(within: Vec<StageFilter>) -> Result<String, Failure> {
    // The limits of a chain are those of a view.
    if Chain::of(String::new(), within.clone())?.is_none() {
        filter_of("")?;
    }
    let links = within.iter().map(|link| Link {
        text: &link.text,
        is_rest: link.rest,
    });
    let links: Vec<_> = links.collect();
    let text = joined_text(&links).map_err(|ChainError { link, error }| Failure {
        link: Some(link as u64),
        ..error.into()
    })?;
    if !is_one_filter(&text, |text| cond::compile(text).is_ok()) {
        let message = "This chain is too long for one filter";
        return Err(Failure::new(ErrorCode::Filter, message));
    }
    Ok(text)
}

/// The copy can be many times as long as the chain, and compiling it needs hundreds of bytes
/// of memory for each of its own: so its length comes first.
fn is_one_filter(text: &str, compiles: impl FnOnce(&str) -> bool) -> bool {
    text.len() <= FILTER_MAX_BYTES && compiles(text)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use bigjson_core::cancel::Cancel;
    use futures_util::FutureExt;
    use serde_json::{Value, json};
    use tempfile::TempDir;
    use tokio::runtime::Runtime;
    use tokio::time::timeout;

    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::protocol::{
        FileKind, PathStep, SessionPlace, SessionSave, SessionStage, SessionView, Stage, StageId,
    };
    use crate::saved_sessions::{SavedSessions, State};
    use crate::server::testing::{Gate, Hooks, runtime};
    use crate::session::saved::{Asked, Current, Gates, keep_view};

    /// The same as in the tests of the server.
    const PATIENCE: Duration = Duration::from_secs(20);

    /// Opens a gate at the end, also after a failure: a thread would wait for ever.
    struct OpenAtEnd(Gate);

    impl Drop for OpenAtEnd {
        fn drop(&mut self) {
            self.0.open();
        }
    }

    /// Open files with a session, and without a server.
    struct Place {
        files: Files,
        current: Arc<Current>,
        folder: TempDir,
        /// The last: the others need it until they end.
        runtime: Runtime,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            self.files.stop();
        }
    }

    impl Place {
        fn new() -> Self {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let runtime = runtime().expect("a runtime");
            let _entered = runtime.enter();
            let hooks = Hooks {
                no_watcher: true,
                ..Hooks::default()
            };
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let sessions = SavedSessions::new(&folders, None).expect("a folder");
            let locked = sessions.create("a", State::default()).expect("a session");
            let (notices, _) = tokio::sync::mpsc::unbounded_channel();
            let current = Arc::new(Current::new(locked, None, None, &hooks, notices));
            let files = Files::new(folders, access, true, Work::new(), hooks);
            files.restore(&current);
            drop(_entered);
            Self {
                files,
                current,
                folder,
                runtime,
            }
        }

        /// Writes a document and opens it.
        fn open(&self, name: &str, text: &str) -> Arc<File> {
            let path = self.folder.path().join(name);
            fs::write(&path, text).expect("a file");
            let _entered = self.runtime.enter();
            let file = self.files.open(Path::new(&path), Some(FileKind::Json));
            file.expect("it opens")
        }

        fn tab(&self) -> Arc<Tab> {
            self.files.hub().add_tab().expect("it runs")
        }

        /// What a tab is told next.
        fn message(&self, tab: &Tab) -> Value {
            let text = self
                .runtime
                .block_on(async { timeout(PATIENCE, tab.next()).await });
            let text = text.expect("no message came").expect("the tab is open");
            serde_json::from_str(&text).expect("a message is JSON")
        }
    }

    fn wait_until(what: &str, is_so: impl Fn() -> bool) {
        let until = std::time::Instant::now() + PATIENCE;
        while !is_so() {
            assert!(std::time::Instant::now() < until, "{what}: not in time");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn stage(id: u32) -> Stage {
        Stage {
            id: StageId(id),
            parent: None,
            name: None,
            text: format!("a == {id}"),
            rest: false,
        }
    }

    fn place_in(file: &File, container: ContainerPath, stages: &[Stage]) -> SessionPlace {
        let stages = stages.iter().cloned().map(|stage| SessionStage {
            id: stage.id,
            parent: stage.parent,
            name: stage.name,
            text: stage.text,
            rest: stage.rest,
            anchor: None,
            fraction: 0.5,
        });
        SessionPlace {
            file: shown_path(file.path()),
            container,
            filter: None,
            query: None,
            anchor: None,
            fraction: 0.0,
            stages: stages.collect(),
            stage: None,
        }
    }

    /// A list of a document. The first step of a member is the place of its record.
    fn orders(text: &str) -> ContainerPath {
        let at = text.find("\"orders\"").expect("the member");
        ContainerPath(vec![PathStep::Key(at.to_string())])
    }

    fn itself() -> ContainerPath {
        ContainerPath(Vec::new())
    }

    #[test]
    fn a_change_to_a_closed_file() {
        let place = Place::new();
        let file = place.open("a.json", "[1]");
        let (tab, other) = (place.tab(), place.tab());
        let (files, work) = (&place.files, place.files.work());
        let call = tab.begin(1, false).expect("there is room");
        let ask = |text: &str| StagesChange {
            file: file.id(),
            container: itself(),
            change: StageChange::Add {
                parent: None,
                text: text.to_owned(),
                rest: false,
            },
        };
        // No thread is free to compile.
        let conditions = &work.conditions;
        let count = u32::try_from(conditions.available_permits()).expect("a few");
        let held = Arc::clone(conditions).try_acquire_many_owned(count);
        let held = held.expect("nobody compiles");
        let result = place.runtime.block_on(async {
            let mut change = std::pin::pin!(change_tree(files, work, &tab, &call, ask("a == 1")));
            tokio::select! {
                biased;
                result = &mut change => panic!("it did not wait: {result:?}"),
                () = std::future::ready(()) => {}
            }
            files.close(file.id()).expect("it is open");
            drop(held);
            timeout(PATIENCE, change).await.expect("not in time")
        });
        let failure = result.expect_err("the file is closed");
        assert_eq!(failure.code, ErrorCode::NotOpen);
        assert_eq!(files.hub().trees.get(file.id(), &itself()), None);
        // Neither an answer nor an event.
        for tab in [&tab, &other] {
            assert_eq!(tab.load().unsent_bytes, 0);
        }
        // One that is closed before is not compiled at all.
        let wrong = change_tree(files, work, &tab, &call, ask("a =="));
        let failure = place.runtime.block_on(wrong).expect_err("it is closed");
        assert_eq!(failure.code, ErrorCode::NotOpen);
    }

    /// The state of a session can be large, so it is asked once for each list at most.
    #[test]
    fn a_known_tree_is_not_looked_for_again() {
        let place = Place::new();
        let text = r#"{"orders":[1],"users":[2]}"#;
        let file = place.open("a.json", text);
        let known = [
            place_in(&file, itself(), &[]),
            place_in(&file, orders(text), &[stage(7)]),
        ];
        let state = |state: &mut State| state.view.places = known.to_vec();
        place.current.locked().change(state);
        let tab = place.tab();
        let get = |id, container: ContainerPath| {
            let call = tab.begin(id, false).expect("there is room");
            let request = StagesGet {
                file: file.id(),
                container,
            };
            let told = tell_tree(&place.files, &tab, &call, &request);
            place.runtime.block_on(told).expect("it is open");
            place.message(&tab)["stages"].take()
        };
        assert_eq!(get(1, itself()), json!([]));
        // With that, the hub has all trees of the file. Whoever still wants the turn waits
        // for ever.
        std::thread::scope(|scope| {
            let _turn = place.current.trees_turn();
            let users = ContainerPath(vec![PathStep::Key("14".to_owned())]);
            let asked = scope.spawn(|| {
                assert_eq!(get(5, users), json!([]));
                [get(2, itself()), get(3, orders(text))]
            });
            wait_until("the answers", || {
                asked.is_finished() || place.current.waits() > 0
            });
            assert_eq!(place.current.waits(), 0);
            let expected = json!([{ "id": 7, "text": "a == 7" }]);
            assert_eq!(asked.join().expect("no panic"), [json!([]), expected]);
        });
        // Then a page saves a tree that is not known here: decision 18 keeps it.
        let users = ContainerPath(vec![PathStep::Key("14".to_owned())]);
        let view = SessionView {
            active: None,
            places: vec![place_in(&file, users.clone(), &[stage(9)])],
        };
        let asked = Asked {
            files: &place.files,
            work: place.files.work(),
            tab: &tab,
            cancel: &Cancel::new(),
            number: place.files.number_of_view(),
        };
        let request = SessionSave {
            session: None,
            view,
        };
        let saved = place.runtime.block_on(keep_view(asked, request));
        saved.expect("it is saved");
        let expected = json!([{ "id": 9, "text": "a == 9" }]);
        assert_eq!(get(4, users), expected);
    }

    /// A save looks at the hub first and changes the state then. In between, the hub must not
    /// take the state of before for all that there is.
    #[test]
    fn a_tree_is_taken_from_the_state_in_turn() {
        let place = Place::new();
        let file = place.open("a.json", "[1]");
        let tab = place.tab();
        std::thread::scope(|scope| {
            let turn = place.current.trees_turn();
            let asked = scope.spawn(|| {
                let call = tab.begin(1, false).expect("there is room");
                let request = StagesGet {
                    file: file.id(),
                    container: itself(),
                };
                let told = tell_tree(&place.files, &tab, &call, &request);
                place.runtime.block_on(told).expect("it is open");
            });
            wait_until("a tab that waits", || {
                asked.is_finished() || place.current.waits() > 0
            });
            let saved = place_in(&file, itself(), &[stage(3)]);
            let state = |state: &mut State| state.view.places = vec![saved];
            place.current.locked().change(state);
            drop(turn);
        });
        let expected = json!([{ "id": 3, "text": "a == 3" }]);
        assert_eq!(place.message(&tab)["stages"], expected);
    }

    /// It is closed while a tab waits for the state.
    #[test]
    fn a_file_that_is_closed_leaves_no_tree() {
        let place = Place::new();
        let file = place.open("a.json", "[1]");
        let saved = place_in(&file, itself(), &[stage(3)]);
        let state = |state: &mut State| state.view.places = vec![saved];
        place.current.locked().change(state);
        let tab = place.tab();
        std::thread::scope(|scope| {
            let turn = place.current.trees_turn();
            let asked = scope.spawn(|| {
                let call = tab.begin(1, false).expect("there is room");
                let request = StagesGet {
                    file: file.id(),
                    container: itself(),
                };
                place
                    .runtime
                    .block_on(tell_tree(&place.files, &tab, &call, &request))
            });
            wait_until("a tab that waits", || {
                asked.is_finished() || place.current.waits() > 0
            });
            place
                .files
                .hub()
                .remove_file(file.id())
                .expect("it is open");
            drop(turn);
            let failure = asked.join().expect("no panic").expect_err("it is closed");
            assert_eq!(failure.code, ErrorCode::NotOpen);
        });
        assert_eq!(place.files.hub().trees.get(file.id(), &itself()), None);
        assert_eq!(tab.load().unsent_bytes, 0);
    }

    /// The add of a page that is behind: its list has moved while the filter was compiled.
    #[test]
    fn a_reload_during_a_change() {
        let place = Place::new();
        let old = r#"{"orders":[1,2]}"#;
        let new = r#"{"more":true,"orders":[1,2]}"#;
        let file = place.open("a.json", old);
        let tab = place.tab();
        let (files, work) = (&place.files, place.files.work());
        let request = |id: u64, container: ContainerPath| {
            let call = tab.begin(id, false).expect("there is room");
            let request = StagesChange {
                file: file.id(),
                container,
                change: StageChange::Add {
                    parent: None,
                    text: "a == 1".to_owned(),
                    rest: false,
                },
            };
            (call, request)
        };
        // The way to the list was looked at in the file of before, and the hub has another.
        let (call, asked) = request(1, orders(old));
        fs::write(file.path(), new).expect("a file");
        {
            let _entered = place.runtime.enter();
            files.reload(file.id(), None).expect("it is read again");
        }
        let done = change_in(files, &tab, &call, &file, &asked);
        assert_eq!(done.map_err(|failure| failure.code), Ok(false));
        let changed = change_tree(files, work, &tab, &call, asked);
        let failure = place.runtime.block_on(changed).expect_err("it has moved");
        assert_eq!(failure.code, ErrorCode::ContainerGone);
        assert_eq!(files.hub().trees.lists_of(file.id()), 0);
        // As for a view: the document has to be read so far.
        let now = files.get(file.id()).expect("it is open");
        wait_until("the list", || {
            now.track(&orders(new), &Cancel::new()).is_ok()
        });
        let (call, asked) = request(2, orders(new));
        let changed = change_tree(files, work, &tab, &call, asked);
        place.runtime.block_on(changed).expect("it is there");
        assert_eq!(files.hub().trees.lists_of(file.id()), 1);
    }

    /// Answers of a tab that reads nothing wait as those of windows do.
    #[test]
    fn a_tab_that_reads_nothing_gets_no_more_trees() {
        let place = Place::new();
        let file = place.open("a.json", "[1]");
        let (files, work) = (&place.files, place.files.work());
        let large = Stage {
            text: "a".repeat(1 << 20),
            ..stage(1)
        };
        files.hub().trees.put(file.id(), &itself(), vec![large]);
        let get = |tab: &Tab, id| {
            let call = tab.begin(id, false).expect("there is room");
            let request = StagesGet {
                file: file.id(),
                container: itself(),
            };
            let told = tell_tree(files, tab, &call, &request);
            place
                .runtime
                .block_on(async { told.now_or_never() })
                .is_some()
        };
        let tab = place.tab();
        let answered = (1..=30).filter(|&id| get(&tab, id)).count();
        assert_eq!(answered, 8);

        let call = tab.begin(31, false).expect("there is room");
        let request = StagesChange {
            file: file.id(),
            container: itself(),
            change: StageChange::Rename {
                stage: StageId(1),
                name: None,
            },
        };
        let changed = change_tree(files, work, &tab, &call, request);
        let changed = place.runtime.block_on(async { changed.now_or_never() });
        assert_eq!(changed, None);
        let request = StagesText { within: Vec::new() };
        let told = tell_copy(work, &tab, &call, request);
        place.runtime.block_on(async {
            let mut told = std::pin::pin!(told);
            assert_eq!(told.as_mut().now_or_never(), None);
            assert_eq!(work.busy(), 0, "a copy is being made");
        });
        // A tab that reads gets them.
        assert!(get(&place.tab(), 1));
    }

    /// Compiling a long text needs much memory, also when it is refused after that.
    #[test]
    fn a_copy_that_is_too_long_is_not_compiled() {
        let longest = "a".repeat(FILTER_MAX_BYTES);
        assert!(is_one_filter(&longest, |text| text == longest));
        assert!(!is_one_filter(&longest, |_| false));
        let longer = format!("{longest}a");
        assert!(!is_one_filter(&longer, |_| panic!("it is compiled")));
    }

    /// The tab has sent the lists of before, and the state gets those of now.
    #[test]
    fn a_reload_during_a_save() {
        let old = r#"{"orders":[1,2]}"#;
        let new = r#"{"more":true,"orders":[1,2]}"#;
        // Whether a page has asked for the tree, and whether the file is read as the other
        // kind.
        for (is_asked, is_other_kind) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            let shown = format!("{is_asked} {is_other_kind}");
            let place = Place::new();
            let (files, current) = (&place.files, &place.current);
            let file = place.open("a.json", old);
            let tab = place.tab();
            let places = vec![
                place_in(&file, itself(), &[stage(1)]),
                place_in(&file, orders(old), &[stage(1), stage(2)]),
            ];
            let save = || {
                let asked = Asked {
                    files,
                    work: files.work(),
                    tab: &tab,
                    cancel: &Cancel::new(),
                    number: files.number_of_view(),
                };
                let view = SessionView {
                    active: None,
                    places: places.clone(),
                };
                let request = SessionSave {
                    session: None,
                    view,
                };
                place.runtime.block_on(keep_view(asked, request))
            };
            wait_until("the names", || {
                file.names_of(&orders(old), &Cancel::new()).is_some()
            });
            save().expect("it is saved");
            if is_asked {
                let call = tab.begin(1, false).expect("there is room");
                let request = StagesGet {
                    file: file.id(),
                    container: itself(),
                };
                let told = tell_tree(files, &tab, &call, &request);
                place.runtime.block_on(told).expect("it is open");
            }

            let gate = Gate::new();
            current.hold_at(Gates {
                save: Some(gate.clone()),
                ..Gates::default()
            });
            fs::write(file.path(), new).expect("a file");
            std::thread::scope(|scope| {
                let _open = OpenAtEnd(gate.clone());
                let save = scope.spawn(save);
                wait_until("the save at the names", || gate.waiting() == 1);
                let _entered = place.runtime.enter();
                let kind = is_other_kind.then_some(FileKind::Jsonl);
                files.reload(file.id(), kind).expect("it is read again");
                gate.open();
                save.join().expect("no panic").expect("it is saved");
            });
            let expected = if is_other_kind {
                Vec::new()
            } else {
                vec![
                    (itself(), vec![stage(1)]),
                    (orders(new), vec![stage(1), stage(2)]),
                ]
            };
            let shown_at = shown_path(file.path());
            assert_eq!(current.trees_of(&shown_at), expected, "{shown}");
            let hub = files.hub();
            for list in [itself(), orders(old), orders(new)] {
                let tree = expected.iter().find(|(at, _)| *at == list);
                let tree = tree.map_or(&[][..], |(_, tree)| tree);
                assert_eq!(
                    hub.trees.get(file.id(), &list),
                    Some(tree),
                    "{shown} {list:?}"
                );
            }
        }
    }
}
