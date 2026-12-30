# map: storage
release bigjson=01d68cf801c7ecc3e5ded3efeb869929703b60f5

## about
storage | what bigjson keeps on the disk, where, how large it may grow, and how it is cleared
preferences | theme, `Wrap long lines`, `Colors`, the depth of `Expand levels`, whether the filter is shown as `Tree` or `Code`, the histories of filters and queries, recent files
dialog "Storage" | `Storage…` in the menu of the session button and in the drawer `Indexes`
index cache | saved record indexes of large files that are open without a session
copies | dropped files and data from a pipe, stored by bigjson itself
downloads | exports that wait for their download
browser | keeps no preference: a cookie with the token, and in the tab the version for which it was loaded again
command line | --clear-cache, --no-cache, --session-dir; the variable BIGJSON_DATA_DIR

## options
--session-dir | moves only the sessions; a relative folder counts from the folder of the start; index cache, copies, preferences and secret stay where they are
--no-cache | a file without a session: no saved index is read or written; the indexes of a session are saved as without it; also for `bigjson export`
--clear-cache | empties the index cache, the copies outside of sessions and the downloads; without files, --session and --sessions it then ends the program
--read-only | forbids nothing here: preferences are saved and the dialog clears as without it
--root | does not move any folder of bigjson; the copies can be opened whatever it names
--from-pipe | data is stored as a copy: in the open session, else with the copies, where it is deleted at the end; a list of paths is not stored
--sessions | lists the sessions of the folder; before that, leftovers in that folder are deleted

## objects
session | its folder holds its state, indexes and copies; the dialog shows their sizes; an open session has histories of its own
index | saved in the folder of the session, else, for a JSON Lines file, in the index cache
file | a file that the user opens goes to the recent files; a dropped file becomes a copy
filter | each one that is applied goes into the history of filters
query | each one that is exported goes into the history of queries
export | a download waits in a folder of its own beside the copies

## collections
cache=<cache folder of the user>
index=<cache>/index
cached_index=<cache>/index/<64 hex digits of the path>.index
copies=<cache>/copies
copy=<cache>/copies/<random name>
name_file=<cache>/copies/<random name>.name
lock_file=<cache>/copies/<random name>.lock
downloads=<cache>/<folder of downloads>
config=<configuration folder of the user>
prefs=<configuration folder of the user>/bigjson.json
data=<local data folder of the user>
secret=<data>/key
sessions=<data>/sessions
session=<sessions>/<id>
indexes=<sessions>/<id>/indexes/<key of the file>
session_copies=<sessions>/<id>/copies
state=<sessions>/<id>/session.jsonl
ignore=<folder of --session-dir>/.gitignore

## kinds
is_needed - | of a copy outside of sessions: it is open here, it is this run's copy of standard input, or it has no name file yet and changed less than 60 seconds ago
starred - | of a filter or query in a history: the user has set a star

## terms
"Storage" | StorageGet | the dialog with the sizes and the buttons `Clear`
"Indexes not used for 30 days" | StorageKind::Unused | indexes of sessions not used for 30 days, and of files that are not in their session any more
"Index cache of files without a session" | StorageKind::Cache | the files in the index cache
"Copies outside of sessions" | StorageKind::Copies | copies of dropped files and of data from a pipe that lie in no session
"Sessions" | SessionStorage | one row for each session: its indexes and its copies
"Indexes on fields" | field_indexes | all indexes on fields of all sessions together
"Add star" | HistoryEntry.starred | keeps a filter or query when the history is trimmed or cleared

