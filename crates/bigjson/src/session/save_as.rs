//! `save.as` (design spec, sections 11 and 12).

use std::path::Path;

use super::requests::Context;
use super::save::{Noted, Of, run};
use crate::failure::Failure;
use crate::files::save::Saved;
use crate::protocol::{FileAnswer, SaveAs};
use crate::server::remember;

pub(super) async fn save_as(context: &Context, request: SaveAs) -> Result<(), Failure> {
    let SaveAs {
        file,
        path,
        overwrite,
    } = request;
    let work = move |of: Of, noted: Noted| {
        let Of { app, tab, call } = &of;
        let mut new = None;
        let answer = |ended: Result<&Saved, &Failure>| match ended {
            Ok(saved) => {
                new = Some(saved.file.path().to_owned());
                let file = saved.file.info();
                tab.answer(call, &FileAnswer { file });
            }
            Err(failure) => {
                tab.fail(call, failure);
            }
        };
        let target = (Path::new(&path), overwrite);
        let files = &app.files;
        files.save_file_as(file, target, noted, answer, &call.cancel);
        // As after a `file.open`. Not in the answer: that is given under the hub.
        if let Some(new) = new {
            remember(&app.store, &new);
        }
    };
    run(context, file, work).await
}
