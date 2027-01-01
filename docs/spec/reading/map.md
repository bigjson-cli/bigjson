# map: reading
release bigjson=db9b6a96b8d8ffed054ca5b2a467f061ef5c7517

## about
reading | how a user reads the records of one file, of several files together, or of a list inside a file
records | the area below the search bar: one row for each closed record, more rows when it is expanded, and a scrollbar at the right
list of files | at the top of the sidebar: a name for each open file; with at least two files, a box for each file and above them `All files`
place line | below the search bar: the way from the file to the list on the screen; only inside a file, and for a file that is one object and alone in view
status bar | at the left kind, number of records, size and index; at the right the place, a button that opens `Go to record`
menu `More` of the bar | the button with three dots behind `Filter`: `Expand levels`, `Collapse all`, `Colors`, `Wrap long lines`, and the entries of export and bulk edit
actions of a line | at the right of the line under the pointer, else of the current line: `Search in {field:data}` (filter A-25), `Copy value`, `Filter by this`, `More`
command line | no option of its own

## objects
file | open for all tabs; which files are in view, the place and what is expanded belong to the tab
filter | one search and one filter for all open files, also those that are not in view and one that is one object; one of its own for each list inside a file
session | keeps the files in view and the place in each list (sessions A-5); what is expanded is not in it
preferences | theme, `Colors`, `Wrap long lines` and the depth of `Expand levels` are stored for the user (storage A-6; A-7; A-8)
pending changes | the rows show the records as they look with them
file on the disk | what the page says when it changes, and what is still read then, is in file-changes

## kinds
list - | of a file or of a value in it: the lines of a JSON Lines file, the items of an array, or one other value as the only record
object - | the members of an object: each key with its value is a record
holds - | of an open file: `list` or `object`
cut - | the text of a record was sent in part: it is longer than 4 KiB without its white space
valid - | of a record: true, false, or unknown for one above 1 MiB that nobody has expanded
estimate - | the number of a record that the index has not reached

## terms
"in view" | Chosen.files | the files whose records are on the screen, as one list
"All files" | viewAll | every open file
"File" | texts.fileHeading | the heading of the list of files with one open file; with none it is `Files`
"Record ≈" | ViewRecord.estimate | the number is estimated from the bytes before the record
"Key number" | statusBar.memberAt | the place in an object
"reading…" | waiting | a line in place of a value whose text has not come
"collapsed" | compact; folded | a record, list or object on one line
"expanded" | open | with its values below it, one on each line
"Zoom in" | Session.zoomIn | show a list or an object inside a record as a list of its own
"Records" | viewport | the name of the area with the records, which takes the keys

## codes
not_open | "This file is not open" | text files.file_not_open
not_open | "This list is not open" | text files.list_not_open
container_gone | "This list is no longer there" | text files.list_gone
bad_id | "This record is no longer there" | text files.bad_id
changed | "The file changed since it was opened" | text files.changed
read_failed | "The file cannot be read: {reason:system}" | text files.cannot_be_read
not_open | "The file was saved or read again, so nothing was changed. Try again." | text editing.nothing_changed
container_gone | "This list is not in the file yet. Save to open it." | text editing.not_in_the_file
too_large | "This is too large: {bytes:text}. The limit is {limit:text}." | text files.too_large
internal | "Too many lists are open in this tab. Close some files." | text files.too_many_views

## actions

### A-1 none
actor: system
when: a file or a list inside a file comes on the screen, or near it in the list of several files, and has no open view
api: view.open
perm: any
who: the tab
screen: the records
fn: session#Session.#open; session#Session.#opened; session::requests::Context::open_view
look: the first records, or the place where the list was left
g1 * page | the connection is open; else it is opened when the connection is back | - | text - | fn session#Session.#open
g2 * not_open | the file is open | ViewOpen.file | text files.file_not_open | fn files::hub::Hub::file
g3 * container_gone | the path leads to an array or an object that the index has reached | ViewOpen.container | text files.list_gone page records.part_gone; records.not_read_yet | fn files::File::track
g4 * changed | the bytes on the way to it are there | - | text files.changed | fn core::source::SourceFile::read_at
g5 * read_failed | the system reads them | - | text files.cannot_be_read | fn core::source::SourceFile::read_at
g6 * container_gone | no pending change has deleted or replaced it | - | text files.list_gone page records.part_gone | fn session::requests::Context::open_view
g7 * not_open | the file was not closed or read again meanwhile | - | text files.file_not_open | fn files::hub::Hub::new_view
g8 * internal | the tab has fewer than 4096 views | - | text files.too_many_views | fn files::hub::Hub::new_view

### A-2 none
actor: system
when: fewer than two screens of records are left the way the user goes, a place is looked for, or the list is short and is not in the page as a whole
api: view.window
perm: any
who: the tab
screen: the records
fn: windows#Windows.look; windows#Windows.complete; windows#Windows.seek; windows#Windows.#ask; session::windows::answer; session::windows::every_record
look: the records; while they are waited for, a note above or below them
g1 * page | the connection is open, and the last request that way has not failed since the user has moved | - | text - | fn windows#Windows.#fetch
g2 * not_open | the view is open | ViewWindow.view | text files.list_not_open | fn files::hub::Hub::view
g3 * bad_id | the place is the id of a record, a part or a number | ViewWindow.from | text files.bad_id | fn session::windows::place
g4 * container_gone | no pending change has deleted or replaced the list | - | text files.list_gone page records.part_gone | fn session::windows::rows_or_ahead
g5 * changed | the file still has the bytes, and the named record is where it was | - | text files.changed | fn session::windows::or_changed
g6 * bad_id | the named record is there | ViewWindow.from | text files.bad_id | fn session::windows::rows_or_ahead
g7 * read_failed | the system reads the file | - | text files.cannot_be_read | fn core::source::SourceFile::read_at
ev: view.records

### A-3 none
actor: person
api: record.get
perm: any
who: any tab
screen: a click anywhere on the line of a record, a list or an object that has an arrow, on the arrow or on its `{…}` or `[…]`; the arrow on its vertical line under the mouse, or the keys → and ←
fn: dataview#mountDataView; guides#mountGuides; session#Session.toggleFold; folds#FoldState.setOpen; windows#Windows.opened; session::records::answer
look: the values below the record, one on each line
g1 * page | the rows are not out of date, and no message stands over them | - | text - | fn dataview#mountDataView
g2 * bad_id | the record has an id of this file | RecordGet.record | text files.bad_id | fn session::records::answer
g3 * not_open | the file is open | RecordGet.file | text files.file_not_open | fn files::hub::Hub::file
g4 * container_gone | the list is there | RecordGet.container | text files.list_gone | fn files::File::track; session::windows::rows_or_ahead
g5 * changed | the file still has the bytes, and the record is where it was | - | text files.changed | fn session::windows::or_changed
g6 * bad_id | the record, and the value in it, are there | RecordGet.path | text files.bad_id | fn session::windows::rows_or_ahead; core::doc::show::find
g7 * read_failed | the system reads the file | - | text files.cannot_be_read | fn core::source::SourceFile::read_at

