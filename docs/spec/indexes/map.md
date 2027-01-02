# map: indexes
release bigjson=1e128aae0ab4c1f97f4c107435aa15c6b0cb4917

## about
index | what bigjson keeps of a container, a file or a list in a JSON document, so that it is fast to read or to filter
index of the records | where each record starts; made by itself when a file is opened or a list is looked at
index of a field | the values of one field; made only when it is asked for, and kept in a session; the page asks for none, and a session can have some from before
status bar | "indexing {percent:plain}%", "indexed" or "indexing": how far the records are read, with several files in view of all of them together
file row | "indexing {percent:plain}%", with a bar, while its records are indexed
dialog "Storage" | what the indexes take
command line | --no-cache, --clear-cache

## options
--no-cache | the index of the records of a file without a session is not read and not written; a session keeps its indexes all the same
--clear-cache | empties the index cache first, and deletes the downloads and the copies of dropped files that nobody uses; without a file, --session and --sessions the program ends then
--session | the fields that this session has indexed are indexed when it is opened
--session-dir | the indexes of a session lie in its folder, so in this folder

## objects
file | has one index of its records; a list in a JSON document has its own
session | names the indexed fields of each container of its files, and holds what is built of them
filter | reads an index where it can, and names the fields that have none
storage | shows what indexes take, and deletes those that are not used
list | a list inside a record of a JSONL file can have no index of a field

## collections
cache=<data folder of the cache>/index
session=<folder of the session>
state=<session>/session.jsonl
indexes=<session>/indexes/<key of the file>
record_index=<indexes>/<16 hex of the container>.index
identity=<indexes>/identity
field_folder=<indexes>/<16 hex of the container>
field_records=<field_folder>/<records>.data
field_data=<field_folder>/<8 hex>.data
field_list=<field_folder>/<8 hex>.list

## statuses
building - open
ready - open
stopped - open
failed - open

## kinds
records - | the index of where each record starts; it is building, ready or failed
fields - | the indexes of fields, one for each field that was asked for

## terms
"indexing" | IndexProgress.bytes | the index of the records is being built
"indexed" | IndexProgress.done | the index of the records is complete
"Indexes on fields" | StorageGetAnswer.fieldIndexes | what the indexes of fields of all sessions take; not shown when there are none

## codes
no_session | "No session is open. Save the open files as a session first." | text sessions.none_open
index_refused | "This file is small: filters on it are fast without an index" | text indexes.file_is_small
index_refused | "A list inside a record cannot be indexed. Go back to the file." | text indexes.list_in_record
index_refused | "This file is not in the session, so its indexes have no place there" | text indexes.file_not_in_session
index_refused | "{max:number} fields are indexed. Delete one to add another." | text indexes.too_many
index_refused | "{field} cannot be indexed as a field" | text indexes.not_a_field
index_refused | "An index on {field} would take more than half as much space as the file" | text indexes.too_large_for_file
index_refused | "All indexes on fields together take {used:bytes} of the {max:bytes} that they may take. Delete some of them to make room." | text indexes.no_room
index_refused | "Expected a field path such as user.email" | text filters.expected_field_path
no_space | "There is not enough space for the index" | text indexes.no_space
write_failed | "The index cannot be written: {reason:system}" | text indexes.cannot_be_written
write_failed | "The old indexes of this file cannot be deleted, so they are not built again" | text indexes.not_built_again
write_failed | "{path} cannot be written: {reason:system}" | text files.cannot_be_written
internal | "This is a fault of bigjson" | text indexes.fault
internal | "bigjson cannot clear the index cache and the copies: {error:system}" | text terminal.cache_not_emptied
not_open | "This file is not open" | text files.file_not_open
not_found | "No file at {path}" | text files.not_found
no_permission | "You are not allowed to read {path}" | text files.no_permission
read_failed | "The file cannot be read: {reason:system}" | text files.cannot_be_read
read_failed | "The system lets bigjson open no more files" | text files.no_handles
container_gone | "This list is no longer there" | text files.list_gone
changed | "The file changed since it was opened" | text files.changed
busy | "{file} has {count:change}, which would be lost" | text editing.would_be_lost
saving | "Wait until the save is done" | text editing.wait_for_save

## transitions

