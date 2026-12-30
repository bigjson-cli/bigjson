# Language package l6a: the new words, before and after

For the owner. Every text of the product keeps to the dictionary (`crates/bigjson-text/words.toml`) and the style guide now. This file has each message that changed: 253 messages. 238 have new words, and 18 have a new kind. A kind says where a text stands (a button, a part behind `·`), and so whether it begins with a capital letter. `␣` is a blank at the edge of a text, `<br>` parts the form for one from the form for more.

## The words that changed most

| Before | Now | Why |
|---|---|---|
| fold, unfold | collapse, expand | Decided by the owner on 2026-12-30: `Collapse all`, `Expand levels`. The entry of the dictionary and its rule are turned round |
| piped in, the pipe, standard input | piped data | "Standard input" stays in the terminal alone |
| take out | remove | |
| go on, search on | continue | |
| element, member | item, key | |
| condition, pattern | filter, regular expression | |
| broken lines, broken ones | broken records | |
| could not | cannot | |
| on disk | on the disk | It was said in both ways |
| "Wrote 3 records." | "Exported 3 records" | One word for an export, on the page and in the terminal |

A sentence that stands alone has no full stop any more, and a status that stands alone begins with a capital letter.

## Where this differs from the 40 examples of the research

| Id | The research | Here | Why |
|---|---|---|---|
| `records.search_on` | Continue the search | Continue | The long button was cut on a phone |
| `filters.nested_too_deeply` | This filter has too many levels of ( ) | This filter has too many levels | It also comes for many `not` without a bracket |
| `status_bar.too_large` | {count} untested | {count:record} untested | It says what is counted |
| `terminal.help_clear_cache` | Clear the index cache first (section 5) | … , and delete the copies of dropped files | The option deletes them too |
| `files.too_large` | This record has {size}. The limit is {limit}. | This is too large: {size}. The limit is {limit}. | It is also said of a value that somebody types, and then it is no record |
| `files.bad_id` | This record is no longer there | not changed | The sentence loses its place `{place}`, so code changes: l6b |
| `banners.changed`, `banners.deleted` | begin with the name of the file | "This file …" | They need a new place `{name}`: l6b |
| `export_dialog.replace_title` | Replace {name}? | Replace the file? | The same |
| `count.stop` | `Stop` beside a count that runs | not changed: `Cancel` | The page takes `common.cancel` there: l6b |
| `layout.collapse_all`, `layout.expand_all` | Fold all, Unfold all | not changed | The owner's decision of 2026-12-30 |

## The authors' own words of phases 3 and 5

| Id | Holds? |
|---|---|
| `editing.draft_lost`, `editing.stop_save_and_switch` | yes |
| `editing.records_not_open` | yes; `records.not_open` says the same words now |
| `editing.still_counting` | yes. It is also the text of a button that waits, so it stays short |
| `saving.still_growing`, `saving.has_names`, `saving.only_read`, `saving.not_writable`, `saving.closed_folder`, `saving.not_regular`, `saving.own_name`, `saving.target_is_open` | yes |
| `saving.never_tried` | changed: it told about our tests and not about the file |
| `records.unfold_fully`, `help_dialog.unfold_record` | changed: expand |
| `help_dialog.next_value`, `add_with_and`, `apply_value`, `leave_value`, `apply_record`, `leave_record` | yes |
| `reader`, 15 messages | nine hold; the six with folded and unfolded say collapsed and expanded |
| `pending.switch_with_changes`, `pending.switch_while_saving` | changed: both titles ask now, with the words of their buttons |

## `old.txt` is empty

`copies.stdin_name`, the name `stdin` that piped data has in the list of files, stays. The dictionary has the name as a term of its own now, and the rule `pipe` passes over the area `copies`.

## Decided after the review

| What | Decided |
|---|---|
| The plain word `could` | taken out. `p` was gone already |
| "Toggle sidebar" | waits for the simple view |
| "Type outliers", "Format outliers" | stay for now |
| `files.too_large`, and `quitting.piped_in_no_session` behind another thing | l6b: see the notes for later packages |

## All changed messages

### banners

| Id | Before | After | Kind |
|---|---|---|---|
| `changed` | `This file changed on disk.` | `This file changed on the disk. Reload it to see the new content.` | warning |
| `records_added_unknown` | `Records were added.` | `Records were added` | notification |
| `records_added` | `{count:record} was added.`<br>`{count:record} were added.` | `{count:record} was added`<br>`{count:record} were added` | notification |
| `stopped` | `bigjson stopped.` | `bigjson has stopped` | error |
| `start_with_session` | `Start it again with this session.` | `Start it again with this session` | hint |
| `object_empty` | `This object has no members.` | `This object has no keys` | empty |
| `file_empty` | `This file has no records.` | `This file has no records` | empty |
| `list_empty` | `This list is empty.` | `This list is empty` | empty |

