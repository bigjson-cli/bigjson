# map: file-changes
release bigjson=d3b2871a824bdd75420ffa112824f4ed94fe90bc

## about
file change | what bigjson does when an open file is no longer on the disk what it read
disk banner | above the records of the file on the screen, when it is `changed` or `gone`
growth message | a short message when lines were added at the end of a JSON Lines file
command line | no option of its own

## options
--read-only | files are watched as without it; the banner has neither `Export pending changes` nor `Save as…`
--root | a path that now leads outside of these folders counts as `changed`, and reading it again is refused

## objects
file | has one state on the disk, told to all tabs
view | keeps reading through the handle that was opened; reading the file again ends all views of it
filter | a count that still runs stops when the file has `changed`; a finished one stays; new records are tested when it has `grown`
export | fails when the bytes that it read are no longer the same
index | indexes on fields pause while the file has `changed`
pending changes | cannot be saved in place once the file has `changed` or is `gone`
session | a file that is read again is no longer marked as changed in it

## statuses
grown - open
changed - open
gone - open

## terms
"Reload" | FileReload | reads the file again from the disk under the same id

## codes
changed | "The file changed since it was opened" | text files.changed
not_open | "This file is not open" | text files.file_not_open
not_open | "This list is not open" | text files.list_not_open
saving | "Wait until the save is done" | text editing.wait_for_save
busy | "{file} has {count:change}, which would be lost" | text editing.would_be_lost
outside_root | "{path} is outside the folders given with --root" | text paths.outside_root
not_found | "No file at {path}" | text files.not_found
no_permission | "You are not allowed to read {path}" | text files.no_permission
is_folder | "{path} is a folder" | text files.is_folder
read_failed | "The file cannot be read: {reason:system}" | text files.cannot_be_read
encoding | "This file is {found}. bigjson reads UTF-8 only." | text files.encoding

## transitions

### T-1 none,grown,changed,gone>grown
actor: system
when: a look finds a JSON Lines file larger, with the same bytes at its start and where it ended before
who: the server
screen: the growth message; no banner
fn: files::watch::Files::check; files::watch::Files::look; files::watch::Files::grow; files::track::Job::report
look: the number of records, and the growth message
w: FileChanged.what=grown; FileChanged.added=<records that came, absent when the number before was not known>; FileChanged.canSaveAs=true
ev: index.progress; files.updated; file.changed
fx: the index of the records goes on from where it ended (indexes); paused indexes on fields go on (indexes); filters test the new records (filters); a profile that is out of date is made again (schema); a later save asks first (saving)

### T-2 none,grown,changed,gone>changed
actor: system
when: a look finds other bytes in the open file, or only another time: a document that grew, or a file that was cut or written over in its place
who: the server
screen: the disk banner with `Reload`
fn: files::watch::Files::check; files::watch::Files::look; files::watch::Files::tell_disk
look: the disk banner
w: FileChanged.what=changed; FileChanged.canSaveAs=false
ev: file.changed
fx: stops the counts that still run (filters); pauses its indexes on fields (indexes); refuses new pending changes (editing); refuses Save and Save as (saving)

### T-3 none,grown,changed,gone>changed
actor: system
when: a look finds another file at the path, such as one that was renamed onto it, while the open one still reads as before
who: the server
screen: the disk banner with `Reload`
fn: files::watch::Files::check; files::watch::Files::look; files::watch::Files::tell_disk
look: the disk banner
w: FileChanged.what=changed; FileChanged.canSaveAs=true
ev: file.changed
fx: stops the counts that still run (filters); pauses its indexes on fields (indexes); pending changes can still be made, and saved with Save as, but not in place (editing, saving)

### T-4 none,grown>changed
actor: system
when: lines are added after a last line without an end, and a pending change needs that line
who: the server
screen: the disk banner with `Reload`
fn: files::watch::Files::look; files::watch::Files::grow; files::watch::Files::tell_disk
look: the disk banner
w: FileChanged.what=changed; FileChanged.canSaveAs=false
ev: file.changed
fx: stops the counts that still run (filters); pauses its indexes on fields (indexes); Save and Save as are refused (saving)

