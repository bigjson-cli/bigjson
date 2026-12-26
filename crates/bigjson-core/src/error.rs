//! What can go wrong, and the codes that the user interface knows.

use std::io;
use std::path::PathBuf;

/// The code of an error in the protocol (design spec, sections 12 and 17).
///
/// These are the codes that the core gives. The program has more, for example
/// for paths outside `--root`. Later phases add codes together with the modules
/// that give them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    /// `not_found`: there is no file at the path.
    NotFound,
    /// `no_permission`: the user may not read the file.
    NoPermission,
    /// `is_folder`: the path leads to a folder.
    IsFolder,
    /// `encoding`: the file is not UTF-8.
    Encoding,
    /// `bad_id`: the record or value is not there.
    BadId,
    /// `container_gone`: the container is not there.
    ContainerGone,
    /// `filter`: the condition does not parse.
    Filter,
    /// `regex`: the condition has a regular expression that is not supported.
    Regex,
    /// `query`: the query does not parse, or it does not tell the columns of a table.
    Query,
    /// `too_large`: the record or value is too large for what was asked.
    TooLarge,
    /// `changed`: the file changed on disk.
    Changed,
    /// `cancelled`: the operation was stopped on request.
    Cancelled,
    /// `read_failed`: the system reports an error while reading, for example
    /// because the disk was unplugged.
    ReadFailed,
    /// `exists`: there is something at the path that is to be written.
    Exists,
    /// `no_space`: the disk is full, or the user may not use more of it.
    NoSpace,
    /// `write_failed`: the system reports another error while writing.
    WriteFailed,
    /// `cannot_replace`: the file cannot be saved in its place.
    CannotReplace,
    /// `locked`: another program holds the file.
    Locked,
    /// `index_refused`: an index cannot be made or kept.
    IndexRefused,
    /// `internal`: a fault in the program. It stays the last code: the test of
    /// [`ErrorCode::ALL`] then notices a new code that is missing there.
    Internal,
}

impl ErrorCode {
    /// All codes, in the order of the enum.
    pub const ALL: [Self; 20] = [
        Self::NotFound,
        Self::NoPermission,
        Self::IsFolder,
        Self::Encoding,
        Self::BadId,
        Self::ContainerGone,
        Self::Filter,
        Self::Regex,
        Self::Query,
        Self::TooLarge,
        Self::Changed,
        Self::Cancelled,
        Self::ReadFailed,
        Self::Exists,
        Self::NoSpace,
        Self::WriteFailed,
        Self::CannotReplace,
        Self::Locked,
        Self::IndexRefused,
        Self::Internal,
    ];

    /// The code as it is spelled in the protocol.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::NoPermission => "no_permission",
            Self::IsFolder => "is_folder",
            Self::Encoding => "encoding",
            Self::BadId => "bad_id",
            Self::ContainerGone => "container_gone",
            Self::Filter => "filter",
            Self::Regex => "regex",
            Self::Query => "query",
            Self::TooLarge => "too_large",
            Self::Changed => "changed",
            Self::Cancelled => "cancelled",
            Self::ReadFailed => "read_failed",
            Self::Exists => "exists",
            Self::NoSpace => "no_space",
            Self::WriteFailed => "write_failed",
            Self::CannotReplace => "cannot_replace",
            Self::Locked => "locked",
            Self::IndexRefused => "index_refused",
            Self::Internal => "internal",
        }
    }
}