### common

| Id | Before | After | Kind |
|---|---|---|---|
| `connection_lost` | `The connection to bigjson was lost.` | `The connection to bigjson was lost` | error |
| `request_stopped` | `The request was stopped.` | `The request was stopped` | error |

### copies

| Id | Before | After | Kind |
|---|---|---|---|
| `copy_failed` | `The file could not be copied: {error:system}` | `The file cannot be copied: {error:system}` | error |
| `stdin_name` | `stdin` | no change | label → part |
| `stdin_not_stored` | `Standard input cannot be stored: {error:system}` | `The piped data cannot be copied: {error:system}` | error |
| `no_space_for_stdin` | `There is not enough space to store standard input` | `There is not enough space to copy the piped data` | error |
| `stdin_unreadable` | `Standard input cannot be read: {error:system}` | `The piped data cannot be read: {error:system}` | error |
| `stdin_read_no_further` | `Standard input cannot be read any further: {error:system}. What came until then stays open.` | `The piped data cannot be read any further: {error:system}. What came until then stays open.` | error |
| `no_space_for_rest` | `There is not enough space for the rest of standard input. What came until then stays open.` | `There is not enough space for the rest of the piped data. What came until then stays open.` | error |
| `rest_not_stored` | `The rest of standard input cannot be stored: {error:system}. What came until then stays open.` | `The rest of the piped data cannot be copied: {error:system}. What came until then stays open.` | error |

### demo

| Id | Before | After | Kind |
|---|---|---|---|
| `no_copies` | `The demo server keeps no copies.` | `The demo server keeps no copies` | error |
| `reads_only_as` | `` The demo server reads `{name}` only as {kind}. `` | `The demo server reads {name} only as {kind}` | error |
| `failed_on` | `` The demo server failed on `{op}`: {error:system} `` | `The demo server failed on {op}: {error:system}` | error |

### dropping

| Id | Before | After | Kind |
|---|---|---|---|
| `refused` | `bigjson refused the copy (status {status:plain}).` | `bigjson refused the copy (status {status:plain})` | error |
| `copy_stopped` | `The copy was stopped.` | `The copy was stopped` | error |
| `connection_lost` | `The connection to bigjson was lost during the copy.` | `The connection to bigjson was lost during the copy` | error |
| `locating` | `Locating {name} on disk…` | `Locating {name} on the disk…` | status |
| `not_found` | `Could not find this file. Browsers do not reveal where a dropped file lives.` | `This file cannot be found. Browsers do not reveal where a dropped file lives.` | error |
| `copy_note` | `Changes go to the copy, not to your file.` | `Changes go to the copy, not to your file` | hint |
| `several_fit` | `Several files fit. Choose one:` | `Several files fit. Which one is it?` | question |

### export_dialog

| Id | Before | After | Kind |
|---|---|---|---|
| `some_fields_note` | `␣A field that only few records have can be missing.` | `␣They come from a sample. A field that only few records have can be missing.` | hint |
| `queries_empty` | `Queries you use appear here.` | `Queries you use appear here` | empty |
| `so_far` | `␣so far` | no change | status → part |
| `no_space_download` | `There is not enough space for the download.` | `There is not enough space for the download` | error |
| `not_written` | `The download cannot be written.` | `The download cannot be written` | error |
| `replace_title` | `Replace the file` | `Replace the file?` | title → question |

### exporting