### T-1 none>building
actor: person
api: index.create
perm: any
who: any tab
screen: none, the page does not ask for it
fn: session::indexes::create; files::indexes::Files::index_fields
read: index.list [fields, path, state, refused]
g1 * not_open | the file is open | - | text files.file_not_open | fn files::hub::Hub::file
g2 * container_gone | the list is there | - | text files.list_gone | fn files::File::track
g3 * changed | reading the list does not show that the file is another one | - | text files.changed | fn files::File::track
g4 * index_refused | the list is not inside a record of a JSONL file | ContainerIndexes.refused | text indexes.list_in_record | fn files::indexes::Files::refusal
g5 * index_refused | the container has at least 256 MiB; while its end is not known, the rest of the file has | ContainerIndexes.refused | text indexes.file_is_small | fn files::indexes::Files::is_small
g6 * index_refused | with a session open, the file is in it | ContainerIndexes.refused | text indexes.file_not_in_session | fn files::indexes::Files::index_fields
g7 * no_session | a session is open | ContainerIndexes.refused | text sessions.none_open | fn files::indexes::Files::index_fields; session::saved::no_session
g8 * index_refused | each name is the path of a field, with 1 to 64 names and at most 4 KiB of them | IndexCreate.fields | text filters.expected_field_path | fn files::indexes::field_to_index; files::indexes::refuse
g9 * index_refused | the container has at most 16 indexed fields with the new ones | ContainerIndexes.fields | text indexes.too_many | fn files::indexes::Files::index_fields; files::indexes::refuse
g10 * index_refused | when the folder of the file is ready: all indexes on fields have room | field_data | text indexes.no_room | fn core::fields::room::Room::take
g11 * no_session | the session was not left meanwhile | - | text sessions.none_open | fn files::indexes::Files::index_fields; session::saved::no_session
g12 * not_open | the file was not taken out of the session meanwhile | - | text files.file_not_open | fn files::indexes::Files::index_fields
g13 * not_open | the file was not closed meanwhile | - | text files.file_not_open | fn files::indexes::Files::index_fields
w: state.files.indexed=<the fields, for the container>; state.named=<the names that lead to a list in a document>; field_data=<begun>
ev: index.updated

### T-2 stopped>building
actor: person
api: index.create
perm: any
who: any tab
screen: none, the page does not ask for it
fn: session::indexes::create; files::indexes::Files::index_fields
read: index.list [fields, path, state]
g1 * not_open | the file is open | - | text files.file_not_open | fn files::hub::Hub::file
g2 * container_gone | the list is there | - | text files.list_gone | fn files::File::track
g3 * changed | reading the list does not show that the file is another one | - | text files.changed | fn files::File::track
g4 * index_refused | the list is not inside a record of a JSONL file | ContainerIndexes.refused | text indexes.list_in_record | fn files::indexes::Files::refusal
g5 * index_refused | the container has at least 256 MiB | ContainerIndexes.refused | text indexes.file_is_small | fn files::indexes::Files::is_small
g6 * index_refused | with a session open, the file is in it | ContainerIndexes.refused | text indexes.file_not_in_session | fn files::indexes::Files::index_fields
g7 * no_session | a session is open | ContainerIndexes.refused | text sessions.none_open | fn files::indexes::Files::index_fields; session::saved::no_session
g8 * no_session | the session was not left meanwhile | - | text sessions.none_open | fn files::indexes::Files::index_fields; session::saved::no_session
g9 * not_open | the file was not taken out of the session meanwhile | - | text files.file_not_open | fn files::indexes::Files::index_fields
g10 * not_open | the file was not closed meanwhile | - | text files.file_not_open | fn files::indexes::Files::index_fields
w: state.files.indexed=<as before>
ev: index.updated

