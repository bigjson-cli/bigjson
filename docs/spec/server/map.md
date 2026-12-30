# map: server
release bigjson=01d68cf801c7ecc3e5ded3efeb869929703b60f5

## about
server | the running program `bigjson`, which serves the page to browsers, from its start to its end
link | printed on standard output, `http://<address>:<port>/?t=<key>`, one line for each address
tab | one browser tab of the page, with its own connection
connection banner | over the page, while the connection is lost and after it is given up
command line | --port, --host, --no-open, --read-only, --root, --verbose, --help, --version
terminal | the link, the questions before an end with changes, and lines about problems

## options
--port | uses this port and no other; short `-p`; 0 lets the system choose one
--host | binds this address instead of 127.0.0.1; it takes an IP address, not a name
--no-open | prints the link and does not open the browser
--read-only | refuses every change, save and save as, and an export to a file; a download still works
--root | limits files to this folder; can be given more than once
--verbose | logs to standard error what bigjson does; short `-v`
--help | prints the help and ends; short `-h`
--version | prints the version and ends; short `-V`

## objects
session | written when bigjson ends; a tab that connects gets the one that is open
file | all tabs see the same open files and the same pending changes
export | one that runs is stopped by the end and does not hold it up with a question
tab | bigjson serves any number of them

## terms
"link" | Running.urls | the address with the key of this run, as the terminal prints it
"tab" | Tab | one connection of a page to the server

## codes
cli | "--from-pipe needs piped data, for example: kubectl logs web | bigjson --from-pipe" | text terminal.nothing_piped
cli | "The current folder cannot be used: {error:system}" | text terminal.no_current_folder
cli | "Your home folder cannot be found" | text terminal.no_home_folder
cli | "bigjson cannot start: {error:system}" | text terminal.cannot_start
cli | "No file at {path}" | text files.not_found
cli | "{path} is not a folder" | text paths.not_a_folder
cli | "You are not allowed to read {path}" | text files.no_permission
cli | "These are {count:file}. Add --yes to open more than {max:number} at once." | text terminal.needs_yes
cli | "These are more than {max:file}. That is the most that bigjson opens at once from a manifest, a folder or a list." | text terminal.too_many_files
cli | "None of the files can be opened" | text terminal.no_file_opened
cli | "The system gives no random numbers: {error:system}" | text terminal.no_random
cli | "Port {port:plain} is in use. Choose another with --port." | text terminal.port_in_use
cli | "No port from {first:plain} to {last:plain} is free. Choose another with --port." | text terminal.no_free_port
cli | "The address cannot be used: {error:system}. Choose another with --host or --port." | text terminal.address_unusable
cli | "Press Ctrl+C again to end bigjson without saving them" | text quitting.end_without_saving
cli | "Press Ctrl+C again to stop the save and end bigjson" | text quitting.stop_save_and_end
cli | "Press Ctrl+C again to end bigjson without it" | text quitting.end_without_change
cli | "Press Ctrl+C again to end bigjson and lose all of it" | text quitting.end_and_lose_all
cli | "{file} has pending changes" | text quitting.has_changes
cli | "{files:text} have pending changes" | text quitting.have_changes
cli | "{file} is being saved" | text quitting.is_saved
cli | "{files:text} are being saved" | text quitting.are_saved
cli | "A change is being made" | text quitting.change_runs
cli | "a change is being made" | text quitting.a_change_runs
read_only | "bigjson was started with --read-only, so your files cannot be changed" | text terminal.read_only
outside_root | "{path} is outside the folders given with --root" | text paths.outside_root
bad_request | "The message cannot be read: {reason:system}" | text terminal.message_unreadable
bad_request | "it is not text" | text terminal.message_not_text
internal | "Too many requests of this tab are waiting" | text sessions.too_many_requests
internal | "Too many lists are open in this tab. Close some files." | text files.too_many_views

## actions

