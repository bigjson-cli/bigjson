//! `stages.*`: the trees of stages (design spec, section 8b).
//!
//! A tree is changed under the lock of the hub, and the answer and the event are put in line
//! under the same one: so all tabs see the changes in one order.

use std::collections::HashMap;
use std::sync::{Arc, MutexGuard};

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{self, ChainError, Link, joined_text};
use bigjson_text::stages;

use super::chain::Chain;
use super::message::bad_request;
use super::requests::Context;
use super::tab::{Call, Event, Kind, Tab};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::files::{File, Files, Hub};
use crate::prefs::FILTER_MAX_BYTES;
use crate::protocol::{
    ContainerPath, ErrorCode, ServerEvent, SessionView, Stage, StageChange, StageFilter,
    StagesAnswer, StagesChange, StagesGet, StagesText, StagesTextAnswer, StagesUpdated,
};
use crate::server::work::{Work, internal};
use crate::stages::{TREES_MAX, filter_of, make_sound};

/// How often a request looks again because the file was read again, or another session was
/// opened, while it was at work. Nobody does that so often, and a fault must not go on for
/// ever.
const TRIES_MAX: usize = 10;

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
    for _ in 0..TRIES_MAX {
        let of = files.get(*file)?;
        read_state(files, std::slice::from_ref(&of));
        look_for_lists(files, files.work(), &call.cancel, &of, Some(container)).await?;
        if let Some(hub) = hub_of(files, &of)? {
            let stages = hub.trees.get(*file, container).unwrap_or_default().to_vec();
            let stage = None;
            tab.answer(call, &StagesAnswer { stage, stages });
            return Ok(());
        }
    }
    Err(internal())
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
    for _ in 0..TRIES_MAX {
        let file = files.get(request.file)?;
        read_state(files, std::slice::from_ref(&file));
        // Stages that are there can always be deleted.
        let there = if matches!(request.change, StageChange::Delete { .. }) {
            Ok(())
        } else {
            is_there(files, work, call, &file, &request.container).await
        };
        // What the file of before says is of no use when it was read again meanwhile.
        let is_same = Arc::ptr_eq(&file, &files.get(request.file)?);
        if is_same {
            there?;
            if change_in(files, tab, call, &file, &request)? {
                return Ok(());
            }
        }
    }
    Err(internal())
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
        && failure.code() == ErrorCode::Changed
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
    let Some(mut hub) = hub_of(files, file)? else {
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

/// Locks the hub, which knows the trees of this file by then. `None`: the file was read
/// again, or another session is open, whose state was not read.
///
/// # Errors
///
/// `not_open`.
fn hub_of<'a>(files: &'a Files, file: &Arc<File>) -> Result<Option<MutexGuard<'a, Hub>>, Failure> {
    let hub = files.hub();
    let is_same = Arc::ptr_eq(&hub.file(file.id())?, file);
    let is_read = files.current().is_none() || hub.trees.is_state_read(file.id());
    Ok((is_same && is_read).then_some(hub))
}

/// Gives the hub all trees that the state of the open session has for these files. The state
/// is read once for a file: from then on the hub knows better.
fn read_state(files: &Files, wanted: &[Arc<File>]) {
    let Some(session) = files.current() else {
        return;
    };
    let is_unread = {
        let hub = files.hub();
        let mut wanted = wanted.iter();
        wanted.any(|file| !hub.trees.is_state_read(file.id()))
    };
    if !is_unread {
        return;
    }
    // Until the hub has them: a file that is read again in between would have its lists at
    // other paths, and a save could bring others.
    let _turn = session.trees_turn();
    // The state can be large: not under the hub.
    let mut trees: HashMap<String, Vec<_>> = HashMap::new();
    for place in session.open_session().view.places {
        if !place.stages.is_empty() {
            let stages = place.stages.into_iter().map(Stage::from).collect();
            let of_file = trees.entry(place.file).or_default();
            of_file.push((place.container, stages));
        }
    }
    let mut hub = files.hub();
    if !files.current().is_some_and(|it| Arc::ptr_eq(&it, &session)) {
        return;
    }
    for file in wanted {
        let id = file.id();
        // One that was closed or read again meanwhile is another one.
        let is_same = hub.file(id).is_ok_and(|now| Arc::ptr_eq(&now, file));
        if !is_same || hub.trees.is_state_read(id) {
            continue;
        }
        for (list, tree) in trees.remove(&shown_path(file.path())).unwrap_or_default() {
            hub.trees.begin(id, &list, tree);
        }
        hub.trees.state_is_read(id);
    }
}

