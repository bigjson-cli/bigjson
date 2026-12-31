# map: file-changes
release bigjson=01d68cf801c7ecc3e5ded3efeb869929703b60f5

## about
file change | what bigjson does when an open file is no longer on the disk what it read
disk banner | above the records, when a file in view is `changed` or `gone`
growth message | a short message when lines were added at the end of a JSON Lines file
command line | no option of its own; `bigjson export` does not watch, it looks at the end whether the bytes are the same

## objects
file | has one state on the disk, told to all tabs
view | keeps reading through the handle that was opened; reading the file again ends all views of it
counts of the files | the matches of each open file in the list of files; they are counted again when a file has `grown` or is read again
filter | when the file has `changed`, a count that still runs stops, and a finished one stays but lists no further records; new records are tested when it has `grown`
export | fails when the bytes that it read are no longer the same, on the page and on the command line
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
not_open | "The file was saved or read again, so nothing was changed. Try again." | text editing.nothing_changed
saving | "Wait until the save is done" | text editing.wait_for_save
busy | "{file} has {count:change}, which would be lost" | text editing.would_be_lost
not_found | "No file at {path}" | text files.not_found
no_permission | "You are not allowed to read {path}" | text files.no_permission
is_folder | "{path} is a folder" | text files.is_folder
read_failed | "The file cannot be read: {reason:system}" | text files.cannot_be_read
read_failed | "it is not a regular file" | text files.not_regular
encoding | "This file is {found}. bigjson reads UTF-8 only." | text files.encoding
encoding | "not text" | text files.not_text

## transitions

### T-1 none,grown,changed,gone>grown
actor: system
when: a look finds a larger JSON Lines file at the path, with the same first 64 KiB and the same 64 KiB where it ended before; also when it is another file
who: the server
screen: the growth message; no banner
fn: files::watch::Files::check; files::watch::Files::look; files::watch::Files::grow; files::track::Job::report
look: the number of records, and the growth message
w: FileChanged.what=grown; FileChanged.added=<records that came, absent when the number before was not known>; FileChanged.canSaveAs=true
ev: index.progress; files.updated; file.changed
fx: the index of the records goes on from where it ended (indexes); paused indexes on fields go on (indexes); filters test the new records (filters); a profile that is out of date is made again (schema); a later save asks first (saving); what `changed` or `gone` had refused is allowed again (editing, saving)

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
when: a look finds another file at the path, such as one that was renamed onto it, or a folder, while the open one still reads as before
who: the server
screen: the disk banner with `Reload`
fn: files::watch::Files::check; files::watch::Files::look; files::watch::Files::tell_disk
look: the disk banner
w: FileChanged.what=changed; FileChanged.canSaveAs=true
ev: file.changed
fx: stops the counts that still run (filters); pauses its indexes on fields (indexes); pending changes can still be made, and saved with Save as, but not in place (editing, saving)

### T-4 none,grown,changed,gone>changed
actor: system
when: a look finds what T-1 needs, but the last line had no end, and a pending change needs that line
who: the server
screen: the disk banner with `Reload`
fn: files::watch::Files::look; files::watch::Files::grow; files::watch::Files::tell_disk
look: the disk banner
w: FileChanged.what=changed; FileChanged.canSaveAs=<false when the open file itself has grown, true when the longer one is another file>
ev: file.changed
fx: stops the counts that still run (filters); pauses its indexes on fields (indexes); refuses Save, and without `canSaveAs` also Save as and new pending changes (saving, editing)

### T-5 none,grown,changed,gone>changed
actor: system
when: Save or Save as finds other bytes in the open file, although its size and its time are the same
who: the server
screen: the disk banner with `Reload`
fn: files::save::Files::why_not_saved; files::watch::Files::has_changed; files::watch::Files::tell_disk
look: the disk banner
w: FileChanged.what=changed; FileChanged.canSaveAs=false
ev: file.changed
fx: stops the counts that still run (filters); pauses its indexes on fields (indexes); refuses new pending changes (editing); refuses Save and Save as (saving)