### A-4 none "Expand fully"
actor: person
api: record.get
perm: any
who: any tab
screen: the menu `More` of a closed or expanded record; the keys Shift →; a click with Alt on the arrow of a record
fn: rowactions#mountRowActions; dataview#mountDataView; session#Session.toggleFold; folds#FoldState.openFully; windows#Windows.opened; session::records::answer
look: every level of the record
g1 * page | the rows are not out of date, and no message stands over them | - | text - | fn dataview#mountDataView
g2 * page | in the menu: the line stands for a whole record that has something in it | - | text - | fn rowactions#mountRowActions
g3 * bad_id | the record has an id of this file | RecordGet.record | text files.bad_id | fn session::records::answer
g4 * not_open | the file is open | RecordGet.file | text files.file_not_open | fn files::hub::Hub::file
g5 * container_gone | the list is there | RecordGet.container | text files.list_gone | fn files::File::track; session::windows::rows_or_ahead
g6 * changed | the file still has the bytes, and the record is where it was | - | text files.changed | fn session::windows::or_changed
g7 * bad_id | the record, and the value in it, are there | RecordGet.path | text files.bad_id | fn session::windows::rows_or_ahead; core::doc::show::find
g8 * read_failed | the system reads the file | - | text files.cannot_be_read | fn core::source::SourceFile::read_at

### A-5 none "Show more"
actor: person
api: record.get
perm: any
who: any tab
screen: behind the first 400 characters of a longer text: without `Wrap long lines` at the right edge of the page, with it behind the text; the key → on the line
fn: dataview#mountDataView; session#Session.showInFull; folds#FoldState.showInFull; lines#Builder.addText; session::records::answer
look: the whole text; of one above 1 MiB its first 4 KiB, its size and `Copy value`
g1 * bad_id | the record has an id of this file | RecordGet.record | text files.bad_id | fn session::records::answer
g2 * not_open | the file is open | RecordGet.file | text files.file_not_open | fn files::hub::Hub::file
g3 * container_gone | the list is there | RecordGet.container | text files.list_gone | fn files::File::track; session::windows::rows_or_ahead
g4 * changed | the file still has the bytes, and the record is where it was | - | text files.changed | fn session::windows::or_changed
g5 * bad_id | the record, and the value in it, are there | RecordGet.path | text files.bad_id | fn session::windows::rows_or_ahead; core::doc::show::find
g6 * read_failed | the system reads the file | - | text files.cannot_be_read | fn core::source::SourceFile::read_at

### A-6 none "Expand levels"
actor: person
perm: any
who: any tab
screen: `1`, `2`, `3` and `All` in the menu `More` of the bar
fn: viewmenu#buildMenu; session#Session.foldAll; folds#FoldState.setAll
look: all records in view are expanded so deep
fx: the depth is stored for the user (storage A-8)

### A-7 none "Collapse all"
actor: person
perm: any
who: any tab
screen: the menu `More` of the bar
fn: viewmenu#buildMenu; session#Session.foldAll; folds#FoldState.setAll
look: each record on one line
g1 * page | a record in view is expanded | - | text - | fn viewmenu#buildMenu; folds#FoldState.isAnyOpen

### A-8 none "Go to record"
actor: person
api: view.window
perm: any
who: any tab
screen: the place in the status bar, or the key G; the text "1204331, 60%, first or last" stands in the empty field
fn: statusbar#mountStatusBar; statusbar#parseTarget; session#Session.goTo; dataview#mountDataView; scroller#Scroller.goToShare; scroller#Scroller.jump; session::windows::answer
look: the record at the top; one near the end stands further down, below the first row, whose number the status bar has
g1 * page | a file is on the screen | - | text - | fn statusbar#mountStatusBar
g2 * page | what is typed is a whole number, a percentage up to 100%, `first` or `last` | - | text status_bar.go_bad | fn statusbar#parseTarget
g3 * not_open | the view is open | ViewWindow.view | text files.list_not_open | fn files::hub::Hub::view
g4 * container_gone | no pending change has deleted or replaced the list | - | text files.list_gone page records.part_gone | fn session::windows::rows_or_ahead
g5 * changed | the file still has the bytes | - | text files.changed | fn session::windows::or_changed; core::source::SourceFile::read_at
g6 * read_failed | the system reads the file | - | text files.cannot_be_read | fn core::source::SourceFile::read_at

### A-9 none "Cancel"
actor: person
perm: any
who: the tab
screen: the status bar, behind "Looking for record {number:number}…"
fn: statusbar#mountStatusBar; session#Session.stopGoing; windows#Windows.stopSeek
look: the note goes, and the records stay where they are

### A-10 none "Zoom in"
actor: person
api: view.open; container.find
perm: any
who: any tab
screen: the menu `More` of a line; a click on the line of a list that is too large to be expanded, on its arrow or its `[…]`; `Zoom in to see all`
fn: session#Session.zoomIn; paths#pathInside; session#Session.zoomTo; session#Session.#zoomChoice; session::requests::Context::open_view
look: the place line has one step more
g1 * page | in the menu: the value is a list or an object with something in it | - | text - | fn rowactions#mountRowActions
g2 * page | the record is here | - | text - | fn session#Session.zoomIn
g3 * page | the value is a list or an object | - | text records.only_container | fn session#Session.zoomIn
g4 * not_open | the file was not saved or read again since the user saw the record | ContainerFind.rev | text files.list_not_open page editing.nothing_changed | fn session::changes::has_seen
g5 * container_gone | for a record with a pending change: the value stands in the file | ContainerFind.path | text files.list_gone page editing.not_in_the_file | fn session::changes::find; changes#Changes.find
g6 * page | else, inside a list in a file: the number of the record is known | - | text records.number_unknown | fn paths#pathInside
g7 * not_open | the file is open | ViewOpen.file | text files.file_not_open | fn files::hub::Hub::file
g8 * container_gone | the value is a list or an object, is there, and the index has reached it | ViewOpen.container | text files.list_gone page records.part_gone; records.not_read_yet | fn files::File::track
g9 * changed | the bytes on the way to it are there | - | text files.changed | fn core::source::SourceFile::read_at
g10 * read_failed | the system reads them | - | text files.cannot_be_read | fn core::source::SourceFile::read_at
g11 * container_gone | no pending change has deleted or replaced it | - | text files.list_gone page records.part_gone | fn session::requests::Context::open_view
g12 * not_open | the file was not closed or read again meanwhile | - | text files.file_not_open | fn files::hub::Hub::new_view
g13 * internal | the tab has fewer than 4096 views | - | text files.too_many_views | fn files::hub::Hub::new_view