### T-3 failed>building
actor: person
api: index.create
perm: any
who: any tab
screen: none, the page does not ask for it
fn: session::indexes::create; files::indexes::Files::index_fields
read: index.list [fields, path, state, message]
g1 * not_open | the file is open | - | text files.file_not_open | fn files::hub::Hub::file
g2 * container_gone | the list is there | - | text files.list_gone | fn files::File::track
g3 * changed | reading the list does not show that the file is another one | - | text files.changed | fn files::File::track
g4 * index_refused | the list is not inside a record of a JSONL file | ContainerIndexes.refused | text indexes.list_in_record | fn files::indexes::Files::refusal
g5 * index_refused | the container has at least 256 MiB | ContainerIndexes.refused | text indexes.file_is_small | fn files::indexes::Files::is_small
g6 * index_refused | with a session open, the file is in it | ContainerIndexes.refused | text indexes.file_not_in_session | fn files::indexes::Files::index_fields
g7 * no_session | a session is open | ContainerIndexes.refused | text sessions.none_open | fn files::indexes::Files::index_fields; session::saved::no_session
g8 * no_session | the session was not left meanwhile | - | text sessions.none_open | fn files::indexes::Files::index_fields; session::saved::no_session
g9 * not_open | the file was not taken out of the session meanwhile | - | text files.file_not_open | fn files::indexes::Files::index_fields
g10 * not_open | the file was not closed meanwhile | - | text files.file_not_open | fn files::indexes::Files::index_fields
w: state.files.indexed=<with the field, also one that was taken out as too large>
ev: index.updated

### T-4 building>stopped
actor: person
api: index.stop
perm: any
who: any tab
screen: none, the page does not ask for it
fn: session::indexes::stop; files::indexes::Files::stop_indexes
read: index.list [fields, path, state]
g1 * not_open | the file is open | - | text files.file_not_open | fn files::hub::Hub::file
g2 * container_gone | the list is there | - | text files.list_gone | fn files::File::track
g3 * changed | reading the list does not show that the file is another one | - | text files.changed | fn files::File::track
w: field_list=<written>
ev: index.updated; files.updated

### T-5 building,ready,stopped,failed>none
actor: person
api: index.delete
perm: any
who: any tab
screen: none, the page does not ask for it
fn: session::indexes::delete; files::indexes::Files::delete_indexes
read: index.list [fields, path, state]
g1 * not_open | the file is open | - | text files.file_not_open | fn files::hub::Hub::file
g2 * container_gone | the list is there | - | text files.list_gone | fn files::File::track
g3 * changed | reading the list does not show that the file is another one | - | text files.changed | fn files::File::track
g4 * write_failed | the files of the index can be deleted | field_data; field_list | text files.cannot_be_written | fn core::fields::FieldIndexes::remove
w: field_data=<deleted>; field_list=<deleted>; field_records=<deleted with the last field>; state.files.indexed=<without the field>
ev: index.updated; files.updated

### T-6 building,ready,stopped,failed>building
actor: person
api: index.rebuild
perm: any
who: any tab
screen: none, the page does not ask for it
fn: session::indexes::rebuild; files::Files::read_anew; files::Files::put_back
read: index.list [fields, path, state]
g1 * not_open | the file is open | - | text files.file_not_open | fn files::hub::Hub::file
g2 * saving | no save of the file runs | - | text editing.wait_for_save | fn files::pending::File::may_be_dropped
g3 * busy | the file has no pending changes, or the user has said yes to losing these | IndexRebuild.drop | text editing.would_be_lost | fn files::pending::File::may_be_dropped
g4 * no_session | a session is open | - | text sessions.none_open | fn files::restore::can_be_rebuilt
g5 * index_refused | with a session open, the file is in it | - | text indexes.file_not_in_session | fn files::restore::can_be_rebuilt
g6 * write_failed | files of bigjson can be deleted and made in the folder of the indexes | indexes | text indexes.not_built_again | fn files::restore::can_be_rebuilt; files::restore::not_cleared
g7 * not_found | the file is still at its path | - | text files.not_found | fn browse::access::Access::resolve; files::Files::read
g8 * no_permission | the file may be read | - | text files.no_permission | fn files::Files::read
g9 * read_failed | the file can be read, and the system gives a file handle | - | text files.cannot_be_read; files.no_handles | fn files::Files::read; files::failure_of_file
g10 * write_failed | the old indexes were deleted when the file was read | indexes | text indexes.not_built_again | fn files::Files::read_again_with; files::restore::not_cleared
g11 * not_open | the file was not closed while it was read | - | text files.file_not_open | fn files::Files::put_back
g12 * saving | no save was begun while it was read | - | text editing.wait_for_save | fn files::pending::File::last_step_now
g13 * busy | no other changes were made while it was read; the indexes are deleted by then | IndexRebuild.drop | text editing.would_be_lost | fn files::pending::File::last_step_now
w: record_index=<deleted, then built>; field_data=<deleted, then built>; field_list=<deleted, then built>
ev: files.updated; index.progress; index.updated
fx: reads the whole file again and ends its views, in all tabs (files); pending changes of the file are discarded (editing)