| Id | Before | After | Kind |
|---|---|---|---|
| `file_name` | `download` | no change | label → part |
| `stopped_complete` | `Stopped, but the new file is complete.` | `Stopped, but the new file is complete` | status |
| `stopped_unsaid` | `Stopped.` | `Stopped` | status |
| `wrote` | `Wrote {count:record}.` | `Exported {count:record}` | notification |
| `wrote_left_out` | `Wrote {count:record}. Left out {left:text}.` | `Exported {count:record}. Left out {left:text}.` | notification |
| `wrote_left_out_both` | `Wrote {count:record}. Left out {broken:text} and {large:text}.` | `Exported {count:record}. Left out {broken:text} and {large:text}.` | notification |
| `left_broken` | `{count:number} broken one`<br>`{count:number} broken ones` | `{count:number} broken record`<br>`{count:number} broken records` | part |
| `left_large` | `{count:number} that is too large or took too much work`<br>`{count:number} that are too large or took too much work` | `{count:record} that is too large or took too much work`<br>`{count:record} that are too large or took too much work` | part |
| `left_large_from` | `{count:number} that is too large or took too much work: it is record {first:number}`<br>`{count:number} that are too large or took too much work: the first is record {first:number}` | `{count:record} that is too large or took too much work: it is record {first:number}`<br>`{count:record} that are too large or took too much work: the first is record {first:number}` | part |
| `out_dash` | `--out: the export goes to standard output without --out. A file of this name is given as ./-` | `--out does not take -. Leave out --out to write to standard output, or give ./- for a file with the name -.` | error |
| `out_nameless` | `{name} leads to a file that has no name any more, so it cannot be replaced.` | `{name} leads to a file that has no name any more, so it cannot be replaced` | error |
| `out_not_regular` | `{name} is not a regular file, so it cannot be replaced.` | `{name} is not a regular file, so it cannot be replaced` | error |

### files

| Id | Before | After | Kind |
|---|---|---|---|
| `no_permission` | `You may not read {path}` | `You are not allowed to read {path}` | error |
| `too_large` | `This has {bytes:plain} bytes. The limit is {limit:plain} bytes.` | `This is too large: {bytes:bytes}. The limit is {limit:bytes}.` | error |
| `stopped` | `This was cancelled` | `The request was stopped` | error |
| `setting_not_stored` | `The setting could not be stored: {reason:text}` | `The setting cannot be saved: {reason:text}` | error |
| `folder_silent` | `The folder does not answer. The drive may be disconnected.` | `The folder does not answer. Is its disk still connected?` | error |

### filter_bar

| Id | Before | After | Kind |
|---|---|---|---|
| `placeholder` | `Filter records, e.g. level == "error" and latency_ms > 500` | `Filter records, such as level == "error" and latency_ms > 500` | placeholder |
| `applying` | `applying…` | `Applying…` | status |
| `star` | `Star` | `Add star` | reader |
| `history_empty` | `Filters you use appear here.` | `Filters you use appear here` | empty |
| `click_to_use` | `Click to use, Shift-click to add with "and"` | `Click to use it. Shift click to add it with "and".` | hint |
| `matches` | `{count:number} match · {share:percent2}` | `{count:match} · {share:percent2}` | status |
| `any_element` | `any element` | `any item` | help |
| `one_element_both` | `one element, both` | `one item, both` | help |
| `how_many_elements` | `how many elements` | `how many items` | help |
| `broken_lines` | `broken lines` | `broken records` | help |
| `name_in_object` | `the name, in an object` | `the key, in an object` | help |
| `not_applied_lost` | `The filter was not applied: the connection to bigjson was lost.` | `The filter was not applied: the connection to bigjson was lost` | error |
| `not_removed_lost` | `The filter was not removed: the connection to bigjson was lost.` | `The filter was not removed: the connection to bigjson was lost` | error |

### filters

| Id | Before | After | Kind |
|---|---|---|---|
| `not_a_date_or_number` | `"{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract` | `"{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract.` | error |
| `nested_too_deeply` | `This condition is nested too deeply` | `This filter has too many levels` | error |
| `unknown_operator` | `Unknown operator "{source}".` | `Unknown operator "{source}"` | error |
| `needs_text_not_pattern` | `"{name}" needs text, use "matches" for a pattern` | `"{name}" needs a text. Use "matches" for a regular expression.` | error |
| `matches_needs_pattern` | `"matches" needs a pattern such as /time ?out/i` | `"matches" needs a regular expression such as /time ?out/i` | error |
| `unknown_type` | `Unknown type "{name}".` | `Unknown type "{name}"` | error |
| `unknown_field` | `Unknown field "{source}". Use {known}` | `Unknown field "{source}". Use {known}.` | error |
| `unknown_function` | `Unknown function "{source}".` | `Unknown function "{source}"` | error |
| `flag_not_supported` | `The flag "{flag}" is not supported. Use i, m, s or x` | `The flag "{flag}" is not supported. Use i, m, s or x.` | error |
| `some_element` | `some element passes` | `some item passes` | part |
| `every_element` | `every element passes` | `every item passes` | part |
| `how_many_elements` | `how many elements pass` | `how many items pass` | part |
| `false_for_broken` | `false for broken lines` | `false for broken records` | part |
| `member_name` | `name of the member` | `the key, in an object` | part |

### help_dialog