### A-11 none "Zoom"
actor: person
api: view.open
perm: any
who: any tab
screen: the button `Zoom` at the place line of an object that has lists or objects in it, with the tooltip "Zoom into a list"; its menu names each, a list with "{count:item}" and an object with "{count:key}"
fn: searchbar#mountSearchBar; searchbar#insidesOf; searchbar#sizeOf; session#Session.zoomTo; session::requests::Context::open_view
look: the place line has one step more
g1 * not_open | the file is open | ViewOpen.file | text files.file_not_open | fn files::hub::Hub::file
g2 * container_gone | the value is a list or an object, is there, and the index has reached it | ViewOpen.container | text files.list_gone page records.part_gone; records.not_read_yet | fn files::File::track
g3 * changed | the bytes on the way to it are there | - | text files.changed | fn core::source::SourceFile::read_at
g4 * read_failed | the system reads them | - | text files.cannot_be_read | fn core::source::SourceFile::read_at
g5 * container_gone | no pending change has deleted or replaced it | - | text files.list_gone page records.part_gone | fn session::requests::Context::open_view
g6 * not_open | the file was not closed or read again meanwhile | - | text files.file_not_open | fn files::hub::Hub::new_view
g7 * internal | the tab has fewer than 4096 views | - | text files.too_many_views | fn files::hub::Hub::new_view

### A-12 none
actor: person
perm: any
who: any tab
screen: a step of the place line leads to that list; the key Backspace leads one step up
fn: searchbar#mountSearchBar; help#mountHelp; session#Session.up; session#Session.zoomTo; session#Session.#zoomChoice
look: the list around, at the place where it was left
g1 * page | the list on the screen lies inside a file | - | text - | fn help#mountHelp

### A-13 none "Copy value"
actor: person
api: record.get
perm: any
who: any tab
screen: the actions of a line; behind a text of which only the start is shown
fn: rowactions#mountRowActions; session#Session.copyValue; session#Session.copyText; session::records::answer
look: "Copied"
g1 * page | the line is not a list that can only be zoomed into | - | text records.zoom_to_copy | fn rowactions#mountRowActions
g2 * bad_id | the record has an id of this file | RecordGet.record | text files.bad_id | fn session::records::answer
g3 * not_open | the file is open | RecordGet.file | text files.file_not_open | fn files::hub::Hub::file
g4 * container_gone | the list is there | RecordGet.container | text files.list_gone | fn files::File::track; session::windows::rows_or_ahead
g5 * changed | the file still has the bytes, and the record is where it was | - | text files.changed | fn session::windows::or_changed
g6 * bad_id | the record is there | RecordGet.record | text files.bad_id | fn session::windows::rows_or_ahead
g7 * bad_id | the value is there | RecordGet.path | text files.bad_id | fn core::doc::show::find
g8 * too_large | the value has at most 16 MiB, in the message "16.8 MB" | RecordGet.full | text files.too_large | fn core::doc::show::check_copy
g9 * read_failed | the system reads the file | - | text files.cannot_be_read | fn core::source::SourceFile::read_at
g10 * page | the browser lets the page write to the clipboard | - | text records.copy_refused | fn session#Session.copyText

### A-14 none "Copy record as JSON"
actor: person
api: record.get
perm: any
who: any tab
screen: the menu `More` of a line
fn: rowactions#mountRowActions; session#Session.copyValue; session#Session.copyText; session::records::answer
look: "Copied"
g1 * page | the record is not a list that can only be zoomed into | - | text - | fn rowactions#mountRowActions
g2 * bad_id | the record has an id of this file | RecordGet.record | text files.bad_id | fn session::records::answer
g3 * not_open | the file is open | RecordGet.file | text files.file_not_open | fn files::hub::Hub::file
g4 * container_gone | the list is there | RecordGet.container | text files.list_gone | fn files::File::track; session::windows::rows_or_ahead
g5 * changed | the file still has the bytes, and the record is where it was | - | text files.changed | fn session::windows::or_changed
g6 * bad_id | the record is there | RecordGet.record | text files.bad_id | fn session::windows::rows_or_ahead
g7 * too_large | the record has at most 16 MiB, in the message "16.8 MB" | RecordGet.full | text files.too_large | fn core::doc::show::check_copy
g8 * read_failed | the system reads the file | - | text files.cannot_be_read | fn core::source::SourceFile::read_at
g9 * page | the browser lets the page write to the clipboard | - | text records.copy_refused | fn session#Session.copyText

### A-15 none "Copy path"
actor: person
perm: any
who: any tab
screen: the menu `More` of a line, with the path beside it
fn: rowactions#mountRowActions; paths#pathText; session#Session.copyText
look: "Copied"
g1 * page | the line stands for a value inside a record, or for a key of an object | - | text - | fn rowactions#mountRowActions
g2 * page | the browser lets the page write to the clipboard | - | text records.copy_refused | fn session#Session.copyText

### A-16 none "View only this file"
actor: person
perm: any
who: the tab
screen: the name of a file in the list of files, also with Shift, Ctrl or Cmd; Enter and Space on it
fn: filelist#mountFileList; chosen#viewOnly; session#Session.choose
look: the records of this file; its name in the top bar

### A-17 none "Add to the view"
actor: person
perm: any
who: the tab
screen: the empty box of a file
fn: filelist#mountFileList; chosen#toggle; session#Session.choose
look: the box is ticked, and the top bar has the number of files
g1 * page | two files or more are open | - | text - | fn filelist#mountFileList; chosen#canJoin

### A-18 none "Remove from the view"
actor: person
perm: any
who: the tab
screen: the ticked box of a file
fn: filelist#mountFileList; chosen#toggle; session#Session.choose
look: the box is empty
g1 * page | another file stays in view | - | text files_in_view.one_stays | fn filelist#mountFileList; chosen#toggle
g2 * page | two files or more are open | - | text - | fn filelist#mountFileList; chosen#canJoin

### A-19 none "View all files"
actor: person
perm: any
who: the tab
screen: the box and the name of `All files`; the keys Ctrl or Cmd with A in the list of files
fn: filelist#mountFileList; chosen#viewAll; chosen#viewEvery; session#Session.choose
look: "All {files:number} files" in the top bar
g1 * page | two files or more are open | - | text - | fn filelist#mountFileList; chosen#canJoin

### A-20 none
actor: person
perm: any
who: the tab
screen: a click with Shift on the box of a file
fn: filelist#mountFileList; chosen#viewRange; session#Session.choose
look: all files from the one clicked last to this one are ticked
g1 * page | two files or more are open | - | text - | fn filelist#mountFileList; chosen#canJoin

### A-21 none "Try again"
actor: person
api: view.open; view.window
perm: any
who: the tab
screen: in the list of several files, the row that stands in place of what cannot be read; the key → on it
fn: dataview#mountDataView; session#Session.tryAgain; joined#Joined.retry; joined#Joined.moved; windows#Windows.retry
look: the records in place of the row; or the row stays, with the newest reason

### A-22 none "Find a file"
actor: person
perm: any
who: the tab
screen: a field above the list of files, only with more than 20 open files
fn: filelist#mountFileList
look: only files whose name has the text are listed; "No matching file" when there is none

### A-23 none
actor: person
api: view.window
perm: any
who: any tab
screen: a key in the list below `Fields`, while an object of at most 1000 keys is alone on the screen
fn: sidebar#mountFields; session#Session.goTo; session::windows::answer
look: that key at the top of the records
g1 * not_open | the view is open | ViewWindow.view | text files.list_not_open | fn files::hub::Hub::view
g2 * container_gone | no pending change has deleted or replaced the list | - | text files.list_gone page records.part_gone | fn session::windows::rows_or_ahead
g3 * changed | the file still has the bytes | - | text files.changed | fn session::windows::or_changed; core::source::SourceFile::read_at
g4 * read_failed | the system reads the file | - | text files.cannot_be_read | fn core::source::SourceFile::read_at

