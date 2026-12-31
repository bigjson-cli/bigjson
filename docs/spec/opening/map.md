# map: opening
release bigjson=db9b6a96b8d8ffed054ca5b2a467f061ef5c7517

## about
opening | every way in which data comes into bigjson and leaves it again
command line | files and folders by name, --from-file, --from-dir, --from-pipe, --as, --yes
dialog "Open files" | `Open…` in the top bar, the plus at the top of the list of files in the sidebar, `Open files…` on the page without a file, or the keys Ctrl or Cmd with O
drop | files that are dragged anywhere over the page; the dialog "Opening the dropped file" follows
list of files | in the sidebar: which files are open and which of them are in view; each row has a button that closes its file, and a menu
piped data | standard input, shown from a copy that bigjson writes while it reads
export from standard input | `bigjson export -`, on the command line only

## options
--from-file | opens the files that a JSON file names; it can be given more than once
--from-dir | opens the JSON and JSONL files of a folder; it can be given more than once
--recursive | with --from-dir: also the files of its subfolders
--from-pipe | reads standard input: as data, or with `=paths` and `=paths0` as a list of paths
--yes | lets a manifest, folders and lists of paths name more than 100 files, at most 500
--as | the kind of the files of the command line and of the piped data; the `as` of a manifest entry wins over it
--session | the files of the command line are added to the session, and piped data is copied into its folder
--clear-cache | alone it does only this, and the program ends; at the start deletes the copies of dropped files and what a crash has left of piped data; piped data that another bigjson writes and a copy that it has open stay
--no-cache | changes nothing here but that no index of an opened file is kept between runs

## objects
session | it keeps the files that are opened in it, and the copies of dropped files and of piped data; a file of it that waits for a word of the user, since somebody else made the session or a link leads out of its project now, is listed and not open (sessions)
file | one that is open is known once, under its canonical path, to all tabs
pending changes | they are lost when their file is closed or read again, so the page asks
indexes | those on fields are deleted when their file is taken out of a session
export | `bigjson export -` copies standard input first and deletes the copy at its end

## collections
cache=<cache folder of the user>
copies=<cache>/copies
name_file=<a copy>.name
lock_file=<a copy>.lock
session_copies=<folder of the session>/copies
settings=<config folder of the user>/bigjson.json

## statuses
arriving - open
ended - open

## kinds
jsonl - | the given kind; or nothing but a byte-order mark; or a name that ends with .jsonl or .ndjson; or a first line that is one JSON value with more behind it
json - | the given kind; or every other file: one document
is_plain - | a plain argument of the command line: it does not count against the limits, and a folder opens the dialog
is_piped - | the copy of standard input of this run, or a file of a session that came through a pipe
sure - | of a dropped file that was looked for: the page sent the hashes of its start and its end

## terms
"piped data" | Source::Input(Input::Data) | what standard input holds
"stdin" | copies::STDIN_NAME | the name under which the copy of piped data is shown
"dropped file" | Origin::Dropped | a file that was dragged onto the page, or its copy
"copy" | NamedCopy | a file that bigjson has written and will delete
"JSON files" | FsList.all | the dialog lists folders and files that end with .json, .jsonl or .ndjson
"All files" | FsList.all | the dialog lists every file
"Recent" | RecentFile | the files opened last

## codes
not_found | "No file at {path}" | text files.not_found
no_permission | "You are not allowed to read {path}" | text files.no_permission
is_folder | "{path} is a folder" | text files.is_folder
encoding | "This file is {found}. bigjson reads UTF-8 only." | text files.encoding
encoding | "not text" | text files.not_text
read_failed | "The file cannot be read: {reason:system}" | text files.cannot_be_read
read_failed | "it is not a regular file" | text files.not_regular
read_failed | "The system lets bigjson open no more files" | text files.no_handles
read_failed | "The system lets bigjson open no more files, so {count:number} of them was left out. On macOS and Linux, "ulimit -n" with a higher number before the start allows more." | text files.left_out
read_failed | "The system lets bigjson open no more files, so {count:number} of them were left out. On macOS and Linux, "ulimit -n" with a higher number before the start allows more." | text files.left_out
read_failed | "The folder does not answer. Is its disk still connected?" | text files.folder_silent
cancelled | "The request was stopped" | text files.stopped
cancelled | "Another session was opened meanwhile, so this file was not opened" | text sessions.opened_meanwhile
not_open | "This file is not open" | text files.file_not_open
saving | "Wait until the save is done" | text editing.wait_for_save
busy | "{file} has {count:change}, which would be lost" | text editing.would_be_lost
not_found | "The path is too long" | text paths.too_long
not_found | "{path} is not a folder" | text paths.not_a_folder
not_found | "No JSON or JSONL files in {path}" | text paths.no_json_files
read_failed | "{path} is not a manifest: {reason:system}" | text paths.not_a_manifest
read_failed | "The piped data is not a list of paths: {reason:system}" | text paths.not_a_list
read_failed | "it is not a file" | text paths.not_a_file
read_failed | "it is not UTF-8" | text paths.not_utf8
read_failed | "it is larger than {limit:bytes}" | text paths.list_too_large
read_failed | "it is not JSON ({error:system})" | text paths.not_json
read_failed | "it is not an array" | text paths.not_an_array
read_failed | "it names no files" | text paths.names_no_files
read_failed | "item {number:plain} must be a path, or an object with "path" and, if wanted, "as": "json" or "jsonl"" | text paths.bad_entry
upload | "The name of the file cannot be read" | text copies.name_unreadable
upload | "The file cannot be copied: {error:system}" | text copies.copy_failed
upload | "the folder for copies is a link or a file, so it is left alone" | text copies.folder_left_alone
upload | "Another session was opened during the copy. Drop the file again." | text copies.other_session
upload | "The copy was stopped, because nothing more of the file came" | text copies.stalled
upload | "The connection was lost during the copy" | text copies.connection_lost
upload | "The connection to bigjson was lost during the copy" | text dropping.connection_lost
upload | "bigjson refused the copy (status {status:plain})" | text dropping.refused
write_failed | "The piped data cannot be copied: {error:system}" | text copies.stdin_not_stored
write_failed | "bigjson has stopped" | text exporting.stopped
write_failed | "The session cannot be saved: {reason:system}" | text sessions.not_saved
no_space | "There is not enough space to copy the piped data" | text copies.no_space_for_stdin
read_failed | "The piped data cannot be read: {error:system}" | text copies.stdin_unreadable
read_failed | "The piped data cannot be read any further: {error:system}. What came until then stays open." | text copies.stdin_read_no_further
no_space | "There is not enough space for the rest of the piped data. What came until then stays open." | text copies.no_space_for_rest
write_failed | "The rest of the piped data cannot be copied: {error:system}. What came until then stays open." | text copies.rest_not_stored
no_space | "There is not enough space to copy this file into the session" | text copies.no_space_for_file
write_failed | "This file cannot be copied into the session: {error:system}" | text copies.file_not_copied
cli | "--from-pipe needs piped data, for example: kubectl logs web | bigjson --from-pipe" | text terminal.nothing_piped
cli | "bigjson export - needs piped data, for example: kubectl logs web | bigjson export - --query '…'" | text terminal.nothing_piped_export
cli | "These are {count:file}. Add --yes to open more than {max:number} at once." | text terminal.needs_yes
cli | "These are more than {max:file}. That is the most that bigjson opens at once from a manifest, a folder or a list." | text terminal.too_many_files
cli | "None of the files can be opened" | text terminal.no_file_opened
internal | "{count:number} more problem at the start. The terminal names them all." | text terminal.more_problems_at_start
internal | "{count:number} more problems at the start. The terminal names them all." | text terminal.more_problems_at_start