### A-1 none "Start bigjson"
actor: command line
api: --port; --host; --no-open; --read-only; --root; --verbose
perm: any
screen: the terminal
fn: server::program::run; server::start_with
look: the link on standard output, or a line on standard error
g1 * cli | with --from-pipe, standard input is not a terminal |  | text terminal.nothing_piped | fn server::program::run
g2 * cli | the current folder can be used |  | text terminal.no_current_folder | fn folders::Folders::find
g3 * cli | the system names a home folder, when no other data folder is set |  | text terminal.no_home_folder | fn folders::Folders::find_from
g4 * cli | the system gives threads and a way to hear signals |  | text terminal.cannot_start | fn server::program::run; server::program::serve
g5 * cli | every --root is there, is a folder and can be read |  | text files.not_found; paths.not_a_folder; files.no_permission | fn browse::access::Access::new
g6 * cli | a manifest, folders and a list of paths name at most 500 files, also with --yes |  | text terminal.too_many_files | fn sources::steps
g7 * cli | they name at most 100 files, or --yes is given |  | text terminal.needs_yes | fn sources::steps
g8 * cli | without a session, when files were named: one of them opens, standard input can still open, or a folder was named without --from-dir |  | text terminal.no_file_opened | fn server::prepare
g9 * cli | the system gives random numbers for the key and the name of the run |  | text terminal.no_random | fn server::secrets
g10 * cli | the port of --port is free |  | text terminal.port_in_use | fn server::bind
g11 * cli | without --port, one of the ports 4191 to 4290 is free |  | text terminal.no_free_port | fn server::bind
g12 * cli | the address and port can be bound; a port of --port that the system forbids is refused here |  | text terminal.address_unusable | fn server::bind
fx: prints one link for each address (server); opens the first link in the browser (server)

### A-2 none "Show the help or the version"
actor: command line
api: --help; --version
perm: any
screen: the terminal
fn: cli::Command::try_from_words; export::command::refuse_words
look: the text on standard output

### A-3 none "Open the link"
actor: person
perm: any
who: whoever has the link
screen: a tab of the browser
fn: server::http::answer; server::http::route
look: the page, or one line of plain text where the page is refused
fx: sets a cookie with the key for this port (server)

### A-4 none "Connect a tab"
actor: system
when: the page opens its WebSocket
api: hello
perm: any
fn: client#ProtocolClient.#connect; session::run; session::requests::Context::hello
look: the page shows the open files and the open session
fx: the first tab is told what went wrong at the start (opening)

### A-5 none "Send a message"
actor: system
when: the page sends a message over its WebSocket
perm: any
fn: session::requests::Reader::receive; session::requests::Reader::start
g1 * bad_request | the message is text, is JSON and is a request of the protocol |  | text terminal.message_unreadable; terminal.message_not_text | fn session::message::read; session::requests::Reader::refuse_binary
g2 * internal | fewer than 256 requests of the tab have not ended |  | text sessions.too_many_requests | fn session::tab::Tab::begin

### A-6 none "Show one more list"
actor: person
api: view.open
perm: any
who: any tab
fn: session::requests::Context::open_view; files::hub::Hub::new_view
g1 * internal | the tab has fewer than 4096 views |  | text files.too_many_views | fn files::hub::Hub::new_view

### A-7 none "Change records"
actor: person
api: change.add; change.undo; change.redo; change.revert; change.discard; change.list
perm: not --read-only
who: any tab
screen: the page offers none of this with --read-only
fn: session::message::read; session::message::changes_something
read: hello [readOnly]
g1 * read_only | bigjson was started without --read-only | HelloAnswer.readOnly | text terminal.read_only | fn session::message::read; session::message::refused_in_read_only

### A-8 none "Save"
actor: person
api: save
perm: not --read-only
who: any tab
screen: the page offers no save with --read-only
fn: session::message::read; session::save::run
read: hello [readOnly]
g1 * read_only | bigjson was started without --read-only | HelloAnswer.readOnly | text terminal.read_only | fn session::message::read; session::message::refused_in_read_only

### A-9 none "Save as"
actor: person
api: save.as
perm: not --read-only
who: any tab
screen: the dialog of Save as
fn: session::message::read; files::save_as::Files::save_file_as
read: hello [readOnly, roots]
g1 * read_only | bigjson was started without --read-only | HelloAnswer.readOnly | text terminal.read_only | fn session::message::read; session::message::refused_in_read_only
g2 * outside_root | the path to write lies in a folder of --root | HelloAnswer.roots | text paths.outside_root | fn browse::access::Access::resolve_new; files::save_as::Files::path_of_target