## codes
internal | "bigjson cannot clear the index cache and the copies: {error:system}" | text terminal.cache_not_emptied
internal | "{path} is not a folder but a link or a file, so it is left as it is" | text terminal.folder_left_as_is
internal | "{path} is {kind:text}, so {effect:text}" | text terminal.left_alone
internal | "a link" | text terminal.a_link
internal | "not a folder" | text terminal.not_a_folder
internal | "--clear-cache does not clear it" | text terminal.not_emptied
internal | "nothing in it is used or deleted, and dropped files cannot be copied" | text terminal.no_copies
internal | "nothing in it is used or deleted, and exports cannot be downloaded" | text terminal.no_downloads
internal | "Your home folder cannot be found" | text terminal.no_home_folder
internal | "The current folder cannot be used: {error:system}" | text terminal.no_current_folder
internal | "The folder {path} cannot be used for sessions: {error:system}" | text sessions.folder_unusable
internal | "The folder of sessions, {path}, cannot be used: {reason:system}" | text sessions.folder_of_sessions_unusable
internal | "it is a link or a file" | text sessions.link_or_file
internal | "Your settings cannot be read, so the defaults are used: {reason:system}" | text files.settings_unreadable
internal | "The setting cannot be saved: {reason:text}" | text files.setting_not_stored
read_failed | "The folder does not answer. Is its disk still connected?" | text files.folder_silent
filter | "This filter is too long" | text filters.too_long
filter | "The filter history is full. Remove a starred filter first." | text filters.history_full
query | "This query is too long" | text queries.too_long
query | "The query history is full. Remove a starred query first." | text queries.history_full

## actions

### A-1 none "Storage…"
actor: person
api: storage.get
perm: any
who: any tab
screen: the menu of the session button, or the drawer `Indexes`
fn: session::storage::get; saved_sessions::SavedSessions::list
read: storage.get [folder, cache, copies, sessions, fieldIndexes, fieldIndexesMax, unused]
g1 * page | the page is connected to bigjson | - | text common.connection_lost | fn client#ProtocolClient.#send
g2 * internal | the folder of sessions is a real folder that can be read; one that is not there counts as empty | sessions | text sessions.folder_of_sessions_unusable | fn saved_sessions::SavedSessions::names

### A-2 none "Clear"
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
fx: the page says "Freed {size:bytes}"; the indexes are built again when they are needed (indexes)

### A-3 none "Clear"
actor: person
api: storage.clear
perm: any
who: any tab
screen: the row "Index cache of files without a session" of the dialog `Storage`
fn: session::storage::clear; session::storage::clear_cache
read: storage.get [cache]
look: the size in this row
g1 * page | the size in the row is not zero and it is not being cleared | StorageGetAnswer.cache | text - | fn storagepanel#showStorage
g2 * page | the page is connected to bigjson | - | text common.connection_lost | fn client#ProtocolClient.#send
w: index=<every file in the folder is deleted; folders and links stay>
fx: the page says "Freed {size:bytes}"; a file that is open keeps its index, and the next opening builds it again (indexes)

### A-4 none "Clear"
actor: person
api: storage.clear
perm: any
who: any tab
screen: the row "Copies outside of sessions" of the dialog `Storage`; then the question "Delete the copies ({size:bytes})?" with `Delete` and `Cancel`
fn: session::storage::clear; session::storage::Copies::look; session::storage::Copies::clear
read: storage.get [copies]
look: the size in this row
g1 * page | the size in the row is not zero and it is not being cleared | StorageGetAnswer.copies | text - | fn storagepanel#showStorage
g2 * page | the user has chosen `Delete` in the question | - | text storage.delete_copies_warning | fn storagepanel#showStorage
g3 * page | the page is connected to bigjson | - | text common.connection_lost | fn client#ProtocolClient.#send
w: copies=<deleted with their name and lock files; is_needed ones and those that another bigjson has locked stay>
fx: the page says "Freed {size:bytes}"; a deleted dropped file cannot be opened again (files)

### A-5 none
actor: command line
api: --clear-cache
perm: any
who: the start of the program
fn: server::program::run; folders::Folders::clear_cache
look: the message in the terminal, and the folders
g1 * cli | with --from-pipe, something is piped in | - | text terminal.nothing_piped | fn server::program::run
g2 * cli | the system names a current folder | - | text terminal.no_current_folder | fn folders::Folders::find
g3 * cli | the system names a home folder, unless BIGJSON_DATA_DIR is set | - | text terminal.no_home_folder | fn folders::Folders::find_from
g4 * cli | everything in the three folders can be deleted, and none of them is a link or a file | index; copies; downloads | text terminal.cache_not_emptied | fn folders::Folders::clear_cache
w: index=<emptied, with the folders in it>; copies=<the same, but for those that a running bigjson has locked>; downloads=<emptied, also of downloads of another bigjson that runs>
fx: without files, --session and --sessions the program ends, after a failure with the message; with one of them a failure is said and the program goes on (sessions)