### A-24 none "Keyboard shortcuts"
actor: person
perm: any
who: any tab
screen: the button in the top bar, or the key ?
fn: help#mountHelp; help#openHelp; help#shortcuts
look: the dialog with all keys

### A-25 none
actor: system
when: the file was read again, here or in another tab, and is another one, and a list inside it was looked at in this tab
api: container.named
perm: any
who: the tab
screen: the records of that list
fn: files#TabFile.take; files#TabFile.putBack; session#Session.#findAgain; session#Session.#find; session#Session.#found; session::changes::find_named; files::File::named
look: the list with the same name; or the nearest list or object around it, with a message
g1 * page | the name of the key of the document in which the list lies is known | - | text records.part_gone | fn session#Session.#find
g2 * not_open | the file is open | ContainerNamed.file | text files.file_not_open | fn files::hub::Hub::file
g3 * container_gone | the file is an object that has a key with this name, and its value is a list or an object | ContainerNamed.name | text files.list_gone page records.part_gone | fn files::File::named; core::doc::names::find
g4 * changed | the file still has the bytes | - | text files.changed | fn core::source::SourceFile::read_at
g5 * read_failed | the system reads them | - | text files.cannot_be_read | fn core::source::SourceFile::read_at

## rules
R-1 | a closed record is one line without its white space: 700 characters of it, or 6000 with `Wrap long lines`; before `Expand levels` was used, and above 1 MiB, never more than its first 4 KiB; `…` stands at the end of a cut one, and without `Wrap long lines` its end fades out | fn lines#closedTokens; core::doc::show::draw_text | at A-1; A-2
R-2 | the first line of a record has its number, from 1 in each list; `≈` stands before one that the index has not reached, and nothing when it is not known at all | fn render#numberText; render#gutter | at A-1; A-2
R-3 | a record is expanded as deep as `Expand levels` says, two levels at first; what lies deeper is `{…}` or `[…]` with "{count:key}" or "{count:item}" | fn folds#FoldState.isOpen; lines#Builder.#read; render#remarks | at A-3
R-4 | ← on a line without an open value goes to the line that holds it; on the first line of a closed record it does nothing | fn dataview#mountDataView | at A-3
R-5 | → on a line also does what the line offers: `Show more`, `Zoom in`, `Try again` or `Reopen as JSONL` | fn dataview#mountDataView | at A-3; A-5; A-10; A-21
R-6 | an empty list or object, a text of up to 256 KiB, a number, true, false and null have no arrow | fn lines#Builder.addContainer; lines#Builder.#read | at A-3
R-7 | a value stands as it is in the file: numbers keep all digits, keys their order, and a key that is there twice stands there twice | fn jsontext#tokensOf; lines#Builder.#countRepeats | at A-3
R-8 | a record or a value is sent whole up to 1 MiB; of a larger list or object each value above 256 KiB is one line with its number of items or keys and its size | fn core::doc::show::read_text; core::doc::show::outline; render#remarks | at A-3; A-5
R-9 | a click on such a line expands a text, and a list or object up to 1 MiB, in its place; it zooms into a larger list or object; of a text above 1 MiB it shows the first 4 KiB, the size and `Copy value` | fn lines#Builder.#addStub | at A-3; A-10
R-10 | when the parts of a large value take more than 1 MiB, the last line is `Zoom in to see all` | fn core::doc::show::outline; lines#Builder.#addOpened | at A-3; A-10
R-11 | a list above 1 MiB that is a key of an object is not expanded: its arrow zooms into it | fn lines#Builder.addContainer | at A-3; A-10
R-12 | what lies deeper than 500 levels is not expanded but zoomed into | fn lines#Builder.#read | at A-3; A-10
R-13 | a text shows its first 400 characters, "… +{size:bytes}" and `Show more`; once shown whole it is not cut again while the file is open | fn lines#Builder.addText; lines#endOfStart; folds#FoldState.showInFull | at A-5
R-14 | a key of more than 4 KiB is cut | fn lines#shownName; core::doc::show::cut_name | at A-1; A-3
R-15 | while the text of a record is read, "reading…" stands in its place; collapsing the record stops that | fn lines#Builder.#addWaiting; windows#Windows.stopOpening | at A-3; A-4; A-5
R-16 | when the text of a record cannot be read, the message stands in its place; collapsing and expanding it asks again | fn lines#Builder.#addWaiting; dataview#Rows.forgetFailure | at A-3; A-4; A-5
R-17 | a record that is not JSON is its raw text on one line, with the reason at the right: "empty line", "not valid UTF-8", "the value is not complete", "unexpected character", "escape that JSON does not allow", "control character in a string" or "text after the end of the value" | fn lines#Builder.addBroken; render#renderLine; core::scan::JsonFault::text | at A-1; A-2
R-18 | bytes that are not UTF-8 are shown as `�` | fn core::doc::show::into_text; core::scan::text::one_line | at A-1; A-2; A-3
R-19 | a broken record of more than 4 KiB has an arrow that shows all of it, on one line; of one above 1 MiB its first 4 KiB, its size and `Copy value` | fn lines#Builder.addBroken; core::doc::show::read_text | at A-3
R-20 | a syntax error in a document is a row behind its last record, "Syntax error at byte {offset:number}: {reason}", with up to 200 bytes of the file from there on and `Reopen as JSONL` (opening A-14) | fn lines#errorLine; dataview#Rows.#errorAfter; render#remarks | at A-2
R-21 | a list without a record says "This file has no records", "This list is empty" or "This object has no keys" in place of the records; with several files in view the last one only when each of them is one object | fn banner#reasonText; session#Session.showsKeys; dataview#mountDataView | at A-1; A-2
R-22 | when one list alone cannot be opened, its message stands in place of the records, without a button; it is asked for again when the list is shown the next time | fn banner#reasonText; session#Session.#openFailed; session#Session.#show | at A-1
R-23 | when more records of one list alone cannot be read, the message is told at the edge of the page, and they are asked for again as soon as the user moves on | fn session#Session.#windowFailed; windows#Windows.look | at A-2
R-24 | a list inside a file that is gone gives way to the list around it, and the page says "This part of the file is gone" | fn session#Session.#gone; session#Session.#tellGone | at A-1; A-2; A-10; A-11
R-25 | a list inside a file that the index has not reached, or that takes longer than one second to open, says "This part is shown as soon as the file has been read so far", and opens by itself then | fn session#Session.#opened; session#Session.#waitForIndex; session#Session.#openReached | at A-1; A-10; A-11
R-26 | when a view has ended because the file was read again or saved, it is opened anew without a message (file-changes E-18) | fn session#Session.#viewGone; session#Session.#windowFailed | at A-2
R-27 | records come in parts of at most 200, and of 4 MiB of text; the page keeps up to 3000 of a list around the place | fn session::windows::drawn; windows#Windows.#trim | at A-2
R-28 | after 150 ms of waiting for another place the rows get pale, take no click, and ↑, ↓, → and ← do nothing; the wheel, Space, PgDn and PgUp end the waiting; a note says "Searching…", or "Reading the file…" when the index of a document or of a list inside a file is not complete | fn scroller#Scroller.#wait; scroller#Scroller.moveBy; dataview#Rows.note | at A-2; A-8
R-29 | keys that are pressed before that, while a jump by a key is on its way, are done when it has ended | fn scroller#Scroller.hold; dataview#mountDataView | at A-8
R-30 | in a JSON Lines file every place can be reached while it is still read; in a document, and in a list inside a file, only what the index has reached: a percentage or a drag behind it leads to the last record that is there | fn dataview#Rows.isPartly; dataview#mountDataView | at A-2; A-8
R-31 | the index goes on first where the user looks | fn session::requests::Context::hint; session::windows::rows_from | at A-2
R-32 | when the list has at most 400 records, or matches once these are counted, the thumb of the scrollbar and the percentage of the status bar stand for the place in the lines as they are expanded now: 0% at the first line, 100% with the last line on the screen, and no marks of matches beside them; in every other list they stand for the place in the bytes; never for the number of the record; the lines of expanded records that are not read yet are estimated, and while the user scrolls a better estimate does not move the thumb by itself, and lines that are added move it by their own share only; while records are on their way the thumb stays where it is; what is decided holds while the length is not known, and a list that was longer is short again only at 200; there is no thumb when all lines are on the screen | fn unit#shortLength; dataview#Rows.inLines; dataview#Rows.listed; dataview#Rows.size; dataview#Rows.fraction; scroller#Scroller.#lineCount; scroller#Scroller.#updateBar; scroller#Scroller.#bendAt; scroller#Scroller.#shown; scrollbar#Scrollbar.update | at A-2
R-33 | dragging the thumb shows "Record {number} · {share}" beside it and leads to the line at that place, also inside of an expanded record, as a percentage in `Go to record` does; a press above or below it moves one page | fn scrollbar#Scrollbar.#press; dataview#mountDataView; scroller#Scroller.goToShare; scroller#Scroller.#enter | at A-2; A-8
R-34 | the records are scrolled with a wheel or a touchpad, a finger, the scrollbar and the keys | fn scroller#Scroller.constructor; scroller#Scroller.#wheeled; touch#Touch.#move | at A-2
R-35 | `Go to record` takes numbers with commas, spaces and `_`; 100% is the same as `last`; a number behind the last record leads to the last one, and 0 to the first | fn statusbar#parseTarget; windows#Windows.#searched | at A-8
R-36 | a number and `first` also make the record the current line; a percentage and `last` leave the current line where it is | fn dataview#mountDataView; scroller#Scroller.jump | at A-8
R-37 | with one list in view, below the field stands "A record number up to {count:number}, a percentage, first or last", with the number of the records that are read so far; for a list inside a file it is left out while none is known | fn statusbar#mountStatusBar | at A-8
R-38 | a number that the index has not reached is waited for, with "Looking for record {number:number}…" in the status bar; going to another list or file, a lost connection, and scrolling end that | fn session#Session.goTo; statusbar#mountStatusBar; session#Session.stopGoing; scroller#Scroller.moveBy; dataview#mountDataView | at A-8; A-9
R-39 | a click on a line makes it the current line, and one with an arrow does what the arrow does, too (R-108); ↑ and ↓ go line by line, also into the next record; when the current line is not on the screen, they begin at the first line that is | fn dataview#mountDataView; scroller#Scroller.selectNeighbour | at A-2
R-40 | Space and PgDn go one page down, Shift Space and PgUp one up, each less one line; Home goes to the first record, End to the last | fn dataview#mountDataView; scroller#Scroller.page | at A-2; A-8
R-41 | `.` and `,` pick the next and the previous value of a closed record that is the current line, and the text of the line moves until the value is seen; a click with Alt on a value of a closed record picks it, too, and expands nothing | fn rowactions#mountRowActions; rowactions#reveal | at A-13; A-15; A-10
R-42 | the key for the menu, or Shift F10, opens the menu `More` of the current line | fn rowactions#mountRowActions | at A-4; A-10; A-14; A-15
R-43 | the keys of the records work while the area with the records has the focus; G, Backspace and ? work everywhere on the page but in a field; none of them works while a dialog is open | fn dataview#mountDataView; help#mountHelp | at A-3; A-4; A-8; A-12; A-24
R-44 | the actions of a line are about its value, on a closed record about the picked value, else about the whole record; a line without a value, such as one with a message, has none; they are hidden while the wheel turns | fn rowactions#mountRowActions | at A-13; A-14; A-15; A-10
R-45 | `Copy value` copies a text without its quotes, and with an escape such as \n as the sign that it stands for; all else, and a broken record, as it stands in the file | fn session#Session.copyValue; session#decoded | at A-13
R-46 | `Copy record as JSON` copies the record as it stands in the file, with its white space; of an object the value of the key, without the key | fn session#Session.copyValue; core::doc::show::read_text | at A-14
R-47 | a copied path is written as in a filter: `user.email`, `items[0]`, `."user-agent"`; it begins at the record and not at the file, and in an object with the key | fn paths#pathText; rowactions#mountRowActions | at A-15
R-48 | the menu `More` of a line has `Show in context` only while a search or a filter is applied (filter) | fn rowactions#mountRowActions
R-49 | each list keeps its place, its current line and what is expanded in it as long as the file is open; also when the file is read again as the same kind, but a list inside a file that is another one then keeps only its filter, its search and its part of the bytes (R-93) | fn files#TabFile.placeAt; files#TabFile.take; session#Session.#reloaded | at A-1; A-12; A-16
R-50 | a list that was not on the screen among the last four is opened anew when the user comes back to it, at the same place | fn session#Session.#show; session#Session.#drop | at A-1; A-12
R-51 | `Expand levels` and `Collapse all` forget what was expanded or collapsed by hand; a list that is shown for the first time has all records collapsed | fn folds#FoldState.setAll; files#TabFile.placeAt | at A-6; A-7
R-52 | with several files in view, `Expand levels` and `Collapse all` are about the records of all of them; a level has its mark only when the records of all are expanded so deep | fn session#Session.foldAll; viewmenu#buildMenu | at A-6; A-7
R-53 | the line at the top of the screen, or the one that was clicked, stays where it is when records are expanded or collapsed, or lines are wrapped; so does a line that is edited while its record is read again, unless the user has gone elsewhere since (R-111) | fn scroller#Scroller.update; session#Session.#refresh; session#Session.#windowsOf | at A-3; A-4; A-5; A-6; A-7
R-54 | with `Wrap long lines` a line goes on below itself and can break anywhere; without it, it ends at the edge of the page | fn dataview#mountDataView; scroller#Scroller.setWrap
R-55 | without `Colors` keys and values have one color | fn dataview#mountDataView
R-56 | the menu `More` of the bar stays open when a level, `Collapse all`, `Colors` or `Wrap long lines` is chosen | fn viewmenu#buildMenu | at A-6; A-7
R-57 | a step of the place line is the name of the file, the key, or "Record {number:number}", with `≈` when the number is estimated and "Record" when it is not known; with several files in view the line is not there | fn files#TabFile.labelOf; session#labelOf; searchbar#mountSearchBar | at A-10; A-11; A-12
R-58 | inside a file only that list is in view; back at the file itself, the files that were in view before are in view again; choosing several files leaves the list inside | fn session#Session.#zoomChoice; session#Session.choose | at A-10; A-11; A-12
R-59 | a click on the name of a file shows it alone, with or without Shift, Ctrl or Cmd; the hint of the name is "View only this file", and "In view" when the file is alone | fn chosen#viewOnly; filelist#mountFileList | at A-16
R-60 | a click on the name of the file that is in view alone changes nothing, also inside a file, and neither does one on the name `All files` while all are in view, so the second click of a double click does nothing; the hint of the name `All files` is "View all files", and "In view" then | fn chosen#viewOnly; chosen#viewEvery; filelist#mountFileList | at A-16; A-19
R-61 | a click on the box of `All files` while all are in view goes back to the files that were in view before all were chosen, else to the file that was clicked last, else to the first one; choosing by the name or the box of a file forgets the files before; inside a list of a file there are none, and back at the file they are there again | fn chosen#viewAll; chosen#viewOnly; chosen#toggle; session#Session.#zoomChoice | at A-19
R-62 | the box of `All files` has a tick when all files are in view and a dash when several but not all are | fn chosen#allInView | at A-17; A-18; A-19; A-20
R-63 | a click with Shift on a box adds files and takes none out; the start of the range stays the same for the next one | fn chosen#viewRange | at A-20
R-64 | a file that is one object stands in view with others as a list does; its rows are its keys, with their own numbers, and what one does with a row goes by the kind of its file | fn chosen#toggle; chosen#viewAll; chosen#viewRange; dataview#Rows.#build; onelist#OneList.constructor | at A-16; A-17; A-19; A-20
R-65 | one file always stays in view: the box of the last one keeps its tick, and the page says "One file always stays in view" | fn chosen#toggle; filelist#mountFileList | at A-18
R-66 | with one open file there is no `All files` and no box; a click on its name, with or without Shift, Ctrl or Cmd, and Ctrl or Cmd with A change nothing; and the heading is `File`, without a file `Files`; it follows at once when a file is opened or closed | fn filelist#mountFileList; chosen#canJoin; chosen#viewOnly; chosen#viewEvery | at A-16; A-17; A-18; A-19; A-20
R-67 | a row of the list of files has the name, and below it "{count:record} · {size:bytes}", for a file that is one object "{count:key} · {size:bytes}", or how far its index is; the row `All files` has the sums, in records, or in keys when every file is one object | fn filelist#mountFileList; filelist#recordsAndSize; filelist#countedBy; sidebar#mountFiles
R-68 | in the list of files ↑ and ↓ go from box to box or from name to name, and round at the ends; Space and Enter on a name or a box are a click on it; where `All files` stands, Ctrl or Cmd with A puts all in view | fn filelist#mountFileList; chosen#viewEvery | at A-16; A-17; A-18; A-19
R-69 | `Find a file` looks in the names, without regard to case, also of files that are missing in the session; `Close {count:file}` below the list closes those that are found (opening A-12) | fn filelist#mountFileList | at A-22
R-70 | when files are closed, those left in view stay; when none is left, the file that follows in the list is shown alone, else the last one; after several were closed at once here, the first one of the list | fn chosen#listChanged; session#Session.closeAll; session#Session.#takeFiles; session#Session.#showAny
R-71 | the records of several files stand below each other, file after file in the order of the list of files; each file begins with number 1 again | fn onelist#OneList.constructor; joined#Joined.next | at A-1; A-2; A-17; A-19; A-20
R-72 | a thin line stands between the last row of a file and the first row of the next one; no row names the file | fn dataview#mountDataView | at A-17; A-19; A-20
R-73 | with several files in view the status bar has "{file:data} · record {number:number}" for the row under the pointer, else for the first row on the screen, and "{file:data} · key number {number:number}" when its file is one object; "{file:data} · Record ≈{number:number} · {share:percent}", or "{file:data} · Key number ≈{number:number} · {share:percent}", while the number is estimated, and only the name of the file when that row is no record | fn statusbar#mountStatusBar | at A-17; A-19; A-20
R-74 | it has the sums of records and sizes, in keys when every file in view is one object, the kind only when all files have the same, and "indexed" only when all of them are | fn statusbar#mountStatusBar; session#Session.showsKeys | at A-17; A-18; A-19; A-20
R-75 | the top bar and the title of the tab have "{files:number} files", or "All {files:number} files" when all open files are in view; the hint in the top bar has the names; with one file they have its name, and the top bar its folder and kind, too | fn topbar#namesOf; topbar#mountTopbar | at A-16; A-17; A-18; A-19; A-20
R-76 | the scrollbar of several files stands for the lines of all of them, one file after the other, when they have at most 400 records together and are at most 24 files, else for the bytes of all of them | fn unit#shortLength; joined#Joined.inLines; joined#Joined.listed; joined#Joined.size; joined#Joined.#measure; joined#Joined.fraction | at A-2
R-77 | with several files in view a number of `Go to record` is one of the file of the first row, and percentages, `first` and `last` are about all of them; below the field stands "A record number up to {count:number} in {file:data}, or a percentage, first or last of these {files:number} files", with the number of the records of that file that are read so far, 0 at first | fn dataview#mountDataView; joined#Joined.countIn; statusbar#mountStatusBar | at A-8
R-78 | when files are added to the view or taken out and several are in view then, the first row on the screen stays where it is; when its file is no longer in view, the list goes on at the first record of the next file behind it, else at the end | fn dataview#mountDataView; onelist#OneList.placeFor; rowkey#placeBehind | at A-17; A-18; A-19; A-20
R-79 | of the files in view, only those near the screen are opened: up to 8 further ones the way the user goes, at an end of the list on the other side once nothing is looked for in those that are here, and 24 stay open, or as many as are needed there and the one to which a jump has led | fn joined#Joined.#fetchAhead; onelist#OneList.#trim | at A-1
R-80 | a file without records, or without a match, has no row in the list of several files | fn joined#Joined.#nextFile; onelist#ListPart.isEmpty | at A-2
R-81 | a file of the list that cannot be opened has one row, "{file:data} cannot be shown: {reason:text}" with `Try again`; the records of the other files stand around it | fn onelist#ListPart.failed; joined#FailedRow.constructor; render#content | at A-1; A-21
R-82 | where more records of a file of the list cannot be read, one row has "{file:data} cannot be shown: {reason:text}" and `Try again`, and the next file follows; scrolling back to it asks again, too; when the user goes to such a place, the reason is also told at the edge of the page | fn joined#Joined.#beyond; joined#Joined.#fail; dataview#Rows.failure; joined#Joined.#noteUnread; joined#Joined.moved | at A-2; A-21
R-83 | when the rows of a file of the list are out of date and cannot be read again, the page says "{file:data} cannot be shown: {reason:text}" | fn session#Session.#windowFailed | at A-2
R-84 | a screen reader hears the current line after a key, 200 ms after the last one: its record or key, "collapsed" or "expanded" with the number of its keys or items, or its value; with several files in view the name of the file comes first at the first record of a file, and when the line heard before was one of another file | fn scroller#Scroller.sayCurrent; dataview#mountDataView; scroller#plainText; scroller#foldText | at A-3; A-4
R-85 | in a window at most 900 pixels wide the sidebar lies over the records and is closed at first; `Toggle sidebar` opens it, and it closes after a click on the name of a file, but not after a box or `All files`; it opens by itself when the window gets wider than that | fn topbar#mountTopbar | at A-16; A-17; A-19
R-86 | the size of the page decides alone what a narrow window leaves out: the folder in the top bar up to 1100 pixels, the kind, number, size and index in the status bar up to 600 while a search or filter is applied, the word of the button `Filter` up to 520, and the key beside `Open…` up to 480 | fn layout#buildLayout; statusbar#mountStatusBar
R-87 | while the drawer at the right opens in a window at most 900 pixels wide, the sidebar closes | fn drawers#makeDrawers
R-88 | where the pointer is a finger, the controls of the search bar, of the lines below it and of its menu are 36 to 40 pixels high, the thumb of the scrollbar takes a finger over 24 pixels, those of the top bar and of the status bar are as they are for a mouse, and the buttons of the rows in the list of files are always seen | fn layout#buildLayout
R-89 | without the connection a copy says "The connection to bigjson was lost", and nothing is copied | fn client#ProtocolClient.#send; session#Session.copyText | at A-13; A-14
R-90 | `Try again` asks as A-1 for a file that was not opened, and as A-2 for records, with the guards of these | fn dataview#mountDataView; session#Session.tryAgain | at A-21
R-91 | when bigjson is started without a session, the first file of the list is in view alone | fn session#Session.start; session#Session.#showAny | at A-1
R-92 | without `Wrap long lines` a line ends at the edge of the page; behind a text of which only the start is shown, what is missing or its size, and `Show more` or `Copy value`, stand at the right and are always seen, and the actions of the line stand beside them | fn render#renderLine; render#remarks; rowactions#mountRowActions | at A-3; A-5; A-13
R-93 | when a file was read again and is another one, each list inside it is looked for by the name of its key in the document, as at the start of bigjson; of two keys with this name the last one counts, in a document of more than 64 MiB the first one; until it is found nothing is shown or asked at the place where it was | fn session#Session.#findAgain; session#Session.#found; session#Session.ofList; files#TabFile.take; files#TabFile.putBack; core::doc::locate::Search::member_and_start | at A-25
R-94 | with one list in view the status bar has "Record {number:number} · {share:percent}" for the first row on the screen, in an object "Key number {number:number} · {share:percent}", and only the percentage while the number is not known at all | fn statusbar#mountStatusBar | at A-2; A-8
R-95 | when the record from which more are asked for is no longer there, the list goes on at the same part of its bytes, without a message | fn windows#Windows.#searchFailed; windows#Windows.#fetchFailed; windows#Windows.#askByFraction | at A-2
R-96 | with a search or a filter the server checks these before the guards of A-1, and only the records that match are shown (filter) | fn session::requests::Context::open_view | at A-1; A-10; A-11
R-97 | when no list or object has this name any more, the file itself is shown; a list below an item of a list gives way to the last one before that item, as another item can stand at its position now; the page says "This part of the file is gone" when it was on the screen | fn files#TabFile.putBack; session#Session.#found; session#Session.#tellGone | at A-25
R-98 | a list that a session has brought back and that was not looked at yet has no name in the page: after such a reload the page gives it up, and the session forgets it with the next place that it is told | fn session#Session.#loadName; session#Session.#find; savestate#viewOf | at A-25
R-99 | when the file could not be read for this, the reason stands in place of the records; the list is looked for again when it is shown the next time | fn session#Session.#opened; session#Session.#openFailed | at A-25
R-100 | the open menu of `Zoom` closes when the file is read again or saved | fn searchbar#mountSearchBar | at A-11
R-101 | a finger moves the rows from 8 pixels on; when it leaves fast they go on and get slower, but not when the system asks for less motion; the next finger, key or turn of the wheel stops them, and a finger that has moved or stopped them clicks on nothing | fn touch#Touch.#move; touch#Touch.#leave; touch#Touch.#goOn; touch#Touch.#click | at A-2
R-102 | the menu `More` of a line has `Edit` as the first entry of what changes a record, with `Enter` behind it; it does what `Enter` and a double click do; it is off while a save of this file runs or waits for its turn, with "wait until the save is done"; in a menu that was open while the file was saved or read again it says "This menu is out of date. Open it again." and opens nothing; a deleted record does not have it; `Edit record as JSON` stands behind it only where `Edit` does not open the JSON editor of the record itself and does not say to zoom in, so for one value, and for a value of which the end is not known yet (editing) | fn rowactions#mountRowActions; rowactions#editsOf; editing#mountEditing | at A-13; A-15
R-103 | each vertical line beside the rows belongs to the record or to an expanded list or object; with the mouse on it, or at most one letter beside it, it gets stronger on all its rows on the screen, and an arrow stands on it at the pointer; on a row with an arrow of its own the last line has none, and only the first 100 levels have lines | fn guides#mountGuides; lines#levelAt; lines#parentAt; render#code | at A-3
R-104 | the hint of that arrow is "Collapse {name:text}" with the key or the position such as `[0]`, of a record "Collapse record {number:number}", "Collapse record" while the number is not known or estimated, or "Collapse new record" | fn guides#collapseText | at A-3
R-105 | a click on that arrow collapses what the line belongs to, also with Alt; its first line stays where it is when all of it is on the screen, else the collapsed line comes to the place of the click, as far as there are enough lines above it; it becomes the current line; the rest of a double click does nothing, whatever is under the pointer then | fn dataview#mountDataView; guides#mountGuides | at A-3
R-106 | a finger gets no such arrow; it is no stop for Tab, and a screen reader does not hear of it | fn guides#mountGuides | at A-3
R-107 | with a search or a filter, while more matches are looked for, the last one that was found stays at the bottom of the screen when the user scrolls further down; what is found until 150 ms after the last move is scrolled to, and what is found later stands below it and moves nothing; a move the other way, a key that goes to a line and a jump end that at once | fn scroller#Scroller.#stays; scroller#Scroller.#dropOldRest; scroller#Scroller.#dropRest; scroller#Scroller.#halt; dataview#Rows.isNarrowed; joined#Joined.isNarrowed | at A-2
R-108 | a click on a line with an arrow expands or collapses it, or zooms in where the arrow does; with Alt it expands nothing; a click that ends a selection only makes the line the current one; dragging and a finger that has moved or stopped the rows do nothing; a press counts also when its row is drawn anew before the button is let go | fn dataview#mountDataView; lines#arrowAction; presses#mountPresses | at A-3; A-10
R-109 | after a click on a value of a closed record the line of this value is the current one, when it is among the lines and on the screen, else the first line of the record; nothing is scrolled | fn dataview#mountDataView; lines#valueLine; scroller#Scroller.mark | at A-3
R-110 | a double click on a value edits it (editing); a closed record is expanded for it with all that is around the value, and the value is the one that was under the pointer at the first click, in its own line, which comes on the screen; when its line cannot be shown, the field stands on the first line of the record; when the first click was on no value, the rest of a double click does nothing | fn dataview#mountDataView; lines#valueLine; render#nthOf | at A-3
R-111 | what the user asks for last counts: a jump whose record is not on the screen yet, or that was made while another search or filter was on its way, leads to its place in the rows of that one, too, with the keys of R-29 behind it, and before the record that `Show in context` holds; with several files in view so does a click on a change in the drawer `Changes` (E-13); neither the news of an edit made before it nor rows that come above those on the screen undo a jump, and the news of an edit undoes no scrolling; scrolling, a click on a line or its arrow and ↑ and ↓ in the rows end that, and so does another choice of files or another list, which begins at its own place | fn dataview#mountDataView; scroller#Scroller.show; scroller#Scroller.update; scroller#Scroller.changed; scroller#Scroller.isOnItsWay; session#Session.isViewComing; session#Session.goTo; session#Session.#goToPart | at A-2; A-8