## transitions

### T-1 none>arriving
actor: command line
api: --from-pipe
perm: any
who: the start of the program
fn: server::program::run; server::open_input; pipe::follow; pipe::Copying::run; pipe::Beginning::is_lines_after; pipe::Copying::open
read: hello [files, input]
look: the file `stdin` in the list of files, as soon as its data is known to be lines
g1 * cli | standard input is not a terminal | standard input | text terminal.nothing_piped | fn server::program::run
g2 * write_failed | with a session, its folder for copies is there, or can be made | session_copies | text sessions.not_saved | fn saved_sessions::locked::Locked::copies
g3 * write_failed | the copy and the files beside it can be made | copies; session_copies; name_file; lock_file | text copies.stdin_not_stored | fn pipe::follow; pipe::Place::make
g4 * no_space | the disk has room for them | copies | text copies.stdin_not_stored | fn pipe::code_of_write
g5 * encoding | what has arrived does not begin as UTF-16 or UTF-32, or with a zero byte | the first 4 bytes | text files.encoding | fn core::source::first_record_offset
w: copies=<the copy under a random name, without a session>; lock_file=<locked, without a session>; session_copies=<the copy, with a session>; name_file=<stdin>
ev: files.updated
fx: with a session the file belongs to it, and the copy stays when the reading ends (sessions)

### T-2 none>ended
actor: command line
api: --from-pipe
perm: any
who: the start of the program
fn: server::program::run; server::open_input; pipe::follow; pipe::Copying::run; pipe::Beginning::at_end; pipe::Copying::open
read: hello [files, input]
look: the file `stdin` in the list of files, when all of the data has come
g1 * cli | standard input is not a terminal | standard input | text terminal.nothing_piped | fn server::program::run
g2 * write_failed | with a session, its folder for copies is there, or can be made | session_copies | text sessions.not_saved | fn saved_sessions::locked::Locked::copies
g3 * write_failed | the copy and the files beside it can be made | copies; session_copies; name_file; lock_file | text copies.stdin_not_stored | fn pipe::follow; pipe::Place::make
g4 * no_space | the disk has room for them | copies | text copies.stdin_not_stored | fn pipe::code_of_write
g5 * encoding | the data does not begin as UTF-16 or UTF-32, or with a zero byte | the first 4 bytes | text files.encoding | fn core::source::first_record_offset
w: copies=<the copy under a random name, without a session>; lock_file=<locked, without a session>; session_copies=<the copy, with a session>; name_file=<stdin>
ev: files.updated
fx: this is the way of a JSON document, of one object or list on one line, of empty input and of `--as json` (opening)

### T-3 arriving>ended
actor: system
when: standard input ends
fn: pipe::Copying::run; files::Files::own_copy_is_complete; files::OwnCopy::state
read: hello [files, input]
look: the question of the button that closes the file, which no longer says that reading stops
ev: files.updated

### T-4 arriving>ended
actor: system
when: standard input cannot be read any further
fn: pipe::Copying::run; pipe::not_read; pipe::Copying::tell
read: hello [files, input]
look: the message on the page and in the terminal
ev: error; files.updated
fx: what came until then stays open (opening)

### T-5 arriving>ended
actor: system
when: the disk has no room for the next part
fn: pipe::Copying::run; pipe::not_written; pipe::code_of_write; pipe::Copying::tell
read: hello [files, input]
look: the message on the page and in the terminal
ev: error; files.updated
fx: what came until then stays open (opening)

### T-6 arriving>ended
actor: system
when: the next part cannot be written for another reason
fn: pipe::Copying::run; pipe::not_written; pipe::Copying::tell
read: hello [files, input]
look: the message on the page and in the terminal
ev: error; files.updated
fx: what came until then stays open (opening)

### T-7 arriving,ended>none "Close and delete"
actor: person
api: file.close
perm: any
who: any tab
screen: the button at the file in the list of files, its title `Close`, `Close the others` in the menu of another file, or `Close {count:file}` below the list after a search
fn: session::requests::Context::close; files::Files::try_to_take_out; files::Files::closed; pipe::Place::end
read: hello [files, input]
look: the list of files
g1 * page | the user has said yes to the question about the piped data | OpenFile.input | text sidebar.close_file; sidebar.close_file_and_others; sidebar.close_piped; sidebar.close_piped_and_others | fn sidebar#closeFiles; sidebar#questionOf
g2 * not_open | the file is still open | OpenFile.id | text files.file_not_open | fn files::Files::try_to_take_out
g3 * saving | no save of it runs | the save that runs | text editing.wait_for_save | fn files::pending::File::may_be_dropped
g4 * busy | it has no pending changes, or the user has said yes to losing them | OpenFile.pending | text editing.would_be_lost | fn files::pending::File::may_be_dropped
w: copies=<the copy and the files beside it are deleted, without a session>; session_copies=<the copy is deleted when the state without it is on the disk>
ev: files.updated
fx: the reading ends with the next part that arrives (opening); the file is taken out of the session (sessions)

