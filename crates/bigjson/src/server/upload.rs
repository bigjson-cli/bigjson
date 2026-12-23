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

enum Part {
    Bytes(Bytes),
    /// The body is complete. Without it the copy is dropped.
    End,
}

pub(super) async fn upload(app: &App, headers: &HeaderMap, body: Body) -> Response {
    // Encoded by the page, so it is ASCII. `begin_upload` refuses the empty name
    // of a header that is not, or of none.
    let name = headers.get(NAME_HEADER).and_then(|name| name.to_str().ok());
    let mut body = body.into_data_stream();
    match copy(app, name.map(str::to_owned), &mut body).await {
        Ok(path) => Json(json!({ "path": path })).into_response(),
        Err(failure) => {
            let rest = async { while let Some(Ok(_)) = body.next().await {} };
            let _ = tokio::time::timeout(REST_TIME_MAX, rest).await;
            let report = json!({ "code": failure.code, "message": failure.message });
            (StatusCode::INTERNAL_SERVER_ERROR, Json(report)).into_response()
        }
    }
}

/// When the connection breaks, this future is dropped or the body gives an
/// error. The sender is then dropped without `End`, and with it the copy.
async fn copy(
    app: &App,
    name: Option<String>,
    body: &mut BodyDataStream,
) -> Result<String, Failure> {
    let name =
        name.ok_or_else(|| Failure::new(ErrorCode::Upload, "The name of the file cannot be read"))?;
    let (sender, receiver) = mpsc::channel(WAITING_PARTS);
    let browser = app.browser.clone();
    let writer = app
        .work
        .run(&app.work.uploads, move || write(&browser, &name, receiver));
    let reader = async move {
        while let Some(bytes) = body.next().await {
            let Ok(bytes) = bytes else { return };
            // The writer is gone after a failure, which it tells itself.
            if sender.send(Part::Bytes(bytes)).await.is_err() {
                return;
            }
        }
        let _ = sender.send(Part::End).await;
    };
    let (written, ()) = tokio::join!(writer, reader);
    written?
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
