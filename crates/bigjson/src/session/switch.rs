//! The named sessions, as a page manages them: the list, switching, making, renaming,
//! duplicating and deleting (design spec, sections 12 and 14a).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_text::sessions;

use super::requests::{Context, prefs};
use super::saved::Current;
use super::tab::{Kind, Tab};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::files::indexes::field_bytes_in;
use crate::files::{Files, Histories, Loss, NotLeft, lock};
use crate::pipe::Notices;
use crate::prefs::starred as marked;
use crate::protocol::{
    Empty, ErrorCode, OpenSession, SessionCreate, SessionDelete, SessionDuplicate,
    SessionDuplicateAnswer, SessionFiles, SessionId, SessionInfo, SessionList, SessionListAnswer,
    SessionOpen, SessionOpenAnswer, SessionRename, SessionState,
};
use crate::saved_sessions::{Entry, Locked, SavedSessions, State, checked_name, is_folder_name};
use crate::server::App;
use crate::server::testing::Hooks;

/// How long a session that was let go may still be held by a request that has not
/// noticed it, before another request for it fails.
const LET_GO_MAX: Duration = Duration::from_secs(5);

/// The sessions of the folder that this run uses.
pub(crate) struct Sessions {
    saved: SavedSessions,
    /// Whether the folder was given with `--session-dir`.
    is_given: bool,
    notices: Notices,
    /// Held by a request that changes which session is open, or which of its files are.
    pub turn: tokio::sync::Mutex<()>,
    /// Those that were opened here.
    opened: Mutex<Vec<Weak<Locked>>>,
    /// The last question of each tab.
    asked: Mutex<Vec<(Weak<Tab>, Loss)>>,
    let_go_max: Duration,
}

impl Sessions {
    pub fn new(saved: SavedSessions, is_given: bool, notices: Notices, hooks: &Hooks) -> Self {
        Self {
            saved,
            is_given,
            notices,
            turn: tokio::sync::Mutex::default(),
            opened: Mutex::default(),
            asked: Mutex::default(),
            let_go_max: hooks.let_go_max.unwrap_or(LET_GO_MAX),
        }
    }

    /// The folder that holds them.
    pub fn folder(&self) -> &Path {
        self.saved.folder()
    }

    /// What the server knows of a session that is open now.
    pub fn current(&self, locked: Locked, hooks: &Hooks) -> Arc<Current> {
        let given: Option<PathBuf> = self.is_given.then(|| self.saved.folder().to_owned());
        let project = self.saved.project().map(ToOwned::to_owned);
        let current = Current::new(locked, given, project, hooks, self.notices.clone());
        let mut opened = lock(&self.opened);
        opened.retain(|locked| locked.strong_count() > 0);
        opened.push(Arc::downgrade(current.locked()));
        Arc::new(current)
    }

    /// What a request of this tab says yes to. `force` answers the question that the tab was
    /// asked last, and no other.
    fn yes_of(&self, tab: &Arc<Tab>, force: bool) -> Loss {
        let asked = lock(&self.asked);
        let asked = asked.iter().find(|(of, _)| is_tab(of, tab));
        let asked = asked.filter(|_| force).map(|(_, loss)| loss.clone());
        asked.unwrap_or_else(|| Loss::from(force))
    }

    /// Notes what the tab is asked now. A yes to it is used up by the switch: what was asked is
    /// about the files that were open before.
    fn note_question(&self, tab: &Arc<Tab>, question: Loss) {
        let mut asked = lock(&self.asked);
        asked.retain(|(of, _)| of.strong_count() > 0 && !is_tab(of, tab));
        asked.push((Arc::downgrade(tab), question));
    }

    /// Whether the session was open here, and somebody still holds it.
    fn is_being_let_go(&self, id: &SessionId, files: &Files) -> bool {
        let is_this = |locked: &Weak<Locked>| locked.upgrade().is_some_and(|it| it.id() == id);
        let is_held = lock(&self.opened).iter().any(is_this);
        is_held && !is_open(id, files)
    }