### A-10 none "Export to a file"
actor: person
api: export
perm: not --read-only
who: any tab
screen: the export dialog; with --read-only it has `Download` only
fn: session::export::answer; session::export::target
read: hello [readOnly, roots]
g1 * read_only | the export has no path, or bigjson was started without --read-only | HelloAnswer.readOnly | text terminal.read_only | fn session::export::answer; session::message::refused_in_read_only
g2 * outside_root | the path to write lies in a folder of --root | HelloAnswer.roots | text paths.outside_root | fn browse::access::Access::resolve_new; session::export::target

### A-11 none "List a folder"
actor: person
api: fs.list
perm: any
who: any tab
screen: the file dialog
fn: browse::list::Browser::list
read: hello [roots]
g1 * outside_root | the folder lies in a folder of --root | HelloAnswer.roots | text paths.outside_root | fn browse::access::Access::resolve

### A-12 none "Open a file"
actor: person
api: file.open
perm: any
who: any tab
screen: the file dialog
fn: session::requests::Context::open; files::Files::add
read: hello [roots]
g1 * outside_root | the file lies in a folder of --root | HelloAnswer.roots | text paths.outside_root | fn browse::access::Access::resolve

### A-13 none "Reload"
actor: person
api: file.reload
perm: any
who: any tab
screen: the banner of a file that changed on the disk
fn: session::requests::Context::reload; files::Files::read_for
read: hello [roots]
g1 * outside_root | the path of the file still leads into a folder of --root | HelloAnswer.roots | text paths.outside_root | fn browse::access::Access::resolve

### A-14 none
actor: system
when: the WebSocket of a tab closes, cannot be made, or `hello` is refused
perm: any
fn: client#ProtocolClient.#lost; client#ProtocolClient.#welcome
look: the banner `Connecting again…`
g1 * page | a new connection gets its answer to `hello` within 5 seconds |  | text terminal.server_stopped | fn client#ProtocolClient.#lost
g2 * page | the server that answers is the same run | HelloAnswer.run | text terminal.server_stopped | fn client#ProtocolClient.#welcome
fx: the requests without an answer fail with `The connection to bigjson was lost`; the page takes the files and the session of the new connection, with new views

### A-15 none "Ask for something without a connection"
actor: person
perm: any
who: any tab
fn: client#ProtocolClient.#send
g1 * page | the connection is there, or the page still waits for its first one |  | text common.connection_lost | fn client#ProtocolClient.#send

### A-16 none "Press Ctrl+C"
actor: command line
perm: any
who: whoever is at the terminal of bigjson; Ctrl+\ on Linux and macOS does the same
screen: the terminal
fn: server::program::serve; server::program::Ending::hear
g1 * cli | nothing would be lost, or it is the key again after a question that covers what would be lost now | Loss.saving; Loss.changed; Loss.is_changing | text quitting.end_without_saving; quitting.stop_save_and_end; quitting.end_without_change; quitting.end_and_lose_all | fn server::program::Ending::hear; server::program::question_about

### A-17 none
actor: system
when: bigjson is asked to end by SIGTERM or SIGHUP, or on Windows by Ctrl+Break; a terminal that closes sends SIGHUP
perm: any
fn: server::program::Ending::hear
fx: ends at once without a question, also with pending changes or a save at work (server)

### A-18 none
actor: system
when: an interrupt ends the program
perm: any
fn: server::program::end; server::Running::stop_within; server::stop_files
fx: stops saves, exports and all other requests, closes all connections and files (server); writes the open session and lets it go (sessions); deletes unfinished files and waiting downloads (export)

### A-19 none "Close or reload a tab"
actor: person
perm: any
who: any tab
screen: the question of the browser before the page is left
fn: app#startApp; saveas#wouldLoseChanges
g1 * page | no open file has pending changes, or the page was told that bigjson has stopped, or the user leaves all the same |  | text - | fn saveas#wouldLoseChanges
fx: the server ends the requests of the tab, but a save and a save as go on; open files and pending changes stay (file-changes)

