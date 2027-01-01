# map: filter
release bigjson=db9b6a96b8d8ffed054ca5b2a467f061ef5c7517

## about
search | the field "Search the records" in the bar above the records, "Search the keys and values" over the members of an object: a text that is looked for in the whole record; its count stands in the field
field of the search | before the text in the same field, with a cross: the one field of the records in which the search looks; `Search in {field:data}` at a line puts it there
filter | a condition on the fields of a record; both narrow the list together, and a record has to pass both
button `Filter` | in the same bar, or the key F: opens and closes the popup of the filter
popup | at the left the filter as `Tree` or as `Code`, at the right `Suggested`, `Recent` and `Syntax`, below them what is wrong, `Clear` and `Apply`
line `Filter` | below the bar, only with an applied filter or with a draft that is not applied: the filter on one line, "Changes not applied", and the button that removes it
fields | in the sidebar: the fields of the records in view, with a card for each
status bar | how far the count is, its result, and `Stop`
list of files | in the sidebar: how many records of each file match
command line | `bigjson export` with --filter

## options
--filter | of `bigjson export`: only records that match are exported; the same language as in the popup; nothing or blanks alone are no filter
--in | of `bigjson export`: the list inside of a JSON document that is filtered
--no-cache | of `bigjson export`: changes nothing here but the time that the filter takes

## objects
file | all open files share one search and one filter, also one that is one object
list inside of a file | has a search and a filter of its own, which are there again when it is shown again
session | keeps search, filter and history; one with stages of an older version makes one filter of those of the file on the screen, and of those of a list inside of a file when it is shown; those of the other files are only offered in `Recent` (sessions:E-14, R-84)
index | answers a filter without reading the file where it can (indexes:R-39)
history | the applied filters, at most 200 without a star (storage:A-10)
export, bulk edit | take the records that search and filter have left
pending changes | records are tested as they are now, with their changes

## kinds
estimated - | of the numbers of a field: median and p95 are of a part of the numbers
whole - | of the sample: it holds every record, and every value of it was looked at
partly - | of the sample: it has more fields than are listed
kept - | of a record: it is listed and does not pass the filter any more, since it was changed

## terms
"Suggested" | Suggestion | filters made from the sample of the records
"Recent" | HistoryEntry | the filters that were applied
"Stages of before" | Stage | what a session of version 0.2.0 has kept of this list
"Syntax" | HelpLine | the operators, each with a usage
"Tree" | FilterView::Tree | levels of `and` and `or` with one test in each row
"Code" | FilterView::Code | the text of the filter
"Not applied yet" | FilterDraft.isApplied | what stands in the popup is not what narrows the list
"untested" | ViewCount.skipped | records of more than 64 MiB, which no filter reads
"mix" | Field.types | the field has values of more than one type, null not counted
"cannot be counted" | FileCount.failed | the count of this file has failed

