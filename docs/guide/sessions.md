# Sessions, indexes and storage

[Open files](files.md) · [export](export.md) · [limits](limits.md)

```sh
cargo xtask gen --records 1000 --out events.jsonl
```

## What a session is

A session is a named piece of work. It remembers:

- the files, and the format that you gave them
- where you were in each file, the search and the filter, and which files are in view. Every open file can be among them, a list or one object. One search and one filter count for all files; a list inside of a file has its own
- the history of filters and of queries, with their stars
- the indexes
- the copies of dropped files and of piped data

It does not remember pending changes, text in a filter that you did not apply, which records were collapsed, or exports. Without a session, bigjson remembers only recent files, recent filters and queries, and the look of the page.

A session that was made by an earlier bigjson can have stages, filters in steps. When it is opened, the stages of the file on the screen become one filter, and a message says so. Those of a list inside of a file do when the list is shown. The stages of the other files make no filter: they are in **Recent**, in the filter popup.

## Make and open a session

On the command line, `--session` opens the session of that name, or makes it. Files that you give too are added to it, also those of `--from-file`, `--from-dir` and `--from-pipe`.

```sh
bigjson --session api-errors events.jsonl
bigjson --session api-errors
```

`--sessions` lists the sessions: name, files, the space that the session takes on the disk (not the size of your files) and last use. A session is deleted in the page; there is no option for it.

```sh
bigjson --sessions
```
```text
api-errors …
…
```

In the page, the button beside the name bigjson in the top bar opens the menu of the session. With a session open it has **Rename…**, **Duplicate…** and **Leave the session**; without one, and with an open file, it has **Save as session…**. Below stand other sessions, **New session…**, **All sessions…** (the keys Shift S) and **Storage…**. Opening another session closes the open files; bigjson asks first when something would be lost.

**Save as session…** makes a session from what is open. **Leave the session** closes its files; the session stays on the disk. **Delete…**, in the menu **More** of a session in **All sessions…**, deletes the session, its indexes and copies. Your files stay as they are, but for piped data the copy is the only one, and it is lost. To delete the open session, leave it first.

A file that is in a session and is gone, or cannot be opened, stays in the list with the reason. **Find it…** points to where it is now, and **Remove from the session** removes it. A file that another program changed gets its indexes built again.

A session is open in one bigjson at a time. A second one is refused.

A large file opens at once with exact record numbers, because its record index is kept in the session. A folder given with `--from-dir`, or a manifest, is **not read again** when the session opens: it has the files that were there. Run the same command again with `--session` to add what is new. What comes through `--from-pipe`, and dropped files that were copied, stay in the session until you close the file or delete the session. Closing a file removes it from the session. All tabs of the browser show the same session. On Linux and macOS only your user can read a session.

## Where sessions are

Sessions are in the data folder of your user:

| System | Folder |
|---|---|
| Linux | `~/.local/share/bigjson/sessions`, or under `$XDG_DATA_HOME` |
| macOS | `~/Library/Application Support/bigjson/sessions` |
| Windows | `%LOCALAPPDATA%\bigjson\data\sessions` |

`--session-dir <DIR>` keeps them in another folder, for example in a project.

```sh
bigjson --session-dir work --session api-errors events.jsonl
bigjson --session-dir work --sessions
```

There, files below the folder around it are saved with relative paths, so the project can be moved, and a `.gitignore` leaves out the indexes and copies, which hold values of your files; the state itself, `session.jsonl`, with its paths and filters, is not left out. A session is not encrypted: it holds paths, filters and values.

A session that somebody else made, for example in a project that you got from others, is not trusted. bigjson does not open its files on sight, except those of the project when you use `--session-dir`. The page asks for each of them, and bigjson builds all indexes anew.

In a session of a project, a file whose link now leads out of the project is not opened on sight either, also when the session is yours. The list says `Not opened: a link leads out of the project now`, and **Open them all** above the records opens such files.

## Indexes

An index keeps what bigjson would else read again from the file.

**Where records start.** For a file of 1 MiB or more, a session keeps this index, so the file opens with exact record numbers at once. Without a session, bigjson keeps it only for a JSONL file of 256 MiB or more, in the *index cache* (up to 1 GiB, oldest first). `--no-cache` neither reads nor writes the index cache, and `--clear-cache` clears it and deletes the copies of dropped files and of piped data, and old downloads. Neither touches a session.

```sh
bigjson --no-cache events.jsonl
bigjson --clear-cache
```

**An index on a field** makes filters on that field fast in a large file. It needs a session. It can be made for a list of 256 MiB or more, at most 16 fields of one list. Make it from the card that opens beside a field in the sidebar (**Index this field**), or in the drawer **Indexes** (the key `I`, or **Indexes…** in the menu of a file): type the field in **Field to index** and choose **Add**. The drawer also has **Stop**, **Continue**, **Delete** and **Rebuild all…**.

An export on the command line has no session, so it does not use these indexes. When you do not have one and a filter on one field takes long, the status bar offers **Index …**. An index does not help a text search over the whole record, and values of more than 1 KiB are not in it. All indexes on fields of one folder of sessions take at most 50 GB. An index that would take more than half as much space as its file is not kept.

Indexes are good for fields with few different values, numbers and dates, and most of all for files that are larger than your memory. They do not help:

- a rare literal text, such as `user.id startswith "da28"`: without an index bigjson passes over records without the text already, so an index saves reading from the disk, not computing;
- a filter that searches the whole record (`"timeout"`), or one that reads another field without an index and joins it with `or`;
- files below 256 MiB, which are filtered quickly anyway.

When indexes answered for at least half of the file, the status bar says `· index`. The result is the same as without. When a file grows, its index grows with it; when it changes in any other way, its indexes are built again. A file that was changed and then got its old content and its old time back while an index was being built can leave a wrong index behind.

**Rebuild all…** reads the file again. Use it when a file was changed in a way that bigjson did not notice and records or counts look wrong: the same size and time can hide a change in the middle.

## Storage

**Storage…** in the menu of the session button shows what sessions, indexes and copies take on the disk, and clears on request:

| Line of the dialog | What **Clear** deletes |
|---|---|
| **Index cache of files without a session** | The index cache |
| **Copies outside of sessions** | Copies of dropped files that no open file uses. Your own files stay |
| **Indexes not used for 30 days** | Indexes of old sessions, and of files that left their session. The sessions stay |

Files of yours are never deleted.

The index cache and the copies outside of sessions are in the folder of your user for cached data: `~/.cache/bigjson` (Linux, or under `$XDG_CACHE_HOME`), `~/Library/Caches/bigjson` (macOS) or `%LOCALAPPDATA%\bigjson\cache` (Windows). bigjson also saves its settings, such as the recent files, in a configuration folder.