## rules
R-1 | the address is 127.0.0.1 unless --host names another one | fn server::start_with | at A-1
R-2 | with --host and an address that is not of this computer alone (loopback), standard error says "Warning: anyone on the network who has the link can reach the files, and the connection is not encrypted" | fn server::program::serve | at A-1
R-3 | with --host 0.0.0.0 or ::, one link is printed for each address of this computer of that family, without IPv6 link-local ones, the loopback one first | fn server::addresses::reachable; server::addresses::of_open_host | at A-1
R-4 | without --port the first free port from 4191 to 4290 is taken; a port that the system refuses with no permission is passed over | fn server::bind | at A-1
R-5 | the files are opened before the port is bound; when the port cannot be had, they are closed again and the session is written | fn server::start_with | at A-1
R-6 | standard output gets each link; "Press Ctrl+C to stop bigjson" follows only when it is a terminal | fn server::program::announce | at A-1
R-7 | without --no-open the first link is opened; when that fails, standard output says "Open this link in your browser: {url}" | fn server::program::announce | at A-1
R-8 | an interrupt before the link is printed ends the start with code 0, without a question | fn server::program::serve | at A-1
R-9 | exit code 0: a clean end after an interrupt, also when changes were lost or the session could not be written; and --help and --version | fn server::program::serve; export::command::refuse_words | at A-2; A-16; A-17; A-18
R-10 | exit code 1: the port cannot be had, no file can be opened, a wrong --root, and the other reasons that stop a start | fn server::StartError::exit_code; server::program::fail | at A-1
R-11 | exit code 2: --from-pipe without piped data, too many files, and words of the command line that cannot be read | fn server::StartError::exit_code; server::program::run; export::command::refuse_words | at A-1
R-12 | the key is 16 random bytes written as 32 hex digits, new at every start | fn server::access::Token::new; server::secrets | at A-1; A-3
R-13 | every request is checked first for one `Host` header that names this computer: `localhost`, 127.0.0.1, [::1] or an address that a link names; else status 403 and "This request does not come from the page of bigjson, so it is refused" | fn server::access::Hosts::check; server::access::Hosts::read; server::access::Hosts::is_here | at A-3; A-4
R-14 | the port in `Host` can be any number, and none means 80 | fn server::access::Hosts::read | at A-3
R-15 | a GET below `/assets/` needs no key; an unknown name there answers "There is nothing here" (404) | fn server::http::route; server::http::static_file | at A-3
R-16 | a GET of `/` with `t` in its address: the right key gives the page and the cookie, a wrong one status 401 and "Open the link that bigjson printed in the terminal", also with a right cookie | fn server::http::route; server::access::token_of_link | at A-3
R-17 | every other request needs the cookie, else status 401 and "Open the link that bigjson printed in the terminal" | fn server::access::has_cookie; server::http::route | at A-3; A-4
R-18 | the cookie is named `bigjson_<port>` after the port in `Host`, and is HttpOnly and SameSite=Strict | fn server::access::Host::cookie_name; server::http::route | at A-3
R-19 | the WebSocket and every request but a GET need one `Origin` that is `http://` and the `Host`, else status 403 and "This request does not come from the page of bigjson, so it is refused" | fn server::access::is_own_origin; server::http::route | at A-3; A-4
R-20 | behind these checks, a wrong method of a known address answers "This is not possible here" (405), and any other address "There is nothing here" (404) | fn server::http::route | at A-3
R-21 | a build without the page answers `This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again.` | fn server::http::page | at A-3
R-22 | every answer forbids other sources, frames, type guessing and a referrer; the page is never stored by the browser | fn server::http::add_safety_headers; server::http::page | at A-3
R-23 | the page takes the key out of the address bar as soon as it has loaded | fn boot#boot | at A-3
R-24 | a request that comes while bigjson stops is answered with status 503 and "bigjson has stopped" | fn server::http::answer | at A-18
R-25 | a page of another version than the server loads itself again, once for each version | fn client#ProtocolClient.#checkVersion | at A-4; A-14
R-26 | each tab has its own connection, views and requests; open files, pending changes and the open session are one for all tabs | fn session::run; files::hub::Hub::add_tab; files::hub::Hub::remove_tab | at A-4
R-27 | news go only to tabs that have had their answer to `hello`: those about the files to all, those about one list to the tabs that show it | fn files::hub::Hub::listening; files::hub::Hub::tell_all; files::hub::Hub::tell_viewers | at A-4
R-28 | a message, and a frame, is at most 40 MiB; a larger one breaks the connection | fn server::http::socket | at A-5
R-29 | while 8 MiB of answers of a tab wait to be read, no further request of it is read or worked on | fn session::run; session::tab::Tab::has_room; session::tab::Tab::turn | at A-5
R-30 | 8 requests of one kind of a tab work at the same time, the others wait | fn session::tab::Tab::turn; session::tab::Tab::new | at A-5
R-31 | `cancel` is done as soon as it is read, before the limit of 256 requests | fn session::requests::Reader::start | at A-5
R-32 | requests of one tab that are not worked off hold at most 80 MiB | fn session::requests::Reader::receive | at A-5
R-33 | with --read-only a request that changes is refused before its other fields are read | fn session::message::read; session::message::changes_something | at A-7; A-8; A-9
R-34 | every folder of --root counts from the folder of the start, with its links resolved | fn browse::access::Access::new | at A-1
R-35 | with --root a path is checked after its links, and one that leaves the folders on its way is refused, also when it comes back; a link from outside into them is allowed; a path outside gets the same message whether or not something is there | fn browse::access::Access::resolve; browse::access::Access::walk | at A-11; A-12; A-13
R-36 | beside --root these are allowed: the folder of copies of bigjson unless it is a link, that of the open session, and those of sessions before it as long as a file in them is open | fn browse::access::Access::allows; browse::access::Access::open_copies; browse::access::Access::keep_copies | at A-9; A-10; A-11; A-12; A-13
R-37 | the file dialog starts in the first folder of --root when the folder of the start is not allowed, and offers no parent outside | fn browse::list::Browser::first_folder; browse::list::Browser::list | at A-11
R-38 | links that lead outside of --root are not listed, completed paths give nothing outside, and recent files outside are left out | fn browse::list::Browser::found; browse::list::Browser::complete; browse::list::Browser::recent | at A-11
R-39 | a dropped file is searched for only in folders that reach into those of --root | fn browse::locate::Search::walk | at A-12
R-40 | `bigjson` asks before it ends for pending changes, for saves at work and for a change on its way; not for an export, piped data or the session | fn files::switch::loss::Loss::of_changes; files::switch::Files::changes_at_risk | at A-16
R-41 | a Ctrl+C within 500 ms of the question counts as the one that was asked about | fn server::program::Ending::hear | at A-16
R-42 | a Ctrl+C for something that the last question did not name asks again, also for a further change of the same file; a question holds without a limit of time | fn server::program::Ending::hear; files::switch::loss::Loss::covers | at A-16
R-43 | the question names up to 10 files and says how many more there are | fn server::program::of_files; server::program::question_about | at A-16
R-44 | the end waits 1 second, on Windows 10, for saves and exports that were stopped; what is unfinished then is deleted | fn server::program::end; server::Running::stop_within | at A-18
R-45 | a file that is just getting its name is waited for, at most 10 seconds | fn server::program::after_naming | at A-18
R-46 | a session that is not written after 10 seconds is left, and the terminal says "The disk does not answer, so bigjson ends without waiting for it. The last changes of the session may be missing."; when the session cannot be written for another reason, the terminal says that | fn server::stop_files; files::switch::Files::leave | at A-18
R-47 | the page tries to connect again about every second, for 5 seconds; after that it never tries again, and only a reload starts anew | fn client#ProtocolClient.#lost; client#ProtocolClient.#stop | at A-14
R-48 | a page that has stopped says "Start it again: " with a command: the open session, with `--session-dir=` when it lies in another folder, or the open files without piped ones and without those whose path cannot be written safely; the other options of this start, such as --read-only, --root and --port, are not in it; "Start it again with this session" when the session cannot be written in a command | fn banner#mountConnectionBanner; banner#startCommand; banner#quoted | at A-14
R-49 | --verbose logs only lines of bigjson itself; of a request its method, path and status, never the part behind `?` | fn server::program::log_to_terminal; server::http::answer | at A-1
R-50 | a fault inside is printed as "Something went wrong inside bigjson, at {place:text}", with its place in the program only, never with its text | fn server::program::hide_panics | at A-1
R-51 | control characters and signs that turn the direction of text are replaced in lines about problems | fn server::program::printable; server::program::say_problem | at A-1; A-16
R-52 | the page writes a `bad_request` to the console of the browser; most parts of the page do not show it to the user | fn client#ProtocolClient.#receive | at A-5
R-53 | a refused upload, with a status and no reason that the page can read, is told as "bigjson refused the copy (status {status:plain})" | fn backend#upload
R-54 | the question goes to standard error: what would be lost, such as "{file} has pending changes", then how to end | fn server::program::question_about; server::program::serve | at A-16
R-55 | on Linux and macOS a closed terminal ends bigjson also when it was started with `nohup` | fn server::program::serve; server::program::Interrupts::listen | at A-17
R-56 | with --read-only only the requests of changes, the list of pending changes among them, save, save as and an export with a path are refused; all other requests and dropped files are served as without it | fn session::message::changes_something; session::export::answer; server::http::route | at A-7; A-8; A-9; A-10
R-57 | `bigjson export` knows neither --read-only nor --root | fn cli::Command::try_from_words
R-58 | a new start has a new key: old links and old cookies get status 401, so a tab of the run before says "bigjson has stopped" also when bigjson runs again on the same port; the new link has to be opened; once a browser has opened it, an old tab of that browser with the same address and port works again after a reload | fn server::secrets; server::access::has_cookie; client#ProtocolClient.#lost | at A-3; A-14
R-59 | bigjson goes on when the last tab is closed; only an interrupt ends it | fn server::program::serve; files::hub::Hub::remove_tab | at A-18; A-19
R-60 | while bigjson ends, a further Ctrl+C does nothing | fn server::program::serve; server::program::end | at A-16; A-18
R-61 | each problem of the start is a line on standard error, before the links, and before "None of the files can be opened" one for each file | fn server::program::serve | at A-1
R-62 | the first tab is told the first 3 problems of the start and how many more there are; files that are missing in the open session are told in the terminal and shown in the list of files | fn server::prepare; server::in_short; server::open_all | at A-1; A-4
R-63 | when the preferences do not answer for 10 seconds, the address of the page answers status 500 and "The folder does not answer. Is its disk still connected?" | fn server::http::page; server::work::Work::run_in_time | at A-3
R-64 | a tab counts the matches of up to 500 files with one request, 8 files at a time; a new count ends the one before, and a file that changes is counted again | fn session::tally::open; session::tally::run; session::tab::Tab::begin_tally | at A-5