### T-7 none>building
actor: system
when: fields: a session is opened, or a file of it, and the session names fields
fn: files::indexes::File::want_indexes; files::indexes::Files::follow_indexes
read: index.list [fields, path, state]
w: field_data=<what is missing>
ev: index.updated

### T-8 ready,stopped,failed>building
actor: system
when: fields: the file is read again, or the open files are saved as a session; the fields that the session names are begun anew
fn: files::indexes::File::want_indexes; files::indexes::Files::follow_indexes
read: index.list [fields, path, state]
ev: index.updated

### T-9 building>ready
actor: system
when: fields: all chunks are in the index, and the file is still as it was read
fn: files::indexes::Files::build_is_done; files::indexes::Files::settle_with
read: index.list [fields, path, state]
w: field_data=<complete>; field_list=<written>
ev: index.updated; files.updated

### T-10 ready>building
actor: system
when: fields: the file has grown, and the pass reads the new part
fn: files::indexes::Files::look_at_build
read: index.list [fields, path, state]
ev: index.updated

### T-11 ready>building
actor: system
when: fields: a filter has ended, and the index has fewer chunks than before; or the pass over the new part of a file is done, and the index has lost chunks; once
fn: files::indexes::File::look_for_damage; files::indexes::Files::look_for_lost_chunks; files::indexes::Files::build_is_done; files::indexes::Files::has_lost_chunks
read: index.list [fields, path, state]
ev: index.updated

### T-12 building>failed
actor: system
when: fields: the build cannot go on: the disk is full or cannot be written, the index is too large, there is no room, the file cannot be read, or the folder of the file cannot be used
fn: files::indexes::Files::give_up; files::indexes::Files::is_refused; files::indexes::Files::build_has_failed
read: index.list [fields, path, state, message]
w: state.files.indexed=<without the fields that were too large>
ev: index.updated; files.updated

### T-13 ready>failed
actor: system
when: fields: an index that was ready cannot follow the file, and nothing else is being built; or it turns out to be too large while another one is built
fn: files::indexes::Files::give_up; files::indexes::Files::is_refused
read: index.list [fields, path, state, message]
ev: index.updated

### T-14 building,ready,stopped,failed>none
actor: system
when: fields: the file is closed, is read as another kind, or its list is not in the changed document any more
fn: files::restore::Files::forget; files::restore::move_places; files::indexes::File::end_indexes
read: index.list [fields, path, state]
w: state.files.indexed=<without them>; indexes=<the folder of a closed file is deleted once the state is written>

### T-15 none>building
actor: system
when: records: a file is opened, or a list in a document is looked at, and no saved index fits it
fn: files::track::Job::start_index; files::track::Job::run_index
look: "indexing {percent:plain}%" in the status bar
ev: index.progress

### T-16 none>ready
actor: system
when: records: a saved index fits the file or the list
fn: core::jsonl::cache::load; core::doc::saved::SavedIn::load
look: "indexed" in the status bar

### T-17 building>ready
actor: system
when: records: the index has reached the end
fn: files::track::index; files::indexes::Files::records_are_kept
look: "indexed" in the status bar
w: record_index=<written, when it is kept>; cache=<written, without a session>
ev: index.progress; index.updated; files.updated

### T-18 building>failed
actor: system
when: records: reading ends early; when the file is another one on the disk, the page hears of that instead
fn: files::track::index; files::track::Job::report_failure
look: the message on the page
ev: error

### T-19 failed>building
actor: system
when: records: the file grows, a view of the file or the list is opened, as with a new filter, an export or its preview begins, or a build of a field begins
fn: files::track::Job::start_index; files::Files::start_track
look: "indexing {percent:plain}%" in the status bar
ev: index.progress

