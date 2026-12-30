//! What is lost or cut off when all files are closed, and the question about it (design spec,
//! sections 13 and 14a).
//!
//! A yes is for the question that was asked. So the question is kept as a value, and before
//! anything is closed it has to [cover](Loss::covers) what would be lost then.

use bigjson_text::{Text, editing, quitting, sessions};

use super::super::Hub;
use super::super::pending::question_for;
use crate::failure::Failure;
use crate::protocol::{ErrorCode, FileId, SessionId};

/// What would be lost, or what the user has said yes to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each is a reason of its own")]
pub(crate) struct Loss {
    /// The files and the session that this is about. `None`: whatever is open.
    pub of: Option<OpenNow>,
    /// The files that are being saved. Their changes, if there are any, are lost with the save.
    pub saving: Vec<Changed>,
    /// The other files with pending changes.
    pub changed: Vec<Changed>,
    /// A change is on its way: nobody can say yet of which file, or whether it is made.
    pub is_changing: bool,
    /// The question about `changed` alone.
    pub discard: Option<Text>,
    pub is_exporting: bool,
    pub is_input_open: bool,
    /// What was piped in is all here, and in no session.
    pub is_piped_lost: bool,
    /// Standard input is still open, and its file does not come into the new session. It
    /// stays open.
    pub is_left_out: bool,
    /// The open session cannot be written.
    pub unsaved: Option<Unsaved>,
}

/// A session that cannot be written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Unsaved {
    pub name: String,
    /// What stands behind the colon.
    pub reason: String,
}

/// What is open at a moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpenNow {
    /// How often all files were closed for another session before.
    pub switches: u64,
    /// A session that is made from the open files closes none.
    pub session: Option<SessionId>,
}

/// A file with pending changes, and which. Or one that is being saved, which can have none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Changed {
    pub id: FileId,
    pub rev: u64,
    pub is_changed: bool,
    pub name: String,
}

/// Why the open files were not closed. Nothing has changed.
#[derive(Debug)]
pub(crate) enum NotLeft {
    /// The user has to be asked about this.
    Asked(Box<Loss>),
    Failed(Failure),
}

impl From<Failure> for NotLeft {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

/// `force` of a request whose tab was asked nothing before. It covers no pending changes and no
/// save.
impl From<bool> for Loss {
    fn from(force: bool) -> Self {
        if !force {
            return Self::default();
        }
        Self {
            is_exporting: true,
            is_input_open: true,
            is_piped_lost: true,
            is_left_out: true,
            unsaved: Some(Unsaved::default()),
            ..Self::default()
        }
    }
}

impl From<&Self> for Loss {
    fn from(known: &Self) -> Self {
        known.clone()
    }
}

/// One reason to ask.
struct Reason {
    /// The question, when it is the only one.
    alone: Text,
    /// How a sentence about several reasons begins with it.
    first: Text,
    /// The same inside of such a sentence.
    inside: Text,
}

impl Reason {
    /// One that begins with the name of a file.
    fn of_files(alone: Text, fact: Text) -> Self {
        Self {
            alone,
            first: fact.clone(),
            inside: fact,
        }
    }
}

impl Loss {
    /// The pending changes, the saves, and the changes that are on their way.
    pub(super) fn of_changes(hub: &Hub) -> Self {
        let mut loss = Self {
            of: Some(OpenNow {
                switches: hub.switches(),
                session: None,
            }),
            is_changing: hub.has_step(),
            ..Self::default()
        };
        for file in hub.files() {
            let now = file.pending_now();
            // First: without a change, a save as is under way all the same.
            let of = if now.saving.is_some() {
                &mut loss.saving
            } else if now.count > 0 {
                &mut loss.changed
            } else {
                continue;
            };
            of.push(Changed {
                id: file.id(),
                rev: now.rev,
                is_changed: now.count > 0,
                name: file.name().to_owned(),
            });
        }
        if loss.saving.is_empty() {
            loss.discard = question_for(hub);
        }
        loss
    }

    /// Whether this is about what `now` is about. What a question named before a switch is gone,
    /// and another session can have come over the same files.
    pub(super) fn is_about(&self, now: &Self) -> bool {
        self.of.is_none() || self.of == now.of
    }

    pub(crate) fn is_nothing(&self) -> bool {
        self.reasons().is_empty() && self.unsaved.is_none()
    }