    /// Asks something about a session, and again as long as it is only on its way out
    /// here. Blocks.
    ///
    /// # Errors
    ///
    /// Those of the question. `read_failed`: it was held here for too long.
    fn ask<T>(
        &self,
        id: &SessionId,
        files: &Files,
        question: impl Fn(&SavedSessions) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let until = Instant::now() + self.let_go_max;
        loop {
            // Before the question: it can be gone just after it.
            let is_on_its_way = self.is_being_let_go(id, files);
            match question(&self.saved) {
                Err(failure)
                    if matches!(failure.code(), ErrorCode::Busy | ErrorCode::SessionBusy)
                        && is_on_its_way =>
                {
                    if Instant::now() >= until {
                        return Err(still_held());
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                answer => return answer,
            }
        }
    }

    /// All sessions, those that are open here with the right word.
    pub fn list(&self, files: &Files) -> Result<Vec<Entry>, Failure> {
        let mut entries = self.saved.list()?;
        for entry in &mut entries {
            let SessionInfo { id, state, .. } = &mut entry.info;
            // The files of the others are closed already, or not open yet.
            if *state == SessionState::Open && !is_open(id, files) {
                *state = SessionState::Free;
            }
        }
        Ok(entries)
    }

    /// Whether a session could be opened, when the user has to be asked about something
    /// else first.
    fn look_at(&self, id: &SessionId, files: &Files) -> Result<(), Failure> {
        let entries = self.list(files)?;
        let entry = entries.iter().find(|entry| entry.info.id == *id);
        match entry.map(|entry| entry.info.state) {
            Some(SessionState::Free | SessionState::Open) => Ok(()),
            // It says why.
            Some(SessionState::Elsewhere | SessionState::Damaged) | None => {
                self.saved.open(id).map(drop)
            }
        }
    }

    /// Deletes a session that was made just now, and could not be opened. Why that is so is
    /// what the user has to hear, and not what goes wrong here.
    fn unmake(&self, id: &SessionId) {
        if let Err(failure) = self.saved.delete(id) {
            tracing::warn!("Something is left of a new session: {failure}");
        }
    }

    /// # Errors
    ///
    /// `exists`.
    fn check_free(&self, name: &str) -> Result<(), Failure> {
        match self.saved.find(name)? {
            None => Ok(()),
            Some(_) => Err(Failure::said(ErrorCode::Exists, sessions::name_taken(name))),
        }
    }
}

fn is_tab(weak: &Weak<Tab>, tab: &Arc<Tab>) -> bool {
    std::ptr::eq(weak.as_ptr(), Arc::as_ptr(tab))
}

/// No other bigjson has the session, so this is not `session_busy`.
fn still_held() -> Failure {
    Failure::said(ErrorCode::ReadFailed, sessions::STILL_HELD.clone())
}

fn is_open(id: &SessionId, files: &Files) -> bool {
    files.saved().is_some_and(|open| open.id() == id)
}

/// The filters and the queries with a star, with which a new session starts.
fn starred(app: &App) -> Histories {
    let prefs = prefs(app);
    Histories {
        filters: marked(prefs.history),
        queries: marked(prefs.queries),
    }
}

impl Context {
    /// Answers with the result of a job about the folder of sessions.
    async fn in_sessions<T: Send + 'static>(
        &self,
        job: impl FnOnce(&App) -> Result<T, Failure> + Send + 'static,
    ) -> Result<T, Failure> {
        let _turn = self.tab.turn(Kind::Folder).await;
        let app = Arc::clone(&self.app);
        let work = &self.app.work;
        work.run(&work.sessions, move || job(&app)).await?
    }

    /// Runs a job that opens another session. It gets what the user has said yes to, and what
    /// answers the request.
    async fn in_turn(
        &self,
        force: bool,
        job: impl FnOnce(&App, &Loss, &dyn Fn(Option<OpenSession>)) -> Result<(), NotLeft>
        + Send
        + 'static,
    ) -> Result<(), Failure> {
        let _turn = self.tab.turn(Kind::Open).await;
        let _one = self.app.sessions.turn.lock().await;
        let (app, tab) = (Arc::clone(&self.app), Arc::clone(&self.tab));
        let call = Arc::clone(&self.call);
        let work = &self.app.work;
        let job = move || {
            let sessions = &app.sessions;
            let done = job(&app, &sessions.yes_of(&tab, force), &|session| {
                tab.answer(&call, &SessionOpenAnswer { session });
            });
            done.map_err(|reason| match reason {
                NotLeft::Failed(failure) => failure,
                // Noted before the tab hears it, and can say yes.
                NotLeft::Asked(loss) => {
                    let question = loss.question();
                    sessions.note_question(&tab, *loss);
                    question
                }
            })
        };
        work.run(&work.switches, job).await?
    }
}

/// `session.list`.
pub(super) async fn list(context: &Context, _: SessionList) -> Result<(), Failure> {
    let answer = context.in_sessions(|app| {
        let entries = app.sessions.list(&app.files)?;
        Ok(SessionListAnswer {
            folder: shown_path(app.sessions.folder()),
            sessions: entries.into_iter().map(|entry| entry.info).collect(),
        })
    });
    context.answer(&answer.await?);
    Ok(())
}

/// `session.rename`.
pub(super) async fn rename(context: &Context, request: SessionRename) -> Result<(), Failure> {
    let SessionRename { id, name } = request;
    let renamed = id.clone();
    let rename = context.in_sessions(move |app| {
        let rename = |saved: &SavedSessions| saved.rename(&id, &name);
        app.sessions.ask(&id, &app.files, rename)
    });
    rename.await?;
    let files = &context.app.files;
    let hub = files.hub();
    context.answer(&Empty {});
    if is_open(&renamed, files) {
        files.tell_session(&hub);
    }
    Ok(())
}

/// `session.duplicate`.
pub(super) async fn duplicate(context: &Context, request: SessionDuplicate) -> Result<(), Failure> {
    let SessionDuplicate { id, name } = request;
    let duplicate = context.in_sessions(move |app| {
        let duplicate = |saved: &SavedSessions| saved.duplicate(&id, &name);
        app.sessions.ask(&id, &app.files, duplicate)
    });
    let id = duplicate.await?;
    context.answer(&SessionDuplicateAnswer { id });
    Ok(())
}

/// `session.delete`.
pub(super) async fn delete(context: &Context, request: SessionDelete) -> Result<(), Failure> {
    let id = request.id;
    let delete = context.in_sessions(move |app| {
        let delete = |saved: &SavedSessions| saved.delete(&id);
        // Its indexes go with it. Nobody has them open here.
        let session = app.sessions.folder().join(&id.0);
        let fields = || {
            if is_folder_name(&id.0) {
                field_bytes_in(&session)
            } else {
                0
            }
        };
        let delete = || app.sessions.ask(&id, &app.files, delete);
        app.files.fields().deleting(fields, delete)
    });
    delete.await?;
    context.answer(&Empty {});
    Ok(())
}

/// `session.open`.
pub(super) async fn open(context: &Context, request: SessionOpen) -> Result<(), Failure> {
    let SessionOpen { id, force } = request;
    let switch = context.in_turn(force, move |app, yes, answer| {
        let (files, sessions) = (&app.files, &app.sessions);
        if files.saved().map(|open| open.id().clone()) == id {
            // Without a word to the others: nothing has changed.
            answer(files.session_in(&files.hub()));
            return Ok(());
        }
        if let Err(reason) = files.may_leave(yes) {
            if let Some(id) = &id {
                sessions.look_at(id, files)?;
            }
            return Err(reason);
        }
        // It is locked and read before the other one is let go.
        let next = id.map(|id| sessions.ask(&id, files, |saved| saved.open(&id)));
        let next = next.transpose()?;
        let next = next.map(|locked| sessions.current(locked, &app.hooks));
        files.switch_to(next.as_ref(), yes, answer)
    });
    switch.await
}

/// `session.create`.
pub(super) async fn create(context: &Context, request: SessionCreate) -> Result<(), Failure> {
    let SessionCreate { name, files, force } = request;
    // Set when the tab goes, as for the opening of a file.
    let cancel = context.call.cancel.clone();
    let create = context.in_turn(force, move |app, yes, answer| {
        let name = checked_name(&name)?;
        match files {
            SessionFiles::None => create_empty(app, &name, yes, answer),
            SessionFiles::Current => create_from_open(app, &name, yes, &cancel, answer),
        }
    });
    create.await
}

/// A new session without files. The files that are open are closed.
fn create_empty(
    app: &App,
    name: &str,
    yes: &Loss,
    answer: &dyn Fn(Option<OpenSession>),
) -> Result<(), NotLeft> {
    let (files, sessions) = (&app.files, &app.sessions);
    if let Err(reason) = files.may_leave(yes) {
        sessions.check_free(name)?;
        return Err(reason);
    }
    let Histories { filters, queries } = starred(app);
    let state = State {
        history: filters,
        queries,
        ..State::default()
    };
    let next = sessions.current(sessions.saved.create(name, state)?, &app.hooks);
    let id = next.locked().id().clone();
    let switched = files.switch_to(Some(&next), yes, answer);
    if switched.is_err() {
        drop(next);
        sessions.unmake(&id);
    }
    switched
}

/// A new session with the files that are open. None is closed.
fn create_from_open(
    app: &App,
    name: &str,
    yes: &Loss,
    cancel: &Cancel,
    answer: &dyn Fn(Option<OpenSession>),
) -> Result<(), NotLeft> {
    let (files, sessions) = (&app.files, &app.sessions);
    let histories = starred(app);
    // It has its name from the start, so nobody else can take it.
    let next = sessions.current(sessions.saved.create(name, State::default())?, &app.hooks);
    let id = next.locked().id().clone();
    let made = files.make_from_open(&next, histories, yes, cancel, answer);
    if made.is_err() {
        drop(next);
        sessions.unmake(&id);
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folders::Folders;

    /// A page that is loaded again is another tab, and a browser can run for weeks.
    #[test]
    fn the_question_of_a_closed_tab_is_forgotten() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let saved = SavedSessions::new(&folders, None).expect("a folder");
        let (notices, _) = tokio::sync::mpsc::unbounded_channel();
        let sessions = Sessions::new(saved, false, notices, &Hooks::default());
        for id in 0..9 {
            let tab = Arc::new(Tab::new(id));
            sessions.note_question(&tab, Loss::default());
            sessions.note_question(&tab, Loss::default());
            assert_eq!(lock(&sessions.asked).len(), 1, "{id}");
        }
    }
}