### T-8 arriving,ended>none
actor: system
when: another session is opened or made with `Start empty`, or the open one is left
fn: files::switch::Files::switch_to; files::OwnCopy::end; pipe::Place::end; pipe::Place::put
read: hello [files, input]
look: the list of files
w: copies=<the copy is deleted, unless a session names it>
ev: files.updated; session.updated
fx: asked before, with the questions of the switch (sessions)

### T-9 arriving,ended>none
actor: system
when: the file of the piped data is saved under another name with `Save as…`
fn: files::save_as::Files::leave_old_path; files::restore::Files::moves_to; pipe::Place::end
read: hello [files, input]
look: the list of files, which has the new file in the place of `stdin`
w: copies=<the copy is deleted, without a session>; session_copies=<the copy is deleted when the state without it is on the disk>
ev: files.updated
fx: what arrives after the save has begun is lost, as the dialog says before (saving)

### T-10 arriving,ended>none
actor: system
when: bigjson ends: Ctrl+C, a signal to end, or the end of its terminal
fn: server::Running::stop_within; pipe::DeletedAtEnd::drop; pipe::Place::end
look: the folder for copies
w: copies=<the copy is deleted, unless a session names it>
fx: Ctrl+C asks first only when a file has pending changes, or a save or a change runs, never because of the piped data (opening); a copy that a session names is shown again when the session is opened (sessions)

### T-11 none>ended
actor: system
when: a session that names piped data is opened
fn: files::restore::Files::open_one; files::File::info
read: hello [files, input]
look: the file in the list of files
ev: files.updated; session.updated
fx: the file is read from the copy of the session, and nothing is read from standard input (sessions)

### T-12 none>ended
actor: system
when: standard input cannot be read, or its next part cannot be stored, before the data is known to be lines
fn: pipe::Copying::run; pipe::Beginning::at_end; pipe::Copying::open; pipe::Copying::tell
read: hello [files, input]
look: the file `stdin` in the list of files, and the message on the page and in the terminal
ev: files.updated; error
fx: what came until then is opened, also when it is nothing (opening)

## actions

### A-1 none
actor: command line
perm: any
who: the start of the program
fn: server::prepare; sources::steps; server::open_all; files::Files::open_from
read: hello [files, openDialog]
look: the list of files; one file alone is in view: without a session the first that is open, with one the last of those named here that is open
g1 * cli | a manifest, folders and lists of paths name at most 500 files; plain arguments do not count | the sources of the command line | text terminal.too_many_files | fn sources::Steps::add
g2 * cli | they name at most 100 files, or --yes is there | the sources of the command line | text terminal.needs_yes | fn sources::steps
g3 * not_found | the path is not too long for any system | the path | text paths.too_long | fn browse::access::check_length
g4 * not_found | the file is there | the path | text files.not_found | fn browse::access::Access::resolve
g5 * is_folder | it is a file, or a folder that is a plain argument | the path | text files.is_folder | fn core::source::SourceFile::open; server::open_all
g6 * read_failed | it is a regular file | the file | text files.cannot_be_read | fn core::source::SourceFile::open
g7 * no_permission | it may be read | the file | text files.no_permission | fn core::source::SourceFile::open
g8 * read_failed | it can be read | the file | text files.cannot_be_read | fn core::source::SourceFile::open
g9 * encoding | it does not begin as UTF-16 or UTF-32, or with a zero byte | the first 4 bytes | text files.encoding | fn core::source::first_record_offset
g10 * cli | without a session, something that was named is open, or a folder for the dialog | what was named | text terminal.no_file_opened | fn server::prepare
w: settings=<the opened files, first in the list of recent files>
fx: a folder that is a plain argument opens the dialog there in every page that is loaded, the first one of several (opening); a file that cannot be opened is missing in the open session, and else is told on the page and in the terminal (sessions)

### A-2 none
actor: command line
api: --from-file
perm: any
who: the start of the program
fn: server::prepare; sources::steps; sources::manifest; sources::read_manifest; server::open_all
read: hello [files]
look: the list of files
g1 * not_found | the path is not too long for any system | the path | text paths.too_long | fn browse::access::check_length
g2 * not_found | the manifest is there | the path | text files.not_found | fn browse::access::Access::resolve
g3 * read_failed | it is a file | the path | text paths.not_a_manifest | fn sources::manifest
g4 * no_permission | it may be read | the file | text files.no_permission | fn sources::manifest
g5 * read_failed | it can be read and has at most 4 MiB | the file | text paths.not_a_manifest | fn sources::read_short
g6 * read_failed | it is UTF-8 and JSON, an array with at least one entry, and each entry is a path or an object with `path` and, if wanted, `as`, with no other key | the file | text paths.not_a_manifest | fn sources::read_manifest; sources::read_entry
g7 * cli | with the other sources at most 500 files | the sources of the command line | text terminal.too_many_files | fn sources::Steps::add
g8 * cli | at most 100, or --yes is there | the sources of the command line | text terminal.needs_yes | fn sources::steps
w: settings=<the opened files, first in the list of recent files>
fx: a manifest that cannot be used is told, and the other sources go on (opening); its files are then opened as under A-1 (opening)

### A-3 none
actor: command line
api: --from-dir
perm: any
who: the start of the program
fn: server::prepare; sources::steps; browse::folder::Browser::json_files; server::open_all
read: hello [files]
look: the list of files
g1 * not_found | it is a folder | the path | text paths.not_a_folder | fn browse::folder::real_folder
g2 * no_permission | it can be listed | the folder | text files.no_permission | fn browse::folder::Browser::json_files
g3 * not_found | it has a file that ends with .json, .jsonl or .ndjson, with --recursive also in its subfolders | the folder | text paths.no_json_files | fn browse::folder::Browser::json_files
g4 * cli | with the other sources at most 500 files | the sources of the command line | text terminal.too_many_files | fn sources::Steps::add
g5 * cli | at most 100, or --yes is there | the sources of the command line | text terminal.needs_yes | fn sources::steps
w: settings=<the opened files, first in the list of recent files>
fx: a subfolder that cannot be read is told, and the other folders go on (opening)