/// Looks for the lists of trees that came from a state, or for one of them, and takes out
/// the trees of those that the file does not have. As long as the index runs, nobody can say
/// that a list is not there: until then they stay.
async fn look_for_lists(
    files: &Files,
    work: &Work,
    cancel: &Cancel,
    file: &Arc<File>,
    only: Option<&ContainerPath>,
) -> Result<(), Failure> {
    let itself = file.track(&ContainerPath(Vec::new()), cancel)?;
    if !itself.job().container().progress().done {
        return Ok(());
    }
    let mut lists = files.hub().trees.unproven(file.id());
    lists.retain(|list| only.is_none_or(|only| only == list));
    if lists.is_empty() {
        return Ok(());
    }
    let (of, cancel) = (Arc::clone(file), cancel.clone());
    let look = move || -> Vec<_> {
        let lists = lists.into_iter().filter_map(|list| {
            let is_there = match of.track(&list, &cancel) {
                Ok(_) => true,
                Err(failure) if failure.code() == ErrorCode::ContainerGone => false,
                // It cannot be read now.
                Err(_) => return None,
            };
            Some((list, is_there))
        });
        lists.collect()
    };
    let looked = work.run(&work.records, look).await?;
    let mut hub = files.hub();
    if hub.file(file.id()).is_ok_and(|now| Arc::ptr_eq(&now, file)) {
        for (list, is_there) in looked {
            hub.trees.prove(file.id(), &list, is_there);
        }
    }
    Ok(())
}