    /// Whether a yes to this is a yes to all of `now`.
    pub(crate) fn covers(&self, now: &Self) -> bool {
        let has = |files: &[Changed], file: &Changed| {
            let mut files = files.iter();
            files.any(|known| (known.id, known.rev) == (file.id, file.rev))
        };
        // Who wants a save to be stopped knows that its changes are lost. Who wants the changes
        // to be lost has not heard that somebody saves them now.
        let is_saving_known = |file: &Changed| has(&self.saving, file);
        let is_change_known = |file: &Changed| has(&self.saving, file) || has(&self.changed, file);
        now.is_nothing()
            || self.is_about(now)
                && now.saving.iter().all(is_saving_known)
                && now.changed.iter().all(is_change_known)
                && (self.is_changing || !now.is_changing)
                && (self.is_exporting || !now.is_exporting)
                && (self.is_input_open || !now.is_input_open)
                && (self.is_piped_lost || !now.is_piped_lost)
                && (self.is_left_out || !now.is_left_out)
                && (self.unsaved.is_some() || now.unsaved.is_none())
    }

    /// What the user is asked. `busy`, or `unsaved` when the open session cannot be written.
    pub(crate) fn question(&self) -> Failure {
        let code = if self.unsaved.is_some() {
            ErrorCode::Unsaved
        } else {
            ErrorCode::Busy
        };
        Failure::said(code, self.text())
    }

    fn text(&self) -> Text {
        let reasons = self.reasons();
        let unsaved = self.unsaved.as_ref();
        let Some((first, others)) = reasons.split_first() else {
            // Without any reason there is no question, and nobody asks for one.
            let Unsaved { name, reason } = self.unsaved.clone().unwrap_or_default();
            return sessions::unsaved_switch(name, reason);
        };
        let how = if self.is_left_out {
            &sessions::GO_ON_AND_LOSE
        } else if reasons.len() + usize::from(unsaved.is_some()) == 2 {
            &sessions::LOSE_BOTH
        } else {
            &quitting::LOSE_ALL
        };
        match (others.split_last(), unsaved) {
            (None, None) => first.alone.clone(),
            (Some((last, others)), None) => {
                let before = listed(&first.first, others);
                quitting::asked(&quitting::and_last(before, &last.inside), how)
            }
            (_, Some(Unsaved { name, reason })) => {
                sessions::and_unsaved(listed(&first.first, others), name, how, reason)
            }
        }
    }