### A-4 none
actor: command line
api: --from-pipe
perm: any
who: the start of the program, with `=paths` or `=paths0`
fn: server::program::run; server::prepare; sources::steps; sources::list; sources::read_list
read: hello [files]
look: the list of files
g1 * cli | standard input is not a terminal | standard input | text terminal.nothing_piped | fn server::program::run
g2 * read_failed | the list can be read and has at most 4 MiB | standard input | text paths.not_a_list | fn sources::read_short
g3 * read_failed | on Windows: each path is UTF-8 | standard input | text paths.not_a_list | fn sources::read_list
g4 * read_failed | it names a file | standard input | text paths.not_a_list | fn sources::read_list
g5 * cli | with the other sources at most 500 files | the sources of the command line | text terminal.too_many_files | fn sources::Steps::add
g6 * cli | at most 100, or --yes is there | the sources of the command line | text terminal.needs_yes | fn sources::steps
w: settings=<the opened files, first in the list of recent files>
fx: standard input is read to its end before bigjson serves (opening)

### A-5 none
actor: command line
perm: any
who: `bigjson export -`
fn: export::command::open; pipe::copy_all
look: the export that is written
g1 * cli | standard input is not a terminal | standard input | text terminal.nothing_piped_export | fn export::command::open
g2 * write_failed | the copy can be made and written | copies | text copies.stdin_not_stored | fn pipe::copy_all
g3 * no_space | the disk has room for it | copies | text copies.no_space_for_stdin | fn pipe::copy_all
g4 * read_failed | standard input can be read | standard input | text copies.stdin_unreadable | fn pipe::copy_all
g5 * encoding | it does not begin as UTF-16 or UTF-32, or with a zero byte | the first 4 bytes | text files.encoding | fn core::source::first_record_offset
w: copies=<the copy, deleted when the command ends; before it, copies that were last changed 7 days ago or longer are deleted: of piped data that a crash has left, and of dropped files that were open and that no bigjson has open now>
fx: the copy is read to its end before anything is exported (export)

### A-6 none "Open files…"
actor: person
api: fs.list
perm: any
who: any tab
screen: the dialog "Open files", with its folder, the parts of the path and the list
fn: session::requests::Context::look_at_folders; browse::list::Browser::list; openfiles#showBrowser
read: fs.list [path, parent, entries, cut]
look: the list of the dialog
g1 * read_failed | the folder answers within 10 seconds | the folder | text files.folder_silent | fn server::work::Work::run_in_time
g2 * not_found | the path is not too long | FsList.path | text paths.too_long | fn browse::access::check_length
g3 * not_found | it is there | FsList.path | text files.not_found | fn browse::access::Access::resolve
g4 * not_found | it is a folder | FsList.path | text paths.not_a_folder | fn browse::list::Browser::list
g5 * no_permission | it can be listed | the folder | text files.no_permission | fn browse::list::Browser::list
g6 * read_failed | the system gives its list | the folder | text files.cannot_be_read | fn browse::list::Browser::list

### A-7 none
actor: person
api: fs.complete
perm: any
who: any tab, while a path is typed in the dialog
screen: the offers below the path field
fn: browse::list::Browser::complete; openfiles#showBrowser
read: fs.complete [paths]
look: the offers below the path field
g1 * read_failed | the folder answers within 10 seconds; the page shows no offer then | the folder | text files.folder_silent | fn server::work::Work::run_in_time

### A-8 none
actor: person
api: fs.recent
perm: any
who: any tab, when the dialog is opened
screen: `Recent` in the dialog
fn: browse::list::Browser::recent; openfiles#showBrowser
read: fs.recent [files]
look: the list under `Recent`
g1 * read_failed | the disk answers within 10 seconds; the page shows no file then | settings | text files.folder_silent | fn server::work::Work::run_in_time

### A-9 none "Open file"
actor: person
api: file.open
perm: any
who: any tab
screen: the dialog "Open files": `Open file` or `Open {count:file}`, `Enter`, or a double click; and the dialog for dropped files
fn: openfiles#showBrowser; session#Session.openFiles; session::requests::Context::open; files::Files::add; files::Files::try_to_add; folders::Folders::hold_copy
read: hello [files]
look: the list of files; the last file that opens is in view alone
g1 * page | a file is chosen | - | text - | fn openfiles#showBrowser
g2 * not_found | the path is not too long | FileOpen.path | text paths.too_long | fn browse::access::check_length
g3 * not_found | the file is there | FileOpen.path | text files.not_found | fn browse::access::Access::resolve
g4 * cancelled | no other session is being opened | the switch that runs | text sessions.opened_meanwhile | fn files::Files::try_to_add
g5 * no_space | with a session: a copy that bigjson has stored elsewhere can be copied into it | session_copies | text copies.no_space_for_file | fn browse::upload::copy_into
g6 * write_failed | the same copy can be written | session_copies | text copies.file_not_copied | fn browse::upload::copy_into
g7 * is_folder | it is a file | the path | text files.is_folder | fn core::source::SourceFile::open
g8 * read_failed | it is a regular file | the file | text files.cannot_be_read | fn core::source::SourceFile::open
g9 * no_permission | it may be read | the file | text files.no_permission | fn core::source::SourceFile::open
g10 * read_failed | it can be read, and the system gives a file handle | the file | text files.cannot_be_read; files.no_handles | fn core::source::SourceFile::open; files::failure_of_file
g11 * encoding | it does not begin as UTF-16 or UTF-32, or with a zero byte | the first 4 bytes | text files.encoding | fn core::source::first_record_offset
g12 * cancelled | the tab is still there; nobody sees the message | - | text files.stopped | fn files::Files::file_of
w: settings=<the file, first in the list of recent files, unless it is a copy of a session>; lock_file=<without a session, for a copy of a dropped file: made beside it, and locked until the file is closed>
ev: files.updated
fx: the file is added to the open session (sessions); its index and profile begin (indexes)