### A-6 none "Switch theme"
actor: person
api: prefs.set
perm: any
who: any tab
screen: the button in the top bar
fn: session::requests::set_pref; prefs::Store::set
read: prefs.get [theme]
look: the colors of the page
g1 * read_failed | the preferences are read and written within 10 seconds | prefs | text files.folder_silent | fn server::work::Work::run_in_time
g2 * internal | the file of preferences can be read and written | prefs | text files.setting_not_stored | fn prefs::Store::store
w: prefs.theme=<dark or light>

### A-7 none "Wrap long lines"
actor: person
api: prefs.set
perm: any
who: any tab
screen: the entries `Wrap long lines` and `Colors` in the menu `More` of the bar above the records; a click changes one of the two
fn: session::requests::set_pref; prefs::Store::set
read: prefs.get [wrap, colours]
look: the records
g1 * read_failed | the preferences are read and written within 10 seconds | prefs | text files.folder_silent | fn server::work::Work::run_in_time
g2 * internal | the file of preferences can be read and written | prefs | text files.setting_not_stored | fn prefs::Store::store
w: prefs.wrap=<on or off>; prefs.colours=<on or off>

### A-8 none "Expand levels"
actor: person
api: prefs.set
perm: any
who: any tab
screen: the buttons `1`, `2`, `3` and `All` in the menu `More` of the bar above the records
fn: session::requests::set_pref; prefs::Store::set
read: prefs.get [depth]
look: the records
g1 * read_failed | the preferences are read and written within 10 seconds | prefs | text files.folder_silent | fn server::work::Work::run_in_time
g2 * internal | the file of preferences can be read and written | prefs | text files.setting_not_stored | fn prefs::Store::store
w: prefs.depth=<1, 2, 3 or none for `All`>

### A-9 none "Tree"
actor: person
api: prefs.set
perm: any
who: any tab
screen: the tabs `Tree` and `Code` of the filter popup; choosing the other one stores it, and so does a click on a field in the list of fields, which opens `Tree`
fn: filterpopup#mountFilterPopup; session#Session.setFilterView; session::requests::set_pref; prefs::Store::set
read: prefs.get [filterView]
look: the filter in the popup
g1 * read_failed | the preferences are read and written within 10 seconds | prefs | text files.folder_silent | fn server::work::Work::run_in_time
g2 * internal | the file of preferences can be read and written | prefs | text files.setting_not_stored | fn prefs::Store::store
w: prefs.filterView=<code or tree>

### A-10 none
actor: system
when: a filter was applied, a query was exported, or a session had a filter that has no other place any more (sessions)
api: prefs.set
perm: any
who: any tab
fn: session#Session.#remember; session#Session.#keepFilters; session::requests::set_pref; prefs::Store::set; session::saved::Current::change_history
read: prefs.get [history, queries]
look: the lists of recent filters and queries
g1 * filter | a filter has at most 1 MiB | - | text filters.too_long | fn prefs::check_length
g2 * query | a query is not longer than a query may be | - | text queries.too_long | fn prefs::check_query_length
g3 * read_failed | without a session: the preferences are read and written within 10 seconds | prefs | text files.folder_silent | fn server::work::Work::run_in_time
g4 * filter | the starred filters leave room for this one in 4 MiB | prefs.history | text filters.history_full | fn prefs::Step::do_on_list
g5 * query | the starred queries leave room for this one in 2 MiB | prefs.queries | text queries.history_full | fn prefs::Step::do_on_list
g6 * internal | without a session: the file of preferences can be read and written | prefs | text files.setting_not_stored | fn prefs::Store::store
w: prefs.history=<this filter first>; prefs.queries=<this query first>; state=<the same lists, in place of the file of preferences, while a session is open>

### A-11 none "Add star"
actor: person
api: prefs.set
perm: any
who: any tab
screen: a row in the list of recent filters or queries; the button reads `Remove star` on a starred one
fn: session::requests::set_pref; prefs::Store::set; session::saved::Current::change_history
read: prefs.get [history, queries]
look: the lists of recent filters and queries
g1 * page | the page is connected to bigjson | - | text common.connection_lost | fn client#ProtocolClient.#send
g2 * read_failed | without a session: the preferences are read and written within 10 seconds | prefs | text files.folder_silent | fn server::work::Work::run_in_time
g3 * internal | without a session: the file of preferences can be read and written | prefs | text files.setting_not_stored | fn prefs::Store::store
w: prefs.history=<the star of this filter>; prefs.queries=<the star of this query>; state=<the same, while a session is open>