### T-5 none,grown>changed
actor: system
when: a save finds other bytes in the file, although its size and its time are the same
who: the server
screen: the disk banner with `Reload`
fn: files::watch::Files::has_changed; files::watch::Files::tell_disk
look: the disk banner
w: FileChanged.what=changed; FileChanged.canSaveAs=false
ev: file.changed
fx: stops the counts that still run (filters); pauses its indexes on fields (indexes); refuses new pending changes (editing); no look can find the file the same again

### T-6 none,grown,changed>gone
actor: system
when: a look finds no file at the path
who: the server
screen: the disk banner, with `Save as…` while the open handle reads as before
fn: files::watch::Files::check; files::watch::Files::look; files::watch::Files::tell_disk
look: the disk banner
w: FileChanged.what=gone; FileChanged.canSaveAs=<whether the open handle still reads the same bytes>
ev: file.changed
fx: filters and indexes go on over the open handle, unless `changed` has ended them before (filters, indexes); Save in place is refused (saving)

### T-7 changed,gone>none
actor: system
when: a look finds the file at the path the same as it was opened: the same size, time, first 64 KiB and last 64 KiB
who: the server
screen: nothing changes: the banner stays until the file is read again
fn: files::watch::Files::look; files::indexes::File::go_on_with_indexes
look: nothing on the page
fx: paused indexes on fields go on (indexes); steps and saves are allowed again (editing, saving)

### T-8 none,grown,changed,gone>none "Reload"
actor: person
api: file.reload
perm: any
who: any tab
screen: `Reload` in the disk banner or in the dialog of a save that failed; `Reopen as JSON` and `Reopen as JSON Lines` in the menu of a file in the sidebar
fn: session::requests::Context::reload; files::Files::read_again; files::Files::put_back
read: file.reload [file]
look: the records are read again and the banner goes
g1 * page | there are no pending changes, or the user has said yes | the changes of the file | text editing.would_be_lost page pending.read_again | fn saveas#reloadFile
g2 * not_open | the file is open | FileReload.file | text files.file_not_open | fn files::hub::Hub::file
g3 * saving | no save of the file runs | the file | text editing.wait_for_save | fn files::pending::File::may_be_dropped
g4 * busy | there are no pending changes, or FileReload.drop names the last state of them | FileReload.drop | text editing.would_be_lost page pending.read_again | fn files::pending::File::may_be_dropped
g5 * outside_root | the path leads to a place inside of the folders of --root | the path | text paths.outside_root | fn browse::access::Access::resolve
g6 * not_found | there is a file at the path | the path | text files.not_found | fn browse::access::Access::resolve; core::source::SourceFile::open
g7 * no_permission | the file may be read | the path | text files.no_permission | fn core::source::SourceFile::open
g8 * is_folder | the path is no folder | the path | text files.is_folder | fn core::source::SourceFile::open
g9 * read_failed | it is a regular file that can be read | the path | text files.cannot_be_read | fn core::source::SourceFile::open
g10 * encoding | it is UTF-8 text | the first bytes | text files.encoding | fn core::source::first_record_offset
w: FileReload.drop=<the state of the changes that the user was asked about>; FileReload.as=<the other kind, only with `Reopen as`>
ev: files.updated
fx: ends all views of the file in all tabs (records); discards its pending changes and their undo history (editing); closes the record editor, and says that its text is lost (editing); ends its filters, and applies the filter of a list again when it is shown (filters); ends its indexes on fields, and follows what the session kept (indexes)

## actions