| Id | Before | After | Kind |
|---|---|---|---|
| `unfold_record` | `Unfold a record fully` | `Expand a record fully` | help |
| `group_fold` | `Fold` | `Collapse and expand` | title |
| `tree_of_stages` | `The tree of stages` | `All stages` | help |
| `unfold_fold` | `Unfold, fold` | `Expand, collapse` | help |
| `indexes` | `Indexes of the container on screen` | `Indexes of the list on screen` | help |
| `add_condition_with_and` | `Add a condition with "and"` | `Add a filter with "and"` | help |

### index_panel

| Id | Before | After | Kind |
|---|---|---|---|
| `not_built` | `The index could not be built.` | `The index was not built` | error |
| `unknown` | `Nothing is known about the indexes yet.` | `Nothing is known about the indexes yet` | empty |
| `list_is_indexed` | `{list} is indexed: {field} is a part of it.` | `{list} is indexed: {field} is a part of it` | hint |
| `go_on` | `Go on` | `Continue` | action |

### indexes

| Id | Before | After | Kind |
|---|---|---|---|
| `not_in_a_session` | `Indexes are kept in a session.` | `Indexes are kept in a session` | error |
| `file_is_small` | `This file is small: filters on it are fast without an index.` | `This file is small: filters on it are fast without an index` | error |
| `file_not_in_session` | `This file is not in the session, so its indexes have no place there.` | `This file is not in the session, so its indexes have no place there` | error |
| `not_a_field` | `` `{field}` cannot be indexed as a field `` | `{field} cannot be indexed as a field` | error |
| `too_large_for_file` | `` An index on `{field}` would take more than half as much space as the file `` | `An index on {field} would take more than half as much space as the file` | error |

### launcher

| Id | Before | After | Kind |
|---|---|---|---|
| `no_program` | `bigjson: there is no program for this system ({system}).` | `bigjson: there is no program for this system ({system})` | error |
| `supported` | `Supported: {systems}.` | `Supported: {systems}` | error |
| `install_again` | `If yours is one of them, install again without --omit=optional.` | `If yours is one of them, install again without --omit=optional` | error |
| `report_it` | `If it is not, please report it at {link}` | `If it is not, report it at {link}` | error |

### layout

| Id | Before | After | Kind |
|---|---|---|---|
| `depth` | `How deep records open` | `Expand levels` | reader |
| `colours` | `Colours` | `Colors` | action |
| `or_run` | `or run:` | `Or run:` | empty |

### paths

| Id | Before | After | Kind |
|---|---|---|---|
| `not_a_list` | `Standard input is not a list of paths: {reason:system}` | `The piped data is not a list of paths: {reason:system}` | error |
| `bad_entry` | `entry {number:plain} must be a path, or an object with "path" and, if wanted, "as": "json" or "jsonl"` | `item {number:plain} must be a path, or an object with "path" and, if wanted, "as": "json" or "jsonl"` | reason |

### pending

| Id | Before | After | Kind |
|---|---|---|---|
| `discard_text` | `This discards {count:change} to {file:apart}. The file on disk stays as it is.` | `This discards {count:change} to {file:apart}. The file on the disk stays as it is.` | warning |
| `lost_but_not_the_file` | `It has {count:change}. It will be lost. The file on disk stays as it is.`<br>`It has {count:change}. They will be lost. The file on disk stays as it is.` | `It has {count:change}. It will be lost. The file on the disk stays as it is.`<br>`It has {count:change}. They will be lost. The file on the disk stays as it is.` | warning |
| `files_stay` | `The files on disk stay as they are` | `The files on the disk stay as they are` | hint |
| `switch_with_changes` | `There are pending changes` | `Discard the changes and switch?` | title → question |
| `switch_while_saving` | `A file is being saved` | `Stop the save and switch?` | title → question |
| `cannot_be_applied` | `This file changed on disk. Its pending changes cannot be applied to it.` | `This file changed on the disk. Its pending changes cannot be applied to it.` | warning |

### queries