### T-6 none,grown,changed>gone
actor: system
when: a look finds no file at the path
who: the server
screen: the disk banner, with `Save as…` while the open handle reads as before
fn: files::watch::Files::check; files::watch::Files::look; files::watch::Files::tell_disk
look: the disk banner
w: FileChanged.what=gone; FileChanged.canSaveAs=<whether the open handle still reads the same bytes>
ev: file.changed
fx: filters and indexes go on over the open handle, unless `changed` has ended them before (filters, indexes); new pending changes can be made, also when `changed` had refused them (editing); refuses Save, and without `canSaveAs` also Save as (saving)

### T-7 changed,gone>none
actor: system
when: a look finds the file at the path the same as it was opened, or as it had grown to: the same size, time, first 64 KiB and last 64 KiB
who: the server
screen: nothing changes: the banner stays until the file is read again or another state is told
fn: files::watch::Files::look; files::indexes::File::go_on_with_indexes
look: nothing on the page
fx: paused indexes on fields go on (indexes); steps and saves are allowed again (editing, saving)

### T-8 none,grown,changed,gone>none "Reload"
actor: person
api: file.reload
perm: any
who: any tab
screen: `Reload` in the disk banner of a file that changed, not of one that was deleted, or in the dialog of a save that failed; in the menu of a file in the sidebar `Reopen as JSON` for a JSON Lines file and `Reopen as JSONL` for a JSON file, that also on a syntax error of a JSON file
fn: session::requests::Context::reload; files::Files::read_again; files::Files::put_back
read: file.reload [file]
look: the records are read again and the banner goes
g1 * page | there are no pending changes, or the user has said yes | the changes of the file | text editing.would_be_lost page pending.read_again | fn saveas#reloadFile
g2 * not_open | the file is open | FileReload.file | text files.file_not_open | fn files::hub::Hub::file
g3 * saving | no save of the file runs | the file | text editing.wait_for_save | fn files::pending::File::may_be_dropped
g4 * busy | there are no pending changes, or FileReload.drop names the last state of them | FileReload.drop | text editing.would_be_lost page pending.read_again | fn files::pending::File::may_be_dropped
g5 * not_found | there is a file at the path | the path | text files.not_found | fn browse::access::Access::resolve; core::source::SourceFile::open
g6 * is_folder | the path is no folder | the path | text files.is_folder | fn core::source::SourceFile::open
g7 * read_failed | it is a regular file, and no pipe or device | the path | text files.cannot_be_read | fn core::source::SourceFile::open
g8 * no_permission | the file may be read | the path | text files.no_permission | fn core::source::SourceFile::open
g9 * changed | the file is not cut while its first and last bytes are read | the file | text files.changed | fn core::source::SourceFile::open
g10 * encoding | it is UTF-8 text | the first 4 bytes | text files.encoding | fn core::source::first_record_offset
w: FileReload.drop=<the state of the changes that the user was asked about>; FileReload.as=<the other kind, only with `Reopen as`>
ev: files.updated
fx: ends all views of the file in all tabs (records); discards its pending changes and their undo history (editing); closes the record editor, and says that its text is lost (editing); the banner that another program still writes to the old file goes (saving); ends its filters, and applies the filter of a list again when it is shown (filters); ends its indexes on fields, and follows what the session kept (indexes)

## actions

### A-1 none,grown,changed,gone
actor: person
api: view.hint
perm: any
who: the tab that the user comes back to, for the file on its screen; with several files in view, for that of the first row
screen: the page gets the focus, or becomes visible again
fn: session#Session.#focused; session::requests::Context::hint; files::watch::Files::check
look: a banner or a message appears
g1 * page | at least one second has passed since the last look that this tab asked for | the tab | text - | fn session#Session.#focused
g2 * page | the file on the screen has a view, and the connection is open | the tab | text - | fn session#Session.#hint
g3 * not_open | the view is there | ViewHint.view | text files.list_not_open | fn files::hub::Hub::view

