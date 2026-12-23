//! `POST /upload`: a dropped file is copied into bigjson's own folder.

use std::time::Duration;

use axum::Json;
use axum::body::{Body, BodyDataStream, Bytes};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use serde_json::json;
use tokio::sync::mpsc;

use super::App;
use crate::browse::{Browser, shown_path};
use crate::failure::Failure;
use crate::protocol::ErrorCode;

const NAME_HEADER: &str = "x-file-name";

/// Pieces of the body that wait for the disk.
const WAITING_PARTS: usize = 4;

/// After a failure the rest of the body is still read for this long. A browser
/// that cannot send all of it does not look at the answer.
const REST_TIME_MAX: Duration = Duration::from_secs(5);

/// How long an upload may send nothing. Without a limit a few that have stalled
/// would keep all others waiting.
const PAUSE_MAX: Duration = Duration::from_secs(30);

enum Part {
    Bytes(Bytes),
    /// The body is complete. Without it the copy is dropped.
    End,
}

/// Why there is no copy.
enum Refusal {
    Failed(Failure),
    /// Nothing more came. There is no rest to wait for.
    Stalled,
}

pub(super) async fn upload(app: &App, headers: &HeaderMap, body: Body) -> Response {
    // Encoded by the page, so it is ASCII. Without a name, or with one that is
    // not ASCII, the upload fails. An empty one is allowed: the copy is then
    // shown with its stored name.
    let name = headers.get(NAME_HEADER).and_then(|name| name.to_str().ok());
    let mut body = body.into_data_stream();
    let failure = match copy(app, name.map(str::to_owned), &mut body).await {
        Ok(path) => return Json(json!({ "path": path })).into_response(),
        Err(Refusal::Failed(failure)) => {
            let rest = async { while let Some(Ok(_)) = body.next().await {} };
            let _ = tokio::time::timeout(REST_TIME_MAX, rest).await;
            failure
        }
        Err(Refusal::Stalled) => Failure::new(
            ErrorCode::Upload,
            "The copy was stopped, because nothing more of the file came",
        ),
    };
    let report = json!({ "code": failure.code, "message": failure.message });
    (StatusCode::INTERNAL_SERVER_ERROR, Json(report)).into_response()
}

/// When the connection breaks, this future is dropped or the body gives an
/// error. The sender is then dropped without `End`, and with it the copy.
async fn copy(
    app: &App,
    name: Option<String>,
    body: &mut BodyDataStream,
) -> Result<String, Refusal> {
    let name = name.ok_or_else(|| {
        Refusal::Failed(Failure::new(
            ErrorCode::Upload,
            "The name of the file cannot be read",
        ))
    })?;
    let pause_max = app.hooks.upload_pause_max.unwrap_or(PAUSE_MAX);
    let (sender, receiver) = mpsc::channel(WAITING_PARTS);
    let browser = app.browser.clone();
    let writer = async {
        let written = app
            .work
            .run(&app.work.uploads, move || write(&browser, &name, receiver));
        written.await.flatten().map_err(Refusal::Failed)
    };
    let reader = async move {
        loop {
            // Only the wait for the page counts, not the one for the disk or for
            // the other uploads.
            let part = match tokio::time::timeout(pause_max, body.next()).await {
                Ok(Some(Ok(bytes))) => Part::Bytes(bytes),
                Ok(None) => Part::End,
                // The connection is broken. The writer tells it.
                Ok(Some(Err(_))) => return Ok(()),
                Err(_) => return Err(Refusal::Stalled),
            };
            let is_end = matches!(part, Part::End);
            // The writer is gone after a failure, which it tells itself.
            if sender.send(part).await.is_err() || is_end {
                return Ok(());
            }
        }
    };
    // The first failure ends both. A writer that waits for its turn is dropped,
    // and one that runs finds its sender gone and deletes the copy.
    let (path, ()) = tokio::try_join!(writer, reader)?;
    Ok(path)
}

fn write(
    browser: &Browser,
    name: &str,
    mut parts: mpsc::Receiver<Part>,
) -> Result<String, Failure> {
    let mut upload = browser.begin_upload(name)?;
    loop {
        match parts.blocking_recv() {
            Some(Part::Bytes(bytes)) => upload.write(&bytes)?,
            Some(Part::End) => return upload.finish().map(|path| shown_path(&path)),
            None => {
                return Err(Failure::new(
                    ErrorCode::Upload,
                    "The connection was lost during the copy",
                ));
            }
        }
    }
}
