//! `GET /download/<id>`: a finished file that the browser may fetch once.
//!
//! The id is random and leads to the file through a map. No path is ever built
//! from a request.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use axum::body::{Body, Bytes};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use bigjson_core::limits::DOWNLOAD_LIFETIME;
use futures_util::stream;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use tokio::runtime::Handle;
use tokio::sync::mpsc;

use super::App;
use super::connection::Closer;
use crate::failure::Failure;
use crate::folders::{create_private_folder, is_real_folder, random_name};
use crate::protocol::ErrorCode;
use bigjson_text::exporting;

/// A file that is older at the start was left by a run that was cut off. A
/// younger one can belong to another bigjson that runs now.
const LEFT_BEHIND_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// How many downloads may wait to be fetched. A page fetches each at once, so
/// this is enough for one user with many tabs.
const OFFERS_MAX: usize = 8;

/// How much of a file is read at once.
const PART_BYTES: usize = 256 * 1024;

/// Parts of a file that wait for the browser.
const WAITING_PARTS: usize = 1;

/// How long the browser may take nothing of a download that has begun. Until
/// then its file needs space on the disk. It is long, because a user can stop a
/// download for a while, or look for the folder to save it in.
const PAUSE_MAX: Duration = Duration::from_secs(5 * 60);

/// What stands for itself in `filename*` (RFC 5987, `attr-char`).
const ENCODED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The files that wait for their download.
pub(crate) struct Downloads {
    folder: PathBuf,
    offers: Arc<Mutex<Offers>>,
    /// Every download that is being sent holds a clone.
    running: Arc<()>,
    runtime: Handle,
}

#[derive(Default)]
struct Offers {
    by_id: HashMap<String, Offer>,
    is_stopped: bool,
}

impl Offers {
    /// Takes away the offers whose time is over: a timer can be late. The caller
    /// drops them without the lock, because that deletes their files.
    fn take_over(&mut self) -> Vec<Offer> {
        let now = Instant::now();
        let over = self.by_id.extract_if(|_, offer| offer.until <= now);
        over.map(|(_, offer)| offer).collect()
    }
}

struct Offer {
    file: OwnFile,
    name: String,
    until: Instant,
}

/// A file that is deleted when this is dropped.
struct OwnFile(PathBuf);

impl Drop for OwnFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0) {
            tracing::warn!("A download could not be deleted: {error}");
        }
    }
}

