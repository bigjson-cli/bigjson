//! `stages.*`: the trees of stages (design spec, section 8b).
//!
//! A tree is changed under the lock of the hub, and the answer and the event are put in line
//! under the same one: so all tabs see the changes in one order.

use bigjson_core::cond::{self, ChainError, Link, joined_text};

use super::chain::Chain;
use super::requests::Context;
use super::tab::{Call, Event, Tab};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::files::{Files, Hub};
use crate::prefs::FILTER_MAX_BYTES;
use crate::protocol::{
    ContainerPath, ErrorCode, FileId, ServerEvent, StageChange, StageFilter, StagesAnswer,
    StagesChange, StagesGet, StagesText, StagesTextAnswer, StagesUpdated,
};
use crate::server::work::Work;
use crate::stages::filter_of;

/// `stages.get`.
pub(super) async fn get(context: &Context, request: StagesGet) -> Result<(), Failure> {
    tell_tree(&context.app.files, &context.tab, &context.call, &request)
}

fn tell_tree(files: &Files, tab: &Tab, call: &Call, request: &StagesGet) -> Result<(), Failure> {
    let StagesGet { file, container } = request;
    with_tree(files, *file, container, |hub| {
        let stages = hub.trees.get(*file, container).unwrap_or_default().to_vec();
        let stage = None;
        tab.answer(call, &StagesAnswer { stage, stages });
        Ok(())
    })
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
    let StagesChange {
        file,
        container,
        change,
    } = request;
    if let StageChange::Add { text, .. } | StageChange::Edit { text, .. } = &change {
        // Nothing is compiled for a file that is closed.
        files.get(file)?;
        filter_of(text)?;
        // As it was sent, so that the place of an error is right. Only to look at it: many
        // stages are never shown.
        drop(work.compile(text.clone()).await?);
    }
    with_tree(files, file, &container, |hub| {
        let changed = hub.trees.change(file, &container, change)?;
        let stages = hub.trees.get(file, &container).unwrap_or_default().to_vec();
        let answer = StagesAnswer {
            stage: changed.stage,
            stages,
        };
        tab.answer(call, &answer);
        if changed.is_changed {
            let event = Event::new(ServerEvent::StagesUpdated(StagesUpdated {
                file,
                container: container.clone(),
                stages: answer.stages,
            }));
            hub.tell_all_but(&event, &[tab.id]);
        }
        Ok(())
    })
}

/// Runs `then` under the lock of the hub, which knows the tree of the container by then: that
/// of the open session if nobody has asked before.
///
/// # Errors
///
/// `not_open`, and those of `then`.
fn with_tree(
    files: &Files,
    file: FileId,
    container: &ContainerPath,
    then: impl FnOnce(&mut Hub) -> Result<(), Failure>,
) -> Result<(), Failure> {
    {
        let mut hub = files.hub();
        hub.file(file)?;
        // Once known, a tree stays known as long as the file is open.
        if hub.trees.get(file, container).is_some() {
            return then(&mut hub);
        }
    }
    let session = files.current();
    // Until the hub has them: a file that is read again in between would have its lists at
    // other paths.
    let _turn = session.as_ref().map(|session| session.trees_turn());
    // The state can be large: not under the hub.
    let known = match &session {
        Some(session) => session.trees_of(&shown_path(files.get(file)?.path())),
        None => Vec::new(),
    };
    let mut hub = files.hub();
    hub.file(file)?;
    // All of the file: the state is not copied for each of its lists.
    for (list, tree) in known {
        hub.trees.begin(file, &list, tree);
    }
    hub.trees.begin(file, container, Vec::new());
    then(&mut hub)
}

/// `stages.text`.
pub(super) async fn text(context: &Context, request: StagesText) -> Result<(), Failure> {
    // Writing the text needs the stack of those threads, too.
    let text = context.app.work.read(|| copy_of(request.within)).await??;
    context.answer(&StagesTextAnswer { text });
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
    // The text can be many times as long as the chain, and compiling it needs hundreds of
    // bytes of memory for each of its own.
    if text.len() > FILTER_MAX_BYTES || cond::compile(&text).is_err() {
        let message = "This chain is too long for one filter";
        return Err(Failure::new(ErrorCode::Filter, message));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use bigjson_core::cancel::Cancel;
    use serde_json::{Value, json};
    use tempfile::TempDir;
    use tokio::runtime::Runtime;
    use tokio::time::timeout;

    use super::*;
    use crate::browse::Access;
    use crate::files::File;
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
            tell_tree(&place.files, &tab, &call, &request).expect("it is open");
            place.message(&tab)["stages"].take()
        };
        assert_eq!(get(1, itself()), json!([]));
        // With that, the hub has all trees of the file. Whoever still wants the turn waits
        // for ever.
        std::thread::scope(|scope| {
            let _turn = place.current.trees_turn();
            let asked = scope.spawn(|| [get(2, itself()), get(3, orders(text))]);
            wait_until("the answers", || {
                asked.is_finished() || place.current.waits() > 0
            });
            assert_eq!(place.current.waits(), 0);
            let expected = json!([{ "id": 7, "text": "a == 7" }]);
            assert_eq!(asked.join().expect("no panic"), [json!([]), expected]);
        });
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
                tell_tree(&place.files, &tab, &call, &request).expect("it is open");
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
                tell_tree(files, &tab, &call, &request).expect("it is open");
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