## effects
E-1 | other files are put in view | the search and the filter hold for all of them, and the list of fields is "Fields of {files:number} files" (filter) | fn session#Session.choose; sidebar#mountFields | at A-16; A-17; A-18; A-19; A-20
E-2 | another place, list or choice of files is on the screen | the open session remembers it (sessions A-5) | fn session#Session.#noteScreen; savestate#viewOf | at A-2; A-8; A-10; A-12; A-16; A-17; A-18; A-19; A-20
E-3 | a session is opened | the files that were in view in it are in view again, each list at its place, when the file that is shown first is one of them; else that file is in view alone; one that was missing and is opened later comes into view beside them, unless what is in view has changed meanwhile, a list inside a file is on the screen, or a page has saved its view without it and was loaded again (sessions E-16) | fn session#Session.#takeWanted; session#Session.#joinView; files#TabFile.restore | at A-1
E-4 | several files are in view | a record is changed where it stands, and only in its own file (editing); the menu `More` of the bar has no `Bulk edit` and no `Export…` (exports) | fn rowactions#mountRowActions; editing#mountEditing; changes#Changes.add; viewmenu#buildMenu | at A-17; A-19; A-20
E-5 | a file is opened in this tab | it is in view alone; one that another tab opens is only listed (opening) | fn session#Session.openFiles; chosen#listChanged | at A-1
E-6 | a file in view beside others is read again and is one object then, or a list again, by `Reopen as JSON` or because it has changed | it stays in view with the others in every tab, with the same search and filter (opening A-14) | fn session#Session.#reloaded; session#Session.#takeFiles | at A-17; A-19
E-7 | `Indexes…` is chosen in the menu of a file | the file is in view alone, at its outermost list (indexes) | fn sidebar#mountFiles; session#Session.activate | at A-16
E-8 | the connection is lost | the records that are here stay; all views are opened anew when it is back (server) | fn windows#Windows.#end; session#Session.#connectionChanged | at A-1; A-2
E-9 | several files are in view and some have pending changes | the bar says "{count:number} changes in {files:file}", or "{count:number} changes in {file:apart}" when one file has them all, with " · {count:number} out of view" behind it for the files that are not in view; only such: "{count:number} changes in files out of view", and `Undo`, `Redo`, `Discard all` and `Save` are off (editing) | fn pending#mountPending; session#Session.changedFiles | at A-17; A-19; A-20
E-10 | a step is taken back or brought back while several files are in view | it is the newest step of this tab in a file in view; one in another file is passed over and stays; those whose order the tab does not know come after its own, the first file in view first; each waits for the one before it (editing) | fn filesteps#FileSteps.next; changes#Changes.stepAmong | at A-17; A-19; A-20
E-11 | `Save` while several files are in view | each of them with pending changes is written, one after the other; one that is refused is asked about when the others are written; until a file is written nothing can be changed in it, "Wait until the save is done"; `Stop` leaves those that are done as saved (saving) | fn pending#mountPending; changes#Changes.save; saveas#saveFailed | at A-17; A-19; A-20
E-12 | `Discard all` while several files are in view | the changes of these files are dropped after a yes, each file in one step, and none when more came since the question: it is asked again (editing) | fn pending#mountPending; changes#Changes.discard | at A-17; A-19; A-20
E-13 | a click on a change in the drawer `Changes` while several files are in view | its record is the current line in the list of all of them; of a change in a list inside a file only that list is in view (editing) | fn session#Session.goToRecord; changelist#ChangeList.#fill | at A-17; A-19; A-20