## rules
R-1 | the system watches the folder of each open file, not the folders below it, and each folder once; opening and closing of a file are not reported; no folder begins to be watched before the files of the start are open | fn files::watch::Watcher::watch; files::watch::watch_folders; files::watch::Watched::watch; files::watch::Files::pause_watching | at T-1; T-2; T-3; T-4; T-6; T-7
R-2 | a notice marks the files at its paths; one without a path, or that says notices were lost, marks all open files | fn files::watch::mark | at T-1; T-2; T-3; T-6
R-3 | when a file is opened, all open files of its folder are marked, so a change from before its folder was watched is found | fn files::watch::follow
R-4 | marked files are looked at 200 ms after the first notice, so a file that is written all the time is still followed; while the files of the start are opened they stay marked, and are looked at 200 ms after that | fn files::watch::look_at_marked; files::watch::Files::pause_watching | at T-1; T-2; T-3; T-4; T-6; T-7
R-5 | one thread looks at a file at a time; a change during a look causes another one | fn files::watch::Files::check
R-6 | files are also looked at after they are read again, when reading shows that the file is another one, before a save and after one that has failed, and after bigjson writes into its copy of piped data | fn files::Files::start_again; session::requests::Context::note_change; files::watch::Files::look_now; files::save::Files::why_not_saved; files::Files::write_own_copy
R-7 | only on macOS, which tells of a write when the writer closes the file, the open files are asked for their size and time once a second, without opening them, also when their folder is not watched or the watcher could not start, and one that has others than those known is marked, once for each; not while the files of the start are opened, and not when no file is open; on other systems there is no such timer: without notices of the system, a change is found by the look at the focus, which is only for the file on the screen, with several files in view for that of the first row, or by one of the other looks | fn files::watch::watch_folders; files::watch::follow; files::watch::ask_open_files; files::watch::Disk::ask; session#Session.#focused | at T-1; T-2; T-3; T-4; T-6; T-7
R-8 | a folder that cannot be watched, or a watcher that cannot start, is only written to the log, the first such folder alone; nothing is shown; the folder is tried again every 5 seconds, and when it is watched all open files are marked | fn files::watch::watch_folders; files::watch::Watcher::start; files::watch::follow; files::watch::Watched::begin; files::watch::Watched::try_again | at T-1; T-2; T-3; T-4; T-6; T-7
R-9 | a path that now is a link leading elsewhere counts as changed; one that leads nowhere as gone | fn files::watch::Files::state_on_disk | at T-2; T-3; T-6
R-10 | when the disk cannot be asked, or the file at the path may no longer be read, nothing is told and only the log has it | fn files::watch::Files::state_on_disk; files::watch::Files::look | at T-1; T-2; T-3; T-4; T-6; T-7
R-11 | a folder, or anything that is no file, at the path counts as changed | fn core::source::compare | at T-2; T-3
R-12 | a JSON Lines file that was empty has grown with the first bytes that are written to it; a file below 4 bytes, also an empty one, has changed when its first bytes are now a byte-order mark or no UTF-8 text | fn core::source::compare; core::source::has_grown | at T-1; T-2
R-13 | `changed` and `gone` are told once for each new pair of state and `canSaveAs`; a tab that connects later is told the present one | fn files::watch::Files::tell_disk; files::hub::Hub::tell_missed | at T-2; T-3; T-4; T-5; T-6
R-14 | a file that is the same again is not told: a tab keeps its banner, and a tab that connects then has none | fn files::watch::Files::look; files::watch::File::disk_event | at T-7
R-15 | after a save has found other bytes with the same size and time, a look never counts the file as the same again, and `canSaveAs` stays false; lines that are added later still count as grown | fn files::watch::Files::has_changed; files::watch::Files::look; files::watch::Files::tell_disk | at T-1; T-5; T-7
R-16 | `canSaveAs` is true when the open handle still reads the bytes that were opened, and no save has proven otherwise | fn files::watch::Files::tell_disk; core::source::SourceFile::is_intact | at T-3; T-4; T-6
R-17 | a look that comes at the end of a save waits for it, so the new file of the save is not told as a change | fn files::watch::Files::look
R-18 | what is added to a last line without an end waits for a step that is being made | fn files::watch::Files::grow | at T-1; T-4
R-19 | the page asks before it discards pending changes; when the server says `busy` because changes came meanwhile, it asks again | fn saveas#dropChanges | at T-8
R-20 | a refused read leaves the old state of the file open, with its banner | fn files::Files::read_again | at T-8
R-21 | the kind stays unless `Reopen as` names another one; with another kind no list of before is kept | fn files::Files::read_for; files#TabFile.take | at T-8
R-22 | the places stay: the file itself, with the record at the top, and the lists inside of it that were shown; the search and the filter stay too, but a file that is one object now has its own and not those of the lists, and one that is a list again has those of the lists; the views are opened anew, and not before the page knows what the file is now | fn session#Session.#reloaded; session#Session.#open | at T-8
R-23 | the request ends when the file is closed meanwhile, and the file is checked for a save and for pending changes again after it was read | fn session::requests::Context::begin_anew; files::Files::put_back | at T-8
R-24 | a change, an undo, a redo, a discard or the taking back of a single change that is asked for while this tab has the file read again waits for the answer: when the file was read again it is not sent, and the page says "The file was saved or read again, so nothing was changed. Try again."; when that was refused it is sent | fn changes#Changes.#sent; changes#Changes.#untilSure; changes#Changes.trust; session#Session.reload; session#Session.#holdBack | at T-8
R-25 | with a session, the lists get their new places in its state after the file was read again or saved; a tab that connects meanwhile gets its answer only then, and a further reload looks for the places only then | fn files::Files::replace; files::Files::read_for; files::save::Files::try_to_take_saved_in; session::requests::Context::hello | at T-8
R-26 | when a file that was read again is another one, a list inside of a JSON document is looked for by its name in it, and its record at the top and its folds are forgotten; when nothing has this name, for an item of a list, and for a list in a record of a file that is a list, the nearest list or the file around it is shown, and the page says "This part of the file is gone" when the list was on the screen; the same in another tab | fn files::Files::read_for; files::File::named; files#TabFile.take; files#TabFile.putBack; session#Session.#find; session#Session.#found; session#Session.#tellGone | at T-8