### A-12 none "Clear history"
actor: person
api: prefs.set
perm: any
who: any tab
screen: below the list of recent filters, and below that of queries
fn: session::requests::set_pref; prefs::Store::set; session::saved::Current::change_history
read: prefs.get [history, queries]
look: the lists of recent filters and queries
g1 * page | the list has an entry without a star | prefs.history; prefs.queries | text - | fn filterlists#filterLists; bulk#openQueries
g2 * page | the page is connected to bigjson | - | text common.connection_lost | fn client#ProtocolClient.#send
g3 * read_failed | without a session: the preferences are read and written within 10 seconds | prefs | text files.folder_silent | fn server::work::Work::run_in_time
g4 * internal | without a session: the file of preferences can be read and written | prefs | text files.setting_not_stored | fn prefs::Store::store
w: prefs.history=<only those with a star>; prefs.queries=<only those with a star>; state=<the same, while a session is open>

### A-13 none
actor: system
when: the user opens a file, by the page or the command line, saves it under another name, or finds it again at another place
fn: server::remember; server::open_all; prefs::Store::add_all_recent
look: the recent files of the dialog that opens files
w: prefs.recent=<the path first; at most 20; not a copy in a session, not what came through a pipe>

### A-14 none
actor: system
when: the server starts: not with --sessions, not with --clear-cache alone
fn: server::prepare; folders::Folders::remove_old_copies; folders::Folders::remove_old
w: copies=<those changed 7 days ago or longer are deleted, unless a running bigjson has locked them>

### A-15 none
actor: system
when: the server starts: not with --sessions, not with --clear-cache alone
fn: server::prepare; server::download::Downloads::remove_old
w: downloads=<files of bigjson that are 24 hours old or older are deleted>

### A-16 none
actor: system
when: the folder of sessions is opened: at a start, also with --sessions
fn: saved_sessions::SavedSessions::remove_leftovers
w: sessions=<folders of deleted sessions go; folders of new ones go when nothing in them has changed for 24 hours>

### A-17 none
actor: system
when: an index was saved in the index cache
fn: core::jsonl::cache::save_in_cache; core::jsonl::cache::remove_oldest
w: index=<the indexes used longest ago are deleted until all take at most 1 GiB, never the new one; temporary files of 1 hour or older are deleted>

### A-18 none
actor: system
when: `bigjson export` is about to read standard input
fn: export::command::open; folders::Folders::remove_old_pipes
w: copies=<copies with a lock file, of standard input or of a dropped file that was open, that are 7 days old or older and that nobody has locked are deleted>

### A-19 none
actor: system
when: bigjson ends, the file of the piped data is closed or saved under another name, another session is opened, or `bigjson export` ends
fn: pipe::Place::put; files::Files::closed; files::switch::Files::switch_to
w: copies=<the copy of standard input is deleted, unless a session has it>

### A-20 none
actor: system
when: a fetched download has ended, nobody has fetched one for 60 seconds, or bigjson ends
fn: server::download::download; server::download::Downloads::offer_for; server::download::Downloads::stop
w: downloads=<the file is deleted>