### A-10 none
actor: person
api: fs.locate
perm: any
who: the tab on which files are dropped
screen: anywhere on the page; the dialog "Opening the dropped file", one row for each file, one file after the other
fn: drop#mountDrop; drop#showDropped; drop#hashes; browse::locate::Browser::locate
read: fs.locate [matches, sure]
look: what the row of the file says

### A-11 none "Open a copy (needs {size:bytes} free)"
actor: person
perm: any
who: the tab on which the file was dropped
screen: the row of a file that was not found, or was not the right one
fn: drop#showDropped; backend#upload; server::upload::upload; server::upload::copy; browse::upload::Browser::begin_upload; browse::upload::Upload::finish
look: `Copying…` in the row, then the file in the list of files
g1 * upload | the request has the cookie of the link, and comes from the page of bigjson | the headers Cookie and Origin | text terminal.no_token; terminal.not_from_page page dropping.refused | fn server::http::route; backend#upload
g2 * upload | the name of the file is sent, and can be read | the header X-File-Name | text copies.name_unreadable | fn server::upload::copy; browse::upload::Browser::begin_upload
g3 * upload | the copy can be made | copies; session_copies | text copies.copy_failed | fn browse::upload::Browser::begin_upload
g4 * upload | the session that was open at the start is still the open one | session_copies | text copies.other_session | fn browse::upload::Upload::look_at_session
g5 * upload | every part can be written | copies; session_copies | text copies.copy_failed | fn browse::upload::Upload::write
g6 * upload | no part takes longer than 30 seconds to come | - | text copies.stalled | fn server::upload::upload; server::upload::copy
g7 * upload | the connection lasts | - | text copies.connection_lost page dropping.connection_lost | fn server::upload::write; backend#upload
g8 * page | the user does not press `Cancel`, and the dialog stays; the row then offers the path and the copy again | - | text - | fn drop#showDropped; backend#upload
w: copies=<the copy under a random name with the extension of the dropped file, without a session>; session_copies=<the copy, with a session>; name_file=<the name of the dropped file>
fx: the page then opens the copy as under A-9 (opening); a copy that was not completed is deleted, and one that is complete but cannot be opened stays (opening)

### A-12 none "Close"
actor: person
api: file.close
perm: any
who: any tab
screen: the button at a file in the list of files; `Close the others` in a menu; `Close {count:file}` below the list after a search
fn: sidebar#closeFiles; sidebar#questionOf; session#Session.closeAll; session::requests::Context::close; files::Files::try_to_take_out
read: hello [files]
look: the list of files
g1 * page | in a session, a file with indexes on fields is taken out only after a yes | OpenFile.indexes | text sidebar.take_out_file; sidebar.take_out_files | fn sidebar#questionOf
g2 * not_open | the file is still open; the page takes it for closed | OpenFile.id | text files.file_not_open | fn files::Files::try_to_take_out
g3 * saving | no save of it runs | the save that runs | text editing.wait_for_save | fn files::pending::File::may_be_dropped
g4 * busy | it has no pending changes, or the user has said yes | OpenFile.pending | text editing.would_be_lost page pending.close_file; pending.close_files | fn files::pending::File::may_be_dropped; saveas#dropChanges
w: copies=<the copy of a dropped file stays>; session_copies=<a copy of the file is deleted when the state without it is on the disk>
ev: files.updated
fx: the file is taken out of the session, and its indexes on fields are deleted (sessions); it stays as it is on the disk (opening)

### A-13 none,arriving,ended "Reopen as JSON"
actor: person
api: file.reload
perm: any
who: any tab
screen: the menu of a JSONL file in the list of files
fn: saveas#reloadFile; session::requests::Context::reload; files::Files::read_again; files::Files::put_back
read: hello [files, kind]
look: the file as one document
g1 * page | with pending changes, the user has said yes | OpenFile.pending | text pending.read_again | fn saveas#dropChanges
g2 * not_open | the file is still open | FileReload.file | text files.file_not_open | fn session::requests::Context::begin_anew
g3 * saving | no save of it runs | the save that runs | text editing.wait_for_save | fn files::pending::File::may_be_dropped
g4 * busy | it has no pending changes, or the user has said yes | OpenFile.pending | text editing.would_be_lost | fn files::pending::File::may_be_dropped
g5 * not_found | the file is still there | OpenFile.path | text files.not_found | fn browse::access::Access::resolve
g6 * is_folder | it is a file | the path | text files.is_folder | fn core::source::SourceFile::open
g7 * read_failed | it is a regular file | the file | text files.cannot_be_read | fn core::source::SourceFile::open
g8 * no_permission | it may be read | the file | text files.no_permission | fn core::source::SourceFile::open
g9 * read_failed | it can be read, and the system gives a file handle | the file | text files.cannot_be_read; files.no_handles | fn core::source::SourceFile::open; files::failure_of_file
g10 * encoding | it does not begin as UTF-16 or UTF-32, or with a zero byte | the first 4 bytes | text files.encoding | fn core::source::first_record_offset
ev: files.updated
fx: when it cannot be read again, the file stays open as it was (opening); the views of the file end, in all tabs, and it keeps its id (opening); in a session the kind is remembered (sessions)

### A-14 none,arriving,ended "Reopen as JSONL"
actor: person
api: file.reload
perm: any
who: any tab
screen: the menu of a JSON file in the list of files, and the button beside a syntax error
fn: saveas#reloadFile; session::requests::Context::reload; files::Files::read_again; files::Files::put_back
read: hello [files, kind]
look: the file as records, one on each line
g1 * page | with pending changes, the user has said yes | OpenFile.pending | text pending.read_again | fn saveas#dropChanges
g2 * not_open | the file is still open | FileReload.file | text files.file_not_open | fn session::requests::Context::begin_anew
g3 * saving | no save of it runs | the save that runs | text editing.wait_for_save | fn files::pending::File::may_be_dropped
g4 * busy | it has no pending changes, or the user has said yes | OpenFile.pending | text editing.would_be_lost | fn files::pending::File::may_be_dropped
g5 * not_found | the file is still there | OpenFile.path | text files.not_found | fn browse::access::Access::resolve
g6 * is_folder | it is a file | the path | text files.is_folder | fn core::source::SourceFile::open
g7 * read_failed | it is a regular file | the file | text files.cannot_be_read | fn core::source::SourceFile::open
g8 * no_permission | it may be read | the file | text files.no_permission | fn core::source::SourceFile::open
g9 * read_failed | it can be read, and the system gives a file handle | the file | text files.cannot_be_read; files.no_handles | fn core::source::SourceFile::open; files::failure_of_file
g10 * encoding | it does not begin as UTF-16 or UTF-32, or with a zero byte | the first 4 bytes | text files.encoding | fn core::source::first_record_offset
ev: files.updated
fx: when it cannot be read again, the file stays open as it was (opening); the views of the file end, in all tabs, and it keeps its id (opening); in a session the kind is remembered (sessions)