    /// In the order in which they are named, without the one of the session.
    fn reasons(&self) -> Vec<Reason> {
        let mut reasons = Vec::new();
        if let Some((first, others)) = self.saving.split_first() {
            let name = &first.name;
            let files = quitting::name_and_others(name, others.len() as u64);
            let (fact, with_changes) = if others.is_empty() {
                (
                    quitting::is_saved(name),
                    editing::stop_save_and_switch(name),
                )
            } else {
                (
                    quitting::are_saved(&files),
                    quitting::stop_all_and_switch(&files),
                )
            };
            // A save as can be under way without any change.
            let alone = if self.saving.iter().any(|file| file.is_changed) {
                with_changes
            } else {
                quitting::asked(&fact, &quitting::STOP_AND_SWITCH)
            };
            reasons.push(Reason::of_files(alone, fact));
        }
        if let Some((first, others)) = self.changed.split_first() {
            let name = &first.name;
            let fact = if others.is_empty() {
                quitting::has_changes(name)
            } else {
                quitting::have_changes(&quitting::name_and_others(name, others.len() as u64))
            };
            // It is there when no file is being saved, and else this is not the only reason.
            let alone = self.discard.clone().unwrap_or_else(|| fact.clone());
            reasons.push(Reason::of_files(alone, fact));
        }
        let others = [
            (
                self.is_changing,
                &quitting::STOP_CHANGE_AND_SWITCH,
                &quitting::CHANGE_RUNS,
                &quitting::A_CHANGE_RUNS,
            ),
            (
                self.is_exporting,
                &sessions::EXPORT_RUNNING,
                &quitting::EXPORT_RUNS,
                &quitting::AN_EXPORT_RUNS,
            ),
            (
                self.is_input_open,
                &sessions::INPUT_OPEN,
                &quitting::DATA_COMES,
                &quitting::DATA_STILL_COMES,
            ),
            (
                self.is_piped_lost,
                &sessions::PIPED_IN_NO_SESSION,
                &quitting::DATA_IN_NO_SESSION,
                // The reason before this one has named the data.
                if self.is_input_open {
                    &quitting::IT_IN_NO_SESSION
                } else {
                    &quitting::PIPED_IN_NO_SESSION
                },
            ),
            (
                self.is_left_out,
                &sessions::DATA_STILL_COMING,
                &quitting::DATA_COMES,
                &quitting::DATA_STILL_COMES,
            ),
        ];
        let others = others.into_iter().filter(|(is_so, ..)| *is_so);
        reasons.extend(others.map(|(_, alone, first, inside)| Reason {
            alone: alone.clone(),
            first: first.clone(),
            inside: inside.clone(),
        }));
        reasons
    }
}

/// `first`, and what follows it before the last.
fn listed(first: &Text, others: &[Reason]) -> String {
    let mut all = first.to_string();
    for other in others {
        all = quitting::listed(all, &other.inside).to_string();
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(all: &[(u64, u64, &str)]) -> Vec<Changed> {
        let file = |&(id, rev, name): &(u64, u64, &str)| Changed {
            id: FileId(id),
            rev,
            is_changed: true,
            name: name.to_owned(),
        };
        all.iter().map(file).collect()
    }

    fn open_now(switches: u64, session: &str) -> Option<OpenNow> {
        let session = Some(SessionId(session.to_owned()));
        Some(OpenNow { switches, session })
    }

    fn nothing() -> Loss {
        Loss {
            of: open_now(0, "a"),
            ..Loss::default()
        }
    }

    /// The whole sentence for one thing and for several. A name can have full stops, and
    /// so can the reason of the system.
    #[test]
    fn each_question_is_a_whole_sentence() {
        let one = &[(1, 1, "a. b.jsonl")][..];
        let three = &[(1, 1, "a. b.jsonl"), (2, 1, "c"), (3, 1, "d")][..];
        let unsaved = Some(Unsaved {
            name: "s".to_owned(),
            reason: "No. Space".to_owned(),
        });
        let saving = |of| Loss {
            saving: files(of),
            ..nothing()
        };
        let changed = |of| Loss {
            changed: files(of),
            ..nothing()
        };
        let export = Loss {
            is_exporting: true,
            ..nothing()
        };
        for (loss, question) in [
            (
                saving(one),
                "a. b.jsonl is being saved. Stop the save, discard the changes and switch?",
            ),
            (
                saving(three),
                "a. b.jsonl and 2 other files are being saved. Stop the save, discard the changes \
                 and switch?",
            ),
            (
                Loss {
                    is_changing: true,
                    ..nothing()
                },
                "A change is being made. Stop it and switch?",
            ),
            (export.clone(), "An export is running. Stop it and switch?"),
            (
                Loss {
                    changed: files(&[(4, 1, "x"), (5, 1, "y")]),
                    ..saving(one)
                },
                "a. b.jsonl is being saved, and x and 1 other file have pending changes. Switch, \
                 and lose both?",
            ),
            (
                Loss {
                    changed: files(one),
                    ..export.clone()
                },
                "a. b.jsonl has pending changes, and an export is running. Switch, and lose both?",
            ),
            (
                Loss {
                    is_piped_lost: true,
                    ..changed(one)
                },
                "a. b.jsonl has pending changes, and the piped data is in no session. Switch, and \
                 lose both?",
            ),
            (
                Loss {
                    is_changing: true,
                    is_exporting: true,
                    is_input_open: true,
                    changed: files(&[(4, 1, "x")]),
                    ..saving(one)
                },
                "a. b.jsonl is being saved, x has pending changes, a change is being made, an \
                 export is running, and piped data is still arriving. Switch, and lose all of it?",
            ),
            (
                Loss {
                    is_piped_lost: true,
                    is_input_open: true,
                    ..nothing()
                },
                "Piped data is still arriving, and it is in no session. Switch, and lose both?",
            ),
            (
                Loss {
                    is_piped_lost: true,
                    is_input_open: true,
                    unsaved: unsaved.clone(),
                    ..export.clone()
                },
                "An export is running, piped data is still arriving, it is in no session, and \
                 the session s cannot be saved: No. Space. Switch, and lose all of it?",
            ),
            (
                Loss {
                    is_piped_lost: true,
                    unsaved: unsaved.clone(),
                    ..nothing()
                },
                "The piped data is in no session, and the session s cannot be saved: No. Space. \
                 Switch, and lose both?",
            ),
            (
                Loss {
                    is_changing: true,
                    ..export.clone()
                },
                "A change is being made, and an export is running. Switch, and lose both?",
            ),
            (
                Loss {
                    unsaved: unsaved.clone(),
                    ..nothing()
                },
                "The session s cannot be saved: No. Space. Switch and lose what changed?",
            ),
            (
                Loss {
                    unsaved: unsaved.clone(),
                    ..changed(one)
                },
                "a. b.jsonl has pending changes, and the session s cannot be saved: No. Space. \
                 Switch, and lose both?",
            ),
            (
                Loss {
                    unsaved: unsaved.clone(),
                    ..export.clone()
                },
                "An export is running, and the session s cannot be saved: No. Space. Switch, and \
                 lose both?",
            ),
            (
                Loss {
                    unsaved: unsaved.clone(),
                    is_input_open: true,
                    ..nothing()
                },
                "Piped data is still arriving, and the session s cannot be saved: No. Space. \
                 Switch, and lose both?",
            ),
            (
                Loss {
                    unsaved: unsaved.clone(),
                    is_left_out: true,
                    ..nothing()
                },
                "Piped data is still arriving, and the session s cannot be saved: No. Space. \
                 Continue without it, and lose what changed?",
            ),
            (
                Loss {
                    unsaved,
                    is_exporting: true,
                    ..changed(three)
                },
                "a. b.jsonl and 2 other files have pending changes, an export is running, and the \
                 session s cannot be saved: No. Space. Switch, and lose all of it?",
            ),
        ] {
            let is_unsaved = loss.unsaved.is_some();
            let asked = loss.question();
            assert_eq!(asked.message(), question);
            let code = if is_unsaved {
                ErrorCode::Unsaved
            } else {
                ErrorCode::Busy
            };
            assert_eq!(asked.code(), code, "{question}");
        }
    }

    /// A save as of a file without a change loses the save alone.
    #[test]
    fn a_save_without_changes_says_nothing_of_them() {
        let all = [(1, 1, "a"), (2, 1, "b"), (3, 1, "c")];
        let saving = |count: usize, changed: &[usize]| {
            let mut saving = files(&all[..count]);
            for (at, file) in saving.iter_mut().enumerate() {
                file.is_changed = changed.contains(&at);
            }
            Loss {
                saving,
                ..nothing()
            }
        };
        for (loss, question) in [
            (
                saving(1, &[]),
                "a is being saved. Stop the save and switch?",
            ),
            (
                saving(3, &[]),
                "a and 2 other files are being saved. Stop the save and switch?",
            ),
            (
                saving(1, &[0]),
                "a is being saved. Stop the save, discard the changes and switch?",
            ),
            // Not the first of them.
            (
                saving(3, &[2]),
                "a and 2 other files are being saved. Stop the save, discard the changes and switch?",
            ),
        ] {
            assert_eq!(loss.question().message(), question);
        }
    }

    /// Each reason alone, asked about and not.
    #[test]
    fn a_yes_covers_what_was_named() {
        let full = Loss {
            saving: files(&[(1, 1, "a")]),
            changed: files(&[(2, 5, "b")]),
            is_changing: true,
            is_exporting: true,
            is_input_open: true,
            is_piped_lost: true,
            is_left_out: true,
            unsaved: Some(Unsaved::default()),
            ..nothing()
        };
        assert!(full.covers(&full) && full.covers(&nothing()));
        assert!(!nothing().covers(&full) && nothing().covers(&nothing()));
        type Take = fn(&mut Loss);
        let without: [(&str, Take); 8] = [
            ("a save", |loss| loss.saving.clear()),
            ("changes", |loss| loss.changed.clear()),
            ("a change on its way", |loss| loss.is_changing = false),
            ("an export", |loss| loss.is_exporting = false),
            ("open input", |loss| loss.is_input_open = false),
            ("piped data", |loss| loss.is_piped_lost = false),
            ("data left out", |loss| loss.is_left_out = false),
            ("the session", |loss| loss.unsaved = None),
        ];
        for (what, take) in without {
            let mut less = full.clone();
            take(&mut less);
            assert!(full.covers(&less), "{what}");
            assert!(!less.covers(&full), "{what}");
        }
        let changed = |id, rev| Loss {
            changed: files(&[(id, rev, "b")]),
            ..nothing()
        };
        assert!(changed(2, 5).covers(&changed(2, 5)));
        assert!(!changed(2, 5).covers(&changed(2, 6)));
        assert!(!changed(2, 5).covers(&changed(3, 5)));
        // A yes to the end of a save is one to the loss of its changes, and not the other way.
        let saving = Loss {
            saving: files(&[(2, 5, "b")]),
            ..nothing()
        };
        assert!(saving.covers(&changed(2, 5)));
        assert!(!saving.covers(&changed(2, 6)));
        assert!(!changed(2, 5).covers(&saving));
        // The question was about another session.
        let later = Loss {
            of: open_now(1, "a"),
            is_exporting: true,
            ..Loss::default()
        };
        assert!(!full.covers(&later));
        // Made from the same files since.
        let beside = Loss {
            of: open_now(0, "b"),
            ..later.clone()
        };
        assert!(!full.covers(&beside));
        // `force` without a question.
        let force = Loss::from(true);
        assert!(force.covers(&later) && force.covers(&nothing()));
        assert!(!force.covers(&changed(2, 5)) && !force.covers(&saving));
        let on_its_way = Loss {
            is_changing: true,
            ..nothing()
        };
        assert!(!force.covers(&on_its_way));
        assert!(!Loss::from(false).covers(&later));
    }
}
