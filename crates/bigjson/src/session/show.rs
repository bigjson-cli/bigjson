//! `file.show`: an open file is shown in its folder.
//!
//! The page names an open file and nothing else, so it has no say in the path.

use std::path::Path;
use std::sync::Arc;

use bigjson_text::files as texts;

use super::requests::Context;
use super::tab::Kind;
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::protocol::{Empty, ErrorCode, FileShow, ShowsFile};
use crate::server::App;
use crate::server::show::{System, start_for};
use crate::server::work::{FOLDER_TIME_MAX, in_time};

/// What this page may offer. A folder that opens on another screen is of no use.
pub(super) fn offered(context: &Context) -> Option<ShowsFile> {
    let system = context.app.shows.system.as_ref();
    system.filter(|_| context.is_here).map(System::shows)
}

pub(super) async fn show(context: &Context, request: FileShow) -> Result<(), Failure> {
    // Also when it is not offered: that a file is not open is said first.
    let file = context.app.files.get(request.file)?;
    if offered(context).is_none() {
        return Err(if context.is_here {
            let text = texts::NO_FOLDER_PROGRAM.clone();
            Failure::said(ErrorCode::Internal, text)
        } else {
            let text = texts::FOLDER_ELSEWHERE.clone();
            Failure::said(ErrorCode::BadRequest, text)
        });
    }
    // One at a time: the next one waits until this program has ended or goes on by itself.
    // A start that hangs keeps the place, and must not leave the others without an answer.
    let most = context.app.hooks.show_wait_max.unwrap_or(FOLDER_TIME_MAX);
    let place = Arc::clone(&context.tab.showing).acquire_owned();
    let one = in_time(most, place).await?;
    let _turn = context.tab.turn(Kind::Folder).await;
    let app = Arc::clone(&context.app);
    let work = &context.app.work;
    let shown = work.run_in_time(&work.folders, move || {
        // It ends with the start, and not with a request that is stopped before.
        let _one = one;
        show_at(&app, file.path())
    });
    shown.await??;
    context.answer(&Empty {});
    Ok(())
}

/// Blocks.
fn show_at(app: &App, path: &Path) -> Result<(), Failure> {
    let gone = |path| {
        Failure::said(
            ErrorCode::NotFound,
            texts::no_longer_there(shown_path(path)),
        )
    };
    let folder = path.parent().ok_or_else(|| gone(path))?;
    let is_own = app.files.folders().own_copies() == Some(folder)
        || app.browser.access().is_copy_of_session(path);
    if is_own {
        let text = texts::FOLDER_OF_COPIES.clone();
        return Err(Failure::said(ErrorCode::BadRequest, text));
    }
    if !folder.is_dir() {
        return Err(gone(path));
    }
    let failure = || {
        let text = texts::folder_not_opened(shown_path(folder));
        Failure::said(ErrorCode::Internal, text)
    };
    // One that cannot be looked at is left to the program.
    let is_there = path.try_exists().unwrap_or(true);
    let system = app.shows.system.as_ref();
    let start = system.and_then(|system| start_for(system, path, folder, is_there));
    let start = start.ok_or_else(failure)?;
    (app.shows.start)(start).map_err(|error| {
        tracing::warn!("A file cannot be shown: {:?}", error.kind());
        failure()
    })
}