### A-15 none "Show in Finder"
actor: person
api: file.show
perm: any
who: a tab on the computer on which bigjson runs
screen: the first entry in the menu of a file in the list of files, with a line below it; `Show in Explorer` on Windows and `Open the folder` on Linux
fn: session#Session.showFile; session::show::show; server::show::start_for
read: hello [showsFile]
look: a window of the system with the folder of the file
g1 * not_open | the file is open | FileShow.file | text files.file_not_open | fn session::show::show
g2 * bad_request | the page is on the computer on which bigjson runs | the addresses of its connection | text files.folder_elsewhere | fn session::show::show; server::connection::Link::is_from_here
g3 * internal | the system has a way to show a folder | HelloAnswer.showsFile | text files.no_folder_program | fn session::show::show; session::show::offered
g4 * read_failed | the file before it in this tab is started, and the disk answers, each within 10 seconds | the folder | text files.folder_silent | fn session::show::show; server::work::in_time; server::work::Work::run_in_time
g5 * bad_request | the file is no copy in a folder of bigjson | OpenFile.path | text files.folder_of_copies | fn session::show::show_at
g6 * not_found | the folder of the file is there | OpenFile.path | text files.no_longer_there | fn session::show::show_at
g7 * internal | the program starts, and does not fail within 250 ms | the system | text files.folder_not_opened | fn session::show::show_at; server::show::launch