## rules
R-1 | the index cache, copies and downloads lie in the folders index, copies and downloads of the cache folder of the user, the preferences in the configuration folder, the secret and the sessions in the local data folder; which folders these are, the system says | fn folders::Folders::find_from
R-2 | with BIGJSON_DATA_DIR set and not empty, all of it lies below that folder: cache/index, cache/copies, cache/downloads, config, key and sessions; a relative one counts from the folder of the start | fn folders::Folders::find_from; folders::Folders::under
R-3 | on Linux and macOS the folders and files that bigjson makes for preferences, secret, copies, downloads and sessions can be read by the user only | fn folders::create_private_folder; folders::create_private_file
R-4 | the index cache is made with the permissions that the system gives by default | fn core::jsonl::cache::write
R-5 | the secret is 32 random bytes, made when it is first needed; a damaged one is never replaced | fn folders::Folders::seal
R-6 | an index goes to the index cache only for a JSON Lines file of 256 MiB or more that is open without a session and is not this run's copy of standard input | fn files::Files::file_of; core::jsonl::Lines::new
R-7 | the index cache holds at most 1 GiB of indexes; an index that is larger alone is not saved | fn core::jsonl::cache::save_in_cache
R-8 | a cached index that is read is marked as used now, so the trimming takes it last; a damaged one is deleted | fn core::jsonl::cache::load
R-9 | a saved index in the cache that cannot be written, and a cache folder that cannot be used, are no error: the index is built again | fn core::jsonl::cache::save_in_cache
R-10 | the copy of a dropped file outside of sessions has no limit of size or number, and stays when the file is closed and when bigjson ends; its age ends it at a start or, when it was open once, at `bigjson export -`, or somebody clears it | fn folders::Folders::remove_old_copies; folders::Folders::remove_old_pipes | at A-4; A-5; A-13; A-17
R-11 | nothing is used or deleted in a folder of copies or of downloads that is a link or a file; the terminal says so at the start | fn folders::Folders::left_alone | at A-4; A-5; A-13; A-14
R-12 | the size of the copies counts also those that are needed and that `Clear` keeps, but not those that another bigjson has locked | fn session::storage::get; session::storage::Copies::clear | at A-1; A-4
R-13 | a bigjson that has a copy of a dropped file open without a session keeps its lock file locked, and several can do so at once; `Clear`, --clear-cache and, after 7 days, a start of another bigjson leave the copy; on a drive that knows no locks they delete it | fn folders::Folders::hold_copy; session::storage::Copies::look; folders::is_in_use | at A-4; A-5; A-13; A-17
R-14 | the indexes of a session are deleted only for the open one and for free ones, a free one under its lock | fn session::storage::clear_unused | at A-2
R-15 | the dialog shows "Adding up…" until the sizes are there; `storage.get` and `storage.clear` have no time limit, and one such job runs at a time | fn session::storage::in_background | at A-1; A-2; A-3; A-4
R-16 | the dialog reads the sizes again after a clear, and when the session, the files or the connection change; a clear in another tab is not told | fn storagepanel#showStorage | at A-1; A-2; A-3; A-4
R-17 | while a row is cleared its button reads "Clearing…" and cannot be used; after a success the row shows zero, until the sizes are read | fn storagepanel#showStorage | at A-2; A-3; A-4
R-18 | a failure of a clear stands in the dialog; when the dialog is closed meanwhile, the page shows it as a message | fn storagepanel#showStorage | at A-2; A-3; A-4
R-19 | the rows of sessions are sorted by size, the largest first; the size of a session is its indexes and its copies only; zero is written `–` | fn storagepanel#showStorage | at A-1
R-20 | the menu of a row has `Open` and `Delete…`; `Open` is off for one that is open elsewhere, a damaged one has only `Delete…`, the open one has no menu | fn storagepanel#showStorage | at A-1
R-21 | the dialog shows "Indexes on fields: {used:bytes} of {max:bytes}", at most 50 000 000 000 bytes, and "In {path}" with the folder of sessions | fn session::storage::get; storagepanel#showStorage | at A-1
R-22 | without a file of preferences: the theme of the system, `Wrap long lines` off, `Colors` on, two levels, the filter as `Tree` | fn prefs::Store::prefs; boot#boot
R-23 | a value in the file that cannot be understood counts as the default; a history entry that cannot be understood or is too long is left out; keys that are unknown stay in the file, only `stripFolded` of an older version is left out at the next write | fn prefs::value; prefs::list; prefs::Store::write
R-24 | a file of preferences that is damaged at the start gives the defaults and a warning; the next change writes the file anew without what was in it | fn prefs::Store::open; prefs::Store::read_again
R-25 | the file of preferences is read again before each read and each change, written under another name and renamed; two programs do not lock it | fn prefs::Store::read_again; prefs::Store::write | at A-6; A-7; A-8; A-9; A-10; A-11; A-12; A-13
R-26 | a change that cannot be stored counts for this run, and the next change stores it too | fn prefs::Store::store; prefs::Store::change | at A-6; A-7; A-8; A-9; A-10; A-11; A-12
R-27 | the page says nothing when theme, `Wrap long lines`, `Colors`, depth or the view of the filter cannot be stored | fn session#Session.#store | at A-6; A-7; A-8; A-9
R-28 | when a used filter or query is not stored, the page tells only that the history is full, and once until a change succeeds | fn session#Session.#remember | at A-10
R-29 | a history keeps at most 200 entries without a star; filters with their starred ones take at most 4 MiB, queries at most 2 MiB | fn prefs::drop_oldest | at A-10; A-11; A-12
R-30 | a star for a text that is not in the history changes nothing | fn prefs::Store::change_history | at A-11
R-31 | a filter that is blank, a query that asks for all records, and a search do not go into the history | fn prefs::Step::of; session#Session.setSearch | at A-10
R-32 | a tab reads the preferences once, when it starts; a change in one tab does not reach the others, and no event tells of it | fn session#Session.start | at A-6; A-7; A-8; A-9
R-33 | the lists of filters and queries are asked for each time one is opened, so they show what another tab has done | fn session#Session.#askHistories | at A-10; A-11; A-12
R-34 | the requests about preferences of one tab are answered in the order in which they were sent | fn session::requests::Reader::start | at A-6; A-12
R-35 | the server writes the stored theme into the page, which is never cached by the browser; when the file of preferences does not answer within 10 seconds, the browser shows "The folder does not answer. Is its disk still connected?" in place of the page | fn server::http::page | at A-6
R-36 | a page of another version than the server is loaded again once, which the tab remembers in the storage of the browser | fn client#ProtocolClient.#checkVersion
R-37 | the cookie with the token has the port in its name, is not readable by the script of the page and has no time of expiry | fn server::http::route
R-38 | an index cache that is a link is still read and written, but its size counts as zero and nobody can clear it here; the terminal says at the start that --clear-cache does not clear it | fn folders::Folders::left_alone; session::storage::files_in | at A-3; A-5
R-39 | what `Clear` cannot delete stays, and no message tells it: "Freed {size:bytes}" counts only what is gone | fn session::storage::clear_unused; session::storage::clear_cache; session::storage::Copies::clear | at A-2; A-3; A-4
R-40 | a clear that has begun goes on when the dialog or the tab is closed or the connection is lost; the page has no button that stops it | fn session::requests::stops | at A-2; A-3; A-4
R-41 | without a connection the dialog says "The connection to bigjson was lost"; when it is back, the message goes and the sizes are read again | fn storagepanel#showStorage | at A-1; A-2; A-3; A-4
R-42 | a file of preferences that is there and cannot be read is not overwritten: each change is refused | fn prefs::Store::store | at A-6; A-7; A-8; A-9; A-10; A-11; A-12; A-13
R-43 | with a session, a change of a history is in its state at once and is written within a second; a failure of that is told later, as of every change of the session | fn session::saved::Current::change_history | at A-10; A-11; A-12
R-44 | a list of filters or queries shows those with a star first, then the newest first; in that of filters the applied one stands above them | fn filterlists#recentEntries; filterlists#filterLists; bulk#openQueries | at A-10; A-11
R-45 | when the recent files cannot be stored, the page says nothing | fn server::remember; server::open_all | at A-13
R-46 | --clear-cache deletes what it can and tells only the first failure; a link or a file in the place of a folder gives "{path} is not a folder but a link or a file, so it is left as it is" | fn folders::Folders::clear_cache; folders::empty | at A-5
R-47 | at a start the terminal says "{path} is {kind:text}, so {effect:text}" for each folder of the cache that is a link or a file | fn folders::Folders::left_alone | at A-3; A-4; A-5
R-48 | without BIGJSON_DATA_DIR the system names these folders. Linux: configuration `$XDG_CONFIG_HOME/bigjson`, else `~/.config/bigjson`; cache `$XDG_CACHE_HOME/bigjson`, else `~/.cache/bigjson`; local data `$XDG_DATA_HOME/bigjson`, else `~/.local/share/bigjson`. macOS: configuration and local data `~/Library/Application Support/bigjson`; cache `~/Library/Caches/bigjson`. Windows: configuration `%APPDATA%\bigjson\config`; cache `%LOCALAPPDATA%\bigjson\cache`; local data `%LOCALAPPDATA%\bigjson\data` | fn folders::Folders::find_from | at A-1; A-5; A-10; A-12; A-13
R-49 | nothing is moved when BIGJSON_DATA_DIR or --session-dir names another folder: bigjson uses what lies there, and preferences, histories, sessions and secret of before stay in the old folders | fn folders::Folders::find_from; folders::Folders::under; server::open_sessions | at A-1; A-10; A-13
R-50 | what lies in the old folders is used when it is copied, while no bigjson runs, to the places of R-2: from the local data folder `sessions` to `sessions` and `key` to `key`, from the configuration folder `bigjson.json` to `config/bigjson.json`; with the sessions but without that `key` each session counts as made by somebody else, so its files are opened only after a question | fn folders::Folders::under; folders::Folders::seal; saved_sessions::session_seal; prefs::Store::open | at A-1; A-10; A-13