impl Downloads {
    /// `folder` is made when it is first needed.
    ///
    /// # Panics
    ///
    /// Outside of a runtime: it measures the time of the offers.
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            offers: Arc::default(),
            running: Arc::default(),
            runtime: Handle::current(),
        }
    }

    /// Deletes what a run that was cut off has left. Blocks.
    pub fn remove_old(&self, now: SystemTime) {
        if !is_real_folder(&self.folder) {
            return;
        }
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        for entry in entries.flatten() {
            let is_old = entry.metadata().is_ok_and(|facts| {
                let age = facts.modified().ok().map(|time| now.duration_since(time));
                facts.is_file() && matches!(age, Some(Ok(age)) if age >= LEFT_BEHIND_AGE)
            });
            if is_old && is_own_name(&entry.file_name()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// A new path in the folder for a file that `save::export` writes. Blocks.
    ///
    /// # Errors
    ///
    /// `write_failed` when the folder cannot be made, and when too many
    /// downloads wait already.
    pub fn place(&self) -> Result<PathBuf, Failure> {
        if self.is_full() {
            return Err(too_many());
        }
        let failure = |error: io::Error| {
            Failure::said(
                ErrorCode::WriteFailed,
                exporting::download_not_written(error),
            )
        };
        create_private_folder(&self.folder).map_err(failure)?;
        // Behind a link lies a folder of somebody else.
        if !is_real_folder(&self.folder) {
            return Err(failure(io::Error::other(
                exporting::FOLDER_IS_LINK.as_str(),
            )));
        }
        // Also when the folder was made with other bits before.
        #[cfg(unix)]
        fs::set_permissions(
            &self.folder,
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )
        .map_err(failure)?;
        Ok(self.folder.join(random_name().map_err(failure)?))
    }

    /// Offers a finished file under a random id for [`DOWNLOAD_LIFETIME`]. `file`
    /// is a path that [`place`](Self::place) gave, and `name` is what the browser
    /// calls it. The file is deleted after it was sent, when the time is over,
    /// when the server stops, and when this fails.
    ///
    /// # Errors
    ///
    /// `write_failed` when too many downloads wait already; `internal` when the
    /// server has stopped or the system gives no random numbers.
    pub fn offer(&self, file: PathBuf, name: String) -> Result<String, Failure> {
        self.offer_for(file, name, DOWNLOAD_LIFETIME)
    }

    pub(super) fn offer_for(
        &self,
        file: PathBuf,
        name: String,
        lifetime: Duration,
    ) -> Result<String, Failure> {
        // A file that is offered is deleted, so it must be one of these.
        if file.parent() != Some(&self.folder) {
            return Err(not_offered(exporting::NOT_IN_FOLDER.as_str()));
        }
        let file = OwnFile(file);
        let id = random_name().map_err(|error| not_offered(&error.to_string()))?;
        let offer = Offer {
            file,
            name,
            until: Instant::now() + lifetime,
        };
        let over;
        {
            let mut offers = lock(&self.offers);
            if offers.is_stopped {
                return Err(not_offered(exporting::STOPPED.as_str()));
            }
            over = offers.take_over();
            if offers.by_id.len() >= OFFERS_MAX {
                return Err(too_many());
            }
            offers.by_id.insert(id.clone(), offer);
        }
        drop(over);
        let (offers, ended) = (Arc::clone(&self.offers), id.clone());
        self.runtime.spawn(async move {
            tokio::time::sleep(lifetime).await;
            let offer = lock(&offers).by_id.remove(&ended);
            // Deleting a large file can take a moment.
            tokio::task::spawn_blocking(move || drop(offer));
        });
        Ok(id)
    }

    fn is_full(&self) -> bool {
        let now = Instant::now();
        let offers = lock(&self.offers);
        let waiting = offers.by_id.values().filter(|offer| now < offer.until);
        waiting.count() >= OFFERS_MAX
    }

    /// How many downloads are being sent.
    pub(super) fn running(&self) -> usize {
        Arc::strong_count(&self.running) - 1
    }

    /// Takes an offer away, so that nobody else gets it.
    fn take(&self, id: &str) -> Option<Offer> {
        let offer = lock(&self.offers).by_id.remove(id)?;
        // The timer can be late.
        (Instant::now() < offer.until).then_some(offer)
    }

    /// Deletes all files, and from now on every file that is offered.
    pub fn stop(&self) {
        let ended = {
            let mut offers = lock(&self.offers);
            offers.is_stopped = true;
            std::mem::take(&mut offers.by_id)
        };
        drop(ended);
    }
}

/// Whether [`Downloads::place`] gave this name, or `save::export` made it from
/// such a one for its temporary file. No other file is deleted at a start: a
/// user can have led the cache to a folder with files of their own.
fn is_own_name(name: &OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    let own = match name.strip_prefix('.') {
        Some(rest) => rest
            .strip_suffix(".tmp")
            .and_then(|rest| rest.split_once(".bigjson-")),
        None => Some((name, "")),
    };
    own.is_some_and(|(name, _)| {
        name.len() == 32 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

fn lock(offers: &Mutex<Offers>) -> MutexGuard<'_, Offers> {
    offers.lock().unwrap_or_else(PoisonError::into_inner)
}

fn too_many() -> Failure {
    Failure::said(
        ErrorCode::WriteFailed,
        exporting::too_many_downloads(OFFERS_MAX as u64),
    )
}

fn not_offered(reason: &str) -> Failure {
    Failure::said(ErrorCode::Internal, exporting::download_not_offered(reason))
}

/// A file on its way to the browser.
struct Sending {
    file: File,
    left: u64,
    /// Dropped after `file`: Windows may refuse to delete an open file.
    _kept: Option<OwnFile>,
    _running: Arc<()>,
}

/// The file behind `id`, which is then used up, also when the connection breaks.
/// When the server stops, a download gets the time that every request gets.
/// `None` when nothing is offered under it, whatever the reason.
pub(super) async fn download(app: &App, id: &str, closer: Closer) -> Option<Response> {
    let Offer {
        file: own, name, ..
    } = app.downloads.take(id)?;
    let file = File::open(&own.0).await.ok()?;
    let size = file.metadata().await.ok()?.len();
    let sending = Sending {
        file,
        left: size,
        // Where an open file can lose its name, it goes now. Nothing is left
        // then, however this ends.
        _kept: if cfg!(unix) { None } else { Some(own) },
        _running: Arc::clone(&app.downloads.running),
    };
    let headers = [
        (CONTENT_TYPE, "application/octet-stream".to_owned()),
        (CONTENT_LENGTH, size.to_string()),
        (CONTENT_DISPOSITION, disposition(&name)),
        (CACHE_CONTROL, "no-store".to_owned()),
    ];
    // A task of its own: nobody asks the body for the next part as long as the
    // browser takes nothing, so the body could not see that this lasts too long.
    let (sender, parts) = mpsc::channel(WAITING_PARTS);
    let pause_max = app.hooks.download_pause_max.unwrap_or(PAUSE_MAX);
    tokio::spawn(send(sending, sender, pause_max, closer));
    let body = Body::from_stream(stream::try_unfold((parts, size), next_part));
    Some((headers, body).into_response())
}

/// Reads the file until all of it is sent, reading fails, the browser is gone,
/// or it has taken nothing for `pause_max`. In the last case the connection is
/// closed, too.
async fn send(
    mut sending: Sending,
    sender: mpsc::Sender<Bytes>,
    pause_max: Duration,
    closer: Closer,
) {
    while sending.left > 0 {
        let mut part = Vec::with_capacity(PART_BYTES);
        let mut rest = (&mut sending.file).take(sending.left);
        let read = match rest.read_buf(&mut part).await {
            Ok(read) if read > 0 => read,
            _ => return,
        };
        sending.left -= read as u64;
        match tokio::time::timeout(pause_max, sender.send(part.into())).await {
            Ok(Ok(())) => {}
            // The browser is gone.
            Ok(Err(_)) => return,
            Err(_) => return closer.close(),
        }
    }
}

/// The next part of the body. `left` is what is still to come.
async fn next_part(
    (mut parts, left): (mpsc::Receiver<Bytes>, u64),
) -> io::Result<Option<(Bytes, (mpsc::Receiver<Bytes>, u64))>> {
    match parts.recv().await {
        Some(part) => {
            let left = left.saturating_sub(part.len() as u64);
            Ok(Some((part, (parts, left))))
        }
        None if left == 0 => Ok(None),
        // The browser sees that a part is missing, because it knows the length.
        None => Err(io::ErrorKind::UnexpectedEof.into()),
    }
}

/// The value of `Content-Disposition` (RFC 6266): the name in plain ASCII, with
/// `_` for what could be misread, and all of it encoded. Every browser of today
/// takes the second one.
fn disposition(name: &str) -> String {
    let name = only_a_name(name);
    let plain: String = name
        .chars()
        .map(|letter| match letter {
            ' ' | '-' | '.' | '_' | '(' | ')' => letter,
            _ if letter.is_ascii_alphanumeric() => letter,
            _ => '_',
        })
        .collect();
    let encoded = utf8_percent_encode(&name, ENCODED);
    // not a text: a header of HTTP
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{encoded}")
}

/// The part after the last separator of any system, without control characters.
fn only_a_name(name: &str) -> String {
    let start = name.rfind(['/', '\\']).map_or(0, |at| at + 1);
    let name: String = name[start..]
        .chars()
        .filter(|letter| !letter.is_control())
        .collect();
    if Path::new(&name).file_name().is_none() {
        return exporting::FILE_NAME.to_string();
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offers(folder: &Path) -> (tokio::runtime::Runtime, Downloads) {
        let runtime = super::super::testing::runtime().expect("a runtime");
        let downloads = {
            let _inside = runtime.enter();
            Downloads::new(folder.join("downloads"))
        };
        (runtime, downloads)
    }

    #[test]
    fn nothing_is_offered_after_the_end() {
        let data = tempfile::tempdir().expect("a temporary folder");
        let (_runtime, downloads) = offers(data.path());
        let [before, after] = [(); 2].map(|()| {
            let file = downloads.place().expect("a path");
            fs::write(&file, "1").expect("a file");
            file
        });
        let id = downloads.offer(before.clone(), "a.json".to_owned());
        let id = id.expect("it is offered");
        downloads.stop();
        assert!(!before.exists());
        assert!(downloads.take(&id).is_none());
        // An export that ends a moment later.
        let refused = downloads.offer(after.clone(), "b.json".to_owned());
        assert_eq!(
            refused.map_err(|error| error.code),
            Err(ErrorCode::Internal)
        );
        assert!(!after.exists());
    }

    #[test]
    fn a_folder_that_is_not_ours_gets_no_file() {
        let data = tempfile::tempdir().expect("a temporary folder");
        let (_runtime, downloads) = offers(data.path());
        let folder = data.path().join("downloads");
        let assert_refused = || {
            let refused = downloads.place().map_err(|error| error.code);
            assert_eq!(refused, Err(ErrorCode::WriteFailed));
        };
        fs::write(&folder, "a file").expect("a file");
        assert_refused();
        fs::remove_file(&folder).expect("it goes");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let theirs = data.path().join("theirs");
            fs::create_dir(&theirs).expect("a folder");
            fs::set_permissions(&theirs, fs::Permissions::from_mode(0o755)).expect("a mode");
            std::os::unix::fs::symlink(&theirs, &folder).expect("a link");
            assert_refused();
            let mode = fs::metadata(&theirs).expect("it is there").permissions();
            assert_eq!(mode.mode() & 0o777, 0o755);
            fs::remove_file(&folder).expect("the link goes");
        }
        assert!(downloads.place().is_ok());
    }

    #[test]
    fn only_some_downloads_wait_at_once() {
        let data = tempfile::tempdir().expect("a temporary folder");
        let (_runtime, downloads) = offers(data.path());
        let offer = |lifetime| {
            let file = data.path().join("downloads").join(random_name()?);
            fs::write(&file, "1")?;
            let offered = downloads.offer_for(file.clone(), "a.json".to_owned(), lifetime);
            io::Result::Ok((file, offered))
        };
        downloads.place().expect("the folder is made");
        // Those whose time is over do not count, also when no timer has run yet.
        for _ in 0..=OFFERS_MAX {
            let (_, offered) = offer(Duration::ZERO).expect("a file");
            offered.expect("the others are over");
        }
        let ids: Vec<String> = (0..OFFERS_MAX)
            .map(|_| offer(DOWNLOAD_LIFETIME).expect("a file").1)
            .map(|offered| offered.expect("there is room"))
            .collect();
        let refusal = Failure::new(
            ErrorCode::WriteFailed,
            "8 downloads are waiting already. Try again in a minute.",
        );
        // Told before anything is written, and again at the end.
        assert_eq!(downloads.place(), Err(refusal.clone()));
        let (file, refused) = offer(DOWNLOAD_LIFETIME).expect("a file");
        assert_eq!(refused, Err(refusal));
        assert!(!file.exists());

        // One is fetched, and there is room again.
        drop(downloads.take(&ids[0]).expect("it waits"));
        assert!(downloads.place().is_ok());
        let (_, offered) = offer(DOWNLOAD_LIFETIME).expect("a file");
        offered.expect("there is room");
    }

    #[test]
    fn only_files_of_the_folder_are_offered() {
        let data = tempfile::tempdir().expect("a temporary folder");
        let (_runtime, downloads) = offers(data.path());
        let file = data.path().join("a.json");
        fs::write(&file, "1").expect("a file");
        let refused = downloads.offer(file.clone(), "a.json".to_owned());
        assert_eq!(
            refused.map_err(|error| error.code),
            Err(ErrorCode::Internal)
        );
        assert!(file.exists());
    }
}