## rules
R-1 | A file is read as the kind that is given; else as lines when it is empty or its name ends with .jsonl or .ndjson | fn core::doc::detect_kind | at A-1; A-9
R-2 | Else it is lines when its first line, looked for in the first 64 MiB, is one JSON value and more than white space follows; else it is one document | fn core::doc::detect_kind; core::doc::stream::starts_with_a_line | at A-1; A-9
R-3 | A byte-order mark of UTF-8 is skipped; UTF-16, UTF-32 and zero bytes among the first 4 bytes are refused | fn core::source::first_record_offset; core::source::start_after_mark | at A-1; A-9
R-4 | In a file of lines every line is a record, also a blank or a broken one; a final line end starts no further record | fn core::jsonl::Lines::new
R-5 | A record that is not JSON is shown as its raw text | fn lines#buildLines; lines#Builder.addBroken
R-6 | After a syntax error in a document nothing more is shown; the page says where, and offers `Reopen as JSONL` | fn render#remarks | at A-14
R-7 | A file is open once: another path or symbolic link that leads to it, but not a hard link, gives the open one, and the asked kind is ignored | fn files::Files::try_to_add; browse::access::Access::resolve | at A-9
R-8 | A path is resolved through links, and the path that comes out is the one that is opened | fn browse::access::Access::resolve
R-9 | A relative path counts from the folder in which bigjson was started; in a manifest from the folder of the manifest | fn browse::access::Access::real; sources::manifest | at A-1; A-2
R-10 | The sources of the command line are opened in the order in which they were given | fn cli::Sources::from_arg_matches; server::open_all | at A-1
R-11 | A file that is named twice is opened and counted once | fn sources::Names::is_new | at A-1; A-2; A-3; A-4
R-12 | A list of paths has one on each line, without the blank lines; with `=paths0` a zero byte ends each | fn sources::read_list | at A-4
R-13 | --from-dir takes the files of a folder, also hidden ones, in the order of the dialog; with --recursive it leaves out linked folders, folders that begin with a dot, and node_modules | fn browse::folder::Browser::json_files; browse::folder::is_followed | at A-3
R-14 | When the system gives no handle for a file, that file and the rest are left out, also when a handle is free again at once; 64 handles are held back for this, and no open file is looked at for changes and no folder begins to be watched meanwhile | fn server::SpareHandles::take; server::open_all; server::prepare; files::failure_of_file; files::watch::Files::pause_watching | at A-1
R-15 | The first page that connects is told of the first 3 problems of the start, and how many more there are; the terminal names all; with a session, a file that cannot be opened is told in the list of files and in the terminal only | fn server::in_short; server::prepare | at A-1
R-16 | Piped data is known to be lines after its first 4 bytes when the first byte that is not white space is not `{` or `[`, or its first line cannot start a value; with a whole value as first line when something follows it | fn pipe::Beginning::look_at; pipe::Beginning::step; pipe::seen_in | at T-1
R-17 | Else the kind is told at the end: a document; or lines when the input has nothing but white space, is shorter than 4 bytes and begins with neither `{` nor `[`, or is one line that is not JSON | fn pipe::Beginning::at_end | at T-2
R-18 | A first line of more than 4 MiB is not kept in memory, and the kind is read from the copy at the end | fn pipe::Beginning::step; pipe::Beginning::at_end | at T-2
R-19 | With --as jsonl the copy opens after the first 4 bytes, with --as json at the end | fn pipe::Beginning::look_at | at T-1; T-2
R-20 | The start waits 1 second for the copy to open; after that bigjson serves, and the terminal says "Standard input is not open yet. It opens on the page by itself: lines as soon as they are known to be lines, a JSON document when all of it is here."; other data than an object or a list opens without a second line | fn server::open_input | at T-1; T-2
R-21 | The copy grows while the data arrives, and the open file with it | fn pipe::Copying::run; files::Files::write_own_copy | at T-1
R-22 | A copy that cannot be opened is deleted | fn pipe::Copying::open; pipe::Place::delete | at T-1; T-2
R-23 | A session that has 500 files takes in no piped data: it is open without the session, and its copy is deleted as without one | fn files::Files::try_to_add; files::restore::Files::place_at | at T-1; T-2
R-24 | `Save as session…` while the data arrives leaves it out of the new session, and the reading goes on; piped data that has ended is copied into the folder of the new session | fn files::switch::Making::plan; files::switch::Making::copy
R-25 | The command that the page shows to start bigjson again leaves out piped data, unless a session is open: then it names the session | fn banner#startCommand
R-26 | The dialog starts in the folder of the command line, else in that of the start | fn browse::list::Browser::list; openfiles#mountOpenFiles
R-27 | The dialog lists folders first, then by name without regard to case, at most 10,000 entries | fn browse::list::Browser::list; browse::list::Found::order | at A-6
R-28 | With `JSON files` the dialog shows folders and files that end with .json, .jsonl or .ndjson; a full path that is typed selects any file | fn browse::list::Browser::list; openfiles#showBrowser | at A-6
R-29 | Files whose names begin with a dot are listed; a path is completed to such a name only when the dot is typed | fn browse::list::Browser::list; browse::list::Browser::complete | at A-6; A-7
R-30 | A link is listed as what it leads to; one that leads nowhere is listed as a file without a size | fn browse::list::Browser::found | at A-6
R-31 | At most 20 paths are offered, and none for a folder that cannot be read | fn browse::list::Browser::complete | at A-7
R-32 | 20 recent files are kept and 4 are shown; one that is gone has no size | fn prefs::Store::add_all_recent; browse::list::Browser::recent; openfiles#showBrowser | at A-8
R-33 | A dropped file is looked for by name, size, time and the hashes of its first and last 64 KiB, in the folders of recent and open files, in 4 levels of the folder of the start, 3 levels of Downloads, Desktop and Documents, and on macOS with Spotlight, for 2 seconds at most | fn browse::locate::Browser::locate_with; browse::locate::Search::check | at A-10
R-34 | One sure match is opened at once; one that is not sure is asked about; several are listed; none lets the user paste the path or make a copy | fn drop#showDropped | at A-10
R-35 | Without `crypto.subtle` the page sends no hashes, and the match is not sure | fn drop#hashes | at A-10
R-36 | When every dropped file is open, the dialog closes; `Done` stops the search and the copies | fn drop#showDropped | at A-10; A-11
R-37 | A dropped file has no size limit here; the name that is shown keeps at most 255 bytes, without folders and control characters | fn browse::upload::Browser::begin_upload; browse::upload::last_part | at A-11
R-38 | At each start, copies that were last changed 7 days ago or longer are deleted, but not piped data that another bigjson writes, nor a copy that another bigjson has open; closing a dropped file or a crash leaves its copy there until then | fn folders::Folders::remove_old_copies; folders::Folders::remove_old
R-39 | When a session is opened, files in its folder for copies that its state does not name are deleted | fn session::saved::Current::remove_unnamed_copies | at T-11
R-40 | A copy that bigjson stored in the cache is copied into the session that opens it | fn files::Files::copy_of_copy | at A-1; A-9
R-41 | Many files are closed 100 at a time, and the pages are told the list once for those that close together | fn session#Session.closeAll; files::Files::tell_files_soon | at A-12
R-42 | Save cannot write over a copy that bigjson deletes, and the page offers Save as; piped data that has ended can be saved in place when the open session has its copy | fn files::save_as::Files::no_place_to_save
R-43 | Without the connection the page sends nothing and says "The connection to bigjson was lost"; a request that was sent before can be done all the same | fn client#ProtocolClient.#send; client#ProtocolClient.#lost | at T-7; A-6; A-9; A-10; A-12; A-13; A-14
R-44 | Several files are opened one after the other; the dialog closes when all are open, else those that failed stay chosen with their messages in the dialog; closing it stops nothing, and the messages then come at the edge of the page | fn openfiles#showBrowser; session#Session.openFiles | at A-9
R-45 | A typed path whose folder cannot be listed, or whose file is not there, gives no message: nothing is chosen, and `Open file` stays off | fn openfiles#showBrowser | at A-6; A-9
R-46 | When nothing that was named can be opened, no folder for the dialog is among it and there is no session, the program ends with "None of the files can be opened", behind the reasons | fn server::prepare | at T-1; T-2; A-1; A-2; A-3; A-4
R-47 | A file counts as a copy of a session when it lies in the folder for copies of the open one, or in that of an earlier one as long as a file there is open | fn browse::access::Access::is_copy_of_session; browse::access::Access::open_copies; browse::access::Access::keep_copies
R-48 | When the folder for copies is a link or a file, nothing in it is used or deleted: without a session no dropped file and no piped data can be copied; the terminal warns at the start | fn folders::Folders::own_copies; folders::Folders::left_alone | at T-1; T-2; A-5; A-11
R-49 | `Copies outside of sessions` in the dialog `Storage` deletes the copies in the cache that are not open here, but not piped data that another bigjson writes, nor a copy that another bigjson has open | fn session::storage::Copies::look; session::storage::Copies::clear
R-50 | When reading ends early, the page and the terminal say "The piped data cannot be read any further: {error:system}. What came until then stays open.", "There is not enough space for the rest of the piped data. What came until then stays open." or "The rest of the piped data cannot be copied: {error:system}. What came until then stays open."; the reading is not tried again | fn pipe::not_read; pipe::not_written; pipe::Copying::tell | at T-4; T-5; T-6; T-12
R-51 | Without --from-pipe standard input is not read, and nothing says so: no copy of it is made, and when nothing else is named the page starts without a file | fn cli::Sources::input; sources::steps; server::program::run | at T-1; T-2; A-1
R-52 | A folder that is dragged onto the page is taken for one file with the name of the folder: the page does not look into it, only files are searched for, and its row says "This file cannot be found. Browsers do not reveal where a dropped file lives." | fn drop#mountDrop; drop#showDropped; browse::locate::Search::check | at A-10
R-53 | In the row of a dropped folder nothing opens it: its path is refused with "{path} is a folder", and `Open a copy` fails because the browser cannot read a folder as a file; the files in it can be dropped, chosen in the dialog "Open files" or named with --from-dir | fn drop#showDropped; backend#upload; core::source::SourceFile::open | at A-9; A-10; A-11
R-54 | In a window at most 600 pixels wide `Recent` stands above the list of the dialog and not beside it, and the rows of files have no date | fn openfiles#showBrowser | at A-6; A-8
R-55 | When the parts of the path are wider than their place, the dialog shows their end: the folder that is listed, with as much of the way to it as still fits; of a name that alone is wider, its start | fn openfiles#showBrowser | at A-6
R-56 | Several files that are opened together, on the command line, from a folder, in the dialog or by a drop, are not shown as one list by that: one of them is in view alone; a click on a name shows another one, and with at least two lists the box of `All files`, or the boxes of the files, bring the others into view (reading) | fn session#Session.openFiles; session#Session.activate; chosen#viewOnly; filelist#mountFileList | at A-1; A-2; A-3; A-4; A-9; A-10
R-57 | A file that a tab did not open itself, from another tab or from piped data, comes into its list of files and not into view; in a tab without a file it is shown; a file of the open session that was missing or held until then can come beside those in view (sessions:E-16) | fn session#Session.#takeFiles; session#Session.#showAny; chosen#listChanged | at T-1; T-2; A-9
R-58 | After files are closed, those that are left of the ones in view stay in view, else another open one; one that could not be closed comes back into view, unless the user has chosen others meanwhile | fn sidebar#closeFiles; session#Session.closeAll; chosen#listChanged | at T-7; A-12
R-59 | A file that is one object is never in one list with others; the others of the list leave the view when it comes into it, and it leaves theirs when it is read again as an object: the tab that has asked for that shows it alone, another tab goes on with the others that were in view; its box, where the list has boxes, says "one object, so it is viewed on its own" | fn chosen#toggle; chosen#viewOnly; chosen#listChanged; filelist#mountFileList; session#Session.#reloaded; session#Session.#stayInView | at A-9; A-13; A-14
R-60 | With more than 20 open files the list has a field `Find a file`, which looks for them by name; `Close {count:file}` below the list closes all that it has found | fn filelist#mountFileList | at T-7; A-12
R-61 | The row of a file has its records and its size, or its keys and its size when it is one object; while the file is being indexed, or an index on a field is built, how far that is stands there instead | fn filelist#mountFileList; sidebar#mountFiles; indexpanel#buildingOf | at T-1; T-2; A-1; A-9; A-13; A-14
R-62 | The entry that shows a file in its folder has the words of the system on which bigjson runs; it is missing when `hello` does not offer it, and for piped data and copies of dropped files | fn sidebar#mountFiles; sessionspanel#isCopy; session::show::offered | at A-15
R-63 | macOS and Windows select the file in its folder, Linux opens the folder; when the file is gone, the folder is shown alone | fn server::show::start_for; session::show::show_at | at A-15
R-64 | It is not offered when bigjson was started over SSH, nor on a Linux without a screen or without a program that opens folders, nor on a Windows whose `SystemRoot` is no whole path to a folder with the Explorer | fn server::show::find | at A-15
R-65 | No shell reads the path: it is one argument, on Windows one part in quotes; a path with a quote or a control character is refused there; when the path of the file has 260 units of UTF-16 or more, the folder is shown alone, and when that one has as many, nothing is started | fn server::show::start_for; server::show::for_explorer; server::show::in_quotes | at A-15
R-66 | One file of a tab is shown at a time, the next ones wait until its program is started, also when its request was stopped, but at most 10 seconds (g4) | fn session::show::show; session::tab::Tab::new | at A-15