### T-20 ready>building
actor: system
when: records: the file has grown, or a saved index turns out not to fit the file
fn: files::watch::Files::grow; core::jsonl::Lines::distrust
look: "indexing {percent:plain}%" in the status bar
ev: index.progress

## actions

### A-1 none,building,ready,stopped,failed
actor: person
api: index.list
perm: any
who: any tab
screen: the question before a file with indexes of fields is closed, for a file of lines
fn: session::indexes::list; files::indexes::Files::indexes_of
look: the number of indexes in the question
g1 * not_open | the file is open | - | text files.file_not_open | fn files::hub::Hub::file
g2 * container_gone | the list is there | - | text files.list_gone | fn files::File::track
g3 * changed | reading the list does not show that the file is another one | - | text files.changed | fn files::File::track

### A-2 none
actor: person
api: index.rebuild
perm: any
who: any tab
screen: none, the page does not ask for it
fn: session::indexes::rebuild; files::Files::read_anew; files::Files::put_back
read: index.list [fields, path, state]
g1 * not_open | the file is open | - | text files.file_not_open | fn files::hub::Hub::file
g2 * saving | no save of the file runs | - | text editing.wait_for_save | fn files::pending::File::may_be_dropped
g3 * busy | the file has no pending changes, or the user has said yes to losing these | IndexRebuild.drop | text editing.would_be_lost | fn files::pending::File::may_be_dropped
g4 * no_session | a session is open | - | text sessions.none_open | fn files::restore::can_be_rebuilt
g5 * index_refused | with a session open, the file is in it | - | text indexes.file_not_in_session | fn files::restore::can_be_rebuilt
g6 * write_failed | files of bigjson can be deleted and made in the folder of the indexes | indexes | text indexes.not_built_again | fn files::restore::can_be_rebuilt; files::restore::not_cleared
g7 * not_found | the file is still at its path | - | text files.not_found | fn browse::access::Access::resolve; files::Files::read
g8 * no_permission | the file may be read | - | text files.no_permission | fn files::Files::read
g9 * read_failed | the file can be read, and the system gives a file handle | - | text files.cannot_be_read; files.no_handles | fn files::Files::read; files::failure_of_file
g10 * write_failed | the old indexes were deleted when the file was read | indexes | text indexes.not_built_again | fn files::Files::read_again_with; files::restore::not_cleared
g11 * not_open | the file was not closed while it was read | - | text files.file_not_open | fn files::Files::put_back
g12 * saving | no save was begun while it was read | - | text editing.wait_for_save | fn files::pending::File::last_step_now
g13 * busy | no other changes were made while it was read; the indexes are deleted by then | IndexRebuild.drop | text editing.would_be_lost | fn files::pending::File::last_step_now
w: record_index=<deleted, then built>
ev: files.updated; index.progress
fx: reads the whole file again and ends its views, in all tabs (files)

### A-3 none "--clear-cache"
actor: command line
api: --clear-cache
perm: any
who: the start of the program
fn: server::program::run; folders::Folders::clear_cache
look: the dialog of the storage
g1 * cli | with nothing else to do: the cache, the copies and the downloads can be emptied | cache | text terminal.cache_not_emptied | fn folders::Folders::clear_cache
w: cache=<emptied>