| Id | Before | After | Kind |
|---|---|---|---|
| `table_needs_object` | `A table needs a query that ends in {{…}} with fixed names.` | `A table needs a query that ends in {{…}} with fixed names` | error |
| `text_ends_with_line` | `A text in quotes ends with its line. Write \n, or use backquotes` | `A text in quotes ends with its line. Write \n, or use backquotes.` | error |
| `not_a_number` | `"{run}" is not a number. Write it as JSON does: 1, 0.5, 1e3` | `"{run}" is not a number. Write it as JSON does: 1, 0.5 or 1e3.` | error |
| `nothing_is_set` | `Nothing can be set in a query. Use == to compare` | `Nothing can be set in a query. Use == to compare.` | error |
| `no_step` | `"{name}" is no step. The steps are filter, map and flatMap, and each works on one record by itself` | `"{name}" is no step. The steps are filter, map and flatMap, and each works on one record by itself.` | error |
| `unknown_method` | `Unknown method "{name}".` | `Unknown method "{name}"` | error |
| `fixed_names` | `The names in an object are fixed. Use Object.fromEntries for others` | `The names in an object are fixed. Use Object.fromEntries for others.` | error |
| `dollar_only_at_start` | `"$" stands only at the start. Inside a function use its name, such as r` | `"$" stands only at the start. Inside a function use its name, such as r.` | error |
| `unknown_field` | `Unknown field "{word}". Use {known}` | `Unknown field "{word}". Use {known}.` | error |
| `unknown_name` | `Unknown name "{word}".` | `Unknown name "{word}"` | error |
| `unknown_name_hyphen` | `Unknown name "{word}". Write {value}["{name}"] for a name with a hyphen` | `Unknown name "{word}". Write {value}["{name}"] for a name with a hyphen.` | error |
| `unknown_function` | `Unknown function "{name}".` | `Unknown function "{name}"` | error |
| `unknown_type` | `Unknown type "{name}".` | `Unknown type "{name}"` | error |

### quitting

| Id | Before | After | Kind |
|---|---|---|---|
| `data_still_comes` | `piped data is still coming` | `piped data is still arriving` | part |

### reader

| Id | Before | After | Kind |
|---|---|---|---|
| `folded` | `{name:text}, folded` | `{name:text}, collapsed` | reader |
| `folded_keys` | `{name:text}, folded, {count:key}` | `{name:text}, collapsed, {count:key}` | reader |
| `folded_items` | `{name:text}, folded, {count:item}` | `{name:text}, collapsed, {count:item}` | reader |
| `unfolded` | `{name:text}, unfolded` | `{name:text}, expanded` | reader |
| `unfolded_keys` | `{name:text}, unfolded, {count:key}` | `{name:text}, expanded, {count:key}` | reader |
| `unfolded_items` | `{name:text}, unfolded, {count:item}` | `{name:text}, expanded, {count:item}` | reader |

### records

| Id | Before | After | Kind |
|---|---|---|---|
| `unfold_fully` | `Unfold fully` | `Expand fully` | action |
| `not_open` | `These records are not open.` | `These records are not open` | error |
| `no_file_open` | `No file is open.` | `No file is open` | error |
| `numbered` | `record {number:number}` | `Record {number:number}` | label |
| `unnumbered` | `record` | `Record` | label |
| `about` | `record ≈{number:number}` | `Record ≈{number:number}` | label |
| `part_gone` | `This part of the file is gone.` | `This part of the file is gone` | error |
| `not_read_yet` | `This part is shown as soon as the file has been read so far.` | `This part is shown as soon as the file has been read so far` | notification |
| `only_container` | `Only an array or an object can be opened on its own.` | `You can zoom in only on a list or an object` | error |
| `number_unknown` | `This can be opened as soon as the number of the record is known.` | `You can zoom in as soon as the number of the record is known` | error |
| `search_on` | `Search on` | `Continue` | action |
| `searching_checked` | `searching… {count:number} records checked` | `Searching… {count:record} checked` | status |
| `reading_file` | `reading the file…` | `Reading the file…` | status |
| `searching` | `searching…` | `Searching…` | status |
| `search_stopped` | `search stopped` | `Search stopped` | status |
| `search_stopped_checked` | `search stopped · {count:number} records checked` | `Search stopped · {count:record} checked` | status |
| `scroll_tip` | `record {number} · {share}` | `Record {number} · {share}` | hint |
| `click_value` | `Click on a value in the record to filter by it.` | `Click on a value in the record to filter by it` | empty |

### saving

| Id | Before | After | Kind |
|---|---|---|---|
| `never_tried` | `Saving in place was never tried on Windows. Use Save as.` | `On Windows, bigjson cannot save in place yet. Use Save as.` | error |

### session_dialogs

