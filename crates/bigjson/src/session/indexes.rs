//! `index.*`: the indexes of a container (design spec, sections 8a and 12).

use std::sync::Arc;

use super::requests::Context;
use super::tab::{Holder, Kind};
use crate::failure::Failure;
use crate::files::{File, Files, Track};
use crate::protocol::{
    ContainerPath, Empty, FileId, IndexCreate, IndexDelete, IndexList, IndexRebuild, IndexStop,
};

/// Runs a job about a container that asks the disk. `answer` gets what it gives, and the
/// tabs that show the container hear of it after that.
async fn with_container<T: Send + 'static>(
    context: &Context,
    file: FileId,
    container: ContainerPath,
    job: impl FnOnce(&Files, &Arc<File>, &Arc<Track>) -> Result<T, Failure> + Send + 'static,
) -> Result<(T, Arc<File>, Arc<Track>), Failure> {
    let (file, track) = context.track(file, container).await?;
    let _turn = context.tab.turn(Kind::Record).await;
    let work = &context.app.work;
    let files = context.app.files.clone();
    let job = {
        let (file, track) = (Arc::clone(&file), Arc::clone(&track));
        move || job(&files, &file, &track)
    };
    let done = work.run(&work.records, job).await??;
    Ok((done, file, track))
}

/// The page learns only from the event what has become of its request, so it always comes,
/// and after the answer.
async fn answer_and_tell(context: &Context, file: Arc<File>, track: Arc<Track>) {
    context.answer(&Empty {});
    let (files, tab) = (context.app.files.clone(), context.tab.id);
    let work = &context.app.work;
    let tell = move || files.tell_indexes(&file, &track, Some(tab));
    // A panic is told by the thread itself.
    let _ = work.run(&work.records, tell).await;
}

/// `index.list`.
pub(super) async fn list(context: &Context, request: IndexList) -> Result<(), Failure> {
    let IndexList { file, container } = request;
    let list =
        |files: &Files, file: &Arc<File>, track: &Arc<Track>| Ok(files.indexes_of(file, track));
    let (indexes, ..) = with_container(context, file, container, list).await?;
    context.answer(&indexes);
    Ok(())
}

/// `index.create`.
pub(super) async fn create(context: &Context, request: IndexCreate) -> Result<(), Failure> {
    let IndexCreate {
        file,
        container,
        fields,
    } = request;
    let create = move |files: &Files, file: &Arc<File>, track: &Arc<Track>| {
        files.index_fields(file, track, &fields)
    };
    let ((), file, track) = with_container(context, file, container, create).await?;
    answer_and_tell(context, Arc::clone(&file), Arc::clone(&track)).await;
    let files = context.app.files.clone();
    let work = &context.app.work;
    let name = move || files.name_indexed(&file, track.job().path());
    // The page has its answer, so an error would be a second one. A panic is told by the
    // thread itself.
    let _ = work.run(&work.records, name).await;
    Ok(())
}

/// `index.stop`.
pub(super) async fn stop(context: &Context, request: IndexStop) -> Result<(), Failure> {
    let IndexStop { file, container } = request;
    let stop = |files: &Files, file: &Arc<File>, track: &Arc<Track>| {
        files.stop_indexes(file, track.job().path());
        Ok(())
    };
    let ((), file, track) = with_container(context, file, container, stop).await?;
    answer_and_tell(context, file, track).await;
    Ok(())
}

/// `index.delete`.
pub(super) async fn delete(context: &Context, request: IndexDelete) -> Result<(), Failure> {
    let IndexDelete {
        file,
        container,
        fields,
    } = request;
    let delete = move |files: &Files, file: &Arc<File>, track: &Arc<Track>| {
        files.delete_indexes(file, track.job().path(), &fields)
    };
    let ((), file, track) = with_container(context, file, container, delete).await?;
    answer_and_tell(context, file, track).await;
    Ok(())
}

/// `index.rebuild`: deletes all indexes of the file and reads it again, as `file.reload`.
pub(super) async fn rebuild(context: &Context, request: IndexRebuild) -> Result<(), Failure> {
    let _turn = context.tab.turn(Kind::Open).await;
    let files = &context.app.files;
    {
        let hub = files.hub();
        // Before the indexes are deleted: when this is refused, nothing has changed.
        hub.file(request.file)?.may_be_dropped(request.drop)?;
        // One that is closed need not be read again.
        context.call.end_with(Holder::AnyStateOf(request.file));
    }
    loop {
        let app = Arc::clone(&context.app);
        let cancel = context.call.cancel.clone();
        let work = &context.app.work;
        let read = work.run(&work.opens, move || {
            app.files.read_anew(request.file, &cancel)
        });
        let read = read.await??;
        let how = (None, request.drop);
        if context.put_back(read, how, |_| Empty {}).await? {
            return Ok(());
        }
    }
}
