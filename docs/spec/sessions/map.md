# map: sessions
release bigjson=01d68cf801c7ecc3e5ded3efeb869929703b60f5

## about
session | a named piece of work: files, those in view, places in them, search, filters, queries, stages, indexes and copies
session button | in the top bar, beside the name bigjson; its menu has the actions, and the five other sessions used last
dialog "Sessions" | `All sessions…` in the menu of the session button and on the empty screen, or the keys Shift S
empty screen | the five sessions used last, below "Continue with", only without a session and without a file
dialog "Storage" | `Storage…` in the menu of the session button and in the drawer `Indexes`
command line | --session, --session-dir, --sessions

## options
--session | opens the session with this name, or makes it; files that are given too are added to it
--session-dir | the folder of sessions; a relative one counts from the folder of the start; it is made if it is not there
--sessions | lists the sessions of the folder, one on a line, and ends
--yes | lets a manifest, folders and a list of paths name more than 100 files, at most 500
--as | the kind of the files of the command line; the session keeps it
--from-pipe | with a session, the copy of the data belongs to it and stays when bigjson ends; without one it is deleted then
--clear-cache | empties the index cache, the copies outside of sessions and the downloads, and nothing in a session; without files, --session and --sessions it then ends the program
--no-cache | changes nothing here: the indexes of a session are read and kept as without it

## objects
file | a session names at most 500; each has a key in it, and an open one belongs to at most one session
index | the indexes of a file lie in the folder of the session, below the key of the file
filter | the history of filters and of queries is that of the open session, else that of the user
stage | the trees of stages that an older bigjson has made are kept with the place of their list; the page makes none
copy | data of a pipe, and dropped files, lie in the folder of the open session
export | one that runs is a reason to ask before all files are closed

## collections
data=<data folder of the user>
sessions=<data>/sessions
session=<sessions>/<id>
state=<sessions>/<id>/session.jsonl
new_state=<sessions>/<id>/session.jsonl.new
lock=<sessions>/<id>/lock
indexes=<sessions>/<id>/indexes/<key of the file>
copies=<sessions>/<id>/copies
new=<sessions>/.new-<8 hex digits>
deleted=<sessions>/.deleted-<8 hex digits>
ignore=<sessions>/.gitignore
secret=<data>/key

## statuses
free - open
open "open" open
elsewhere "open elsewhere" open
damaged "cannot be read" open

## kinds
is_own - | the seal in the state is right for the secret of this user and the id of the session
is_given - | the folder of sessions was given with --session-dir
is_project - | is_given, and the folder around it is not the root of a drive, not the home folder or one around it, and neither holds the data folder of bigjson nor lies in it
is_held - | of a file: somebody else named it, or its link leads out of the project now, and the user has not allowed it yet
is_link - | of a held file: its link is the only reason, in a session of the user

## terms
"No session" | OpenSession | no session is open in this bigjson
"open" | SessionState::Open | open in this bigjson, for all its tabs
"open elsewhere" | SessionState::Elsewhere | another bigjson holds the lock
"open in another bigjson" | SessionState::Elsewhere | the same, in the list of --sessions
"cannot be read" | SessionState::Damaged | the state cannot be read
"cannot be read" | SessionState::Damaged | the same, in the list of --sessions
"Not opened: somebody else made this session" | Held::Held | a file that is held
"Not opened: a link leads out of the project now" | Held::Link | a file that is_link
"Indexes not used for 30 days" | StorageKind::Unused | indexes of sessions not used for 30 days, and of files that are not in their session any more

## codes
not_found | "There is no such session" | text sessions.no_such_session
not_found | "One of these files is not a missing file of this session" | text sessions.not_missing
session_busy | "The session {name} is open in another bigjson" | text sessions.open_elsewhere
session_damaged | "The session {name} cannot be read: {reason:text}" | text sessions.cannot_be_read
session_damaged | "{name} in its folder is a link, or of another kind" | text sessions.link_in_folder
session_damaged | "its state has more than {max:bytes}" | text sessions.state_too_large
session_damaged | "its lock is a link or a folder" | text sessions.lock_is_no_file
session_damaged | "a path in it leads outside of its project" | text sessions.leads_outside
session_damaged | "it is not as expected: {error:system}" | text sessions.not_as_expected
session_damaged | "{name} is not as expected: {error:system}" | text sessions.field_not_as_expected
session_damaged | "the field {name} is missing" | text sessions.field_missing
session_damaged | "a field is there twice" | text sessions.field_twice
session_damaged | "it is not UTF-8: {error:system}" | text sessions.not_utf8
session_damaged | "it has more than {max:number} values" | text sessions.too_many_values
session_damaged | "it was made by a newer version of bigjson" | text sessions.newer_version
session_damaged | "it does not say its format" | text sessions.no_format
session_damaged | "its name is not allowed" | text sessions.name_not_allowed
session_damaged | "it has more than {max:file}" | text sessions.more_files_than
session_damaged | "two files have the same key" | text sessions.same_key
session_damaged | "the name of a copy is not one of bigjson" | text sessions.foreign_copy_name
session_damaged | "the key of a file is not one of bigjson" | text sessions.foreign_key
session_damaged | "a file has no path, or two" | text sessions.no_path_or_two
session_damaged | "it does not say where a file came from" | text sessions.no_origin
session_damaged | "an object" | text sessions.an_object
no_session | "No session is open. Save the open files as a session first." | text sessions.none_open
busy | "The session {name} is open" | text sessions.is_open
busy | "{file} has pending changes. Discard them and switch?" | text editing.discard_and_switch
busy | "{file} and {others:number} other file have pending changes. Discard them and switch?" | text editing.discard_all_and_switch
busy | "{file} and {others:number} other files have pending changes. Discard them and switch?" | text editing.discard_all_and_switch
busy | "{file} is being saved. Stop the save, discard the changes and switch?" | text editing.stop_save_and_switch
busy | "{files:text} are being saved. Stop the save, discard the changes and switch?" | text quitting.stop_all_and_switch
busy | "Stop the save and switch?" | text quitting.stop_and_switch
busy | "A change is being made. Stop it and switch?" | text quitting.stop_change_and_switch
busy | "Switch, and lose all of it?" | text quitting.lose_all
busy | "{file} is being saved" | text quitting.is_saved
busy | "{files:text} are being saved" | text quitting.are_saved
busy | "{file} has pending changes" | text quitting.has_changes
busy | "{files:text} have pending changes" | text quitting.have_changes
busy | "{file} and {others:number} other file" | text quitting.name_and_others
busy | "{file} and {others:number} other files" | text quitting.name_and_others
busy | "A change is being made" | text quitting.change_runs
busy | "a change is being made" | text quitting.a_change_runs
busy | "An export is running" | text quitting.export_runs
busy | "an export is running" | text quitting.an_export_runs
busy | "Piped data is still arriving" | text quitting.data_comes
busy | "piped data is still arriving" | text quitting.data_still_comes
busy | "The piped data is in no session" | text quitting.data_in_no_session
busy | "the piped data is in no session" | text quitting.piped_in_no_session
busy | "it is in no session" | text quitting.it_in_no_session
busy | "{file} has {count:change}, which would be lost" | text editing.would_be_lost
saving | "Wait until the save is done" | text editing.wait_for_save
busy | "An export is running. Stop it and switch?" | text sessions.export_running
busy | "Piped data is still arriving. Stop reading it and switch?" | text sessions.input_open
busy | "The piped data is in no session. Delete it and switch?" | text sessions.piped_in_no_session
unsaved | "The session {name} cannot be saved: {reason:system}. Switch and lose what changed?" | text sessions.unsaved_switch
unsaved | "{first}, and the session {name} cannot be saved: {reason:system}. {question:text}" | text sessions.and_unsaved
busy | "Switch, and lose both?" | text sessions.lose_both
unsaved | "Continue without it, and lose what changed?" | text sessions.go_on_and_lose
busy | "Piped data is still arriving. Save without it?" | text sessions.data_still_coming
bad_name | "A name has 1 to {max:character}, without / and \" | text sessions.name_length
exists | "There is a session {name} already" | text sessions.name_taken
too_large | "The session has no room for this name. Remove a file or a starred filter first." | text sessions.no_room_for_name
too_large | "a session has room for {max:bytes}" | text sessions.room_in_bytes
too_large | "a session has room for {max:number} values" | text sessions.room_in_values
too_large | "a session has at most {max:file}" | text sessions.too_many_files
too_large | "The session has no room for the stages of {lists:number} list in {file}. They are gone when you close the file, leave the session or end bigjson." | text sessions.no_room_for_stages
too_large | "The session has no room for the stages of {lists:number} lists in {file}. They are gone when you close the file, leave the session or end bigjson." | text sessions.no_room_for_stages
too_large | "The session does not remember {name}: {reason:text}" | text sessions.not_remembered
write_failed | "The session does not remember {name}: {reason:text}" | text sessions.not_remembered
write_failed | "The session cannot be saved: {reason:system}" | text sessions.not_saved
write_failed | "its path is not valid UTF-8" | text sessions.path_not_utf8
write_failed | "its filters and queries with a star take too much room" | text sessions.stars_too_large
write_failed | "its folder for copies is a link or a file" | text sessions.copies_is_no_folder
write_failed | "The session cannot be saved: it has no folder for copies" | text sessions.no_folder_for_copies
write_failed | "The session {name} cannot be locked: {error:system}" | text sessions.not_locked
write_failed | "The session cannot be deleted: {error:system}" | text sessions.not_deleted
write_failed | "The disk does not answer, so bigjson ends without waiting for it. The last changes of the session may be missing." | text sessions.ends_without_disk
write_failed | "The session cannot be saved: a copy cannot be copied: {error:system}" | text copies.copy_not_saved
write_failed | "This file cannot be copied into the session: {error:system}" | text copies.file_not_copied
no_space | "There is not enough space to copy the copies into the session" | text copies.no_space_for_copies
no_space | "There is not enough space to copy this file into the session" | text copies.no_space_for_file
read_failed | "This session was open here just now, and something still reads its files: the disk may not answer. Try again in a moment." | text sessions.still_held
read_failed | "The system lets bigjson open no more files" | text files.no_handles
cancelled | "Another session was opened" | text sessions.another_opened
cancelled | "Another session was opened meanwhile, so this file was not opened" | text sessions.opened_meanwhile
cancelled | "The request was stopped" | text files.stopped
outside_root | "Not opened: somebody else made this session" | text files.made_by_another
outside_root | "Not opened: a link leads out of the project now" | text files.link_leads_out
internal | "The folder {path} cannot be used for sessions: {error:system}" | text sessions.folder_unusable
internal | "The folder of sessions, {path}, cannot be used: {reason:system}" | text sessions.folder_of_sessions_unusable
internal | "{count:number} sessions have the name {name}. The one that was used last is open." | text sessions.same_name
internal | "The folder of the session {name} knows no locks. Do not open it in another bigjson at the same time: both would lose changes." | text sessions.no_locks
internal | "{count:file} was not opened. {who:text}." | text sessions.not_opened
internal | "{count:file} were not opened. {who:text}." | text sessions.not_opened
internal | "The page asks for each of them" | text sessions.page_asks
internal | "Somebody else made this session, so the page asks for each of them" | text sessions.page_asks_as_another_made_it
internal | "it is a link or a file" | text sessions.link_or_file
internal | "Too many requests of this tab are waiting" | text sessions.too_many_requests
internal | "The secret for your sessions, {path}, cannot be used: {reason:system}" | text terminal.secret_unusable
internal | "it is damaged; if you delete it, bigjson makes a new one, and your sessions count as made by somebody else" | text terminal.secret_damaged
internal | "The session does not remember {name}: {reason:text}" | text sessions.not_remembered
internal | "its path is not a full one" | text sessions.path_not_full
internal | "it is not a copy of bigjson" | text sessions.not_own_copy
internal | "it has no key of its own" | text sessions.no_own_key
bad_request | "The message cannot be read: {reason:system}" | text terminal.message_unreadable
bad_request | ""path" is there only with "move", which is for one file" | text sessions.path_only_with_move