## rules
R-1 | the index of the records runs by itself; nothing stops it but closing the file or the list | fn files::track::Job::start_index; files::track::Job::cancel | at T-15; T-17
R-2 | a file of lines of less than 64 MiB is indexed on one thread; a larger one on all cores but one, at least one; a document on one thread | fn files::track::Pools::for_file_of; files::track::Job::index_now | at T-15
R-3 | at most 32 lists inside documents are indexed at once; a file never waits | fn files::track::index; server::work::Work::new | at T-15
R-4 | the progress of the records is told at most about 8 times a second: to all tabs for a file, to the tabs that show it for a list | fn files::track::index_once; files::track::Job::report | at T-15; T-17
R-5 | why the index of the records ended early is told once, unless the file has changed on the disk, also to a tab that comes later when it is that of a file; its state is failed, and the passes on it are ended | fn files::track::index; files::track::Job::missed_failure | at T-18
R-6 | after a failure the records are started again when the file grows, a view is opened, an export or its preview begins, or a build of a field begins; scrolling in an open view and its running count do not start them | fn files::track::Job::keep_indexing; files::track::Job::run_index; files::Files::start_track | at T-19
R-7 | without a session, only the index of a file of lines of 256 MiB or more is kept, in the index cache; a document keeps none, and the copy of piped data keeps none; the command `export` reads and writes the index cache too | fn core::jsonl::Kept::takes; files::Files::read | at T-16; T-17
R-8 | the index cache takes at most 1 GiB; the indexes that were used longest ago are deleted first | fn core::jsonl::cache::save_in_cache | at T-17
R-9 | in a session, the index of the records is kept for a file of lines, and for a list in a document, of 1 MiB or more; nothing else is removed for it | fn core::jsonl::Kept::takes; core::doc::saved::SavedIn::takes | at T-16; T-17
R-10 | of a file that grows, the index in the session is written at most once a minute, once more when that time is over, and before the session is left | fn core::jsonl::Lines::save; files::track::Job::start_index; files::track::Files::save_when_due; files::restore::File::save_growth | at T-17; T-20
R-11 | a saved index of the records is used only for a file with the same size, time and first and last part, in the index cache also with the same path; in a session a file of lines that has only grown goes on where it ended; one that is damaged is deleted and built again | fn core::jsonl::cache::load; core::jsonl::cache::read; files::restore::match_with_folder | at T-16
R-12 | the indexed field of a path is the names at its start: for items[].price it is items | fn core::fields::indexed_field | at T-1
R-13 | a field that is ready stays as it is when it is asked for again | fn files::indexes::Files::index_fields | at T-1
R-14 | an index on a field also serves what is in it; a view of a filter names no field that one serves, in any state | fn files::indexes::Files::unindexed | at T-1; T-2; T-3
R-15 | the answer of index.create, index.stop and index.delete is empty; index.updated follows it, to the tab that asked and the tabs that show the container | fn session::indexes::answer_and_tell; files::indexes::Files::send_indexes | at T-1; T-2; T-3; T-4; T-5
R-16 | the fields of a container are built in one pass over the file, which reads only the chunks that an index does not have | fn files::indexes::Files::begin_to_build; core::fields::build::Build::do_chunk | at T-1; T-7
R-17 | at most 2 builds run at once; the others wait and are shown as building; a ready index that only follows its file needs no turn | fn files::indexes::Files::begin_to_build; files::indexes::follow | at T-1; T-2; T-3; T-7
R-18 | a list in a document is built only once the index of the records of the document is done | fn files::indexes::Files::track_of | at T-1; T-7
R-19 | the build of a field also starts the index of the records when that is not complete | fn files::indexes::Files::begin_to_build | at T-1; T-19
R-20 | a field whose index on the disk is complete is ready without a pass | fn files::indexes::Files::settle_with | at T-7; T-9
R-21 | the index of a list in a document is held until it is ready; that of a file is held as long as the file is open, so that growth reaches it | fn files::indexes::Files::build_is_done | at T-9
R-22 | index.stop stops every index of the container that is being built; with nothing being built it does nothing | fn files::indexes::Files::stop_indexes | at T-4
R-23 | stopped and failed are not written into the session: when the file is opened or read again, the fields that the session names are building | fn files::indexes::File::want_indexes; files::indexes::Files::stop_indexes | at T-4; T-7; T-8
R-24 | of several fields that are deleted at once, the one that cannot be deleted and those after it stay; a field without an index is passed over | fn files::indexes::Files::delete_indexes | at T-5
R-25 | an index that takes more than half of the bytes that it covers is given up once it covers 64 chunks: it is deleted, its field leaves the session, and the others are built again; its message is "An index on {field} would take more than half as much space as the file" until the file is read or opened again | fn core::fields::part::Part::is_too_large; core::fields::build::Build::write; files::indexes::Files::is_refused | at T-12
R-26 | all indexes on fields of all sessions of the folder take at most 50 GB; with no room, every index that is being built fails and stays in the session | fn files::indexes::FieldFolders::open; core::fields::room::Room::take; files::indexes::Files::is_refused | at T-1; T-12
R-27 | a value whose JSON text is longer than 1,024 bytes is not kept in an index | fn core::column::values::ColumnBuilder::add | at T-9
R-28 | the last chunk of a file of lines is never kept in an index of a field, so a filter reads it from the file | fn core::fields::build::can_be_final; files::indexes::Files::settle_with | at T-9
R-29 | when a build has read a file that changed meanwhile, the indexes of the container are deleted; they are built again when the file is the same again or read anew | fn files::indexes::Files::are_proven | at T-9
R-30 | a container that turns out to be smaller than 256 MiB shows no indexes of fields and has none on the disk; the session still names its fields | fn files::indexes::Files::is_too_small | at T-7; T-12
R-31 | the folder of a file cannot be used when its old indexes cannot be deleted, or when index.rebuild deleted them and then failed: "The old indexes of this file cannot be deleted"; when the copy in the session is another one: "The copy in the session is another one. Reload the file first."; when the state cannot be written: "What the session knows of this file cannot be written" | fn files::restore::File::home | at T-12
R-32 | a build that waits for the state of its file to be written waits as building | fn files::indexes::Files::begin_to_build; files::restore::File::home | at T-1; T-7
R-33 | a fault in a look at the indexes of a container fails them: "This is a fault of bigjson" | fn files::indexes::follow | at T-12
R-34 | the lists of an index of a file that goes on growing are written at most once a minute | fn files::indexes::Files::build_is_done | at T-9; T-10
R-35 | a filter reads the indexes for a test that reads indexed fields, also with $line or $bytes; a test that reads a path without one, $raw, $key or the text of the whole record reads the file | fn core::cond::columns::plan::Planner::test; core::cond::columns::plan::Reads::operand; core::cond::columns::plan::plan
R-36 | what is built of an index answers in every state; the chunks that it does not have are read from the file | fn files::indexes::Reader::get; core::fields::FieldIndexes::reader
R-37 | no filter reads an index of a field while the file on the disk has changed and is not read again | fn files::indexes::File::pause_indexes; files::indexes::Indexed::pause
R-38 | a view of a filter names up to 4 fields that it reads, that have no index and could have one; none in a small container, in a list inside a record, or with 16 indexed | fn files::indexes::Files::unindexed
R-39 | the row of a file shows the progress of its records, and nothing of the indexes of fields | fn sidebar#mountFiles | at T-15; T-17
R-40 | a state that somebody else wrote gives at most 16 fields to a container, and only paths of fields | fn files::indexes::File::want_indexes | at T-7
R-41 | a session that is made from the open files has the indexed fields of the files of the session before, and builds them anew | fn files::switch::Making::plan | at T-8
R-42 | after index.rebuild the fields that the session names are building, of the file itself and of all its lists, also those that were stopped or failed; one that was taken out as too large is not there | fn files::indexes::File::want_indexes | at T-6
R-43 | the index of a document with a syntax error is complete with the records before the error, and is not kept in the session | fn core::doc::value::List::finished | at T-17
R-44 | with something else to do, a cache that cannot be emptied is told in the terminal, and the program goes on | fn server::program::run | at A-3
R-45 | when a file is gone from its path, its indexes go on answering; only another file at its path stops them | fn files::watch::Files::tell_disk
R-46 | an open file is not in the open session when that names 500 files already, when its path cannot be written as text, or when it was still arriving through the pipe as the session was made | fn files::restore::Files::seat_for_new; files::switch::Making::plan | at T-1
R-47 | a build on a full disk fails with "There is not enough space for the index", and one that cannot write with "The index cannot be written: {reason:system}"; what is built stays and is used, the field stays in the session, and index.create reads only what is missing | fn files::indexes::failure_of_build; files::indexes::Files::give_up | at T-3; T-12
R-48 | with pending changes a filter goes on reading the indexes, which are of the file on the disk; records that were changed, added or deleted are looked at one by one as they are now | fn core::pass::chunk::Job::whole
R-49 | chunks that an index on a field has lost are built again, once until the file is opened or read again or a session is made: after a filter has met damage in them, or when the file has grown after somebody deleted the data file, which is then made again; a field that is building meanwhile is ready only with them | fn files::indexes::Files::look_for_lost_chunks; files::indexes::Files::has_lost_chunks; files::indexes::File::want_indexes; core::fields::part::Part::append | at T-9; T-10; T-11
R-50 | on Windows, an index file that another program has open is replaced or deleted as soon as that program lets it go, tried for up to 1 second; when the session is left, all files have that second together | fn core::saved::patiently_while; core::saved::is_held; core::saved::with_one_patience; files::switch::Files::leave | at T-7
R-51 | a list in a document that is opened before the state of its file is written into the session is held until then, also when nobody shows it any more, so that the index of its records can be saved; of each file the newest 8, and none when nothing of the file can be kept or it leaves the session | fn files::File::track_of; files::restore::File::hold_until_kept; files::restore::File::is_to_be_kept; files::restore::File::keep_from_now; files::indexes::File::has_no_home | at T-17
R-52 | with several files in view the status bar says "indexing {percent:plain}%", at most 99, by the bytes of all of them, and "indexed" when each is indexed to its end | fn statusbar#mountStatusBar | at T-15; T-17
R-53 | the count of a file for the list of files, of one that is one object by its keys, reads its indexes of fields as the filter of a view does, or goes on from what a view with the same filter has counted, also after an edit; when it is done it asks for a look at damage | fn session::tally::One::open; session::tally::One::counted; session::filter::Filter::go_on | at T-11