| Id | Before | After | Kind |
|---|---|---|---|
| `now` | `now` | `Now` | status |
| `pipe_question` | `Data is still coming through the pipe. Save without it?` | `Piped data is still arriving. Save without it?` | question |
| `left` | `Left {name}.` | `You left {name}` | notification |
| `left_saved` | `Left {name}. Everything in it is saved.` | `You left {name}. Everything in it is saved.` | notification |
| `remembers` | `Remembers the open files, their filters and places.` | `Remembers the open files, their filters and places` | hint |
| `indexes_again` | `Indexes are built again when it is opened.` | `Indexes are built again when it is opened` | hint |
| `copies_of_pipe` | `It also deletes {count:plain} copy of data that came through a pipe. There is no other copy.`<br>`It also deletes {count:plain} copies of data that came through a pipe. There is no other copy.` | `It also deletes {count:plain} copy of piped data. There is no other copy.`<br>`It also deletes {count:plain} copies of piped data. There is no other copy.` | warning |
| `copies_maybe_of_pipe` | `It also deletes its copies. For data that came through a pipe there is no other copy.` | `It also deletes its copies. For piped data there is no other copy.` | warning |
| `leave_first` | `leave it first` | `Leave it first` | hint |

### sessions

| Id | Before | After | Kind |
|---|---|---|---|
| `open_elsewhere` | `The session {name} is open in another bigjson.` | `The session {name} is open in another bigjson` | error |
| `page_asks` | `The page asks for each of them.` | `The page asks for each of them` | hint |
| `page_asks_as_another_made_it` | `Somebody else made this session. The page asks for each of them.` | `Somebody else made this session, so the page asks for each of them` | warning |
| `not_opened` | `{count:plain} file was not opened. {who:text}`<br>`{count:plain} files were not opened. {who:text}` | `{count:plain} file was not opened. {who:text}.`<br>`{count:plain} files were not opened. {who:text}.` | warning |
| `list_not_found` | `The list {name} in {file} was not found in time, so its place is not restored.` | `The list {name} in {file} was not found in time, so its place is not restored` | warning |
| `lists_unsure` | `Whether the lists in {file} are still where they were was not found out in time. Their places stay as they are, and the next start looks again.` | `The lists in {file} were not all checked in time. Their places stay as they are, and the next start looks again.` | warning |
| `go_on_and_lose` | `Go on without it, and lose what changed?` | `Continue without it, and lose what changed?` | question |
| `and_unsaved` | `{first}, and the {unsaved}. {question:text}` | no change | question → warning |
| `input_open` | `Standard input is still open. Stop reading it and switch?` | `Piped data is still arriving. Stop reading it and switch?` | question |
| `piped_in_no_session` | `What was piped in is in no session. Delete it and switch?` | `The piped data is in no session. Delete it and switch?` | question |
| `data_still_coming` | `Data is still coming through the pipe. Save without it?` | `Piped data is still arriving. Save without it?` | question |
| `the_session` | `The session` | no change | part → label |
| `path_only_with_move` | `` `path` is there only with `move`, which is for one file `` | `"path" is there only with "move", which is for one file` | reason |

### sidebar

| Id | Before | After | Kind |
|---|---|---|---|
| `indexes_of_file` | `Its indexes ({size:bytes}) are deleted.` | `Its indexes ({size:bytes}) are deleted` | warning |
| `indexes_of_some` | `The indexes of {count:number} of them ({size:bytes}) are deleted.` | `The indexes of {count:number} of them ({size:bytes}) are deleted` | warning |
| `indexes_and_after` | `Its indexes ({size:bytes}) are deleted. {after:text}` | `Its indexes ({size:bytes}) are deleted. {after:text}.` | warning |
| `index_and_after` | `Its index ({size:bytes}) is deleted. {after:text}` | `Its index ({size:bytes}) is deleted. {after:text}.` | warning |
| `count_indexes_and_after` | `Its {count:number} indexes ({size:bytes}) are deleted. {after:text}` | `Its {count:number} indexes ({size:bytes}) are deleted. {after:text}.` | warning |
| `copy_deleted_too` | `The copy is deleted too. The file that you dropped stays as it is.` | `The copy is deleted too, and the file that you dropped stays as it is` | warning |
| `file_stays` | `The file stays as it is.` | `The file stays as it is` | hint |
| `take_out_files` | `Take {count:file} out of the session?` | `Remove {count:file} from the session?` | question |
| `files_stay` | `{sentence:text} The files stay as they are.` | `{sentence:text}. The files stay as they are.` | warning |
| `take_out` | `Take out` | `Remove` | action |
| `take_out_file` | `Take {name} out of the session?` | `Remove {name} from the session?` | question |
| `other_stays` | `The other file stays on the disk as it is.` | `The other file stays on the disk as it is` | hint |
| `others_stay` | `The other files stay on the disk as they are.` | `The other files stay on the disk as they are` | hint |
| `copy_gone` | `The copy of {name} is deleted. What was piped in cannot be opened again.` | `The copy of {name} is deleted. The piped data cannot be opened again.` | warning |
| `stops_and_copy_gone` | `bigjson stops reading standard input. The copy of {name} is deleted. What was piped in cannot be opened again.` | `bigjson stops reading the piped data. The copy of {name} is deleted. The piped data cannot be opened again.` | warning |
| `close_piped` | `Close {count:number} files that were piped in?` | `Close {count:number} files with piped data?` | question |
| `close_piped_and_others` | `Close {count:number} files that were piped in and {others:number} other file?`<br>`Close {count:number} files that were piped in and {others:number} other files?` | `Close {count:number} files with piped data and {others:number} other file?`<br>`Close {count:number} files with piped data and {others:number} other files?` | question |
| `stops_reading` | `bigjson stops reading standard input.` | `bigjson stops reading the piped data` | warning |
| `copies_gone` | `Their copies are deleted. What was piped in cannot be opened again.` | `Their copies are deleted. The piped data cannot be opened again.` | warning |
| `not_opened` | `not opened: somebody else made this session` | `Not opened: somebody else made this session` | status |
| `not_found` | `not found` | `Not found` | status |
| `no_permission` | `may not be read` | `You are not allowed to read it` | status |
| `outside_root` | `outside the folders of --root` | `Outside the folders of --root` | status |
| `take_out_of_session` | `Take out of the session` | `Remove from the session` | action |
| `partly` | `Only a part of the fields is listed.` | `Only a part of the fields is listed` | hint |
| `conditions` | `Conditions` | `Filters` | label |
| `first_entries` | `Only the first {count:plain} entries are shown.` | `Only the first {count:plain} files and folders are shown` | hint |