## effects
E-1 | lines were added | the page says "{count:record} was added" or "{count:record} were added", or "Records were added" when the number is not known; for a file that is not on the screen, and with several files in view for each but that of the first row, "{file}: {notification:text}"; nothing when no record is new (records) | fn banner#mountDiskBanner | at T-1
E-2 | more lines are added within 10 seconds of a message about the file | they are counted and told in one message when these seconds are over (records) | fn banner#mountDiskBanner | at T-1
E-3 | the file has changed or is gone | the banner stands above the records of that file: "{name:apart} changed on the disk. Reload it to see the new content." with `Reload`, or "{name:apart} was deleted. bigjson still shows what it had open." without it; with several files in view it is the file of the first row, or else the first one in view that has changed or is gone; for a file that is not in view nothing is shown until it comes into view (records) | fn banner#mountDiskBanner | at T-2; T-3; T-4; T-5; T-6
E-4 | the file has changed and has pending changes | the banner says "This file changed on the disk. Its pending changes cannot be applied to it." and has `Export pending changes` and `Reload`, but no `Save as…`, also when `canSaveAs`; with several files in view the name of the file stands in front (editing) | fn banner#mountDiskBanner | at T-2; T-3; T-4; T-5
E-5 | the file is gone and `canSaveAs` | the banner has `Save as…` (saving) | fn banner#mountDiskBanner | at T-6
E-6 | the file has changed | with one file in view, a count that is still running stops at "Counting stopped at {share:percent0}" in the status bar, with no message about it; with several, E-28 says what the counts show; a finished count and the records that are on the screen stay, but further records of the filter are refused with "The file changed since it was opened" until a filter is applied, also the same one once more, or the file is read again; with several files in view the same one is applied once more in each of them, and the refusal stands in a row of the file, as in E-30 (filters) | fn files::watch::Files::tell_disk; session::filter::tell_failure; session#Session.#windowFailed; session#Session.#isShown; session#Session.#openOthersAgain | at T-2; T-3; T-4; T-5
E-7 | the user comes back to a list whose count was stopped | its filter is applied again over what the open handle reads; with several files in view only in the file of the first row (filters) | fn session#Session.#show
E-8 | the file has changed | the records on the screen are not read again; what is fetched later without a filter comes from the open handle: the old bytes when the file is gone or was replaced, the bytes of now when it was written over in its place, or the message "The file changed since it was opened" when a record is not where it was; with several files in view the message stands in a row of the file, as in E-30, and the rows of the next file follow (records) | fn files::watch::Files::tell_disk; core::source::SourceFile::open; session::windows::or_changed; session#Session.#windowFailed; joined#Joined.next
E-9 | an export runs and the bytes that it read are no longer the same | it fails with "The file changed since it was opened"; lines added to a JSON Lines file, a deleted file and one that was replaced do not stop it, but see E-17 (exports) | fn session::export::Job::run; export::command::is_unchanged; files::indexes::File::is_as_it_was_read
E-10 | a preview of a query or of a bulk change finds other bytes | it is refused with the same message (queries, editing) | fn session::query::preview; session::bulk::Look::run
E-11 | a save of a file that has grown since it was opened | it asks first with "Save {file:apart} anyway?": "{file} is still being written to. What is added after the save is lost if that program keeps the file open." (saving) | fn files::save::Files::has_not_changed
E-12 | a save is refused with `changed`, also when the file is gone | "The file changed since it was opened" in the dialog "{file:apart} was not saved" has `Cancel`, `Save as…` while `canSaveAs`, `Export pending changes` and `Reload` (saving) | fn saveas#saveFailed
E-13 | the file has changed | the note that it had changed since the session was used goes away (sessions) | fn session#Session.#changedOnDisk
E-14 | the user clicks `Try again` in a row of a file in the list of several | the views of all files in view whose count had stopped or failed, that could not be opened, or whose file has changed or is gone since the view was opened, are opened anew over what the open handle reads; in the others only the records that could not be read are asked for again (records, filters) | fn session#Session.tryAgain; joined#Joined.retry; joined#Joined.moved
E-15 | a list is opened that a session had shown in one of its stages, and that stage is not there any more | the page says "The stages of this list are gone: the file has changed"; the filter that stood below the stage stays as a draft (filters) | fn session#Session.#join; session#Session.#opened; session#Session.#tellGone
E-16 | the file is read again while an export of it runs | the export ends and the page says "The export was stopped. Start it again." (exports) | fn files::hub::Hub::replace_file; session::tab::Tab::end_file | at T-8
E-17 | the file has changed while an export of matching records without a query runs | the export fails with "The file changed since it was opened", also when the file was only replaced; one that is started later goes through (exports) | fn files::watch::Files::tell_disk; export::Taken::write | at T-2; T-3; T-4; T-5
E-18 | another tab reads the file again | when the file is another one, this tab takes its banner away at once and opens its lists anew, that of a file that is not in view when it is shown; when it is the same or has only grown, a tab that has the file in view, alone or among several, asks whether its view is still there, and does so when it is not; without a view the banner goes when the file has another size; no message, but those of E-19 and R-26 (records) | fn session#Session.#takeFiles; session#Session.#hint; session#Session.#windowFailed; session#Session.#viewGone; session#Session.#show | at T-8; A-1
E-19 | the file is read again while the record editor is open | the page says "The file was saved or read again, and your text for a record is lost" (editing) | fn changes#Changes.dropEditor | at T-8
E-20 | the file is read again while the dialog of an export or a bulk change is open | the dialog closes with "The file was saved or read again. Open the dialog again." (exports, editing) | fn bulk#whyClosed | at T-8
E-21 | the file is gone and has pending changes, and the user closes it | the question does not say that the file on the disk stays as it is (editing) | fn saveas#lostOf | at T-6
E-22 | a pending change is made, undone, redone or discarded in a file that was written over in its place | it is refused with "The file changed since it was opened"; in a file that is gone or was replaced it is made (editing) | fn files::pending::File::may_step; files::watch::File::is_known_changed | at T-2; T-3; T-4; T-5; T-6
E-23 | another tab has saved the file or read it again, and this tab, before it knows, changes a record that it saw before, makes a bulk change, takes back a single change in the list of changes, or zooms into a value of a record with a pending change | it is refused with "The file was saved or read again, so nothing was changed. Try again." (editing) | fn changes#Changes.#request; session::changes::add; session::changes::revert; session::changes::find; session::changes::has_seen | at T-8
E-24 | the file has grown and its new profile comes while the card of a field is open | the new profile does not close the card while its field is still listed, and the card shows the new numbers; when the field is no longer listed, the card closes (schema) | fn sidebar#mountFields; sidebar#fieldCard | at T-1
E-25 | with several files in view one of them has grown or is read again | the fields of all files in view are asked for again, with the suggested filters and the offers of a filter (schema, filters) | fn session#Session.#reloaded; session#Session.#profileReady; session#Session.#loadProfile; commonfields#CommonFields.heard | at T-1; T-8
E-26 | none of several files in view can be read, as after they were cut to nothing | the list of fields and the suggested filters keep what they have for these files, and after another choice of files they say the reason, "The file changed since it was opened"; the fields come when one of them is read again (schema, filters) | fn commonfields#CommonFields.#ask; commonfields#CommonFields.heard; session#Session.#loadProfile | at T-2
E-27 | the file has grown or is read again while a search or a filter is applied | its matches are counted again for the list of files, in every tab, and the sums of the files in view with them (filters) | fn session::tally::One::look_again; tallies#Tallies.look; session#Session.#countFiles | at T-1; T-8
E-28 | the file has changed | a finished count in its row stays; one that still ran, or a later one that finds other bytes, ends with "cannot be counted" in the row, until the file is read again or another filter counts it; the status bar has the sum of the others without a share then, unless the view of the file has counted it to its end (filters) | fn session::tally::One::count; tallies#Tallies.of; tallies#Tallies.sum; filelist#wordsOf; statusbar#mountStatusBar | at T-2; T-3; T-4; T-5
E-29 | one of several files in view is one object after it was read again, with `Reload` or `Reopen as` | in the tab that asked for it, this file is shown alone, and a click on its name leads back to the others; in another tab it leaves the view, and the others stay, also when it was on the screen (files) | fn session#Session.#reloaded; session#Session.#takeFiles; session#Session.#stayInView; chosen#listChanged; chosen#viewOnly | at T-8
E-30 | with several files in view the view of a file cannot be opened, or records of it cannot be read | one row stands in their place, with the name of the file: "{file:data} cannot be shown: {reason:text}", and with `Try again`; when the user has gone to such a place, as with a number of a record, a message says it too (records) | fn onelist#ListPart.failed; dataview#Rows.failure; joined#Joined.#fail; session#Session.#openFailed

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
file.changed | "{count:record} were added" | a file has grown, after the new part is indexed; no message when no record is new
file.changed | "Records were added" | the same, when the number of records before was not known
file.changed | "{name:apart} changed on the disk. Reload it to see the new content." | a file has changed
file.changed | "This file changed on the disk. Its pending changes cannot be applied to it." | a file with pending changes has changed
file.changed | "{name:apart} was deleted. bigjson still shows what it had open." | a file is gone
index.progress | nothing | the index of the new part is done
files.updated | nothing | the size or the number of records of a file is another one, or a file was read again