### A-1 none,grown,changed,gone
actor: person
api: view.hint
perm: any
who: the tab that the user comes back to, for the file on its screen
screen: the page gets the focus, or becomes visible again
fn: session#Session.#focused; session::requests::Context::hint; files::watch::Files::check
look: a banner or a message appears
g1 * page | at least one second has passed since the last look that this tab asked for | the tab | text - | fn session#Session.#focused
g2 * page | the file on the screen has a view, and the connection is open | the tab | text - | fn session#Session.#hint
g3 * not_open | the view is there | ViewHint.view | text files.list_not_open | fn files::hub::Hub::view

## rules
R-1 | the system watches the folder of each open file, not the folders below it, and each folder once; opening and closing of a file are not reported | fn files::watch::Watcher::watch; files::watch::watch_folders
R-2 | a notice marks the files at its paths; one without a path, or that says notices were lost, marks all open files | fn files::watch::mark | at T-1; T-2; T-3; T-6
R-3 | when a folder begins to be watched, its open files are marked, so a change from before is found | fn files::watch::watch_folders
R-4 | marked files are looked at 200 ms after the first notice, so a file that is written all the time is still followed | fn files::watch::look_at_marked
R-5 | one thread looks at a file at a time; a change during a look causes another one | fn files::watch::Files::check
R-6 | files are also looked at after they are read again, when reading shows that the file is another one, before a save, and after bigjson writes into its copy of piped data | fn files::Files::start_again; session::requests::Context::note_change; files::watch::Files::look_now; files::Files::write_own_copy
R-7 | there is no timer: without notices of the system, a change is found by the look at the focus, which is only for the file on the screen, or by one of the other looks | fn files::watch::watch_folders; session#Session.#focused
R-8 | a folder that cannot be watched, or a watcher that cannot start, is only written to the log; nothing is shown | fn files::watch::watch_folders; files::watch::Watcher::start
R-9 | a path that now is a link leading elsewhere, or outside of the folders of --root, counts as changed; one that leads nowhere as gone | fn files::watch::Files::state_on_disk | at T-2; T-3; T-6
R-10 | when the disk cannot be asked, nothing is told and only the log has it | fn files::watch::Files::state_on_disk; files::watch::Files::look
R-11 | a folder, or anything that is no file, at the path counts as changed | fn core::source::compare | at T-2
R-12 | a file that was empty has grown, whatever was written to it; a file below 4 bytes whose first bytes now say another encoding has changed | fn core::source::compare; core::source::has_grown | at T-1; T-2
R-13 | `changed` and `gone` are told once for each new pair of state and `canSaveAs`; a tab that connects later is told the present one | fn files::watch::Files::tell_disk; files::hub::Hub::tell_missed | at T-2; T-3; T-4; T-5; T-6
R-14 | a file that is the same again is not told: a tab keeps its banner, and a tab that connects then has none | fn files::watch::Files::look; files::watch::File::disk_event | at T-7
R-15 | after a save has found other bytes with the same size and time, a look never counts the file as the same again | fn files::watch::Files::has_changed; files::watch::Files::look | at T-5
R-16 | `canSaveAs` is true when the open handle still reads the bytes that were opened, and no save has proven otherwise | fn files::watch::Files::tell_disk; core::source::SourceFile::is_intact | at T-3; T-6
R-17 | a look that comes at the end of a save waits for it, so the new file of the save is not told as a change | fn files::watch::Files::look
R-18 | what is added to a last line without an end waits for a step that is being made | fn files::watch::Files::grow | at T-1; T-4
R-19 | the page asks before it discards pending changes; when the server says `busy` because changes came meanwhile, it asks again | fn saveas#dropChanges | at T-8
R-20 | a refused read leaves the old state of the file open, with its banner | fn files::Files::read_again | at T-8
R-21 | the kind stays unless `Reopen as` names another one; with another kind no list of before is kept | fn files::Files::read_for; files#TabFile.take | at T-8
R-22 | the places stay: the list, the text of its filter, its stages and the record at the top; the views are opened anew | fn session#Session.#reloaded; session#Session.#open | at T-8
R-23 | the request ends when the file is closed meanwhile, and the file is checked for pending changes again after it was read | fn session::requests::Context::begin_anew; files::Files::put_back | at T-8