## fields
OpenFile.holds | list or object | what the outermost value of the file is; a file of lines is always a list
OpenFile.moved | number | how often the file was read again and was another one; absent: never
ContainerNamed.file | number | the file
ContainerNamed.name | string | the name of a key of the document
SessionView.chosen | list of paths | the files in view
ViewOpen.file | number | the file
ViewOpen.container | list | the way from the file to the list: the id of a record, then keys and positions; empty for the file itself
ViewOpen.spec | search and filter, or null | null shows every record
View.kind | list or object | what the records are
View.records | number or null | all records of the list, whatever is applied; null until it is indexed
View.start | number | where the list begins in the file, in bytes
View.end | number or null | where it ends; null until the index has found it
ViewWindow.from | id, fraction or number | where to begin
ViewWindow.dir | 1 or -1 | towards the end, or towards the start
ViewWindow.count | number | the most records to send, up to 200
ViewWindow.inclusive | boolean | the record that `from` names may be in the answer
ViewWindow.whole | boolean | whole texts and not one line, for records up to 1 MiB
ViewWindowAnswer.end | end, pending or null | nothing more that way; more follows by itself; there may be more
ViewWindowAnswer.syntaxError | object | the syntax error that ended the document
ViewRecord.id | string | names the record in all requests
ViewRecord.number | number or null | its number, from 1
ViewRecord.estimate | number | an estimated number, while the exact one is not known
ViewRecord.key | string | the key, only in an object
ViewRecord.bytes | number or null | the size of its text; null while its end is not known
ViewRecord.valid | boolean or null | null: not checked yet
ViewRecord.reason | string | why it is broken
ViewRecord.text | string | its text on one line, or whole
ViewRecord.cut | boolean | the text is only a part
RecordGet.record | string | the record
RecordGet.path | list | the way to a value inside it; absent for the whole record
RecordGet.full | boolean | for a copy: the whole text, up to 16 MiB
RecordGetAnswer.bytes | number | the size of the whole record or value
Outline.parts | list | the text of a large value, with a stub for each value above 256 KiB
Outline.cut | boolean | there are more parts than were sent
Stub.children | number or null | its items or keys; null for a text

## events
view.records | nothing | more records of a window that was answered in part
