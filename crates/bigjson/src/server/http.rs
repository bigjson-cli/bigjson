//! The routes of design spec, section 12, and the checks before them.
//!
//! There is one way in, [`answer`], so that no route can forget a check or a
//! header.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, REFERRER_POLICY, SET_COOKIE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use bigjson_core::limits::MESSAGE_MAX_BYTES;

use super::App;
use super::access::{Host, has_cookie, is_own_origin, token_of_link};
use super::connection::{Closer, Link};
use super::download::download;
use super::upload::upload;
use crate::{assets, session};
use bigjson_text::terminal;

const ASSETS: &str = "/assets/";
const DOWNLOAD: &str = "/download/";

pub(super) async fn answer(State(app): State<Arc<App>>, request: Request) -> Response {
    let (mut parts, body) = request.into_parts();
    let host = app.hosts.check(&parts.headers);
    let mut response = match &host {
        Some(host) => tokio::select! {
            response = route(&app, host, &mut parts, body) => response,
            // An upload could otherwise hold up the end of the program.
            () = app.stopped() => plain(StatusCode::SERVICE_UNAVAILABLE, terminal::SERVER_STOPPED.as_str()),
        },
        None => plain(StatusCode::FORBIDDEN, terminal::NOT_FROM_PAGE.as_str()),
    };
    // Never the query: it can hold the token. Nor the id of a download, which
    // still works when the request was refused. Quoted, because anybody can send
    // a path with control characters.
    let path = parts.uri.path();
    let path = if path.starts_with(DOWNLOAD) {
        DOWNLOAD
    } else {
        path
    };
    tracing::debug!(
        "{} {:?}: {}",
        parts.method,
        path,
        response.status().as_u16()
    );
    add_safety_headers(response.headers_mut(), host.as_ref());
    response
}

async fn route(app: &Arc<App>, host: &Host, parts: &mut Parts, body: Body) -> Response {
    let path = parts.uri.path();
    let is_get = parts.method == Method::GET;
    if is_get && let Some(name) = path.strip_prefix(ASSETS) {
        return static_file(name);
    }
    if is_get
        && path == "/"
        && let Some(token) = token_of_link(parts.uri.query())
    {
        return if app.token.is(token) {
            let mut response = page(app).await;
            let cookie = format!(
                "{}={}; Path=/; HttpOnly; SameSite=Strict",
                host.cookie_name(),
                app.token.as_str()
            );
            if let Ok(cookie) = HeaderValue::from_str(&cookie) {
                response.headers_mut().insert(SET_COOKIE, cookie);
            }
            response
        } else {
            plain(StatusCode::UNAUTHORIZED, terminal::NO_TOKEN.as_str())
        };
    }
    if !has_cookie(&parts.headers, host, &app.token) {
        return plain(StatusCode::UNAUTHORIZED, terminal::NO_TOKEN.as_str());
    }
    let is_socket = path == "/ws";
    if (!is_get || is_socket) && !is_own_origin(&parts.headers, host) {
        return plain(StatusCode::FORBIDDEN, terminal::NOT_FROM_PAGE.as_str());
    }
    match (is_get, path) {
        (true, "/") => page(app).await,
        (true, "/ws") => socket(app, parts).await,
        (false, "/upload") if parts.method == Method::POST => {
            upload(app, &parts.headers, body).await
        }
        (true, path) if path.starts_with(DOWNLOAD) => {
            download(app, &path[DOWNLOAD.len()..], closer_of(parts))
                .await
                .unwrap_or_else(not_found)
        }
        (_, path) if matches!(path, "/" | "/ws" | "/upload") || path.starts_with(DOWNLOAD) => {
            plain(
                StatusCode::METHOD_NOT_ALLOWED,
                terminal::NOT_POSSIBLE.as_str(),
            )
        }
        _ => not_found(),
    }
}

/// Closes the connection of this request. Every request has one: `server` serves
/// with it.
fn closer_of(parts: &Parts) -> Closer {
    let link = link_of(parts);
    link.map(|link| link.closer.clone()).unwrap_or_default()
}

fn link_of(parts: &Parts) -> Option<&Link> {
    let link = parts.extensions.get::<ConnectInfo<Link>>();
    link.map(|link| &link.0)
}

async fn page(app: &Arc<App>) -> Response {
    let shared = Arc::clone(app);
    // The preferences can be busy with their file.
    let page = app.work.run_in_time(&app.work.pages, move || {
        assets::page(shared.store.prefs().theme)
    });
    let mut response = match page.await {
        Ok(Some(page)) => Html(page).into_response(),
        Ok(None) => plain(StatusCode::OK, terminal::NO_PAGE.as_str()),
        Err(failure) => plain(StatusCode::INTERNAL_SERVER_ERROR, failure.message()),
    };
    // It names the files of this version, and it has the theme of now.
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn static_file(name: &str) -> Response {
    let Some(file) = assets::asset(name) else {
        return not_found();
    };
    let media_type = HeaderValue::from_str(&file.media_type)
        .unwrap_or(HeaderValue::from_static("application/octet-stream"));
    ([(CONTENT_TYPE, media_type)], Body::from(file.bytes)).into_response()
}

async fn socket(app: &Arc<App>, parts: &mut Parts) -> Response {
    let upgrade = match WebSocketUpgrade::from_request_parts(parts, &()).await {
        Ok(upgrade) => upgrade,
        Err(refusal) => return refusal.into_response(),
    };
    let most = usize::try_from(MESSAGE_MAX_BYTES).unwrap_or(usize::MAX);
    let is_here = link_of(parts).is_some_and(|link| link.is_from_here(app.hooks.comes_from));
    let app = Arc::clone(app);
    upgrade
        .max_message_size(most)
        .max_frame_size(most)
        .on_upgrade(move |socket| session::run(app, socket, is_here))
}

fn plain(status: StatusCode, text: &str) -> Response {
    (status, text.to_owned()).into_response()
}

fn not_found() -> Response {
    plain(StatusCode::NOT_FOUND, terminal::NOTHING_HERE.as_str())
}

/// `host` is `None` when it was refused. It is then not repeated.
fn add_safety_headers(headers: &mut HeaderMap, host: Option<&Host>) {
    let socket = host.map_or(String::new(), |host| format!(" ws://{}", host.text));
    // not a text: a header of HTTP
    let policy = format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; connect-src 'self'{socket}; base-uri 'none'; form-action 'none'; \
         frame-ancestors 'none'"
    );
    let policy =
        // not a text: a header of HTTP
        HeaderValue::from_str(&policy).unwrap_or(HeaderValue::from_static("default-src 'none'"));
    headers.insert(CONTENT_SECURITY_POLICY, policy);
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    // The address of the page holds the token until a script removes it.
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
}
