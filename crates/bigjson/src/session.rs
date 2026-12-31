//! One session for each WebSocket, which is one browser tab: it reads requests,
//! starts a task for each, and writes what the tab is told.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};

mod analyze;
mod bulk;
pub(crate) mod chain;
mod changes;
mod export;
pub(crate) mod filter;
mod indexes;
mod message;
mod query;
mod records;
mod requests;
mod save;
mod save_as;
pub(crate) mod saved;
mod show;
mod stages;
mod storage;
pub(crate) mod switch;
pub(crate) mod tab;
mod tally;
mod windows;

use crate::server::App;
use requests::Reader;

/// How long a tab may take to read the end of its connection.
const CLOSE_TIME_MAX: Duration = Duration::from_millis(200);

/// `is_here`: the page is on this computer, by the address of its connection.
pub(crate) async fn run(app: Arc<App>, socket: WebSocket, is_here: bool) {
    let Some(tab) = app.files.hub().add_tab() else {
        return;
    };
    tracing::debug!("Tab {} is connected", tab.id);
    let (mut sink, mut stream) = socket.split();
    let writer = async {
        while let Some(text) = tab.next().await {
            let bytes = text.len();
            if sink.send(Message::Text(text)).await.is_err() {
                return;
            }
            tab.sent(bytes);
        }
    };
    let reader = async {
        let mut requests = Reader::new(Arc::clone(&app), Arc::clone(&tab));
        requests.is_here = is_here;
        loop {
            let message = stream.next().await;
            // A tab that does not read its answers gets no more work done. At
            // most this one message waits here; the others stay in the network.
            tab.has_room().await;
            match message {
                Some(Ok(Message::Text(text))) => requests.receive(text).await,
                Some(Ok(Message::Binary(_))) => requests.refuse_binary(),
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
            }
        }
    };
    tokio::select! {
        () = writer => {}
        () = reader => {}
        () = app.stopped() => {}
    }
    tab.close();
    let views = app.files.hub().remove_tab(&tab);
    // Without the lock: this can be the last use of a file.
    drop(views);
    let _ = tokio::time::timeout(CLOSE_TIME_MAX, sink.close()).await;
    tracing::debug!("Tab {} is gone", tab.id);
}