/// Before a `session.save`: the hub gets the trees of the state, without those of lists that
/// are not there, and those that only this tab knows, when the file has their lists. From
/// then on it knows all trees of these files, and what else the message says of stages does
/// not count.
pub(super) async fn before_save(
    files: &Files,
    work: &Work,
    cancel: &Cancel,
    open: &HashMap<String, Arc<File>>,
    view: &SessionView,
) {
    let all: Vec<_> = open.values().cloned().collect();
    read_state(files, &all);
    for file in &all {
        // Without it, the trees stay as they are.
        let _ = look_for_lists(files, work, cancel, file, None).await;
    }
    // Hardly ever one: a page has its trees from here.
    let new: Vec<_> = {
        let hub = files.hub();
        let places = view.places.iter().filter(|place| !place.stages.is_empty());
        let places = places.filter_map(|place| Some((open.get(&place.file)?, place)));
        let new = places.filter(|(file, place)| hub.trees.is_new(file.id(), &place.container));
        let new = new.map(|(file, place)| (Arc::clone(file), place.clone()));
        new.take(TREES_MAX).collect()
    };
    if new.is_empty() {
        return;
    }
    let cancel = cancel.clone();
    let look = move || -> Vec<_> {
        let there = new.into_iter().filter_map(|(file, mut place)| {
            file.track(&place.container, &cancel).ok()?;
            make_sound(&mut place);
            let stages: Vec<_> = place.stages.into_iter().map(Stage::from).collect();
            (!stages.is_empty()).then_some((file, place.container, stages))
        });
        there.collect()
    };
    let there = work.run(&work.records, look).await.unwrap_or_default();
    let mut hub = files.hub();
    for (file, list, stages) in there {
        if hub
            .file(file.id())
            .is_ok_and(|now| Arc::ptr_eq(&now, &file))
        {
            hub.trees.take(file.id(), &list, stages);
        }
    }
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
    if within.iter().any(|link| link.search) {
        // not a text: no page of ours asks for it
        return Err(bad_request("a search is no filter"));
    }
    // The limits of a chain are those of a view.
    if Chain::of(String::new(), within.clone())?.is_none() {
        filter_of("")?;
    }
    let links = within.iter().map(|link| Link {
        text: &link.text,
        is_rest: link.rest,
        is_search: false,
        search_in: None,
    });
    let links: Vec<_> = links.collect();
    let text = joined_text(&links)
        .map_err(|ChainError { link, error }| Failure::from(error).with_link(Some(link as u64)))?;
    if !is_one_filter(&text, |text| cond::compile(text).is_ok()) {
        let message = stages::TOO_LONG_FOR_ONE_FILTER.clone();
        return Err(Failure::said(ErrorCode::Filter, message));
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

    use futures_util::FutureExt;
    use serde_json::{Value, json};
    use tempfile::TempDir;
    use tokio::runtime::Runtime;
    use tokio::time::timeout;

    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::protocol::{FileKind, PathStep, SessionPlace, SessionSave, SessionStage, StageId};
    use crate::saved_sessions::{SavedSessions, State};
    use crate::server::testing::{Gate, Hooks, runtime};
    use crate::session::saved::{Asked, Current, Gates, keep_view};
    use crate::session::tab::Stops;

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
        sessions: SavedSessions,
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
            let access = Access::new(&folders);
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
                sessions,
                folder,
                runtime,
            }
        }

        /// The state of the session has these places from now on.
        fn has_places(&self, places: &[SessionPlace]) {
            let state = |state: &mut State| state.view.places = places.to_vec();
            self.current.locked().change(state);
        }

        /// Begins some work and does something else as soon as that waits for a thread that
        /// looks for lists. Then the work goes on to its end.
        fn while_it_looks<T>(&self, work: impl Future<Output = T>, meanwhile: impl FnOnce()) -> T {
            let records = &self.files.work().records;
            let count = u32::try_from(records.available_permits()).expect("a few");
            let held = Arc::clone(records).try_acquire_many_owned(count);
            let held = held.expect("nobody looks");
            let mut work = std::pin::pin!(work);
            self.runtime.block_on(async {
                let is_ended = work.as_mut().now_or_never().is_some();
                assert!(!is_ended, "it looked for nothing");
            });
            {
                let _entered = self.runtime.enter();
                meanwhile();
            }
            drop(held);
            self.runtime
                .block_on(async { timeout(PATIENCE, work).await.expect("not in time") })
        }

        /// The tree of a list as the hub has it. `None`: nobody knows one.
        fn tree_of(&self, file: &File, list: &ContainerPath) -> Option<Vec<Stage>> {
            let hub = self.files.hub();
            hub.trees.get(file.id(), list).map(<[_]>::to_vec)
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
            search: None,
            search_in: None,
            file: shown_path(file.path()),
            container,
            filter: None,
            query: None,
            anchor: None,
            fraction: 0.0,
            stages: stages.collect(),
            stage: None,
            check: None,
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

    /// Waits until a file is read to its end, so that it is known which lists it has.
    fn wait_for_the_index(file: &File) {
        let itself = file.track(&itself(), &Cancel::new()).expect("it is open");
        wait_until("the index", || itself.job().container().progress().done);
    }

    #[test]
    fn a_change_to_a_closed_file() {
        let place = Place::new();
        let file = place.open("a.json", "[1]");
        let (tab, other) = (place.tab(), place.tab());
        let (files, work) = (&place.files, place.files.work());
        let call = tab.begin(1, Stops::Never).expect("there is room");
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
        assert_eq!(failure.code(), ErrorCode::NotOpen);
        assert_eq!(files.hub().trees.get(file.id(), &itself()), None);
        // Neither an answer nor an event.
        for tab in [&tab, &other] {
            assert_eq!(tab.load().unsent_bytes, 0);
        }
        // One that is closed before is not compiled at all.
        let wrong = change_tree(files, work, &tab, &call, ask("a =="));
        let failure = place.runtime.block_on(wrong).expect_err("it is closed");
        assert_eq!(failure.code(), ErrorCode::NotOpen);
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
            let call = tab.begin(id, Stops::Never).expect("there is room");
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
        // Then a page saves a tree that nobody knows. It is taken when the file has the list,
        // and that is known when the document is read so far.
        let users = ContainerPath(vec![PathStep::Key("14".to_owned())]);
        wait_until("the list", || file.track(&users, &Cancel::new()).is_ok());
        let view = SessionView {
            chosen: Vec::new(),
            wanted: None,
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
                let call = tab.begin(1, Stops::Never).expect("there is room");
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

    /// Another session can have come since the state was read, and the file can be another
    /// one: with a session and without, one comparison holds for both.
    #[test]
    fn the_hub_is_asked_only_when_it_knows() {
        let place = Place::new();
        let file = place.open("a.json", "[1]");
        let files = &place.files;
        assert!(hub_of(files, &file).expect("it is open").is_none());
        read_state(files, std::slice::from_ref(&file));
        assert!(hub_of(files, &file).expect("it is open").is_some());
        let new = {
            let _entered = place.runtime.enter();
            files.reload(file.id(), None).expect("it is read again")
        };
        assert!(hub_of(files, &file).expect("it is open").is_none());
        assert!(hub_of(files, &new).expect("it is open").is_some());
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
                let call = tab.begin(1, Stops::Never).expect("there is room");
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
            assert_eq!(failure.code(), ErrorCode::NotOpen);
        });
        assert_eq!(place.files.hub().trees.get(file.id(), &itself()), None);
        assert_eq!(tab.load().unsent_bytes, 0);
    }

    /// Only "there is no such list" takes a tree away.
    #[test]
    fn a_list_that_cannot_be_read_now_keeps_its_tree() {
        let place = Place::new();
        let text = r#"{"orders":[1,2]}"#;
        let file = place.open("a.json", text);
        wait_for_the_index(&file);
        let list = orders(text);
        place.has_places(&[place_in(&file, list.clone(), &[stage(3)])]);
        let files = &place.files;
        read_state(files, std::slice::from_ref(&file));
        let look = |cancel: &Cancel| {
            let looked = look_for_lists(files, files.work(), cancel, &file, None);
            place.runtime.block_on(looked).expect("the file is open");
            files.hub().trees.unproven(file.id())
        };
        let stopped = Cancel::new();
        stopped.cancel();
        // Nothing was found out, so it is looked for again.
        assert_eq!(look(&stopped), std::slice::from_ref(&list));
        assert_eq!(place.tree_of(&file, &list), Some(vec![stage(3)]));
        assert_eq!(look(&Cancel::new()), []);
        assert_eq!(place.tree_of(&file, &list), Some(vec![stage(3)]));
    }

    /// The file of before had no such list, and the one of now has stages in it.
    #[test]
    fn a_look_at_the_file_of_before_says_nothing() {
        let place = Place::new();
        let new = r#"{"more":true,"orders":[1,2]}"#;
        let file = place.open("a.json", r#"{"orders":[1,2]}"#);
        wait_for_the_index(&file);
        let list = orders(new);
        place.has_places(&[place_in(&file, list.clone(), &[stage(3)])]);
        let files = &place.files;
        read_state(files, std::slice::from_ref(&file));
        let cancel = Cancel::new();
        let look = look_for_lists(files, files.work(), &cancel, &file, None);
        let looked = place.while_it_looks(look, || {
            fs::write(file.path(), new).expect("a file");
            files.reload(file.id(), None).expect("it is read again");
            files.hub().trees.put(file.id(), &list, vec![stage(5)]);
        });
        looked.expect("the trees are looked at");
        assert_eq!(place.tree_of(&file, &list), Some(vec![stage(5)]));
    }

    /// Saves places that only a tab knows.
    async fn save_from(place: &Place, file: &Arc<File>, places: &[SessionPlace]) {
        let open = HashMap::from([(shown_path(file.path()), Arc::clone(file))]);
        let view = SessionView {
            chosen: Vec::new(),
            wanted: None,
            active: None,
            places: places.to_vec(),
        };
        let work = place.files.work();
        before_save(&place.files, work, &Cancel::new(), &open, &view).await;
    }

    #[test]
    fn a_tree_of_a_tab_is_not_taken_for_a_closed_file() {
        let place = Place::new();
        let file = place.open("a.json", "[1]");
        let places = [place_in(&file, itself(), &[stage(3)])];
        place.while_it_looks(save_from(&place, &file, &places), || {
            place.files.close(file.id()).expect("it is open");
        });
        assert_eq!(place.tree_of(&file, &itself()), None);
        assert_eq!(place.files.hub().trees.lists_of(file.id()), 0);
    }

    /// The hub holds that no parent stands behind its children, whoever sends a tree.
    #[test]
    fn a_tree_of_a_tab_is_made_sound() {
        let place = Place::new();
        let file = place.open("a.json", "[1]");
        let below = |parent: u32, id| Stage {
            parent: Some(StageId(parent)),
            ..stage(id)
        };
        let blank = Stage {
            text: " ".to_owned(),
            ..stage(6)
        };
        let strange = [
            below(2, 1),
            stage(2),
            stage(2),
            below(2, 4),
            blank,
            stage(0),
        ];
        let places = [place_in(&file, itself(), &strange)];
        let saved = save_from(&place, &file, &places);
        place.runtime.block_on(saved);
        let sound = vec![stage(2), below(2, 4)];
        assert_eq!(place.tree_of(&file, &itself()), Some(sound));
    }

    /// `Save as session…` keeps the files open: they belong to another session then.
    #[test]
    fn a_state_of_another_session_is_not_taken() {
        let place = Place::new();
        let file = place.open("a.json", "[1]");
        place.has_places(&[place_in(&file, itself(), &[stage(3)])]);
        let next = place.sessions.create("b", State::default());
        let (notices, _) = tokio::sync::mpsc::unbounded_channel();
        let next = next.expect("a session");
        let next = Arc::new(Current::new(next, None, None, &Hooks::default(), notices));
        std::thread::scope(|scope| {
            let turn = place.current.trees_turn();
            let read = scope.spawn(|| read_state(&place.files, std::slice::from_ref(&file)));
            wait_until("somebody who waits", || {
                read.is_finished() || place.current.waits() > 0
            });
            let _entered = place.runtime.enter();
            place.files.restore(&next);
            drop(turn);
            read.join().expect("no panic");
        });
        let is_new = place
            .files
            .current()
            .is_some_and(|it| Arc::ptr_eq(&it, &next));
        assert!(is_new, "the other session is not open");
        assert_eq!(place.tree_of(&file, &itself()), None);
        assert!(!place.files.hub().trees.is_state_read(file.id()));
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
            let call = tab.begin(id, Stops::Never).expect("there is room");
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
        assert_eq!(done.map_err(|failure| failure.code()), Ok(false));
        let changed = change_tree(files, work, &tab, &call, asked);
        let failure = place.runtime.block_on(changed).expect_err("it has moved");
        assert_eq!(failure.code(), ErrorCode::ContainerGone);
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
            let call = tab.begin(id, Stops::Never).expect("there is room");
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

        let call = tab.begin(31, Stops::Never).expect("there is room");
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
        // Not `busy`, which also counts the thread that indexes the file.
        let readers = work.conditions.available_permits();
        let told = tell_copy(work, &tab, &call, request);
        place.runtime.block_on(async {
            let mut told = std::pin::pin!(told);
            assert_eq!(told.as_mut().now_or_never(), None);
            let left = work.conditions.available_permits();
            assert_eq!(left, readers, "a copy is being made");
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
                    chosen: Vec::new(),
                    wanted: None,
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
                let call = tab.begin(1, Stops::Never).expect("there is room");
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