## effects
E-1 | a session is chosen with `Open` or `Delete…` in the dialog `Storage` | the dialog closes and the switch begins, or the question to delete the session is asked (sessions) | fn storagepanel#showStorage | at A-1
E-2 | a session is open | its histories take the place of those of the user, and are kept in its state; a new session starts with those that have a star (sessions) | fn session::requests::prefs; session::requests::set_pref | at A-10; A-11; A-12
E-3 | a dropped file is copied without a session | its copy lies with the copies, and `Save` on it says "This is a copy of a dropped file, and it is deleted after {count:day}. Use Save as." (saving) | fn files::save_as::Files::no_place_to_save | at A-14
E-4 | the disk is full or the folder cannot be written while a dropped file is copied, or the folder of copies is a link | "The file cannot be copied: {error:system}", and nothing of the copy is left (opening) | fn browse::upload::failure
E-5 | the disk is full while standard input is copied | "There is not enough space for the rest of the piped data. What came until then stays open." (opening); for `bigjson export` "There is not enough space to copy the piped data" (exports) | fn pipe::not_written; pipe::copy_all
E-6 | a copy is copied into a session and the disk is full | "There is not enough space to copy this file into the session" (sessions) | fn browse::upload::copy_into
E-7 | the folder of downloads cannot be written, or is a link | "The download cannot be written: {error:system}" (exports) | fn server::download::Downloads::place
E-8 | the indexes on fields of all sessions reach 50 000 000 000 bytes | a further one is refused (indexes) | fn files::indexes::FieldFolders::new
E-9 | the copy of standard input cannot be made | "The piped data cannot be copied: {error:system}" (opening) | fn pipe::follow
E-10 | piped data is open without a session | `Save` on it says "This is a copy of piped data, and it is deleted when bigjson ends. Use Save as." (saving) | fn files::save_as::Files::no_place_to_save | at A-19
E-11 | somebody saves or exports into the index cache, the copies, the downloads, the folder of the preferences or that of the data | "bigjson keeps its own files in this folder and deletes some of them. Choose another folder." (saving, exports) | fn files::save_as::Files::is_for_the_user
E-12 | BIGJSON_DATA_DIR is set | a dropped file is not looked for in Downloads, Desktop and Documents, nor with Spotlight (opening) | fn folders::Folders::under