## effects
E-1 | --read-only | the page offers no editing, no bulk edit and no save, and Ctrl S, Ctrl Z and Ctrl Y do nothing (file-changes) | fn session#Session.canEdit; help#mountHelp | at A-7; A-8; A-9
E-2 | --read-only | the export dialog has no field for a path and offers only "Download" (export) | fn bulk#openExport | at A-10
E-3 | --root and a file of the command line or a manifest outside | it is not opened (opening) | fn sources::steps; sources::manifest; server::open_all | at A-1
E-4 | --root and a file of a session outside | it stays missing with "Outside the folders of --root" (sessions) | fn files::restore::Files::open_one; sidebar#reasonOf
E-5 | --root and an open file whose path now leads outside | it counts as changed on the disk (opening) | fn files::watch::Files::state_on_disk
E-6 | the end | pending changes are lost (file-changes) | fn files::Files::stop; files::hub::Hub::stop | at A-18
E-7 | the end | a save that can still be stopped is stopped; one that is giving its file the name comes to its end (file-changes) | fn files::save::Files::stop_saves; server::Running::stop_within | at A-18
E-8 | the end | exports that run are stopped, and downloads that wait are deleted (export) | fn files::hub::Hub::stop; server::Running::stop_within | at A-18
E-9 | the end | the open session is written and let go (sessions) | fn files::restore::Files::let_go; files::Files::stop | at A-18
E-10 | a lost connection that is not made again | pages with pending changes say "Pending changes are lost" (file-changes) | fn changes#Changes.constructor | at A-14
E-11 | the start | with --clear-cache, and without files, --session and --sessions, the cache is cleared and bigjson ends, with code 1 when that fails; with one of them it goes on (storage) | fn server::program::run | at A-1
E-12 | the start | with --sessions the sessions are listed and bigjson ends without a server (sessions) | fn server::program::run; server::list_sessions | at A-1
E-13 | the start | the folder of sessions is opened behind the check of --root (g5), and the session of --session behind the count of files (g7); either can stop the start with code 1 (sessions) | fn server::prepare; server::open_session | at A-1
E-14 | `export` as the first word | no server starts (export) | fn cli::Command::try_from_words

## fields
HelloAnswer.version | text | the version of the server, which the page compares with its own
HelloAnswer.run | text | a random name of this run
HelloAnswer.readOnly | true or false | started with --read-only
HelloAnswer.roots | list of paths | the folders of --root; empty without them
HelloAnswer.openDialog | path | a folder of the command line, where the file dialog opens
Limits.message | bytes | the largest message, 40 MiB