## transitions

### T-1 none>open "Create"
actor: person
api: session.create
perm: any
who: any tab
screen: `New session…` in the menu of the session button or in the dialog of sessions, with `Start empty` or without an open file
fn: session::switch::create; session::switch::create_empty; saved_sessions::SavedSessions::create; files::switch::Files::switch_to
read: session.list [name]
look: the names in the dialog of sessions
g1 * page | the name has 1 to 64 characters, without a control character, `/` and `\` | SessionCreate.name | text sessions.name_length | fn sessionspanel#nameField
g2 * bad_name | the same, asked by the server | SessionCreate.name | text sessions.name_length | fn saved_sessions::names::checked_name
g3 * internal | when nothing has to be asked: the secret of the user can be read, or made | secret | text terminal.secret_unusable | fn folders::Folders::seal
g4 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
g5 * exists | no session has this name, in any case of the letters | SessionInfo.name | text sessions.name_taken | fn saved_sessions::SavedSessions::check_free
g6 * busy | no file is being saved, or the user has said yes | files | text editing.stop_save_and_switch; quitting.stop_all_and_switch; quitting.stop_and_switch page pending.switch_while_saving; pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question
g7 * busy | no other file has pending changes, or the user has said yes | files | text editing.discard_and_switch; editing.discard_all_and_switch page pending.switch_with_changes; pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::pending::question_for
g8 * busy | no change is on its way for more than half a second, or the user has said yes | the changes of all tabs | text quitting.stop_change_and_switch page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question
g9 * busy | no export runs, or the user has said yes | the exports of all tabs | text sessions.export_running page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question
g10 * busy | no piped data is still arriving, or the user has said yes | the copy of standard input | text sessions.input_open page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::switch::Files::is_arriving
g11 * busy | the piped data is in a session, or the user has said yes | the copy of standard input | text sessions.piped_in_no_session page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::switch::Files::has_piped_in_no_session
g12 * unsaved | the session that is open can be written, or the user has said yes | state | text sessions.unsaved_switch; sessions.and_unsaved page session_dialogs.not_savable | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::switch::Files::unsaved
g13 * internal | after a yes: the secret of the user can be read, or made | secret | text terminal.secret_unusable | fn folders::Folders::seal
g14 * write_failed | the folder of the session can be written | new; session | text sessions.not_saved | fn saved_sessions::SavedSessions::build
w: new=<made, then renamed to session>; state=<name, no files, the starred filters and queries of the session that is open, else those of the user>; lock=<empty file>; ignore=<made with is_given, when nothing has its name>
ev: files.updated; session.updated
fx: closes the files that were open (files); discards their pending changes and stops their saves (file-changes); stops the exports (exports); ends the reading of standard input, and deletes what was piped in when no session has it (files)

### T-2 none>open "Save"
actor: person
api: session.create
perm: any
who: any tab
screen: `Save as session…` in the menu of the session button or in the drawer `Indexes`, without a session and with an open file; `New session…`, also while a session is open, with `Keep the open file` or `Keep the {count:number} open files`, whose button is `Create`
fn: session::switch::create; session::switch::create_from_open; saved_sessions::SavedSessions::create; files::switch::Files::make_from_open
read: session.list [name]
look: the names in the dialog of sessions
g1 * page | the name has 1 to 64 characters, without a control character, `/` and `\` | SessionCreate.name | text sessions.name_length | fn sessionspanel#nameField
g2 * bad_name | the same, asked by the server | SessionCreate.name | text sessions.name_length | fn saved_sessions::names::checked_name
g3 * internal | the secret of the user can be read, or made | secret | text terminal.secret_unusable | fn folders::Folders::seal
g4 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
g5 * exists | no session has this name, in any case of the letters | SessionInfo.name | text sessions.name_taken | fn saved_sessions::SavedSessions::check_free
g6 * write_failed | the folder of the session can be written | new; session | text sessions.not_saved | fn saved_sessions::SavedSessions::build
g7 * busy | no piped data is still arriving, or the user has said yes | the copy of standard input | text sessions.data_still_coming | fn files::switch::Files::make_from_open; files::switch::Files::may_lose; files::switch::loss::Loss::question
g8 * unsaved | the session that is open can be written, or the user has said yes | state | text sessions.unsaved_switch; sessions.and_unsaved page session_dialogs.not_savable | fn files::switch::Files::may_lose; files::switch::Files::unsaved; files::switch::loss::Loss::question
g9 * write_failed | the new session has a folder for copies, when there is a copy to be copied | copies | text sessions.no_folder_for_copies | fn files::switch::Making::copy
g10 * no_space | the disk has room for the copies | copies | text copies.no_space_for_copies | fn browse::upload::copy_into
g11 * write_failed | the copies can be copied | copies | text copies.copy_not_saved | fn browse::upload::copy_into
g12 * write_failed | the state of the new session can be written | state | text sessions.not_saved | fn saved_sessions::locked::Locked::write
g13 * cancelled | the tab is still there, and bigjson does not end | - | text files.stopped | fn files::switch::Files::make_from_open
w: new=<made, then renamed to session>; state=<name, the open files, those that the session before misses, its places, its files in view with their search and filter, the starred filters and queries of the session that is open, else those of the user>; lock=<empty file>; copies=<copies of the open copies, with their names and times>; indexes=<follow for the files that are open>; ignore=<made with is_given, when nothing has its name>
ev: files.updated; session.updated
fx: after `Save as session…` the page says "Session {name} was saved" (sessions); no file is closed (files); pending changes stay pending in the open files and are not asked about, and saves go on (file-changes); after `Save without it` the piped data goes on arriving in its open file, which is in no session (files); indexes on fields are built again (indexes); the session that was open becomes free (sessions)

### T-3 none>open
actor: command line
api: --session
perm: any
who: the start of the program
fn: server::prepare; server::open_session; saved_sessions::SavedSessions::create
look: the list of --sessions
g1 * bad_name | the name has 1 to 64 characters, without a control character, `/` and `\` | --session | text sessions.name_length | fn cli::session_name
g2 is_given internal | the folder of --session-dir is there, or can be made | sessions | text sessions.folder_unusable | fn saved_sessions::SavedSessions::with
g3 * cli | a manifest, folders and a list of paths name at most 500 files; plain file names do not count | the sources of the command line | text terminal.too_many_files | fn server::prepare
g4 * cli | they name at most 100 files, or --yes is there | the sources of the command line | text terminal.needs_yes | fn server::prepare
g5 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
g6 * internal | the secret of the user can be read, or made | secret | text terminal.secret_unusable | fn folders::Folders::seal
g7 * write_failed | the folder of the session can be written | new; session | text sessions.not_saved | fn saved_sessions::SavedSessions::build
w: new=<made, then renamed to session>; state=<name, the files of the command line, the last one that opened on the screen and in view alone, the starred filters and queries of the user>; lock=<empty file>; ignore=<made with is_given, when nothing has its name>
fx: files of the command line that cannot be opened belong to the session and are missing (files)

### T-4 none>free "Duplicate"
actor: person
api: session.duplicate
perm: any
who: any tab
screen: `Duplicate…` in the menu of the session button for the open session, and in the menu of a row in the dialog of sessions unless that one is damaged
fn: session::switch::duplicate; saved_sessions::SavedSessions::duplicate
read: session.list [id, name, state]
look: the rows of the dialog of sessions
g1 * page | the name has 1 to 64 characters, without a control character, `/` and `\` | SessionDuplicate.name | text sessions.name_length | fn sessionspanel#nameField
g2 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
g3 * not_found | the session is still there | SessionInfo.id | text sessions.no_such_session | fn saved_sessions::SavedSessions::session_folder
g4 * bad_name | the name is right, asked by the server | SessionDuplicate.name | text sessions.name_length | fn saved_sessions::names::checked_name
g5 * exists | no session has this name, in any case of the letters | SessionInfo.name | text sessions.name_taken | fn saved_sessions::SavedSessions::check_free
g6 * internal | the secret of the user can be read, or made | secret | text terminal.secret_unusable | fn folders::Folders::seal
g7 * session_damaged | unless it is open here: its lock is a file | lock | text sessions.cannot_be_read; sessions.lock_is_no_file | fn saved_sessions::SavedSessions::lock
g8 * write_failed | unless it is open here: its lock can be opened, or made | lock | text sessions.not_locked | fn saved_sessions::SavedSessions::lock
g9 * session_busy | unless it is open here: no other bigjson has it open | lock | text sessions.open_elsewhere | fn saved_sessions::SavedSessions::lock
g10 * read_failed | when it was open here just now, it is let go within 5 seconds | - | text sessions.still_held | fn session::switch::Sessions::ask
g11 * session_damaged | unless it is open here: its state can be read | state | text sessions.cannot_be_read | fn saved_sessions::SavedSessions::load
g12 * too_large | the state has room for the new name without losing a file | state | text sessions.no_room_for_name | fn saved_sessions::content::Fitted::with_all_files
g13 * write_failed | the new session and its copies can be written | new; copies | text sessions.not_saved | fn saved_sessions::SavedSessions::build
g14 * exists | nobody has taken the name during the copying | SessionInfo.name | text sessions.name_taken | fn saved_sessions::SavedSessions::check_free
w: new=<made, then renamed to session>; lock=<empty file>; state=<the same files, places, files in view with their search and filter, filters, queries and indexed fields, with new keys and now as usedAt>; copies=<the copies that the state names>; ignore=<made with is_given, when nothing has its name>
fx: pending changes of the open session are not in the copy (file-changes); no index is copied; they are built when it is opened (indexes)

### T-5 free>open "Open"
actor: person
api: session.open
perm: any
who: any tab
screen: a row in the dialog of sessions, its menu, or a double click; the menu of the session button; the empty screen; the menu of a row in the dialog `Storage`
fn: session::switch::open; saved_sessions::SavedSessions::open; files::switch::Files::switch_to
read: session.list [id, name, state]
look: the word in the row of the session
g1 * page | the row is not one that is open elsewhere | SessionInfo.state | text session_dialogs.state_elsewhere | fn sessionspanel#canOpen
g2 * page | the row is not one that cannot be read | SessionInfo.state | text sessions.word_damaged | fn sessionspanel#canOpen
g3 * page | this tab does not wait for the same session already | - | text - | fn sessionspanel#switchTo
g4 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
g5 * not_found | the session is still there | SessionInfo.id | text sessions.no_such_session | fn saved_sessions::SavedSessions::session_folder
g6 * internal | for a session that is damaged or open elsewhere: the secret of the user can be read, or made | secret | text terminal.secret_unusable | fn folders::Folders::seal
g7 * session_damaged | its state can be read | state | text sessions.cannot_be_read | fn saved_sessions::SavedSessions::load
g8 * write_failed | for a session that is open elsewhere: its lock can be opened | lock | text sessions.not_locked | fn saved_sessions::SavedSessions::lock
g9 * session_busy | no other bigjson has it open | lock | text sessions.open_elsewhere | fn saved_sessions::SavedSessions::lock
g10 * busy | no file is being saved, or the user has said yes | files | text editing.stop_save_and_switch; quitting.stop_all_and_switch; quitting.stop_and_switch page pending.switch_while_saving; pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question
g11 * busy | no other file has pending changes, or the user has said yes | files | text editing.discard_and_switch; editing.discard_all_and_switch page pending.switch_with_changes; pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::pending::question_for
g12 * busy | no change is on its way for more than half a second, or the user has said yes | the changes of all tabs | text quitting.stop_change_and_switch page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question
g13 * busy | no export runs, or the user has said yes | the exports of all tabs | text sessions.export_running page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question
g14 * busy | no piped data is still arriving, or the user has said yes | the copy of standard input | text sessions.input_open page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::switch::Files::is_arriving
g15 * busy | the piped data is in a session, or the user has said yes | the copy of standard input | text sessions.piped_in_no_session page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::switch::Files::has_piped_in_no_session
g16 * unsaved | the session that is open can be written, or the user has said yes | state | text sessions.unsaved_switch; sessions.and_unsaved page session_dialogs.not_savable | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::switch::Files::unsaved
g17 * internal | for a free session: the secret of the user can be read, or made | secret | text terminal.secret_unusable | fn folders::Folders::seal
g18 * write_failed | for a free session: its lock can be opened, or made | lock | text sessions.not_locked | fn saved_sessions::SavedSessions::lock
g19 * read_failed | when it was open here just now, it is let go within 5 seconds | - | text sessions.still_held | fn session::switch::Sessions::ask
w: lock=<held>; state.usedAt=<now>; ignore=<made with is_given, when nothing has its name>
ev: files.updated; session.updated
fx: closes the files that were open and opens those of the session, for all tabs (files); discards the pending changes of those closed and stops their saves (file-changes); stops the exports (exports); ends the reading of standard input, and deletes what was piped in when no session has it (files); the history of filters and queries is that of the session (filters)

### T-6 free>open
actor: command line
api: --session
perm: any
who: the start of the program
fn: server::prepare; server::open_session; saved_sessions::SavedSessions::find; saved_sessions::SavedSessions::open; server::restore
look: the list of --sessions
g1 * bad_name | the name has 1 to 64 characters, without a control character, `/` and `\` | --session | text sessions.name_length | fn cli::session_name
g2 is_given internal | the folder of --session-dir is there, or can be made | sessions | text sessions.folder_unusable | fn saved_sessions::SavedSessions::with
g3 * cli | a manifest, folders and a list of paths name at most 500 files; plain file names do not count | the sources of the command line | text terminal.too_many_files | fn server::prepare
g4 * cli | they name at most 100 files, or --yes is there | the sources of the command line | text terminal.needs_yes | fn server::prepare
g5 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
g6 * internal | the secret of the user can be read, or made | secret | text terminal.secret_unusable | fn folders::Folders::seal
g7 * session_damaged | its state can be read | state | text sessions.cannot_be_read | fn saved_sessions::SavedSessions::load
g8 * write_failed | its lock can be opened, or made | lock | text sessions.not_locked | fn saved_sessions::SavedSessions::lock
g9 * session_busy | no other bigjson has it open | lock | text sessions.open_elsewhere | fn saved_sessions::SavedSessions::lock
w: lock=<held>; state.usedAt=<now>; state.files=<with those of the command line>; state.view=<the last file of the command line that opened is on the screen and in view alone, with the search and the filter that the files in view had>; ignore=<made with is_given, when nothing has its name>
fx: files of the command line that the session knows are allowed, and opened as the kind of --as (files); those that cannot be opened belong to the session and are missing (files)

### T-7 open>free "Leave the session"
actor: person
api: session.open
perm: any
who: any tab
screen: the menu of the session button
fn: session::switch::open; files::switch::Files::switch_to; files::switch::Files::leave
look: the name on the session button
g1 * page | this tab does not wait for the same already | - | text - | fn sessionspanel#switchTo
g2 * busy | no file is being saved, or the user has said yes | files | text editing.stop_save_and_switch; quitting.stop_all_and_switch; quitting.stop_and_switch page pending.switch_while_saving; pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question
g3 * busy | no other file has pending changes, or the user has said yes | files | text editing.discard_and_switch; editing.discard_all_and_switch page pending.switch_with_changes; pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::pending::question_for
g4 * busy | no change is on its way for more than half a second, or the user has said yes | the changes of all tabs | text quitting.stop_change_and_switch page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question
g5 * busy | no export runs, or the user has said yes | the exports of all tabs | text sessions.export_running page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question
g6 * busy | no piped data is still arriving, or the user has said yes | the copy of standard input | text sessions.input_open page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::switch::Files::is_arriving
g7 * busy | the piped data is in a session, or the user has said yes | the copy of standard input | text sessions.piped_in_no_session page pending.switch_anyway_title | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::switch::Files::has_piped_in_no_session
g8 * unsaved | the session that is open can be written, or the user has said yes | state | text sessions.unsaved_switch; sessions.and_unsaved page session_dialogs.not_savable | fn files::switch::Files::may_leave; files::switch::loss::Loss::question; files::switch::Files::unsaved
w: state=<what has changed>; lock=<given back>
ev: files.updated; session.updated
fx: closes all files, for all tabs (files); discards their pending changes and stops their saves (file-changes); stops the exports (exports); ends the reading of standard input, and deletes what was piped in when no session has it (files); the history of filters and queries is that of the user (filters)

### T-8 open>free
actor: system
when: another session was opened or made in this bigjson
fn: files::switch::Files::switch_to; files::switch::Files::make_from_open; files::switch::Files::leave; files::switch::Files::wait_until_written
look: the dialog of sessions
w: state=<what has changed>; lock=<given back when nothing writes there any more>
fx: the building of its indexes stops (indexes)

### T-9 open>free
actor: system
when: the program is asked to end: Ctrl+C, a signal to end, on Linux and macOS the end of its terminal, on Windows Ctrl+Break
fn: server::program::serve; server::Running::stop_within; server::stop_files; files::Files::stop; files::restore::Files::let_go
look: the list of --sessions
g1 * write_failed | the disk answers within 10 seconds | state | text sessions.ends_without_disk | fn server::stop_files
g2 * write_failed | the state can be written; the terminal does not say it again when it was told before | state | text sessions.not_saved | fn session::saved::Current::write; saved_sessions::locked::Locked::write
w: state=<what has changed>; lock=<given back>
fx: pending changes are lost (file-changes); saves and exports that run are stopped, and a save that is giving its file the name comes to its end (file-changes) (exports)

### T-10 open>free
actor: system
when: the program is killed, or the computer loses its power
fn: saved_sessions::lock::take
look: the list of --sessions
w: lock=<given back by the system>
fx: pending changes are lost without a question (file-changes); what was not written yet is missing; copies that the state does not name are deleted when the session is opened (files)

### T-11 free>elsewhere
actor: system
when: another bigjson opens the session
fn: saved_sessions::SavedSessions::entry; saved_sessions::lock::is_taken
read: session.list [state]
look: the word in the row of the session, when the list is read again

### T-12 elsewhere>free
actor: system
when: the other bigjson leaves the session, or ends in whatever way
fn: saved_sessions::SavedSessions::entry; saved_sessions::lock::is_taken
read: session.list [state]
look: the word in the row of the session, when the list is read again

### T-13 none>elsewhere
actor: system
when: another bigjson makes a session in the same folder
fn: saved_sessions::SavedSessions::ids; saved_sessions::SavedSessions::entry
read: session.list [id, state]
look: a new row, when the list is read again

### T-14 free,elsewhere>damaged
actor: system
when: the state of a session that is not open here cannot be read any more
fn: saved_sessions::SavedSessions::read; saved_sessions::content::Content::read; saved_sessions::link_in; saved_sessions::SavedSessions::entry
read: session.list [state]
look: the word in the row of the session, when the list is read again

### T-15 damaged>free
actor: system
when: the state can be read again, and no other bigjson holds the lock
fn: saved_sessions::SavedSessions::read; saved_sessions::SavedSessions::entry
read: session.list [state]
look: the word in the row of the session, when the list is read again

### T-16 damaged>elsewhere
actor: system
when: the state can be read again, and another bigjson holds the lock
fn: saved_sessions::SavedSessions::read; saved_sessions::SavedSessions::entry
read: session.list [state]
look: the word in the row of the session, when the list is read again

### T-17 free,damaged>none "Delete…"
actor: person
api: session.delete
perm: any
who: any tab
screen: the menu of a row in the dialog of sessions, or in the dialog `Storage`
fn: session::switch::delete; saved_sessions::SavedSessions::delete; saved_sessions::disk::Disk::remove_session
read: session.list [id, name, state, files, piped, bytes]
look: the rows of the dialog of sessions
g1 * page | it is not the session that is open here | OpenSession.id | text session_dialogs.leave_first | fn sessionspanel#openList
g2 * page | the user has said yes | SessionInfo.name; SessionInfo.bytes; SessionInfo.piped | text session_dialogs.delete_title; session_dialogs.delete_text; session_dialogs.copies_of_pipe | fn sessionspanel#confirmDelete
g3 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
g4 * not_found | the session is still there | SessionInfo.id | text sessions.no_such_session | fn saved_sessions::SavedSessions::session_folder
g5 * busy | it is not open here | OpenSession.id | text sessions.is_open | fn saved_sessions::SavedSessions::delete
g6 * write_failed | its lock can be opened, or made; a lock that is no file keeps nobody away | lock | text sessions.not_locked | fn saved_sessions::SavedSessions::lock
g7 * session_busy | no other bigjson has it open | lock | text sessions.open_elsewhere | fn saved_sessions::SavedSessions::lock
g8 * read_failed | when it was open here just now, it is let go within 5 seconds | - | text sessions.still_held | fn session::switch::Sessions::ask
g9 * write_failed | its folder can get another name | session; deleted | text sessions.not_deleted | fn saved_sessions::SavedSessions::delete
w: session=<renamed to deleted>; deleted=<the files and folders of bigjson in it are deleted, and the folder when nothing else is in it>
fx: the page says "Deleted {name}" (sessions); its indexes and copies are gone (indexes); no file of the user is deleted (files)

### T-18 free,damaged>none
actor: system
when: another bigjson deletes the session, or somebody deletes its folder
fn: saved_sessions::SavedSessions::ids; saved_sessions::SavedSessions::entry
read: session.list [id]
look: the row is gone, when the list is read again

### T-19 none>free
actor: system
when: another bigjson duplicates a session in the same folder, or somebody puts the folder of a session there
fn: saved_sessions::SavedSessions::ids; saved_sessions::SavedSessions::entry
read: session.list [id, state]
look: a new row, when the list is read again

### T-20 none>damaged
actor: system
when: somebody puts the folder of a session there, and its state cannot be read
fn: saved_sessions::SavedSessions::ids; saved_sessions::SavedSessions::entry
read: session.list [id, state]
look: a new row, when the list is read again

## actions

### A-1 none "All sessions…"
actor: person
api: session.list
perm: any
who: any tab
screen: the menu of the session button, the empty screen, or the keys Shift S
fn: session::switch::list; session::switch::Sessions::list; saved_sessions::SavedSessions::list
read: session.list [folder, sessions]
g1 * internal | the folder of sessions is a real folder that can be read; one that is not there counts as empty | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names

### A-2 none
actor: command line
api: --sessions
perm: any
who: the start of the program, which ends after it
fn: server::list_sessions; server::line_of; saved_sessions::SavedSessions::list
look: one line for each session: name, number of files, names of the first three, size, last use, and the word for elsewhere or damaged
g1 is_given internal | the folder of --session-dir is there, or can be made | sessions | text sessions.folder_unusable | fn saved_sessions::SavedSessions::with
g2 * internal | the folder of sessions is a real folder that can be read; one that is not there counts as empty | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names

### A-3 free "Rename"
actor: person
api: session.rename
perm: any
who: any tab
screen: `Rename…` in the menu of a row in the dialog of sessions, unless that one is damaged
fn: session::switch::rename; saved_sessions::SavedSessions::rename
read: session.list [id, name, state]
look: the rows of the dialog of sessions
g1 * page | the name has 1 to 64 characters, without a control character, `/` and `\` | SessionRename.name | text sessions.name_length | fn sessionspanel#nameField
g2 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
g3 * not_found | the session is still there | SessionInfo.id | text sessions.no_such_session | fn saved_sessions::SavedSessions::session_folder
g4 * bad_name | the name is right, asked by the server | SessionRename.name | text sessions.name_length | fn saved_sessions::names::checked_name
g5 * exists | no other session has this name, in any case of the letters | SessionInfo.name | text sessions.name_taken | fn saved_sessions::SavedSessions::check_free
g6 * internal | the secret of the user can be read, or made | secret | text terminal.secret_unusable | fn folders::Folders::seal
g7 * session_damaged | its lock is a file | lock | text sessions.cannot_be_read; sessions.lock_is_no_file | fn saved_sessions::SavedSessions::lock
g8 * write_failed | its lock can be opened, or made | lock | text sessions.not_locked | fn saved_sessions::SavedSessions::lock
g9 * session_busy | no other bigjson has it open | lock | text sessions.open_elsewhere | fn saved_sessions::SavedSessions::lock
g10 * read_failed | when it was open here just now, it is let go within 5 seconds | - | text sessions.still_held | fn session::switch::Sessions::ask
g11 * session_damaged | its state can be read | state | text sessions.cannot_be_read | fn saved_sessions::SavedSessions::load
g12 * too_large | the state has room for the new name without losing a file | state | text sessions.no_room_for_name | fn saved_sessions::content::Fitted::with_all_files
g13 * write_failed | the state can be written | state | text sessions.not_saved | fn saved_sessions::locked::write_state
w: state.name=<new name>
fx: the page says "Renamed to {name}" (sessions)

### A-4 open "Rename"
actor: person
api: session.rename
perm: any
who: any tab
screen: `Rename…` in the menu of the session button, and in the menu of its row in the dialog of sessions
fn: session::switch::rename; saved_sessions::SavedSessions::rename; saved_sessions::locked::Inner::rename
look: the name on the session button
g1 * page | the name has 1 to 64 characters, without a control character, `/` and `\` | SessionRename.name | text sessions.name_length | fn sessionspanel#nameField
g2 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
g3 * not_found | the folder of the session and its state are still there | SessionInfo.id | text sessions.no_such_session | fn saved_sessions::SavedSessions::session_folder
g4 * bad_name | the name is right, asked by the server | SessionRename.name | text sessions.name_length | fn saved_sessions::names::checked_name
g5 * exists | no other session has this name, in any case of the letters | SessionInfo.name | text sessions.name_taken | fn saved_sessions::SavedSessions::check_free
g6 * too_large | the state has room for the new name without losing a file | state | text sessions.no_room_for_name | fn saved_sessions::content::Fitted::with_all_files
g7 * write_failed | the state can be written; else the old name stays | state | text sessions.not_saved | fn saved_sessions::locked::write_state
w: state.name=<new name>; state.usedAt=<now>
ev: session.updated
fx: the page says "Renamed to {name}" (sessions)

### A-5 open
actor: system
when: the page sends session.save: 2 seconds after the last change of what a used tab shows, at the latest 5 seconds after the first one, and not sooner than 5 seconds after the last save; at once when the tab is hidden, and before it opens, leaves or makes a session
fn: session#Session.#planSave; session#Session.#sendView; session::saved::save; session::saved::keep_view; session::saved::Current::show
g1 * no_session | a session is open | OpenSession.id | text sessions.none_open | fn session::saved::no_session
w: state.view=<the file on the screen, the files in view, their search and filter, the places, the stages as bigjson has them>, in memory

### A-6 open
actor: system
when: the state in memory has changed: 1 second after a change of files, history or stages, 5 seconds after another change of the view
fn: session::saved::Current::write_when_due; session::saved::Current::write; saved_sessions::locked::Locked::write
g1 * too_large | the state has at most 64 MiB, 500,000 values and 500 files; else the file that was added last is not remembered | state | text sessions.not_remembered | fn saved_sessions::content::Content::fitted
g2 * too_large | the state has room for all stages; else those of the oldest lists are left out | state | text sessions.no_room_for_stages | fn saved_sessions::content::no_room_for_trees
g3 * write_failed | the state can be written; it is told once until it can be written again | state; new_state | text sessions.not_saved | fn saved_sessions::locked::write_state
w: new_state=<the whole state with its seal, then renamed to state>; state.usedAt=<now>; indexes=<those of files that were taken out are deleted>; copies=<the same>
ev: error

### A-7 open
actor: system
when: a session is opened: each of its files is opened, those on the screen first
fn: files::restore::Files::open_files_of; files::restore::Files::open_wanted; files::restore::Files::open_one; files::restore::Files::take_in
read: session.open [missing]
look: the grey rows below the open files
g1 * outside_root | the file is not held; the reason is the one that is stored | is_held; is_link | text files.made_by_another; files.link_leads_out page sidebar.not_opened; files.link_leads_out | fn files::restore::Files::open_one
g2 * not_found | its path is a full one on this system | MissingFile.path | text files.not_found page sidebar.not_found | fn files::restore::Files::open_one
g3 * not_found | a copy is no link | copies | text files.not_found page sidebar.not_found | fn files::restore::Files::open_one
g4 is_project outside_root | no link leads out of the project | MissingFile.path | text files.link_leads_out; files.made_by_another page files.link_leads_out; sidebar.not_opened | fn files::restore::leads_out
g5 * not_found | the path is not too long | MissingFile.path | text paths.too_long page sidebar.not_found | fn browse::access::check_length
g6 * not_found | the file is there | MissingFile.path | text files.not_found page sidebar.not_found | fn browse::access::Access::resolve
g7 * not_found | a copy leads to itself, and through no link | copies | text files.not_found page sidebar.not_found | fn files::restore::Files::open_one
g8 * is_folder | it is no folder | MissingFile.path | text files.is_folder | fn core::source::SourceFile::open
g9 * read_failed | it is a regular file | MissingFile.path | text files.cannot_be_read; files.not_regular | fn core::source::SourceFile::open
g10 * no_permission | the user may read it | MissingFile.path | text files.no_permission page sidebar.no_permission | fn core::source::SourceFile::open
g11 * encoding | its first 4 bytes have no mark of UTF-16 or UTF-32 and no zero byte; other bytes that are not UTF-8 are no reason | the first bytes of the file | text files.encoding | fn core::source::first_record_offset
g12 * saving | no save is just giving the path a new file | the paths of saves | text editing.wait_for_save | fn files::restore::Files::take_in
w: state.files.held=<true for a file whose link leads out of the project>; state.files.link=<true for it in a session of the user>; copies=<those that the state does not name are deleted>
fx: a file that is another one than before loses its indexes, and its lists are looked for by their names for at most 10 seconds (indexes)

### A-8 open "Try again"
actor: person
api: session.mend
perm: any
who: any tab
screen: the menu of a missing file in the list of files; for a held one `Open`, and `Open them all` in the banner
fn: session::saved::mend; files::restore::Files::mend
read: session.open [missing]
look: the second line of the row of the file
g1 * page | no request of this tab for this file is out | MissingFile.path | text - | fn banner#mendOnce
g2 * no_session | a session is open | OpenSession.id | text sessions.none_open | fn session::saved::no_session
g3 * bad_request | the message has no path | SessionMend.path | text sessions.path_only_with_move | fn session::saved::mend
g4 * not_found | each file is one that the session misses | MissingFile.path | text sessions.not_missing | fn session::saved::Current::missing_at
w: state.files.held=<false, also when the file cannot be opened>; state.files.link=<false>
ev: files.updated; session.updated
fx: the files that can be opened are open (files)

### A-9 open "Open file"
actor: person
api: session.mend
perm: any
who: any tab
screen: `Find it…` in the menu of a missing file, then the dialog that picks a file
fn: session::saved::mend; files::restore::Files::mend
read: session.open [missing]
look: the second line of the row of the file
g1 * page | no request of this tab for this file is out | MissingFile.path | text sidebar.still_opening | fn sidebar#mountFiles
g2 * no_session | a session is open | OpenSession.id | text sessions.none_open | fn session::saved::no_session
g3 * bad_request | the message has a path, and one file | SessionMend.path; SessionMend.files | text sessions.path_only_with_move | fn session::saved::mend
g4 * not_found | the file is one that the session misses | MissingFile.path | text sessions.not_missing | fn session::saved::Current::missing_at
w: state.files.path=<the other place>; state.files.held=<false when the file is open>; state.files.link=<the same>; state.view=<the new path in the places of the file, and where it was on the screen or in view>
ev: files.updated; session.updated
fx: the file is open, and the first one in the list of recent files (files)

### A-10 open "Remove from the session"
actor: person
api: session.mend
perm: any
who: any tab
screen: the menu of a missing file in the list of files
fn: session::saved::mend; session::saved::Current::take_out
read: session.open [missing]
look: the grey rows below the open files
g1 * page | no request of this tab for this file is out | MissingFile.path | text - | fn banner#mendOnce
g2 * no_session | a session is open | OpenSession.id | text sessions.none_open | fn session::saved::no_session
g3 * bad_request | the message has no path | SessionMend.path | text sessions.path_only_with_move | fn session::saved::mend
g4 * not_found | each file is one that the session misses | MissingFile.path | text sessions.not_missing | fn session::saved::Current::missing_at
w: state.files=<without the file>; state.view=<without its places, and the file is not in view any more>; indexes=<deleted after that>; copies=<the same>
ev: files.updated; session.updated
fx: the file of the user stays on the disk (files); a copy of what was piped in cannot be opened again (files)

### A-11 open
actor: system
when: a file is opened while a session is open
fn: files::Files::try_to_add; files::Files::copy_of_copy; files::restore::Files::remember
g1 * cancelled | no other session is being opened | - | text sessions.opened_meanwhile | fn files::another_session
g2 * no_space | the disk has room, when the file is a copy that lies outside of this session | copies | text copies.no_space_for_file | fn browse::upload::copy_into
g3 * write_failed | such a copy can be copied | copies | text copies.file_not_copied | fn browse::upload::copy_into
g4 * write_failed | the path of the file is valid UTF-8; else the file is open and not remembered | state.files | text sessions.not_remembered; sessions.path_not_utf8 | fn saved_sessions::content::tidy
g5 * too_large | the session has fewer than 500 files; else the file is open and not remembered | state.files | text sessions.not_remembered; sessions.too_many_files | fn saved_sessions::content::tidy
w: state.files=<with the file; one that was missing or held at this path is open, with its places>; copies=<a copy of its own>
ev: files.updated; session.updated

### A-12 open
actor: system
when: a file of the session is closed
fn: files::Files::take_out_now; files::restore::Files::forget; session::saved::Current::take_out
g1 * saving | no save of the file runs | the file | text editing.wait_for_save | fn files::pending::File::may_be_dropped
g2 * busy | it has no pending changes, or the user was asked about just these | the file | text editing.would_be_lost | fn files::pending::File::may_be_dropped
w: state.files=<without the file>; state.view=<without its places, and the file is not in view any more>; indexes=<deleted after that>; copies=<the same>
ev: files.updated
fx: the file of the user stays on the disk (files); a copy of what was piped in cannot be opened again (files)

### A-13 none "Clear"
actor: person
api: storage.clear
perm: any
who: any tab
screen: the row "Indexes not used for 30 days" of the dialog `Storage`
fn: session::storage::clear; session::storage::clear_unused; session::storage::unused_of
read: storage.get [unused]
look: the size in this row
g1 * page | the size in the row is not zero and it is not being cleared | StorageGetAnswer.unused | text - | fn storagepanel#showStorage
g2 * page | the page is connected to bigjson | - | text common.connection_lost | fn client#ProtocolClient.#send
g3 * internal | the folder of sessions is a real folder that can be read | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names
w: indexes=<deleted: all of a free session that was not used for 30 days, else those of files that the session does not have any more; none of a session that is damaged or open elsewhere>
fx: the page says "Freed {size:bytes}" (sessions); the indexes are built again when they are needed (indexes)

### A-14 none
actor: system
when: the program starts, with a session or without one, also with --sessions
fn: saved_sessions::SavedSessions::remove_leftovers
w: deleted=<deleted>; new=<deleted, when nothing in it has changed for 24 hours>

### A-15 open
actor: system
when: a file of the session is saved, in its place or as another file
fn: files::save::Files::take_saved_in; files::restore::Files::remember_again; files::save_as::Files::remember_new; files::restore::Files::moves_to
look: the list of open files
g1 * write_failed | after a save as another file: the new path is valid UTF-8; else the file is open and not remembered | state.files | text sessions.not_remembered; sessions.path_not_utf8 | fn saved_sessions::content::tidy
g2 * too_large | after a save as another file, of a file that was not in the session: it has fewer than 500 files; else the file is open and not remembered | state.files | text sessions.not_remembered; sessions.too_many_files | fn saved_sessions::content::tidy
w: state.view=<the places of the file, with the lists where they are now, without the record at the top; after a save as, the new path there, and where the file was on the screen or in view>; state.files=<after a save as: the new path under a new key, with the places, stages and indexed fields; one that was missing at this path goes out>; indexes=<after a save in its place, those of the file are deleted and built again; after a save as, those of the old key are deleted>
ev: files.updated; session.updated
fx: the saved changes are in the file, and no pending change was ever in the session (file-changes); the old file of a save as stays on the disk (files)

## rules
R-1 | too many files on the command line end the program with 2, every other refusal of a session at the start with 1; a name that is not allowed is refused before that, with 2 | fn server::StartError::exit_code | at T-3; T-6; A-2
R-2 | the question before a switch comes after what is wrong with the other session, and before its lock is taken: only then can the secret and the lock of a free session be a reason | fn session::switch::Sessions::look_at; session::switch::open | at T-5
R-3 | with a session that is damaged or open elsewhere, a secret that cannot be used is told first | fn saved_sessions::SavedSessions::open_as | at T-5; T-6
R-4 | when an empty session is made and nothing has to be asked, a secret that cannot be used is told before a name that is taken | fn session::switch::create_empty | at T-1
R-5 | one reason has a question of its own; several are named in one sentence, which ends with "Switch, and lose both?" for two, "Switch, and lose all of it?" for more, and "Continue without it, and lose what changed?" when data is left out | fn files::switch::loss::Loss::text | at T-1; T-2; T-5; T-7
R-6 | `force` says yes to the question that this tab was asked last; a tab that was never asked, as after its connection was lost, says yes to an export, to piped data and to a session that cannot be written, and never to pending changes, a save or a change on its way | fn session::switch::Sessions::yes_of; files::switch::loss::Loss::covers | at T-1; T-2; T-5; T-7
R-7 | the open session counts as one that cannot be written only when something in it has changed since it was written | fn saved_sessions::locked::Inner::write | at T-1; T-2; T-5; T-7
R-8 | the page does not ask for the session that is open already: `Open` is off in its row; a request for it is answered, and nothing else happens | fn sessionspanel#canOpen; session::switch::open | at T-5
R-9 | before a switch, the page shows the sentence of the server below the title "Switch anyway?", with the button "Switch anyway"; the title is "The session cannot be saved" when that is one of the reasons; when the open files are kept, data that still arrives alone is asked about in the dialog of the name, with the button "Save without it" | fn sessionspanel#askBusy; sessionspanel#openSaveAs; sessionspanel#openNewSession | at T-1; T-2; T-5; T-7
R-10 | the page is silent about bad_request when it opens or leaves a session | fn sessionspanel#tellRefusal | at T-5; T-7
R-11 | a new session that could not be opened, or for which the user is asked first, is deleted again | fn session::switch::Sessions::unmake | at T-1; T-2
R-12 | a session that the command line makes stays when the program cannot start after that, as when its port is in use | fn server::start_with | at T-3
R-13 | with a session the program starts also when none of its files can be opened | fn server::prepare | at T-3; T-6; A-7
R-14 | names are compared in any case of the letters, and without white space around them | fn saved_sessions::names::same_name | at T-1; T-2; T-3; T-4; T-6; A-3; A-4
R-15 | the id of a session is the name of its folder: at most 32 characters of the name, and 8 hex digits; it stays when the session is renamed | fn saved_sessions::names::new_folder_name | at T-1; T-2; T-3; T-4; A-3; A-4
R-16 | of several sessions with one name, --session opens the readable one that was used last, and says "{count:plain} sessions have the name {name}. The one that was used last is open." | fn server::open_session | at T-6
R-17 | a session is a real folder in the folder of sessions, with a name of this form and a file session.jsonl; everything else there is not listed | fn saved_sessions::is_session | at T-19; T-20; A-1; A-2
R-18 | a damaged session is listed under the name of its folder, with 0 files; its last use is that of the state when it can be read, else the time at which the state was changed | fn saved_sessions::SavedSessions::entry | at T-14; T-20; A-1; A-2
R-19 | a session that is damaged and open elsewhere is shown as damaged, and cannot be deleted | fn saved_sessions::SavedSessions::entry | at T-14; T-16; T-17; A-1; A-2
R-20 | the session that is open here is taken from memory: a state on the disk that somebody has damaged meanwhile is written over | fn saved_sessions::SavedSessions::look | at T-14; A-1; A-6
R-21 | the lock is one of the system; opening tries it for 200 milliseconds, and at least 20 times | fn saved_sessions::lock::take | at T-4; T-5; T-6; T-17; A-3
R-22 | where the system has no locks, the session opens, and the terminal says "The folder of the session {name} knows no locks. Do not open it in another bigjson at the same time: both would lose changes." | fn session::saved::no_locks | at T-1; T-2; T-3; T-5; T-6
R-23 | a file of a session that is not is_own is held, unless it lies in the project of is_project, also at the end of its links; a copy that is a link is always held | fn saved_sessions::SavedSessions::load | at T-5; T-6; A-7
R-24 | a held file stays held in the state until the user opens it, names it on the command line, or takes it out, also when the session counts as the user's own by then | fn files::restore::Files::allow | at T-5; T-6; A-7; A-8; A-9; A-10
R-25 | the user who opens a missing file by hand is not asked about links out of the project | fn files::restore::Files::open_one | at A-8; A-9
R-26 | a file that cannot be opened again is no refusal of session.mend: it stays missing, with the new reason | fn files::restore::Files::take_in | at A-8; A-9
R-27 | a missing file that is moved to the place of a file that is open leaves the session, and gives that one its places if it has none | fn files::restore::hand_over | at A-9
R-28 | with is_given, the path of a file below the folder around the folder of sessions is stored relative to it | fn saved_sessions::project::Place::text_of | at A-6; A-7
R-29 | when the state is too large, these go one after the other: filters and queries without a star, places without stages and without a schema of the user, the other places, those of the file on the screen last, then the files that were added last | fn saved_sessions::content::Content::fitted; saved_sessions::content::drop_oldest_places | at T-4; A-3; A-4; A-6
R-30 | of each file at most 20 places are kept: the first one, and of the others those with stages or a schema of the user first; the place with the filter of the files in view stays beside them | fn saved_sessions::content::cut | at A-5; A-6
R-31 | only a tab in which the user did something since the session was opened saves what it shows | fn session#Session.#saveSoon | at A-5
R-32 | session.save for another session than the open one is answered, and does nothing | fn session::saved::keep_view | at A-5
R-33 | a tab has at most 256 requests at once; one more is refused with "Too many requests of this tab are waiting" | fn session::tab::Tab::begin
R-34 | sessions are opened, made and mended one after the other | fn session::switch::Context::in_turn | at T-1; T-2; T-5; T-7; A-8; A-9; A-10
R-35 | a failure that comes up later is told on the page and in the terminal; of several, the page tells the first three and the number of the others | fn session::saved::Current::tell; server::in_short | at T-2; T-8; A-6; A-11
R-36 | the drawer `Indexes` asks for a session before it indexes a field, and indexes it when the session is made; a click or a key outside of the dialog drops that | fn indexpanel#mountIndexes | at T-2
R-37 | when the system gives no more file handles, a file that fails to open is missing with "The system lets bigjson open no more files", and those behind it are not tried | fn files::restore::Files::open_wanted | at A-7; A-8; A-9
R-38 | with --session-dir, that folder takes the place of `sessions` in everything that this map says | fn server::open_sessions | at T-3; T-6; A-2
R-39 | the dialog of sessions shows no files, size and last use of a damaged session | fn sessionspanel#openList | at A-1
R-40 | the empty screen shows 0 files and the last use of a damaged session | fn topbar#mountGoOn | at A-1
R-41 | the list of --sessions shows 0 files, the size and the last use of a damaged session | fn server::line_of | at A-2
R-42 | the dialog of the storage shows the sizes of the indexes and of the copies of a damaged session, as those of the others | fn storagepanel#showStorage | at A-13
R-43 | a file that is held, or whose link leads out of the project, reaches the page with `held` or `link` as MissingFile.why, and not with the error code | fn session::saved::Current::is_held | at A-7
R-44 | the question names every reason that holds, in this order: files being saved, other files with pending changes, a change on its way, an export, piped data that still arrives, piped data in no session; the session that cannot be written comes last | fn files::switch::loss::Loss::reasons; files::switch::loss::Loss::text | at T-1; T-5; T-7
R-45 | a yes is for what was asked: a further change of a file, a new save, another reason or another open session brings a new question after it, which names all reasons again; nothing has changed then | fn files::switch::loss::Loss::covers; files::switch::Files::switch_to | at T-1; T-5; T-7
R-46 | at the first question, unless the session cannot be written: while a file is being saved, the title is "Stop the save and switch?", with the button "Stop the save and switch"; when a file has pending changes, it is "Discard the changes and switch?", with "Discard changes and switch"; both also when other reasons are named below | fn sessionspanel#askBusy; sessionspanel#hasPendingChanges | at T-1; T-5; T-7
R-47 | the name of a damaged session counts as taken when it can still be read, also when the list shows the name of its folder | fn saved_sessions::SavedSessions::check_free | at T-1; T-2; T-3; T-4; T-6; A-3; A-4
R-48 | a state that could not be written is not tried again by itself: only after the next change, before the session is left, and when the program ends | fn session::saved::Current::write_now; session::saved::Current::write_when_due | at T-1; T-2; T-5; T-7; T-9; A-6
R-49 | the session stays open when a tab, also the last one, is closed or loses its connection | fn files::hub::Hub::remove_tab | at T-4; T-5; T-6; T-7; T-9; T-12; T-17; A-3
R-50 | at the start with --session, the terminal says how many files are held, and for each other file that is missing why it is not open | fn server::restore | at T-3; T-6; A-7
R-51 | when the lists of a changed document are not found in time, the terminal says "The list {name} in {file} was not found in time, so its place is not restored" | fn files::restore::Files::keep_later | at A-7
R-52 | when it is not known whether the lists of a document have moved, the terminal says "The lists in {file} were not all checked in time. Their places stay as they are, and the next start looks again." | fn files::restore::Files::keep_later | at A-7
R-53 | a file whose link leads out of the project is said to have such a link in a session of the user, also after the next start; in a session that is not is_own, or with a path that is not written as one in the project, it is one of the files that somebody else named, whatever its state says about the link | fn files::restore::Files::open_one; saved_sessions::SavedSessions::load; sidebar#reasonOf | at A-7; A-8
R-54 | with eight sessions or more, the dialog of sessions has a search in their names and in the names of their first three files | fn sessionspanel#openList | at A-1
R-55 | with no session in the folder, --sessions says "There are no sessions in {folder}" | fn server::list_sessions | at A-2
R-56 | the refusal of a damaged session has its name when that can still be read, else the name of its folder | fn saved_sessions::SavedSessions::load | at T-4; T-5; T-6; A-3
R-57 | a session is not is_own when its state was changed by something else than bigjson, its folder has another name than before, another user made it, or the secret of the user is a new one; other line ends are no reason | fn saved_sessions::content::is_sealed; saved_sessions::session_seal | at T-5; T-6; T-19; A-7; A-8
R-58 | a file that was piped in and is in no session goes into a session that is made with the open files, when its data has ended | fn files::switch::Files::make_from_open | at T-1; T-2; T-5; T-7
R-59 | --session with a name that no session has makes a new session, also with the name that a renamed session had before | fn server::open_session | at T-3; A-3; A-4
R-60 | the .gitignore leaves out the indexes, the copies and the lock of every session: through Git another user gets the state with its paths and filters, and a copy is missing there | fn saved_sessions::SavedSessions::ignore_values | at T-1; T-2; T-3; T-4; T-5; T-6; T-19; A-7
R-61 | the open files are the same in all tabs: a file that is closed in one tab is closed in all, and is out of the session | fn files::hub::Hub::remove_file | at A-12
R-62 | a file that was closed or taken out comes back into the session only when it is opened again, and then without the places, filters and stages that the session had for it | fn session::saved::Current::take_out; files::restore::Files::place_at | at A-10; A-11; A-12
R-63 | a new state is complete on the disk under another name before it takes the place of the old one, so a crash leaves the old one or the new one | fn saved_sessions::disk::Disk::replace_file | at T-10; A-6
R-64 | two sessions have one name only when somebody copied the folder of one, or when two bigjson made them at the same moment | fn saved_sessions::SavedSessions::check_free | at T-6; T-19
R-65 | while data arrives in no session, two reasons hold: what was piped in would be deleted, and the reading would end; the first one holds in a session, too, as long as the data cannot be shown yet | fn files::switch::Files::has_piped_in_no_session; files::switch::Files::is_arriving | at T-1; T-5; T-7
R-66 | for the title of the question, a file has pending changes when the page knows of some; when it knows of none in any file, it asks the server for the list of each file | fn sessionspanel#hasPendingChanges | at T-1; T-5; T-7
R-67 | pending changes are kept in memory only: a session stores none of them, so none is in its state, in its copies or in a duplicate, and none comes back when it is opened again | fn files::switch::Making::plan; saved_sessions::SavedSessions::duplicate | at T-4; T-5; T-7; T-9; T-10
R-68 | a switch stops a save that runs, ends the changes that are on their way, and closes the files with their pending changes; the files on the disk stay as the last save left them, but a save that is giving its file the name comes to its end first | fn files::hub::Hub::begin_switch; files::switch::Files::alone | at T-1; T-5; T-7
R-69 | a session made from the open files closes none, so pending changes stay pending and saves go on; a dropped or piped file is copied as it is on the disk | fn files::switch::Files::make_from_open; files::switch::Making::copy | at T-2
R-70 | a change that a page has sent before the switch is waited for half a second before the user is asked about it | fn files::switch::Files::may_leave | at T-1; T-5; T-7
R-71 | when a tab with pending changes is closed or loaded again, the browser asks first; the session and the changes stay in bigjson | fn saveas#wouldLoseChanges | at T-7; T-9
R-72 | before Ctrl+C ends bigjson while something is being saved, pending or on its way, the terminal asks: "Press Ctrl+C again to end bigjson without saving them", "Press Ctrl+C again to stop the save and end bigjson", "Press Ctrl+C again to end bigjson without it" or "Press Ctrl+C again to end bigjson and lose all of it"; an export or a session that cannot be written is no reason, a signal of the system or a closed terminal ends without asking, a Ctrl+C within half a second of the question is not taken for a yes, and one for something that the question did not name brings a new question | fn server::program::Ending::hear; server::program::question_about; files::switch::loss::Loss::covers | at T-9
R-73 | a file that is opened while a save is giving its path a new file waits for that | fn files::Files::try_to_add | at A-11
R-74 | a file that was saved and cannot be read again is closed, and stays in the session | fn files::save::Files::close_saved | at A-15
R-75 | a query, a search or a schema check of a place that is too long is not kept; when the search or the filter of the files in view is too long, neither of the two is, and the session opens like one of an older bigjson, with the filter at the place of the file on the screen and with this file alone in view; the field of a search that is too long, of a form that is not known, or without a search is left out, and the search stays | fn session::saved::keep_view; saved_sessions::content::view_of; saved_sessions::content::wanted_with_room; saved_sessions::content::search_in_with_room | at A-5; A-7
R-76 | without a connection, or when it is lost before the answer, the page says "The connection to bigjson was lost"; what was asked goes on in bigjson, but a session that is being made from the open files, and is not open yet, is given up and deleted again; once connected again, the page shows the session that is open then | fn client#ProtocolClient.#send; client#ProtocolClient.#failAll; session#Session.#connectionChanged; files::switch::Files::make_from_open | at T-1; T-2; T-4; T-5; T-7; T-17; A-1; A-3; A-4; A-8; A-9; A-10
R-77 | a session that is not open and is deleted, duplicated or renamed in one tab is told to no other tab: their lists show it when they are read again | fn session::switch::delete; session::switch::duplicate; session::switch::rename | at T-4; T-17; A-1; A-3
R-78 | with or without a session, a save writes the whole new file under a temporary name beside the old one, brings it to the disk, and only then gives it the name of the file: when the power fails or bigjson is killed in the middle, the file is the old one or the complete new one | fn core::save::replace::save; core::save::replace::content::NewFile::bring_to_disk; core::save::replace::Work::write | at T-10
R-79 | a save, a save as or an export to a file that was cut off like that can leave a file `.<name>.bigjson-<16 hex digits>.tmp` in the folder of its target; the next one to the same target deletes it, unless a program still has it locked or open | fn core::save::into_file; core::save::target::clear; core::save::target::beginning_of | at T-10
R-80 | a session that is opened has the same files in view as before, with their search and filter; missing files are left out; when the file on the screen is none of them, it is in view alone; when no file could be opened at first, this comes with the first ones that are opened | fn session#Session.#takeSession; session#Session.#takeWanted | at T-5; T-6; A-8; A-9
R-81 | the files in view, their search and their filter are read from a state only when the file on the screen is one of them and has the same filter at its place; else an older bigjson has changed the state, and they are forgotten | fn saved_sessions::content::view_of; saved_sessions::content::is_of_one_time | at T-5; T-6
R-82 | when the file on the screen leaves the session, the first of the files in view takes its place in the state, with the filter of the files in view | fn saved_sessions::content::bring_together | at A-10; A-12
R-83 | a missing or held file that is opened again gets its places back, and the search and the filter of the files hold for it; after the user has closed all files of the session, such a file is in view alone, and no search and no filter hold | fn session#Session.#takeSession; session#Session.#restore; session#Session.#takeFiles; files#TabFile.restore | at A-8; A-9
R-84 | a stage that the session names for a list inside of a file waits until that list is shown; that of a whole file goes on only when this file is the one on the screen, and is named no more when another file is shown first or the files get another filter before; it is still offered in `Recent` | fn session#Session.#takeWanted; session#Session.#show; session#Session.#leaveOld; session#Session.#opened | at T-5; T-6; A-5
R-85 | while a list inside of a file is on the screen, this file alone is stored as in view: when the session is opened again, the files that were in view with it do not come back, also not on the way up to the file | fn session#Session.#zoomChoice; session#Session.#sendView; savestate#viewOf | at T-5; T-6; A-5
R-86 | each tab has its own files in view, search and filter, and a change of them in one tab does not reach the others; the state has those of the tab that saved last, and a page that is opened or loaded again starts with them | fn session#Session.#sendView; session::saved::Current::show; session#Session.#takeSession | at A-5

## effects
E-1 | an export runs, and the user says yes to a switch | it ends with "Another session was opened" (exports) | fn session::tab::Tab::stop_exports | at T-1; T-5; T-7
E-2 | a session is opened, left or made in one tab | all other tabs show the same; when one was opened or made, a tab that did not ask for it says "Session {name} was opened in another tab", and nothing when it was left (sessions) | fn session#Session.#takeSession | at T-1; T-2; T-5; T-7
E-3 | a session is open, and a filter or a query is used or gets a star | the history of the session changes, and that of the user does not (filters) | fn session::saved::Current::change_history | at T-5; T-6; T-7
E-4 | a session is made | it starts with the filters and queries that have a star in the history of the session that is open; without one, and on the command line, in that of the user (filters) | fn session::switch::starred | at T-1; T-2; T-3
E-5 | a file is another one than the session knew | the banner "This file changed since the session was used. The place can differ." stands above its records until it is closed or the file is read again; with several files in view it is that of the first row, or else of another one of them, and begins with the name of the file (files) | fn banner#mountSinceBanner; session::saved::Current::has_changed | at A-7
E-6 | a session with held files is opened | the banner "This session was made by somebody else. {count:file} were not opened." for all of them, or "{count:file} were not opened: each has a link that leads out of the project now" when links are the only reason, stands above the records or on the empty screen, with `Show them` for their paths and `Open them all` (files) | fn banner#mountHeldBanner | at T-5; T-6; A-7; A-8
E-7 | no file of the open session is open | the empty screen says "None of the files of this session can be opened" when some are missing, else "{name} has no files yet" (files) | fn topbar#mountGoOn | at T-1; T-3; T-5; T-6; A-7; A-10; A-12
E-8 | a session is left with "Leave the session", after a yes to a question | the page says "You left {name}"; else "You left {name}. Everything in it is saved." (sessions) | fn sessionspanel#switchTo | at T-7
E-9 | the program ends while a session is open | the page offers the command with --session, and with --session-dir when that was given; when a name in it cannot be written safely, it says "Start it again with this session" (sessions) | fn banner#startCommand | at T-9; T-10
E-10 | a dropped file is being copied while another session is opened | the copy fails with "Another session was opened during the copy. Drop the file again." (files) | fn browse::upload::Upload::look_at_session | at T-1; T-2; T-5; T-7
E-11 | another session is being opened, or an empty one made | the tab that asked for it shows "Opening {name}…" (sessions) | fn sessionspanel#mountSessions | at T-1; T-5
E-12 | another tab says yes to a switch while a save of this tab runs | when the switch ends the save, this tab says "{file:apart} is no longer open. Check whether it was saved."; the tab that said yes, and one that had stopped its save itself, do not say it; a save that is giving its file the name comes to its end first, and is told as every save (file-changes) | fn files::hub::Hub::begin_switch; files::switch::Files::alone; session::tab::Tab::stop_steps; saveas#runSave; session#Session.#switch; changes#Changes.leaveSaves; changes#Changes.hasStopped | at T-1; T-5; T-7
E-13 | bigjson is ended while a save of a tab runs | when the answer that the save was stopped still reaches the tab, it says "{file:apart} is no longer open. Check whether it was saved.", but not when it had stopped the save itself; when no answer reaches it, it says "The connection to bigjson was lost" (file-changes) | fn server::Running::stop_within; files::hub::Hub::stop; saveas#runSave; saveas#saveFailed | at T-9
E-14 | the file on the screen, or a list inside of a file, is shown for the first time after its session was opened, and the session names a stage for it | the way to the stage and the filter below it become one filter with the same records, and the page says "The stages of this file are one filter now. The others are in Recent."; when they do not fit into one filter, it says "The stages of this file are too long for one filter. They are in Recent.", and when the stages are gone, "The stages of this list are gone: the file has changed"; in these two cases the list has no filter, and the one below the stage stays as a draft and, when it was that of the session, goes into the history; stages that are there stay in the session, which names none of them after the next save (filters, stages) | fn files#TabFile.restore; session#Session.#join; session#Session.#opened; session#Session.#keepFilters; savestate#saved | at T-5; T-6
E-15 | a session is opened whose state has a filter for each file, from an older bigjson or changed by one | the search and the filter of the file on the screen, or of the one that is shown because that one is missing, are those of all files, that file is in view alone, the filters of the other files, also of missing ones, go into the history unless they are there, and their stages are named no more; the same holds for a state with an empty `wanted` in which the file on the screen is one object with a search or a filter of its own; beside any other `wanted` the filter that an object had goes into the history; when no file could be opened at first, this comes with the first ones that are opened (filters, stages) | fn session#Session.#takeWanted; session#Session.#keepFilters; session#Session.#restore; savestate#wantedOf | at T-5; T-6
E-16 | files of the session that were not open are opened later, because somebody else had made it or they were missing, also at another place | when no file of the session was open before, the files in view, the search and the filter are those of the state; else a file that the state had in view comes beside the others and follows their search and filter; it stays out of view when the user has chosen other files meanwhile, also when they came back to the same ones, or has closed one of those in view, or a list inside of a file, or a file that is one object, is on the screen; and, after a page has saved its view without it, when it is found at another place, or when the page was loaded or the session opened again since then (files, filters) | fn session#Session.#takeSession; session#Session.#takeWanted; session#Session.#joinView; session::saved::Current::show | at A-8; A-9
E-17 | the tab `Recent` of the filter popup is open for a list that has stages of an older bigjson | below the filters stands "Stages of before" with each of its stages; a click puts the way to the stage into the draft as one filter, a click with Shift adds it to the draft; no filter is applied and no stage is changed (filters, stages) | fn filterstages#stagesBefore; filterlists#filterLists | at T-5; T-6

## fields
SessionInfo.id | string | the name of the folder
SessionInfo.name | string | for a damaged one, the name of its folder
SessionInfo.state | SessionState | free, open, elsewhere, damaged
SessionInfo.files | number | how many files it names
SessionInfo.first | list of strings | the names of the first three files
SessionInfo.piped | number | the files that came through a pipe
SessionInfo.bytes | number | everything in its folder
SessionInfo.usedAt | number | milliseconds since 1970, UTC; the list has the newest first
SessionListAnswer.folder | string | the folder of sessions
SessionListAnswer.sessions | list of SessionInfo | all sessions
SessionOpen.session | string or null | null leaves the session
SessionOpen.force | yes or no | the user has said yes to what this tab was asked
SessionCreate.name | string | the name
SessionCreate.files | SessionFiles | current: with the open files; none: empty
SessionCreate.force | yes or no | the user has said yes; with none, to what this tab was asked; with current, data that still arrives stays out of the session
SessionRename.session | string | which session
SessionRename.name | string | the new name
SessionDuplicate.session | string | which session
SessionDuplicate.name | string | the name of the new one
SessionDuplicateAnswer.id | string | the id of the new one
SessionDelete.session | string | which session
SessionSave.session | string | the session that the tab means; absent: the open one
SessionSave.view | SessionView | what the tab shows
SessionPlace.check | SessionCheck | the schema check of the list
SessionMend.files | list of strings | the paths of missing files
SessionMend.how | MendHow | open, move, remove
SessionMend.path | string | only with move: where the file is now
OpenSession.id | string | the session that is open
OpenSession.name | string | its name
OpenSession.folder | string | the folder of sessions, only with --session-dir
OpenSession.view | SessionView | what was on the screen
OpenSession.missing | list of MissingFile | its files that are not open
OpenSession.changed | list of strings | open files that were another file than the session knew
MissingFile.path | string | the path in the session
MissingFile.name | string | the name for the user
MissingFile.why | error code, held or link | why it is not open
MissingFile.message | string | the sentence
SessionView.active | string or null | the file on the screen
SessionView.places | list of SessionPlace | the lists that were looked at, the newest first; of whole files only the one on the screen has a filter, the one of `wanted`, and one whose stage waits has the one below the stage
SessionView.chosen | list of strings | the files in view
SessionView.wanted | SessionWanted | search and filter of all open files; the page writes it and `chosen` whenever a file is on the screen
SessionPlace.filter | string | the filter of the list
SessionPlace.search | string | the search of a list inside of a file; the page names none for a whole file
SessionPlace.searchIn | SearchIn | the one field in which it looks; only beside a search
SessionPlace.query | string | the query of the last export of the list
SessionPlace.stages | list of SessionStage | its tree of stages
SessionPlace.stage | number | the stage that waits until the list is shown; `filter` is the one below it
SessionWanted.search | string | the search that is applied
SessionWanted.searchIn | SearchIn | the one field in which it looks; only beside a search
SessionWanted.filter | string | the filter
state.format | number | 1
state.name | string | the name
state.usedAt | number | when it was used last
state.files | list | key, path or copy, kind, origin, held, link, indexed
state.view | object | active, places, chosen, wanted
state.named | list | the names that lead to lists in documents
state.history | list | filters with their stars
state.queries | list | queries with their stars

## events
session.updated | "Session {name} was opened in another tab" | another session is open or none, or it has another name or other missing files; after files.updated
files.updated | nothing | the list of open files has changed; before session.updated
error | "The session cannot be saved: {reason:system}" | the state cannot be written, once until it can be again
error | "The session has no room for the stages of {lists:number} lists in {file}. They are gone when you close the file, leave the session or end bigjson." | the state has no room for stages, once for each file
error | "The session does not remember {name}: {reason:text}" | the session cannot remember a file that is open