## effects
E-1 | lines were added | the page says "{count:record} were added", or "Records were added" when the number is not known; for a file that is not on the screen "{file}: {notification:text}"; nothing when no record is new (records) | fn banner#mountDiskBanner | at T-1
E-2 | more lines are added within 10 seconds of a message about the file | they are counted and told in one message after that (records) | fn banner#mountDiskBanner | at T-1
E-3 | the file has changed or is gone | the banner stands above the records of that file: "This file changed on the disk. Reload it to see the new content." with `Reload`, or "This file was deleted. bigjson still shows what it had open." (records) | fn banner#mountDiskBanner | at T-2; T-3; T-4; T-5; T-6
E-4 | the file has changed and has pending changes | the banner says "This file changed on the disk. Its pending changes cannot be applied to it." and has `Export pending changes` and `Reload` (editing) | fn banner#mountDiskBanner | at T-2; T-3; T-4; T-5
E-5 | the file is gone and `canSaveAs` | the banner has `Save as…` (saving) | fn banner#mountDiskBanner | at T-6
E-6 | the file has changed | a count that is still running stops at "Counting stopped at {share:percent0}", with no message about it; a finished count and the records that it listed stay (filters) | fn files::watch::Files::tell_disk; session::filter::tell_failure | at T-2; T-3; T-4; T-5
E-7 | the user comes back to a list whose count was stopped | its filter is applied again over what the open handle reads (filters) | fn session#Session.#show
E-8 | the file has changed | the records on the screen are not read again; what is fetched later comes from the open handle, also from a file that is gone or was replaced (records) | fn files::watch::Files::tell_disk; core::source::SourceFile::open
E-9 | an export runs and the bytes that it read are no longer the same | it fails with "The file changed since it was opened"; lines added to a JSON Lines file and a deleted file do not stop it (exports) | fn session::export::Job::run; files::indexes::File::is_as_it_was_read
E-10 | a preview of a query or of a bulk change finds other bytes | it is refused with the same message (queries, editing) | fn session::query::preview; session::bulk::Look::run
E-11 | a save of a file that has grown since it was opened | it asks first: "{file} is still being written to. What is added after the save is lost if that program keeps the file open." (saving) | fn files::save::Files::has_not_changed
E-12 | a save is refused with `changed` | the dialog "{file:apart} was not saved" has `Cancel`, `Save as…` while `canSaveAs`, `Export pending changes` and `Reload` (saving) | fn saveas#saveFailed
E-13 | the file has changed | the note that it had changed since the session was used goes away (sessions) | fn session#Session.#changedOnDisk
E-14 | the file has grown or changed | the counts of its stages are asked for again (stages) | fn stages#Stages.constructor
E-15 | the file is read again and the stages of the list on the screen are gone | the page says "The stages of this list are gone: the file has changed" (stages) | fn stages#Stages.takeFirst
E-16 | the file is read again while an export of it runs | the export ends and the page says "The export was stopped. Start it again." (exports) | fn files::hub::Hub::replace_file; session::tab::Tab::end_file | at T-8

## fields
FileChanged.file | number | the open file
FileChanged.what | FileChange | grown, changed, gone
FileChanged.added | number | records added, only with `grown`; absent when the number before was not known
FileChanged.canSaveAs | boolean | the bytes that were opened can still be read
FileReload.file | number | the open file
FileReload.drop | number | the state of the pending changes that may be lost
FileReload.as | FileKind | the kind to read it as; absent: the same
ViewHint.view | number | a view of the file on the screen
ViewHint.focus | boolean | the user is back at the page

## events
file.changed | nothing | a file has grown, after the new part is indexed
file.changed | "This file changed on the disk. Reload it to see the new content." | a file has changed
file.changed | "This file was deleted. bigjson still shows what it had open." | a file is gone
index.progress | nothing | the index of the new part is done
files.updated | nothing | the size or the number of records of a file is another one, or a file was read again