## fields
Prefs.theme | Theme or nothing | dark or light; nothing means that of the system
Prefs.wrap | boolean | long lines wrap
Prefs.colours | boolean | values have colors
Prefs.depth | number or nothing | how many levels are expanded; nothing means all
Prefs.filterView | code or tree | how the popup shows the filter
Prefs.history | list of HistoryEntry | filters, newest first
Prefs.queries | list of HistoryEntry | queries, newest first
HistoryEntry.text | string | the filter or query
HistoryEntry.starred | boolean | it is not trimmed or cleared
StorageGetAnswer.folder | string | the folder of sessions, as a full path
StorageGetAnswer.cache | number | bytes of the files in the index cache
StorageGetAnswer.copies | number | bytes of the copies outside of sessions
StorageGetAnswer.sessions | list of SessionStorage | one for each session
StorageGetAnswer.fieldIndexes | number | bytes of all indexes on fields
StorageGetAnswer.fieldIndexesMax | number | the most that they may take
StorageGetAnswer.unused | number | bytes that `Clear` of the unused indexes would free
SessionStorage.recordIndexes | number | bytes
SessionStorage.fieldIndexes | number | bytes
SessionStorage.copies | number | bytes
SessionStorage.usedAt | number | when it was used last
StorageClear.what | StorageKind | cache, copies or unused
StorageClearAnswer.freed | number | bytes that were freed

## events
error | "Your settings cannot be read, so the defaults are used: {reason:system}" | to the first tab after a start