## effects
E-1 | a file is closed | its indexes are deleted with its place in the session; when those of fields take room, the page asks before: "Its indexes ({size:bytes}) are deleted. {after:text}.", for a JSON Lines file with their number, as "Its index ({size:bytes}) is deleted. {after:text}." or "Its {count:number} indexes ({size:bytes}) are deleted. {after:text}.", with `Remove` (files, sessions) | fn sidebar#questionOf; files::restore::Files::forget | at T-14
E-2 | the session is left or another one is opened | the builds end; what is built stays in the folder of the session (sessions) | fn files::indexes::File::end_indexes; files::switch::Files::leave | at T-7
E-3 | a session is deleted or duplicated | deleting it deletes its indexes; a copy of it names the fields and has no index (sessions) | fn saved_sessions::SavedSessions::duplicate; saved_sessions::SavedSessions::delete
E-4 | the storage is cleared | "Indexes not used for 30 days", also those of files that are not in their session any more, and the index cache are deleted there (storage) | fn session::storage::clear_unused; session::storage::clear_cache
E-5 | a file of lines grows | its indexes go on with the new lines (file-changes) | fn files::watch::Files::grow | at T-10; T-20
E-6 | a file on the disk is another one | builds end and no filter reads its indexes of fields until it is the same again or read anew (file-changes) | fn files::watch::Files::tell_disk; files::indexes::File::pause_indexes
E-7 | a changed document is read again | the indexed fields move with their lists; those of a list that is gone leave the session (file-changes) | fn files::restore::move_places | at T-14
E-8 | pending changes are saved | the indexed fields go to the new file and are built anew (saving) | fn files::restore::Files::moves_to; files::passes::Files::let_go_of_saved | at T-8
E-9 | a file is read as another kind | the session forgets its indexed fields (files) | fn files::restore::Files::remember_again | at T-14

