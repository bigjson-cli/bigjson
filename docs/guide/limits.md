# Limits

What bigjson cannot do, or only up to a point, and what to do then. [Open files](files.md) · [edit and save](edit.md) · [export](export.md) · [sessions](sessions.md)

## Files

| Limit | What to do |
|---|---|
| No compressed files (`.gz`, `.zst`) | Unpack the file first |
| Text must be UTF-8. A UTF-8 byte-order mark is kept | Convert the file first |
| A JSON document is read from its start on one core, and you cannot scroll past the part read so far | A JSONL file has neither limit |
| A record above 1 MiB opens in parts. A value above 256 KiB inside it shows its size and count; a text above 1 MiB shows its first 4 KiB | **Zoom in**, or copy the value |
| The format of a file can be guessed wrong when a JSONL file has one line or a broken first line, and its name does not end in `.jsonl` or `.ndjson` | Start with `--as jsonl`. Where the first line is broken, **Reopen as JSONL** stands beside the error |
| A change in the middle of a file is not noticed when size and time are the same, or when the file also grew | In a [session](sessions.md#where-records-start), close the file and open it again. Without one, start with `--clear-cache` |
| The command line opens at most 150 files: the first ones that it names | Name fewer, or open further ones with **Open…** on the page |
| A folder with more than 10,000 files and folders is listed in part | Type the path |

## Filters and queries

| Limit | What to do |
|---|---|
| Records above 64 MiB are not read by filters. Only `$line`, `$bytes` and `$key` work on them, and the number left out is shown | Filter on those, or export without a filter |
| Regular expressions have no look-around and no back-references | Write the test in another way |
| At most 100 regular expressions and 1 MiB of text in one filter; a query has 256 KiB and 16 regular expressions. One expression has at most 8 KiB, or 256 KiB in a filter when it is plain words with `\|` between them | |
| The list of fields and suggested filters come from a sample of at most 20,000 records, marked `≈` | A rare field can be missing: type it |
| A query has no sorting, grouping or totals over all records | |
| The work of a query on one record is limited | The export says how many records it left out |

## Several files in view

| Limit | What to do |
|---|---|
| No bulk change and no export: the menu has neither | Show one file |
| **Undo** knows the order of the steps of this tab only. Those of another tab, or from before the page was loaded again, come after them, file by file | Look at them in **Changes** |

## Editing and saving

| Limit | What to do |
|---|---|
| Pending changes live in memory only, and are lost if bigjson is killed or crashes | Save often |
| Save writes a whole new file beside the old one | Keep that much disk space free |
| Access-control lists and extended attributes are not kept by Save. The owner of a file that belongs to somebody else is kept only for root | |
| At most 100,000 pending changes and 1,000 bulk changes in a file (a bulk change counts as one change), and 512 MiB of memory for those of all files | Save, or discard some |
| A file with several hard links, in a folder that accepts no new file, or a copy of bigjson cannot be saved in place | **Save as…** |
| On Windows bigjson cannot save in place yet | **Save as…** |
| On macOS only automated tests have saved files, and nobody by hand | Keep a copy of important files |
| Save as is not possible after the file was changed in place by another program | Export the pending changes, then **Reload** |
| Pending changes cannot be moved to a file that changed on the disk | Export them as a list |
| A record above 1 MiB cannot be edited as JSON; duplicate and copy go up to 16 MiB | Edit single values |
| No inserting or duplicating in an object | Edit the record around it |
| Inside a record, a key that occurs twice and that a path does not name can be changed only by editing the whole record | |
| A new or replaced value cannot be zoomed into before Save | It opens in place |

## Export

| Limit | What to do |
|---|---|
| A JSON array leaves broken records out, and says how many | JSONL keeps them |
| A table from the records takes their fields from a sample | Name the columns with a query |

## Sessions and piped data

| Limit | What to do |
|---|---|
| A session is open in one bigjson at a time, has at most 500 files and 20 places for each file | |
| A session is not encrypted | It holds paths, filters and values of the files |
| The copy of piped data is deleted when bigjson ends | Use a session, or **Save as…** |
| Piped data that never ends fills the disk, and the reading then stops with a message | |
| Closing `stdin` in the page does not end the other program | It waits, or fails, with its next write |
| Copies of dropped files are deleted after 7 days | Open the file by its path instead |

## Other

| Limit | What to do |
|---|---|
| English only, one user | |
| No password and no encryption with `--host` | Forward the port through SSH: see [a file on a server](remote.md) |
| On a computer shared with other people, the link with its token can show in the list of running programs while the browser starts | `--no-open` |