## codes
filter | "This filter is too long" | text filters.too_long
filter | "This filter needs too much memory. Use fewer or simpler regular expressions." | text filters.needs_too_much_memory
filter | "The open filters need too much memory. Clear one of them first." | text filters.no_room
filter | "The filter history is full. Remove a starred filter first." | text filters.history_full
filter | "Expected a field or a value" | text filters.expected_field_or_value
filter | "Expected a field name after "."" | text filters.expected_field_name
filter | "Expected a position such as [0], or [*]" | text filters.expected_position
filter | "Expected a value after "{before}"" | text filters.expected_value_after
filter | "Expected a value in the list" | text filters.expected_value_in_list
filter | "Expected a list such as ["a", "b"] after "in"" | text filters.expected_list
filter | "Expected a type or format after "{after}"" | text filters.expected_kind_after
filter | "Expected "and" or "or" before {source}" | text filters.expected_and_or_before
filter | "Expected "and" or "or" before "{source}"" | text filters.expected_and_or_before_quoted
filter | "Missing closing quote" | text filters.missing_quote
filter | "Missing closing "/"" | text filters.missing_slash
filter | "Missing "{sign}"" | text filters.missing
filter | "Unexpected "{sign}"" | text filters.unexpected
filter | "This ")" has no matching "("" | text filters.unmatched_parenthesis
filter | "This filter has too many levels" | text filters.nested_too_deeply
filter | "This text has an escape that JSON does not allow" | text filters.bad_escape
filter | ""{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract." | text filters.not_a_date_or_number
filter | "Write ."{run}" for a field with a hyphen in its name, or put spaces around "-" to subtract" | text filters.hyphen_in_name
filter | ""{source}" is not a real date" | text filters.not_a_real_date
filter | "Unknown operator "{source}"" | text filters.unknown_operator
filter | "Unknown operator "{source}". Did you mean "{meant}"?" | text filters.unknown_operator_meant
filter | "Unknown type "{name}"" | text filters.unknown_type
filter | "Unknown type "{name}". Did you mean "{meant}"?" | text filters.unknown_type_meant
filter | "Unknown function "{source}"" | text filters.unknown_function
filter | "Unknown function "{source}". Did you mean "{meant}"?" | text filters.unknown_function_meant
filter | "Unknown field "{source}". Use {known}." | text filters.unknown_field
filter | ""{name}" is written {signature}" | text filters.function_signature
filter | ""{name}" needs a field name" | text filters.needs_field_name
filter | ""{name}" needs a text. Use "matches" for a regular expression." | text filters.needs_text_not_pattern
filter | ""matches" needs a regular expression such as /time ?out/i" | text filters.matches_needs_pattern
filter | ""{name}" stands only inside {functions} and {last}" | text filters.only_in_items
regex | "This filter has more than {max:number} regular expressions" | text filters.too_many_patterns
regex | "This regular expression is too large" | text filters.pattern_too_large
regex | "This regular expression is not valid" | text filters.pattern_not_valid
regex | "The flag "{flag}" is not supported. Use i, m, s or x." | text filters.flag_not_supported
regex | "Look-around such as (?=…) is not supported" | text filters.look_around
regex | "Back-references such as \1 are not supported" | text filters.back_references
filter | "The filters of these stages are too long together" | text stages.filters_too_long_together
filter | "These stages are too long for one filter" | text stages.too_long_for_one_filter
regex | "These stages have more than {max:number} regular expressions" | text filters.too_many_stage_patterns
container_gone | "This list is no longer there" | text files.list_gone
not_open | "This file is not open" | text files.file_not_open
changed | "The file changed since it was opened" | text files.changed
read_failed | "The file cannot be read: {reason:system}" | text files.cannot_be_read
internal | "Something went wrong while filtering" | text files.fault

## actions

### A-1 none "Search the records"
actor: person
api: view.open; tally.open
perm: any
who: any tab
screen: the field in the bar above the records, or the key /
fn: searchbar#mountSearchBar; session#Session.setSearch; session#Session.#search; session::requests::Context::open_view
look: the count in the field, the marks in the records; in the empty field "Search in {field:data}" while it looks in one field
g1 * page | it has at most 50,000 characters | - | text view_bar.search_too_long | fn scope#InScope.canSearch
g2 * page | the page is connected to bigjson; else it is applied when the connection is back | - | text - | fn session#Session.#open
g3 * filter | the search and the filter alone need at most 1 GiB of memory, as guessed from their texts | - | text filters.needs_too_much_memory | fn files::conditions::Limits::check
g4 * filter | there is room for them beside the open filters of all tabs | - | text filters.no_room | fn files::conditions::Limits::check
g5 * regex | the search is not too large as a regular expression that ignores the case | StageFilter.text | text filters.pattern_too_large page view_bar.search_too_long | fn core::cond::chain::compile_chain; session#Session.#searchRefused
g6 * not_open | the file is still open; else nothing is said | - | text files.file_not_open | fn files::hub::Hub::file
g7 * container_gone | the list is still in the file; else the one around it is shown | - | text files.list_gone page records.part_gone | fn session::requests::Context::track; session#Session.#gone
ev: view.count; tally.counts
fx: the list shows the records with this text, and the filter stays; the record at the top stays at the top when it matches, else the next one that does

### A-2 none "Clear the search"
actor: person
api: view.open
perm: any
who: any tab
screen: the cross in the field, only while something stands in it; or Esc in the field
fn: searchbar#mountSearchBar; session#Session.setSearch
look: the field
fx: the search is gone at once, without the pause after a key; the filter stays, and so does the field of the search

### A-3 none "Filter"
actor: person
api: analyze; prefs.get
perm: any
who: any tab
screen: the button in the bar above the records, the key F, the text of the filter in the line below the bar, or "Changes not applied" there
fn: filterpopup#mountFilterPopup; filterpopup#openFrame; session#Session.draftOf
read: prefs.get [filterView]
look: the popup below the button
g1 * page | a file is open | - | text - | fn filterpopup#mountFilterPopup
fx: nothing is applied; the draft of before is there again, else the applied filter

### A-4 none "Filter as code"
actor: person
api: analyze
perm: any
who: any tab
screen: what is typed or chosen in `Tree` or `Code` of the popup, and `Tidy up`
fn: filterdraft#FilterDraft.setText; filterdraft#FilterDraft.setTree; session::analyze::answer; session::analyze::analysed
read: analyze [error, tree, tokens]
look: the sentence at the bottom of the popup
g1 * filter | the text has at most 1 MiB | Analyze.text | text filters.too_long | fn prefs::check_length
g2 * not_open | the file is still open; else nothing is said | - | text files.file_not_open | fn files::hub::Hub::file
g3 * container_gone | the list is still in the file | - | text files.list_gone | fn session::analyze::track
fx: nothing is applied and no record is tested; the sentence says "Applied", "Not applied yet", "No filter", or what is wrong

### A-5 none "Apply"
actor: person
api: view.open; tally.open
perm: any
who: any tab
screen: the button of the popup; Enter in a box of `Tree`; Ctrl or Cmd with Enter everywhere in the popup
fn: filterpopup#openFrame; session#Session.setFilter; session#Session.#open; session::requests::Context::open_view; session::filter::CompiledFilter::new
read: analyze [error, start, message]
look: the sentence at the bottom of the popup
g1 * page | each row of `Tree` has its field and its value; a row with neither is no part of the filter and does not count | - | text filter_popup.choose_field; filter_popup.choose_value; filter_popup.choose_other | fn filterpopup#missing; filterpopup#openFrame
g2 * page | the last answer for this text has no error | FilterError.message | text filter_bar.at_line_column | fn filterpopup#openFrame
g3 * page | the page is connected to bigjson | - | text filter_bar.not_applied_lost | fn filterpopup#openFrame; session#Session.#tellLost
g4 * page | what stands in `Tree` was read by the server within 800 milliseconds | - | text filter_popup.reading | fn filterpopup#openFrame
g5 * filter | the text has at most 1 MiB | - | text filters.too_long | fn prefs::check_length
g6 * filter | the search and the filter alone need at most 1 GiB of memory, as guessed from their texts | - | text filters.needs_too_much_memory | fn files::conditions::Limits::check
g7 * filter | there is room for them beside the open filters of all tabs | - | text filters.no_room | fn files::conditions::Limits::check
g8 * regex | the search beside it is not too large as a regular expression; else the filter is applied with the search of before | StageFilter.text | text filters.pattern_too_large page view_bar.search_too_long | fn core::cond::chain::compile_chain; session#Session.#searchRefused
g9 * filter | each word, text and sign of it can be read; of all that g9 and g10 ask, the first mistake in the text is told, also when one of g11 stands before it | FilterError.start | text filters.missing_quote; filters.missing_slash; filters.bad_escape; filters.unexpected; filters.not_a_date_or_number; filters.hyphen_in_name page filter_bar.at_line_column | fn core::cond::lexer::tokens; core::cond::lexer::Mistake::first
g10 * regex | it has at most 100 regular expressions, and each can be used | - | text filters.too_many_patterns; filters.pattern_too_large; filters.pattern_not_valid; filters.flag_not_supported; filters.look_around; filters.back_references page filter_bar.at_line_column | fn core::cond::lexer::tokens; core::cond::pattern::Pattern::new
g11 * filter | words and signs stand as in a filter: the first mistake is told, with its line and column | FilterError.start | text filters.expected_field_or_value; filters.expected_field_name; filters.expected_position; filters.expected_value_after; filters.expected_value_in_list; filters.expected_list; filters.expected_kind_after; filters.expected_and_or_before; filters.expected_and_or_before_quoted; filters.missing; filters.unmatched_parenthesis; filters.nested_too_deeply; filters.not_a_real_date; filters.unknown_operator; filters.unknown_operator_meant; filters.unknown_type; filters.unknown_type_meant; filters.unknown_function; filters.unknown_function_meant; filters.unknown_field; filters.function_signature; filters.needs_field_name; filters.needs_text_not_pattern; filters.matches_needs_pattern; filters.only_in_items page filter_bar.at_line_column | fn core::cond::chain::parsed; core::cond::parser::parse
g12 * filter | no newer filter of this tab has taken its room while it was made ready | - | text filters.no_room | fn files::conditions::Room::place
g13 * not_open | the file is still open; else nothing is said, and the filter goes along to the next list | - | text files.file_not_open | fn files::hub::Hub::file
g14 * container_gone | the list is still in the file; else the one around it is shown | - | text files.list_gone page records.part_gone | fn session::requests::Context::track; session#Session.#gone
g15 * page | nothing else has opened the records again meanwhile, as another tab that has read the file again | - | text filter_bar.not_applied_reopened | fn session#Session.#tellLost
ev: view.count; tally.counts
fx: the list shows the records that match, and the popup closes; the filter goes first into the history (storage); all files in view, and those that are shown later, have it (files)

### A-6 none "Remove the filter"
actor: person
api: view.open
perm: any
who: any tab
screen: the cross at the end of the line with the filter, below the bar
fn: searchbar#mountSearchBar; session#Session.setFilter
look: the line is gone
g1 * page | the page is connected to bigjson | - | text filter_bar.not_removed_lost | fn session#Session.#tellLost
g2 * page | nothing else has opened the records again meanwhile | - | text filter_bar.not_removed_reopened | fn session#Session.#tellLost
fx: the filter and what is typed and not applied are both gone; when the popup was open for this list before, Ctrl or Cmd with Z in it brings the text back, else it is in `Recent`; the search stays; without a connection what is typed is gone all the same, and the filter stays

### A-7 none "Completions"
actor: person
api: analyze
perm: any
who: any tab
screen: the list below the caret of `Code`, and below each box of a row of `Tree`
fn: codefield#codeField; completion#CompletionList.show; filtertree#Tree.offer; session#Session.complete; session::analyze::completions
read: analyze [completions, label, detail, insert]
g1 * page | in `Code`: nothing is selected; in an empty field only after Ctrl with Space | - | text - | fn completion#CompletionList.show
g2 * page | in `Code`: the text has at most 20,000 characters | - | text - | fn codefield#codeField
fx: Tab or Enter takes the chosen entry; in `Code` the first is chosen, in `Tree` none before an arrow key; Esc closes the list and not the popup

### A-8 none "Suggested"
actor: person
api: profile.get; analyze
perm: any
who: any tab
screen: the tab at the right of the popup; a click on a row
fn: filterlists#filterLists; filterlists#byGroup; core::profile::suggest::Suggestions::finish; filterdraft#FilterDraft.add
read: profile.get [suggestions, text, share, group]
look: the groups, and "Reading a sample…" until the sample is there
g1 * page | the draft has no error, and the server has not refused to read it | - | text filter_popup.mend_first | fn filterhelp#blocked
g2 * page | the draft is not too long for the tree | - | text filter_popup.too_long | fn filterhelp#blocked
fx: the filter goes into the draft with `and`; nothing is applied

### A-9 none "Recent"
actor: person
api: prefs.get; analyze
perm: any
who: any tab
screen: the tab at the right of the popup; a click on a row, or a click with Shift
fn: filterlists#filterLists; filterlists#recentEntries; filterdraft#FilterDraft.replace; filterdraft#FilterDraft.add
read: prefs.get [history, text, starred]
look: the list, or "Filters you use appear here"
g1 * page | for a click with Shift: the draft has no error, and the server has not refused to read it | - | text filter_popup.mend_first | fn filterhelp#blocked
g2 * page | for a click with Shift: the draft is not too long for the tree | - | text filter_popup.too_long | fn filterhelp#blocked
fx: a click puts the filter in the place of the draft, one with Shift adds it with `and`; nothing is applied

### A-10 none "Stages of before"
actor: person
api: stages.get; stages.text
perm: any
who: any tab
screen: the group below the filters of `Recent`, only for a list of which the session has kept stages; a click on a row, or a click with Shift
fn: filterstages#stagesBefore; session::stages::get; session::stages::text; session::stages::copy_of
read: stages.get [stages, text, name]
look: the group
g1 * filter | the filters on the way to the stage have together at most 1 MiB | StageFilter.text | text stages.filters_too_long_together | fn session::chain::Chain::of
g2 * regex | they have together at most 100 regular expressions | StageFilter.text | text filters.too_many_stage_patterns | fn core::cond::chain::parsed
g3 * filter | they can be written as one filter | StageFilter.text | text stages.too_long_for_one_filter | fn session::stages::copy_of
g4 * page | for a click with Shift: the draft has no error, the server has not refused to read it, and it is not too long for the tree | - | text filter_popup.mend_first; filter_popup.too_long | fn filterhelp#blocked
fx: the way to this stage goes into the draft as one filter, with Shift beside what is there; no stage changes and nothing is applied

### A-11 none "Add to the filter"
actor: person
api: analyze
perm: any
who: any tab
screen: an operator in the tab `Syntax` of the popup, and the button in its card
fn: filterhelp#filterHelp; filterdraft#FilterDraft.add
look: the card of the operator
g1 * page | the draft has no error, and the server has not refused to read it | - | text filter_popup.mend_first | fn filterhelp#blocked
g2 * page | the draft is not too long for the tree | - | text filter_popup.too_long | fn filterhelp#blocked
fx: the usage in the card goes into the draft with `and`; nothing is applied

### A-12 none "Filter by this"
actor: person
api: view.open; tally.open
perm: any
who: any tab
screen: the button `Filter by this` at the right of a line, then a filter of its menu; a click, or a click with Shift
fn: rowactions#mountRowActions; conditions#conditionsFor; session#Session.useCondition; conditions#combine
look: the menu "Click to use it. Shift click to add it with "and"."
g1 * page | the record is not deleted | ViewRecord.state | text - | fn rowactions#mountRowActions
g2 * page | a value of the record is there to filter by | - | text records.click_value | fn rowactions#mountRowActions
fx: the filter is applied at once; it takes the place of the one before, and with Shift it is joined to it with `and`

### A-13 none "Fields"
actor: person
api: profile.get; analyze
perm: any
who: any tab
screen: a click on a field in the sidebar
fn: sidebar#mountFields; filterpopup#mountFilterPopup; filtertree#Tree.changed
read: profile.get [fields, path, presence, types]
look: the popup, as `Tree`
g1 * page | the draft has no error, and is not too long for the tree; else the row is added when that is mended, after a mend in `Code` with the next click on `Tree`, as long as the popup stays open | - | text filter_popup.has_error; filter_popup.too_long | fn filtertree#Tree.changed; filterpopup#openFrame
fx: the popup opens with a new row for this field and the caret in its value; a row of this field that has no value yet is used; nothing is applied

### A-14 none "Filters"
actor: person
api: view.open; tally.open
perm: any
who: any tab
screen: a value below "Top values", or a filter below "Filters", in the card of a field in the sidebar; a click, or a click with Shift
fn: sidebar#fieldCard; sidebar#content; sidebar#conditionsOf; session#Session.useCondition
read: profile.get [top, numbers, format, suggestions]
look: the card
fx: the filter is applied at once; it takes the place of the one before, and with Shift it is joined to it with `and`

### A-15 none "Stop"
actor: person
perm: any
who: any tab
screen: the button in the status bar
fn: statusbar#mountStatusBar; session#Session.stopCount; session::filter::stop_counts; windows#Windows.stopSearching
look: "Counting stopped at {share:percent0}", and below the records "Search stopped" or "Search stopped · {count:record} checked"
g1 * page | with one file in view: its count runs, or a search for further records | ViewCount.done | text - | fn statusbar#mountStatusBar
g2 * page | with several files in view: a search for further records runs | - | text - | fn statusbar#mountStatusBar
ev: view.count
fx: the records that were found stay; the counts for the list of files go on

### A-16 none "Continue"
actor: person
api: view.window
perm: any
who: any tab
screen: the button below the records, or in their place, after `Stop`
fn: dataview#mountDataView; windows#Windows.searchOn
look: "Searching… {count:record} checked"
fx: the search for records goes on, as it does when somebody scrolls on; the count stays stopped until the search or the filter is applied again, or the list is shown again

### A-17 none "Show all records"
actor: person
api: view.open
perm: any
who: any tab
screen: the button below "No record matches in {file:data}" or "No record matches in these {files:number} files"
fn: dataview#mountDataView; session#Session.setSearch; session#Session.setFilter
look: the message in the place of the records
g1 * page | there are records, and none of them is listed | ViewCount.matched | text - | fn dataview#mountDataView
fx: the search with its field and the filter are gone

### A-18 none "Look in all files, {count:number} match"
actor: person
api: view.open
perm: any
who: any tab
screen: the button beside `Show all records`
fn: dataview#mountDataView; chosen#viewAll; session#Session.choose; tallies#Tallies.all
look: the message in the place of the records
g1 * page | what is in view is no list inside of a file, and an open file is not in view | - | text - | fn dataview#mountDataView; chosen#allInView
g2 * page | records that match were counted in the other files | FileCount.matched | text - | fn tallies#Tallies.all
fx: all open files are in view, with the same search and filter, and the focus goes to the records (files)

### A-19 none "Show in context"
actor: person
api: view.open
perm: any
who: any tab
screen: the menu `More` of a line, only while something narrows the list; behind it stands "clears the search", "clears the filter" or "clears the search and the filter"
fn: rowactions#mountRowActions; session#Session.showInContext
look: the record, which is marked for a moment
g1 * page | the page is connected to bigjson; else nothing happens | - | text - | fn session#Session.#open
fx: the search with its field and the filter are gone, and the record stays where it is on the screen, among all records

### A-20 none "Try again"
actor: person
api: view.open
perm: any
who: any tab
screen: the button below "Something went wrong while filtering", in the place of the records of one file; with several files in view in the row of a file that cannot be shown
fn: dataview#mountDataView; session#Session.tryAgain; joined#Joined.retry
look: the message in the place of the records, or the row
fx: the records are opened again with the same search and filter, in each file in view that has failed, whose count was stopped or has failed, or that is another file now; in the others only the records that could not be read are asked for again

### A-21 none
actor: system
when: a search or a filter is applied, or the file grows or changes with one
api: view.open
perm: any
who: the tab that has opened the records
fn: session::filter::follow_count; session::filter::tell_counts; session::filter::tell_failure; statusbar#describe
look: the count in the search field and in the status bar, and, with more than 400 matches, the marks at the scrollbar
g1 * changed | the file on the disk is still the one that was opened; else the count stops | - | text files.changed page status_bar.stopped_at | fn session::filter::tell_failure
g2 * read_failed | the file can be read; else the count stops, and the page says why | - | text files.cannot_be_read | fn session::filter::tell_failure; session#Session.#failed
g3 * internal | the count does not fail by a fault of the program | - | text files.fault | fn session::filter::Filter::failure_of; session#Session.#break
ev: view.count; error

### A-22 none
actor: system
when: a search or a filter is applied to the files, another file is opened, or a file grows or changes
api: tally.open; tally.close
perm: any
who: the tab that has the search and the filter
fn: tallies#Tallies.look; session::tally::open; session::tally::run; session::tally::One::count
look: the second line of each row in the list of files
g1 * page | the file is one of the first 500; else its row says "…" and nobody counts it | - | text filter_bar.count_unknown | fn tallies#Tallies.look
g2 * filter | there is room for the filter; else each file "cannot be counted" | - | text filters.needs_too_much_memory; filters.no_room page files_in_view.not_counted | fn files::conditions::Limits::check
g3 * page | the file can be read to its end, and is the one that was opened | FileCount.failed | text files_in_view.not_counted | fn session::tally::One::count
ev: tally.counts

### A-23 none
actor: system
when: a list is shown, other files are in view for 200 milliseconds, a file has another sample, or was read again, also by another tab
api: profile.get
perm: any
who: any tab
fn: session#Session.#loadProfile; commonfields#CommonFields.look; session::requests::Context::profile; files::profiles::common::Files::answer_common
read: profile.get [fields, suggestions, sampled, whole, partly]
look: the fields in the sidebar, and "Reading a sample…" until they are there
g1 * read_failed | with several files in view: one of them at least can be read; else the reason stands in the place of the fields and of `Suggested` | - | text files.cannot_be_read | fn files::profiles::common::Files::take_common; commonfields#CommonFields.refused
ev: profile.ready

### A-24 none
actor: command line
api: --filter
perm: any
who: `bigjson export`
fn: export::command::export; session::chain::Chain::of; session::filter::CompiledFilter::new
look: the terminal: "--filter:", the message, and "(line {line:plain}, column {column:plain})" when the place is known
g1 * cli | a text that begins with - is joined to its option, as --filter=TEXT | --filter | text terminal.joined_to_option | fn cli::explained
g2 * cli | --in, --out, the query and --missing can be read | --in; --out | text exporting.in_name; exporting.out_dash; queries.too_long | fn export::command::names_of; export::command::export; export::command::settings_of
g3 * filter | the text has at most 1 MiB | - | text filters.too_long | fn prefs::check_length
g4 * filter | the filter needs at most 1 GiB of memory, as guessed from its text | - | text filters.needs_too_much_memory | fn files::conditions::Limits::check
g5 * filter | each word, text and sign of it can be read; of all that g5 and g6 ask, the first mistake in the text is told, also when one of g7 stands before it | FilterError.start | text filters.missing_quote; filters.missing_slash; filters.bad_escape; filters.unexpected; filters.not_a_date_or_number; filters.hyphen_in_name | fn core::cond::lexer::tokens; core::cond::lexer::Mistake::first; export::command::placed
g6 * regex | it has at most 100 regular expressions, and each can be used | - | text filters.too_many_patterns; filters.pattern_too_large; filters.pattern_not_valid; filters.flag_not_supported; filters.look_around; filters.back_references | fn core::cond::lexer::tokens; core::cond::pattern::Pattern::new
g7 * filter | words and signs stand as in a filter: the first mistake is told, with its line and column | FilterError.start | text filters.expected_field_or_value; filters.expected_field_name; filters.expected_position; filters.expected_value_after; filters.expected_value_in_list; filters.expected_list; filters.expected_kind_after; filters.expected_and_or_before; filters.expected_and_or_before_quoted; filters.missing; filters.unmatched_parenthesis; filters.nested_too_deeply; filters.not_a_real_date; filters.unknown_operator; filters.unknown_operator_meant; filters.unknown_type; filters.unknown_type_meant; filters.unknown_function; filters.unknown_function_meant; filters.unknown_field; filters.function_signature; filters.needs_field_name; filters.needs_text_not_pattern; filters.matches_needs_pattern; filters.only_in_items | fn core::cond::chain::parsed; core::cond::parser::parse; export::command::placed
fx: a refused filter ends the program with the code 2, before the file is opened; the records that match are written (exports)

### A-25 none "Search in {field:data}"
actor: person
api: view.open; tally.open
perm: any
who: any tab
screen: the first button at the right of a line; `Search` on the line of a whole record of a list
fn: rowactions#mountRowActions; searchfield#fieldOf; searchbar#focusSearch; session#Session.setSearch
look: the field of the search, before its text
g1 * page | the record is not deleted | ViewRecord.state | text - | fn rowactions#mountRowActions
g2 * filter | the path is one of the filter language; else the search of before stays applied, and the reason is said once | StageFilter.in | text filters.expected_field_path | fn core::cond::columns::field_path; session#Session.#searchRefused; session#Session.#tellSearch
fx: the field is the one that the button names, also when the record in the row is another one by now; the caret is in the search, and a text that stands there is selected and looked for in this field at once; without a text nothing is applied; `Search` takes the field away

### A-26 none "Search everywhere"
actor: person
api: view.open; tally.open
perm: any
who: any tab
screen: the cross behind the field of the search; or Esc or Backspace in the empty search, but no Backspace that is held down
fn: searchbar#mountSearchBar; session#Session.setSearch
look: the field of the search
fx: a text that stands there is looked for in the whole record at once, and the caret stays in the search

## rules
R-1 | without a field (with one: R-54) the search looks in the whole record as it is written, names and signs included, in any letter case; also in the same text with the escapes of JSON read, so that é is found where the file has its escape | fn core::cond::chain::compile_chain; marks#Search.placesIn | at A-1
R-2 | blanks alone are no search; beside other letters every blank counts | fn session::chain::Chain::of; wanted#specOf | at A-1
R-3 | a key in the search field is applied 300 milliseconds after the last one; Enter applies at once and goes to the records; Esc empties the field, and in an empty one takes the field of the search away, and without one goes to the records | fn session#Session.setSearch; session#Session.#pause; searchbar#mountSearchBar | at A-1; A-2
R-4 | a search that cannot be keeps the records of the search before, and stays in the field; it is not asked again in this file until the text or its field is another one, but in the next file that is shown; of a refused field the page says the reason of the server | fn scope#InScope.canSearch; scope#InScope.nextSearch; session#Session.#searchRefused | at A-1; A-5
R-5 | the count stands in the search field only when it is that of what was typed and applied; else nothing stands there: "{count:number} so far" while it is counted, "{count:number} match · {share:percent}" at the end, nothing when it was stopped; with several files in view `Stop` does not end this count | fn searchbar#countOf | at A-1; A-5; A-15; A-21
R-6 | search and filter are marked in the records: the search also in names and signs, but with a field only inside its value; the filter in values and in the text of broken records; at most 1,000 places in a line | fn marks#Marks.put; marks#Marks.putName; marks#Marks.foundIn; searchfield#Field.has | at A-1; A-5
R-7 | the regular expressions of a filter are not marked in a text of more than 4 KiB; when they take more than 200 milliseconds for one text, none of them is marked any more, and the status bar says "Some matches are not marked" | fn marks#Marks.look; marks#isGivenUp; statusbar#mountStatusBar | at A-5
R-8 | a closed record that is cut before the first place of the search shows that place at the right of its row: the path and the value around it; a name that was found shows its path alone, and a broken record the text around the place; the key of a member comes before its value, and shows itself when it is cut | fn render#renderLine; render#showFound; render#foundNote; render#keyNote; found#foundAt | at A-1
R-9 | the place at the right has at most 9 letters before the mark, or `…` and 8, and `…` at its end where something was left out; an open record has none, nor has a wrapped one that shows the mark | fn found#around; render#closedOf; render#renderLine | at A-1
R-10 | one search and one filter hold for all open files, lists and objects, also for those that are not in view and those that are opened later; each list inside of a file has its own | fn files#TabPlace.constructor; session#Session.#leaveOld; session#Session.#takeOver | at A-1; A-5; A-6; A-22
R-11 | over the members of an object the field of the search says "Search the keys and values", in its place and for a screen reader, with several files in view only when each of them is one object; the search and the filter there test each member; the search finds it by its value or by its key, in which the quotes are not looked at and what was found is marked too | fn core::cond::eval::Place::sees_key; marks#Search.placesInKey; searchbar#mountSearchBar; session#Session.showsKeys; files#isObject; files#TabPlace.constructor; render#renderLine | at A-1; A-5
R-12 | the draft of the popup begins with the applied filter and stays when the popup is closed, one for the files and one for each list inside of a file | fn session#Session.draftOf; files#TabPlace.constructor | at A-3; A-4
R-13 | when another filter is applied elsewhere, a draft that was the applied filter becomes the new one; any other draft stays, and the line below the bar says "Changes not applied" while the popup is closed | fn session#Session.#followFilter; searchbar#mountSearchBar | at A-3; A-12; A-14
R-14 | the popup is closed by its button, the cross, Esc, or a press outside of it, but not by one on the list of files; a filter that is on its way is called back then, and the one of before stays | fn filterpopup#openFrame; session#Session.callBackFilter; searchbar#mountSearchBar | at A-3; A-5
R-15 | the popup closes when what is shown has another filter: a list inside of a file, or the file again | fn filterpopup#openFrame | at A-3
R-16 | Ctrl or Cmd with Z takes back steps of the draft, at most 200, also over the change between `Tree` and `Code`; with Shift, or with Y, forth again | fn filterdraft#FilterDraft.undo; filterpopup#openFrame | at A-4
R-17 | `Code` lays the text out when it is opened and with `Tidy up`: one test in each line; nothing moves in a text with an error or with more than 20,000 characters; the longer one has no colors either | fn filterdraft#FilterDraft.layOut; filtertext#laidOut; codefield#codeField | at A-4
R-18 | Enter in `Code` begins a new line; with an open list it takes the chosen entry | fn codefield#codeField | at A-4; A-5
R-19 | `Tree` draws 6 levels; what lies deeper, and what is no test of one field, is a row of code with the badge `Code` | fn filtertree#shapeOf; core::cond::form::form | at A-4
R-20 | without a tree the popup says "The tree can show the filter once its text has no error" or, above 500 parts, "This filter is too long for the tree", with `Go to the code`; one that is only too long can be applied from both | fn filtertree#Tree.changed; core::cond::form::form | at A-4; A-5
R-21 | a row without a field or without a value is no part of the filter yet: `Code` does not show it, and `Apply` in `Tree` waits for it; one with neither is left out, and nothing waits | fn filtertext#writtenOf; filterpopup#openFrame | at A-4; A-5
R-22 | a value in `Tree` without quotes is read as a number, a date, true, false or null when it looks like one; in a field in which the sample has seen texts alone, only as a date or null; else it is a text, and quotes make it one | fn filtervalue#rightOf | at A-4
R-23 | a mistake at the end of the text is told 800 milliseconds after the last key, or at once when the box is left or `Apply` is wanted; as long as the list of completions is open it waits | fn filterpopup#openFrame | at A-4; A-5
R-24 | the same filter in another layout is the same filter: `Apply` closes the popup, and the history gets no second entry | fn filterpopup#openFrame; session#Session.setFilter | at A-5
R-25 | a refused filter leaves the records and the applied filter as they are; the popup says why, once, and stays open; without the popup the page says it, and the text stays as the draft when no other one stands there | fn session#Session.#openFailed; searchbar#mountSearchBar; filterpopup#openFrame | at A-5; A-12; A-14
R-26 | a filter of `Filter by this` or of the card of a field is asked as in A-5, from the connection on; what is wrong stands in a message of the page | fn session#Session.useCondition; session#Session.setFilter | at A-12; A-14
R-27 | the memory of a filter is guessed from its text; what is guessed below 16 MiB has to fit in 1 GiB beside other small ones only, and two of them are allowed in each tab whatever the others take; the filter that is replaced does not count | fn files::conditions::Limits::check; files::guess::filter_bytes | at A-1; A-5; A-22
R-28 | `Clear` in the popup empties the draft and applies nothing: `Apply` of an empty draft removes the filter, and the search stays | fn filterpopup#openFrame | at A-4; A-5
R-29 | `Suggested` has the groups "Values", "Missing fields", "Type outliers", "Format outliers", "Numbers", "Nulls and empties", "Broken records" and "Large records", at most 1,000 filters together; without any "No suggestions for these records" | fn filterlists#byGroup; core::profile::suggest::Suggestions::finish | at A-8
R-30 | a field inside of a list, and one with a path of more than 200 characters, gets no suggestion; values are suggested for a field with 2 to 12 different ones, the 4 rarest, without null, empty texts and those of more than 60 characters | fn core::profile::suggest::Suggestions::field; core::profile::suggest::Suggestions::values | at A-8
R-31 | beside a suggestion stands the share of the records that it matches, or their number below 0.1 %, with `≈` unless the sample holds every record; a filter on an estimated p95 has it always | fn filterlists#shareWriter | at A-8; A-14
R-32 | `Recent` shows the applied filter first, then those with a star, then the newest; for stars and `Clear history` see storage:A-11 and storage:A-12 | fn filterlists#recentEntries | at A-9
R-33 | the `Syntax` tab has a search, buttons for its 8 groups, and a card for each operator with a usage, and mostly with records that match and that do not; the card shows after 120 milliseconds of rest, with the focus of a key, or with a touch | fn filterhelp#filterHelp | at A-11
R-34 | while nothing can be added, a note above the lists says why and their entries are off; in `Recent` the note comes after a click with Shift | fn filterlists#filterLists; filterhelp#filterHelp; filterhelp#blocked | at A-8; A-9; A-10; A-11
R-35 | a filter that is added to a draft with `or` or `not` at its top stands beside it in a level of its own, so that its meaning stays | fn filterdraft#FilterDraft.add; filtertree#Tree.changed; conditions#combine | at A-8; A-9; A-10; A-11; A-12; A-13; A-14
R-36 | `Filter by this` offers tests for the value of the line, in a closed record for the picked one: equal, not equal, larger and smaller for a number, `contains` for a text, of a text of more than 60 characters only whether it starts with the first 60; the number of items for a list, for an item whether the list contains it, and whether the field is there; for a whole record the first 8 short fields; for a broken record `$valid == false` | fn conditions#conditionsFor | at A-12
R-37 | the status bar says "Counting… {percent:plain}%", "Counting stopped at {share:percent0}", or the matches with their share and "counted in {elapsed:seconds}", and "{count:record} untested" for records of more than 64 MiB | fn statusbar#describe | at A-15; A-21
R-38 | with several files in view, search field and status bar have the sum of these files, without the time; the share is left out when a file cannot be counted, and the others count | fn tallies#Tallies.sum; statusbar#mountStatusBar; searchbar#countOf | at A-21; A-22
R-39 | the row of a file says "{count:number} match · {size:bytes}", "0 match", "…" while it is counted, or "cannot be counted"; `All files` has the sum of those that can be counted; of a file that is one object the keys are counted | fn filelist#wordsOf; tallies#Tallies.of; tallies#Tallies.all | at A-22
R-40 | the files in view are counted first, from that of the first row on the screen to the last one and then back from it, 8 at a time, and of all files the first 500; a file that cannot be read does not stop the others; the counts of the last 20 searches and filters are kept as long as the files are the same | fn tallies#Tallies.look; session::tally::run | at A-22
R-41 | the fields of the sidebar are of the list on the screen; with several files in view "Fields of {files:number} files", of one sample over the first 500 of them, in which the records of an object are the values of its keys; after another choice the fields of the one before stay until the answer; the card has no line about an index then | fn session#Session.fields; commonfields#CommonFields.look; sidebar#mountFields; sidebar#indexLine | at A-13; A-14; A-23
R-42 | a row of a field has its path, its type or "mix", and the share of the records that have it when that is not all; "Only a part of the fields is listed" when there are more; the box "Find a field" keeps those with this text in their path, or says "No matching field" | fn sidebar#mountFields | at A-13; A-23
R-43 | the card of a field opens when the pointer or the focus has rested on it for 350 milliseconds: the types, minimum, median, p95 and maximum of numbers, the format of texts, up to 6 values and up to 4 filters | fn sidebar#fieldCard; sidebar#content; sidebar#conditionsOf | at A-14
R-44 | of an object with at most 1,000 keys the sidebar lists the keys, without a card, and a click goes to the key (reading) | fn sidebar#mountFields | at A-13
R-45 | a record that was changed so that it does not match any more stays listed with "no longer matches" until the filter is applied again; it is not counted | fn render#renderLine; session#Session.#isShown | at A-5; A-21
R-46 | when the file grows, the new records are tested, and the count goes on | fn session::filter::tell_counts; session::tally::One::look_again | at A-21; A-22
R-47 | the last text alone is answered by `analyze` for each kind of question; an older one ends without an answer, but what it has begun to read is waited for, which takes seconds with many heavy regular expressions | fn session::analyze::until_replaced; server::work::Typed::run | at A-4; A-7
R-48 | `bigjson export` says what is wrong with --in, --out and the query before the filter, and with the filter before the file; it has no search | fn export::command::export | at A-24
R-49 | names of fields and the texts of `==`, `!=`, `in`, `contains`, `startswith` and `endswith` are compared letter for letter, so that "Error" is not "error"; `icontains` and a regular expression with the flag i find any letter case; a text alone, as "error", is looked for in the whole record, letter for letter too | fn core::cond::eval::test_text | at A-5; A-24
R-50 | Tab goes round in the popup and does not leave it | fn filterpopup#openFrame | at A-3
R-51 | when a file was read again and is another one, a list inside of it is looked for by the name of the member of the document that it is or is in, and keeps search, filter and draft; until it is found, its completions, its fields, the check of its draft and its stages wait; without such a name, or when nothing has it, the file itself or the part around it is shown | fn session#Session.ofList; session#Session.#find; session#Session.#found; files#TabFile.putBack | at A-3; A-4; A-7; A-10; A-23
R-52 | when a record is changed, a count that was stopped is put right for the records that were counted, and stays stopped | fn session::filter::tell_count | at A-15; A-21

R-53 | the field of a value is its path in the record; an item stands for its list, and a field inside an item for that field of every item, `items[*].title`; in an object the line of a key stands for that key alone; a single name is shown plain when it is a word, and else in quotes, `"a.b"` | fn searchfield#fieldOf; searchfield#nameOf | at A-25
R-54 | a search in one field looks in the text of its value alone, with the keys inside of it and without its own name; with `[*]` one item has to hold all of the text; of a name that stands twice in an object the last value counts; a broken record matches nothing | fn core::cond::eval::lacks; core::cond::chain::seen; searchfield#Field.partsOf | at A-1; A-25
R-55 | the field belongs to the search: the open files share it, and each list inside of a file has its own; a key that was chosen in an object is, in a file that is a list, the field with that name, for the records, their marks and the counts, and is a key again in an object; its name on the page is the same in both; a session keeps it only beside a text, as it was chosen | fn files#TabPlace.constructor; searchfield#fieldIn; searchfield#nameOf; savestate#ofScope; saved_sessions::content::search_in_with_room | at A-25; A-26
R-56 | a search or a filter that another file shows, and that the server refuses for this one, stays applied in all files; this file shows the reason in the place of its records, but keeps the rows that it has when they are of this search and filter, or while its record editor is open | fn session#Session.#openFailed; session#Session.#searchRefused; scope#InScope.isShownElsewhere | at A-1; A-5; A-17

## effects
E-1 | a filter is applied | it goes first into the history, of the open session or else of the user; when that has no room, the filter is applied all the same (storage) | fn session#Session.#remember | at A-5; A-12; A-14
E-2 | a search or a filter is applied | with one file in view `Export…` and `Bulk edit` in the menu `More` take the records that are left; with several both are off, with "show one file first" (exports, editing) | fn viewmenu#buildMenu | at A-1; A-5
E-3 | a search or a filter is applied while a session is open | the session keeps both, the search with its field, for all files together, and for each list inside of a file; a draft is not kept (sessions) | fn savestate#viewOf | at A-1; A-5; A-6
E-4 | a count took more than 1 second, and the filter reads fields that could have an index | the status bar offers "Index {field}" or "Index {count:number} fields" (indexes) | fn statusbar#mountStatusBar | at A-21
E-5 | indexes have answered at least half of the count of one file | "· index" stands behind the count (indexes) | fn statusbar#mountStatusBar | at A-21
E-6 | the file on the disk is another one | a running count stops, and the list of files says "cannot be counted" for the file, at once when it was being counted, else with the next search or filter (file-changes) | fn session::filter::tell_failure; session::tally::One::count | at A-21; A-22
E-7 | the connection is lost | search and filter stay in the page, and the records are opened with them when it is back (server) | fn session#Session.#connectionChanged | at A-1; A-5

## fields
View.highlights | list of Highlight | what is marked in the records
View.unindexed | list of strings | fields that the filter reads and that could have an index
StageFilter.search | boolean | the text is the search, and no filter
StageFilter.in | SearchIn | the one field in which the search looks, as `path` of the filter language or, in an object, as `key`; without it the whole record
StageFilter.text | string | the search, or a filter
ViewCount.matched | number | records that match so far
ViewCount.checked | number | records that were tested
ViewCount.share | number | the part of the list that was tested
ViewCount.done | boolean | every record was tested
ViewCount.cancelled | boolean | it was stopped, or has failed
ViewCount.skipped | number | records that are too large to be tested
ViewCount.elapsed | number | milliseconds
ViewCount.fromIndex | number or nothing | the part that indexes have answered
ViewCount.ticks | list | where the matches lie, for the scrollbar
FileCount.matched | number | records of this file that match
FileCount.bytes | number | the size of these records
FileCount.failed | boolean | the file cannot be counted
FilterError.start | number | where the mistake begins in the text
FilterError.message | string | what is wrong
Completion.label | string | what the list shows
Completion.insert | string | what is written
Suggestion.text | string | the filter
Suggestion.share | number | the part of the sample that it matches
Field.presence | number | the part of the records that have the field
Field.top | list | its most frequent values
ProfileGetAnswer.whole | boolean | the sample holds every record
ProfileGetAnswer.partly | boolean | not every field is listed

## events
view.count | "Counting… {percent:plain}%" | while the records of a view are counted, at the end, and when that is stopped
tally.counts | "{count:number} match · {size:bytes}" | while the files are counted, and when one of them has changed
profile.ready | nothing | there is another sample of a list: the page asks for it
error | "Something went wrong while filtering" | the count of a view has ended with a fault
error | "The file cannot be read: {reason:system}" | the count of a view has ended, since the file cannot be read