/// An error while opening, reading or writing a file. Its text is a full sentence for
/// the user. The errors of a condition are in `cond` and those of a query in `query`,
/// because they carry a place in the text.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// There is no file at the path.
    #[error("No file at {path}")]
    NotFound {
        /// The path as it was given.
        path: PathBuf,
    },
    /// The system refuses to open the file.
    #[error("You may not read {path}")]
    NoPermission {
        /// The path as it was given.
        path: PathBuf,
    },
    /// The path leads to a folder.
    #[error("{path} is a folder")]
    IsFolder {
        /// The path as it was given.
        path: PathBuf,
    },
    /// The first bytes show that the file is not UTF-8.
    #[error("This file is {found}. bigjson reads UTF-8 only.")]
    Encoding {
        /// `UTF-16`, `UTF-32` or `not text`.
        found: &'static str,
    },
    /// No record, or no value inside the record, is at the place that was
    /// named.
    #[error("There is no record or value at {place}")]
    BadId {
        /// The record id, or the id and the steps inside the record.
        place: String,
    },
    /// The steps of a container path lead to nothing, or to a value that is
    /// neither an array nor an object.
    #[error("This list is no longer there")]
    ContainerGone,
    /// The record or value is larger than what was asked allows.
    #[error("This has {bytes} bytes. The limit is {limit} bytes.")]
    TooLarge {
        /// Its size.
        bytes: u64,
        /// The limit, from [`limits`](crate::limits).
        limit: u64,
    },
    /// The file is shorter than it was when it was opened.
    #[error("The file changed since it was opened")]
    Changed,
    /// The cancel signal was set.
    #[error("This was cancelled")]
    Cancelled,
    /// The system reports an error while reading.
    #[error("The file cannot be read: {0}")]
    Read(#[from] io::Error),
    /// There is something at the path, and it is not to be replaced.
    #[error("{path} exists")]
    Exists {
        /// Only the last part of the path: the user is asked about this name.
        path: PathBuf,
    },
    /// The disk is full, or the user may not use more of it.
    #[error("There is not enough space for {path}")]
    NoSpace {
        /// The path of the file that was to be written.
        path: PathBuf,
    },
    /// The new file would not fit on the disk. Nothing was written.
    #[error("Saving needs about {needed} bytes, and {free} are free")]
    TooLittleSpace {
        /// What the new file takes, about.
        needed: u64,
        /// What the disk has.
        free: u64,
    },
    /// The file cannot be saved in its place. Nothing was written.
    #[error("{reason}")]
    CannotReplace {
        /// A whole sentence.
        reason: String,
    },
    /// The system does not let the new file take the name of the old one.
    #[error("Another program has this file open")]
    Locked,
    /// The system reports another error while writing.
    #[error("{path} cannot be written: {reason}")]
    Write {
        /// The path of the file that was to be written.
        path: PathBuf,
        /// What the system says.
        reason: io::Error,
    },
    /// An index that cannot be made or kept: too large for what it saves, or no room
    /// for it.
    #[error("{reason}")]
    IndexRefused {
        /// A whole sentence.
        reason: String,
    },
    /// A fault in the program ended a pass, or an export.
    #[error("Something went wrong while filtering")]
    Fault,
}

impl Error {
    /// The code for the protocol.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::NotFound { .. } => ErrorCode::NotFound,
            Self::NoPermission { .. } => ErrorCode::NoPermission,
            Self::IsFolder { .. } => ErrorCode::IsFolder,
            Self::Encoding { .. } => ErrorCode::Encoding,
            Self::BadId { .. } => ErrorCode::BadId,
            Self::ContainerGone => ErrorCode::ContainerGone,
            Self::TooLarge { .. } => ErrorCode::TooLarge,
            Self::Changed => ErrorCode::Changed,
            Self::Cancelled => ErrorCode::Cancelled,
            Self::Read(_) => ErrorCode::ReadFailed,
            Self::Exists { .. } => ErrorCode::Exists,
            Self::NoSpace { .. } => ErrorCode::NoSpace,
            Self::Write { .. } => ErrorCode::WriteFailed,
            Self::TooLittleSpace { .. } => ErrorCode::NoSpace,
            Self::CannotReplace { .. } => ErrorCode::CannotReplace,
            Self::Locked => ErrorCode::Locked,
            Self::IndexRefused { .. } => ErrorCode::IndexRefused,
            Self::Fault => ErrorCode::Internal,
        }
    }
}
