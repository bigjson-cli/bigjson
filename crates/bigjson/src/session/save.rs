//! `save` (design spec, sections 11 and 12).

use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use bigjson_core::error::Error;
use bigjson_core::source;
use tokio::sync::{OwnedSemaphorePermit, oneshot};

use super::message::refused_in_read_only;
use super::requests::Context;
use super::tab::{Call, Tab};
use crate::failure::Failure;
use crate::files::save::Saved;
use crate::protocol::{FileId, Identity, Save, SaveAnswer};
use crate::server::App;
use crate::server::work::Work;

/// How long a save waits for its turn before it looks whether it was stopped.
const STOP_LOOK: Duration = Duration::from_millis(50);

pub(super) async fn save(context: &Context, request: Save) -> Result<(), Failure> {
    let work = move |of: Of, noted: Noted| {
        let Of { app, tab, call } = &of;
        let answer = |ended: Result<&Saved, &Failure>| {
            match ended {
                Ok(saved) => tab.answer(call, &answer_of(saved, tab.id)),
                Err(failure) => tab.fail(call, failure),
            };
        };
        let files = &app.files;
        files.save_file(request.file, request.force, noted, answer, &call.cancel);
    };
    run(context, request.file, work).await
}

/// What a save has of its request.
pub(super) struct Of {
    pub app: Arc<App>,
    pub tab: Arc<Tab>,
    pub call: Arc<Call>,
}

/// To be called when the save is noted.
pub(super) type Noted = Box<dyn FnOnce() + Send>;

/// Runs `save` or `save.as` when it has its turn. `save` answers. The save itself goes on when
/// its tab closes.
pub(super) async fn run(
    context: &Context,
    file: FileId,
    save: impl FnOnce(Of, Noted) + Send + 'static,
) -> Result<(), Failure> {
    if context.app.read_only {
        return Err(refused_in_read_only());
    }
    let (files, work) = (&context.app.files, &context.app.work);
    let file = files.get(file)?;
    file.may_begin_to_save()?;
    // Both are waited for without a thread. The step that is being made is the last one before
    // the save.
    let place = turn(context, Work::place(&work.saves)).await?;
    let own = turn(context, file.turn_of_steps()).await?;
    drop(file);

    let (tell, is_noted) = oneshot::channel();
    let of = Of {
        app: Arc::clone(&context.app),
        tab: Arc::clone(&context.tab),
        call: Arc::clone(&context.call),
    };
    let noted = move || {
        drop(own);
        let _ = tell.send(());
    };
    let mut saved = std::pin::pin!(work.run_at(place, move || save(of, Box::new(noted))));
    tokio::select! {
        ended = &mut saved => return ended,
        // From here on the next one hears `saving`, or it was refused and nothing has changed.
        _ = is_noted => context.next_may_begin(),
    }
    saved.await
}

/// Waits for a place, as long as nobody stops the request.
async fn turn(
    context: &Context,
    place: impl Future<Output = Option<OwnedSemaphorePermit>>,
) -> Result<Option<OwnedSemaphorePermit>, Failure> {
    let mut place = std::pin::pin!(place);
    loop {
        if context.call.cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        if let Ok(place) = tokio::time::timeout(STOP_LOOK, &mut place).await {
            return Ok(place);
        }
    }
}

fn answer_of(saved: &Saved, tab: u64) -> SaveAnswer {
    SaveAnswer {
        file: saved.file.info(),
        identity: identity(&saved.file.identity()),
        anchors: saved.anchors_of(tab),
    }
}

fn identity(identity: &source::Identity) -> Identity {
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    // Whole milliseconds, cut and not rounded, as `File.lastModified` in a browser.
    let nanos = match identity.modified.duration_since(UNIX_EPOCH) {
        Ok(after) => i128::try_from(after.as_nanos()).unwrap_or(i128::MAX),
        Err(before) => -i128::try_from(before.duration().as_nanos()).unwrap_or(i128::MAX),
    };
    let mtime = i64::try_from(nanos.div_euclid(1_000_000)).unwrap_or_default();
    Identity {
        size: identity.size,
        mtime,
        head: hex(&identity.head),
        tail: hex(&identity.tail),
    }
}
