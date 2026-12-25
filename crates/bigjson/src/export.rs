//! What the page and the command line share of an export (design spec, section 11a): from
//! its settings to the bytes. So both write the same.
//!
//! Only the types are there so far: every plan is refused.

#![allow(
    dead_code,
    reason = "the page and the command line need different parts"
)]

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::kind;
use bigjson_core::profile::Profile;
use bigjson_core::query::Outputs;
use bigjson_core::save::{Counted, To};
use bigjson_core::table::Frame;

use crate::failure::Failure;
use crate::files::{Files, Track};
use crate::protocol::{ExportFormat, MissingValue};
use crate::session::filter::Filter;

/// How to write, as the user has chosen it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub format: ExportFormat,
    /// Blank and `$` are as `None`.
    pub query: Option<String>,
    pub missing: MissingValue,
    pub guard: bool,
    pub excel: bool,
}

/// What is to be made of each record.
pub(crate) enum Plan {
    /// Nothing: an export without a query, by section 11 of the spec.
    AsTheyAre(kind::FileKind),
    Made {
        maker: Arc<Outputs>,
        frame: Frame,
    },
}

impl Settings {
    /// Whether [`plan`](Self::plan) needs the field profile: a table without a query.
    pub fn needs_fields(&self) -> bool {
        false
    }

    /// Reads the query. On a thread with the stack of conditions.
    ///
    /// # Errors
    ///
    /// `query` with its span; `bad_request` when `missing` is no JSON.
    pub fn plan(&self, _profile: Option<&Profile>) -> Result<Plan, Failure> {
        Err(Failure::not_yet())
    }
}

/// The records that an export takes. It needs neither the view nor its tab any more.
pub(crate) struct Taken {
    track: Arc<Track>,
}

impl Taken {
    pub fn every(track: Arc<Track>) -> Self {
        Self { track }
    }

    /// Those that match. What the pass of the filter has tested is not tested again.
    ///
    /// # Errors
    ///
    /// `not_open` when the view has ended; those of
    /// [`PassThreads::open`](crate::files::PassThreads::open).
    pub fn matching(_files: &Files, _track: Arc<Track>, _filter: &Filter) -> Result<Self, Failure> {
        Err(Failure::not_yet())
    }

    /// Writes the export. Blocks. The index of the container runs or is done.
    /// `before_finish` as in [`Ordered`](bigjson_core::save::Ordered), also for an export
    /// without a query.
    ///
    /// # Errors
    ///
    /// Those of [`export_made`](bigjson_core::save::export_made) and
    /// [`export_to`](bigjson_core::save::export_to).
    pub fn write(
        &mut self,
        _plan: &Plan,
        _to: To<'_>,
        _progress: &mut dyn FnMut(f64),
        _before_finish: &mut dyn FnMut() -> Result<(), Error>,
        _cancel: &Cancel,
    ) -> Result<Counted, Error> {
        Err(Error::Fault)
    }

    /// What to tell of an error of [`write`](Self::write).
    pub fn failure_of(&self, error: Error) -> Failure {
        error.into()
    }
}