### stages

| Id | Before | After | Kind |
|---|---|---|---|
| `chain_too_deep` | `A chain has at most {max:plain} stages` | `Stages can be at most {max:plain} deep` | error |
| `too_long_for_one_filter` | `This chain is too long for one filter` | `These stages are too long for one filter` | error |
| `the_rest` | `the rest` | no change | label → part |
| `rest_of` | `the rest of {other}` | no change | label → part |
| `file_changed` | `The stages of this list are gone: the file has changed.` | `The stages of this list are gone: the file has changed` | notification |
| `below_one` | `The stage below it is deleted too.` | `The stage below it is deleted too` | warning |
| `below_many` | `The {count:number} stages below it are deleted too.` | `The {count:number} stages below it are deleted too` | warning |
| `gone_then_file_stays` | `{gone:text} The file stays as it is.` | `{gone:text}. The file stays as it is.` | warning |
| `delete_before` | `Delete␣` | no change | question → title |

### status_bar

| Id | Before | After | Kind |
|---|---|---|---|
| `stopped_at` | `counting stopped at {share:percent0}` | `Counting stopped at {share:percent0}` | status |
| `counting` | `counting… {percent:plain}%` | `Counting… {percent:plain}%` | status |
| `matches` | `{count:number} match` | `{count:match}` | status |
| `counted_in` | `counted in {elapsed:seconds}` | no change | status → part |
| `too_large` | `{count:record} too large to test` | `{count:record} untested` | status |
| `unmarked` | `Matches of the pattern are not marked` | `Some matches are not marked` | status |
| `indexing_percent` | `indexing {percent:plain}%` | no change | status → part |
| `indexed` | `indexed` | no change | status → part |
| `indexing` | `indexing` | no change | status → part |
| `record_at` | `record {number:number} · {share:percent}` | `Record {number:number} · {share:percent}` | status |
| `member_at` | `member {number:number} · {share:percent}` | `Key number {number:number} · {share:percent}` | status |
| `record_about` | `record ≈{number:number} · {share:percent}` | `Record ≈{number:number} · {share:percent}` | status |
| `member_about` | `member ≈{number:number} · {share:percent}` | `Key number ≈{number:number} · {share:percent}` | status |
| `members` | `{count:member}` | `{count:key}` | status |

### storage

| Id | Before | After | Kind |
|---|---|---|---|
| `row_indexes` | `indexes {size}` | `Indexes {size}` | label |
| `row_copies` | `copies {size}` | `Copies {size}` | label |

### suggestions

| Id | Before | After | Kind |
|---|---|---|---|
| `broken_lines` | `Broken lines` | `Broken records` | label |
| `not_listed` | `{count:number} more are not listed.` | `{count:number} more are not listed` | hint |

### terminal