## effects
E-1 | a file is opened | with a session it is added to it, on sessions | fn files::Files::try_to_add | at A-1; A-9
E-2 | a file is closed | it leaves the session, and its copy and indexes are deleted when the state is on the disk, on sessions and indexes | fn files::restore::Files::forget; session::saved::Current::take_out | at T-7; A-12
E-3 | a file is closed or read again | its views and exports end in all tabs, on export | fn files::hub::Hub::remove_file | at T-7; A-12; A-13; A-14
E-4 | bigjson starts | old copies are deleted, and with --clear-cache all copies but the piped data that another bigjson writes and the copies that it has open | fn server::prepare; folders::Folders::clear_cache
E-5 | a file is opened beside others | the search and the filter of the open files hold for it, too, also when it is one object; when no file was open, it is shown with all of its records (filter) | fn session#Session.#takeFiles; files#TabPlace.constructor | at A-9

## fields
OpenFile.id | number | the file in this run
OpenFile.path | string | the full path, that of the copy for a copy
OpenFile.name | string | the last part of the path, or the name of a copy
OpenFile.kind | jsonl or json | how the file is read
OpenFile.holds | list or object | object: the file is one object, which is viewed on its own; list: lines, an array or another single value
HelloAnswer.showsFile | finder, explorer or folder | how a file is shown in its folder; absent: not for this page
FileShow.file | number | the open file to show
OpenFile.size | number | bytes on the disk
OpenFile.records | number or null | null until the file is indexed
OpenFile.input | arriving or ended | only for piped data
FileOpen.path | string | the file that is asked for
FileOpen.as | jsonl or json | absent: the content and the name decide
FileReload.as | jsonl or json | absent: the kind stays
FsList.path | string | empty: the folder of the start
FsList.all | boolean | every file, not only JSON-like ones
FsListAnswer.cut | boolean | there are more entries than were sent
FsLocate.name | string | the name of the dropped file
FsLocate.size | number | its size
FsLocate.mtime | number | its time of change
FsLocate.head | string | SHA-256 of its start
FsLocate.tail | string | SHA-256 of its end
FsLocateAnswer.matches | list of paths | the files that fit
FsLocateAnswer.sure | boolean | the hashes were compared

## events
files.updated | nothing | a file is opened, closed or read again, and the piped data has ended
session.updated | nothing | the open session or its missing files have changed
error | "The piped data cannot be read any further: {error:system}. What came until then stays open." | standard input cannot be read
error | "There is not enough space for the rest of the piped data. What came until then stays open." | the disk is full
error | "The rest of the piped data cannot be copied: {error:system}. What came until then stays open." | a part cannot be written