## fields
ContainerIndexes.records | IndexInfo | the index of the records
ContainerIndexes.fields | list of FieldIndexInfo | the indexes of fields, in the order in which they were asked for
ContainerIndexes.refused | session, small or inside | why no field can be indexed here; absent when one can
IndexInfo.state | building, ready, stopped or failed | the records are never stopped
IndexInfo.share | number from 0 to 1 | the part that is done
IndexInfo.bytes | number | what it takes in the folder of the session; 0 for the records without a session
IndexInfo.builtAt | milliseconds or null | records: when the index was written into the session; a field: when it was last complete
IndexInfo.message | text | why it has failed
FieldIndexInfo.path | text | the field, as the field list writes it
IndexProgress.done | true or false | the index of the records is complete
OpenFile.indexes | number | what the indexes of fields of the file take
View.unindexed | list of paths | fields of a filter that could be indexed
ViewCount.fromIndex | number from 0 to 1 | the part of a count that indexes answered
state.files.indexed | list of container and fields | the indexed fields of a file, in the session
state.named.names | list of names | how a list in a changed document is found again

## events
index.progress | "indexing {percent:plain}%" | while the records are indexed, and when that is done
index.updated | nothing | when something about the indexes of a container has changed, and after a request
files.updated | nothing | when what the indexes of a file take has changed