| Id | Before | After | Kind |
|---|---|---|---|
| `nothing_piped` | `Nothing is piped into bigjson. For example: kubectl logs my-pod \| bigjson --from-pipe` | `--from-pipe needs piped data, for example: kubectl logs web \| bigjson --from-pipe` | error |
| `no_token` | `Open the link that bigjson printed in the terminal.` | `Open the link that bigjson printed in the terminal` | error |
| `not_from_page` | `This request does not come from the page of bigjson, so it is refused.` | `This request does not come from the page of bigjson, so it is refused` | error |
| `server_stopped` | `bigjson has stopped.` | `bigjson has stopped` | error |
| `not_possible` | `This is not possible here.` | `This is not possible here` | error |
| `nothing_here` | `There is nothing here.` | `There is nothing here` | error |
| `secret_damaged` | `it is damaged. If you delete it, bigjson makes a new one, and your sessions count as made by somebody else.` | `it is damaged; if you delete it, bigjson makes a new one, and your sessions count as made by somebody else` | reason |
| `cache_not_emptied` | `The cache cannot be emptied: {error:system}` | `bigjson cannot clear the index cache and the copies: {error:system}` | error |
| `left_alone` | `{path} is {kind:text}, so {effect:text}.` | `{path} is {kind:text}, so {effect:text}` | warning |
| `not_emptied` | `--clear-cache does not empty it` | `--clear-cache does not clear it` | part |
| `about` | `View, filter, edit and export very large JSON and JSONL files in the browser` | `Open, filter, edit and export very large JSON and JSONL files in the browser` | help |
| `help_kind_of_files` | `Treat the given files as this kind` | `Read the given files as this format` | help |
| `help_clear_cache` | `Empty the cache folder first` | `Clear the index cache first, and delete the copies of dropped files` | help |
| `help_verbose` | `Log what the server does to the terminal, never the content of records` | `Log to the terminal what bigjson does, never the content of records` | help |
| `help_kind_of_file` | `Treat the file as this kind` | `Read the file as this format` | help |
| `help_input_paths0` | `` The same with a zero byte after each path, as from `find -print0` `` | `The same with a zero byte after each path, as from find -print0` | help |
| `help_from_file` | `Open the files that this JSON file names: ["a.json", "logs/b.jsonl"]. Relative paths count from its folder. An entry can also be {{"path": "a.log", "as": "jsonl"}}. Can be given more than once` | `Open the files that this JSON file names: ["a.json", "logs/b.jsonl"]. Relative paths count from its folder. An item can also be {{"path": "a.log", "as": "jsonl"}}. Can be given more than once` | help |
| `help_from_pipe` | `Read what is piped into bigjson. Data is shown while it arrives, from a copy that is deleted when bigjson ends, unless a session is open` | `Read piped data. It is shown while it arrives, from a copy that is deleted when bigjson ends, unless a session is open` | help |
| `missing_wants` | `give omit or JSON, such as null` | no change | error → reason |
| `missing_none` | `a value is required for '--missing <omit\|JSON>' but none was supplied` | no change | error → reason |
| `joined_to_option` | `a text that begins with - is joined to its option: {option}='…'` | no change | hint → reason |
| `not_yet` | `This version of bigjson cannot do this yet.` | `This version of bigjson cannot do this yet` | error |
| `nothing_piped_export` | `Nothing is piped into bigjson. For example: kubectl logs my-pod \| bigjson export - --query '…'` | `bigjson export - needs piped data, for example: kubectl logs web \| bigjson export - --query '…'` | error |
| `fault_at` | `Something went wrong inside bigjson, at {place:text}.` | `Something went wrong inside bigjson, at {place:text}` | error |
| `open_to_network` | `Warning: anyone on the network who has the link can reach the files, and the connection is not encrypted.` | `Warning: anyone on the network who has the link can reach the files, and the connection is not encrypted` | warning |
| `press_to_stop` | `Press Ctrl+C to stop bigjson.` | `Press Ctrl+C to stop bigjson` | hint |
| `no_file_opened` | `None of the files can be opened.` | `None of the files can be opened` | error |
| `too_many_kept_ids` | `` `keep` has too many ids `` | `"keep" has too many items` | reason |

### top_bar

| Id | Before | After | Kind |
|---|---|---|---|
| `go_on_with` | `Go on with` | `Continue with` | label |
| `none_opened` | `None of the files of this session could be opened` | `None of the files of this session can be opened` | empty |

### units

| Id | Before | After |
|---|---|---|
| `member` | `member`, `members` | gone: nothing is counted in it any more, `key` is used |
