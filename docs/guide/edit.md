# Edit and save

Nothing in your file changes until you press **Save**. Every change waits in a list of pending changes, which you can look at, undo and discard.

[Open files](files.md) · [export](export.md) · [limits](limits.md)

With [several files in view](files.md#one-some-or-all-files-at-once) every record is edited where it stands, and only its own file changes: see [Several files at once](#several-files-at-once). Only a bulk change needs one file in view.

## Change one value

Double-click a value, or move to its line and press Enter. In a closed record a double click expands the record and edits the value in its own line. **Edit** in the menu **More** of the line does the same. Type the new value as JSON: text needs double quotes, as in `"warn"`. Enter applies it, and Esc leaves it as it was.

The line gets a yellow mark. Only the bytes of that value change; every other byte of the record stays.

## Change a record

The menu **More** of a record or a line has:

| In the menu | What it does |
|---|---|
| **Edit** | What Enter does: one value is edited in its line; a record, an object, a list or a broken line opens the whole record, up to 1 MiB, in an editor |
| **Edit record as JSON** | The whole record in that editor, from the line of one value or with one value picked. Elsewhere **Edit** does this already, so the entry is not there |
| **Rename key…** | A new name for one key. Refused when the object has that name already |
| **Insert record below** | A new record. A green mark stands beside it. The first record also has **Insert record above** |
| **Duplicate record** | The same record again, up to 16 MiB |
| **Delete record** | The record stays listed, struck through, until you save. **Restore record** takes it back |

In an object you cannot insert or duplicate, because a new value needs a key: edit the record around it. In a document that holds one single value there is no place for another one.

A new or replaced value cannot be zoomed into until you save.

## Change many records at once

A bulk change does one thing to every record that the filter lets through:

| Change | On each record |
|---|---|
| Set a field | The value is replaced. When the record has no such field but the object around it exists, the field is added |
| Remove a field | The field is removed |
| Rename a field | The field gets the new name. A field that has that name already is removed |
| Delete the records | The record is marked deleted |

Show one file, and search or filter first: those are the records that change. Then the button **⋮** (**More**) above the records has **Bulk edit**, or **Bulk edit 28 records**, which opens **Set a field…**, **Remove a field…**, **Rename a field…** and **Delete matching records…**. Without a search or a filter it is off and says `search or filter first`.

The dialog names the search and the filter that choose the records.

A path such as `items[].price` changes the price in every item. The dialog shows how many records the change applies to, and the first three before and after. **Add to pending changes** adds it, and is off until all of them are counted. Nothing is written to the file until you press **Save**. Broken records stay as they are for set, remove and rename, and records above 64 MiB stay as well; the dialog says how many.

A bulk change takes the records that matched when you added it. It is one step to undo. A broken record matches no filter on a field, so a bulk change that deletes leaves it: filter on `$valid == false` to find it.

## Undo, redo, discard

The bar below the records counts the pending changes. **Changes** opens the list of them: a click on one goes to its record, and **Revert** takes back one change.

| Key | What it does |
|---|---|
| Ctrl Z (⌘ Z) | Undo the last step |
| Ctrl Shift Z or Ctrl Y (⌘ Shift Z or ⌘ Y) | Do it again |
| Ctrl S (⌘ S) | Save |

**Discard all** takes back every change. It asks first, and even this can be undone.

A record that was changed and no longer matches the filter stays listed with `no longer matches`, until the filter is applied again.

Pending changes live in memory. **They are lost if bigjson is killed or crashes.** The page asks before you close the tab, and Ctrl+C in the terminal names the files with pending changes and waits for a second Ctrl+C. When you close the terminal, or the connection to a server ends, bigjson ends without asking. Pending changes are not kept in a [session](sessions.md).

## Several files at once

Each file keeps its own pending changes. With two or more files in view the bar counts them together, such as `4 changes in 2 files`, or names the one file that has some: `3 changes in users.jsonl`. When files that are not in view have changes, ` · 2 out of view` stands behind it.

| In the page | With several files in view |
|---|---|
| **Changes** | The changes of each file stand under its name. A click on one goes to its record, and the other files stay in view |
| **Undo**, **Redo** | They go through the steps in the order in which you made them, whichever file they were in. Steps of another tab, or from before you loaded the page again, come after yours |
| **Save** | Writes every file in view that has changes, one after the other. One that cannot be written is asked about at the end, and the others are written. A file that is still to be written cannot be changed until then |
| **Stop** | The files that are written stay written. The others keep their pending changes |
| **Discard all** | Asks with the number of changes and of files, and discards those of the files in view. Each file is one step to undo |

All of these leave a file that is not in view as it is. Its changes are there when it is in view again.

## Save

**Save** writes a new file beside yours, `.<name>.bigjson-….tmp`, and gives it the name of your file in one step. So a save that fails or is stopped leaves your file as it was, and when bigjson is killed your file is the old one or the new one, whole. A kill can leave the temporary file behind; the next save of that file deletes it.

**There is no backup** of the old file, and **Undo** is empty after a save.

What Save keeps and what it does not:

| Kept | Not kept |
|---|---|
| Every byte of records that you did not change, line ends, a byte-order mark, the newline at the end or its absence, permission bits, and the group where the system allows it | Access-control lists, extended attributes, and the owner when the file belongs to somebody else. Only root keeps that owner |

A symbolic link stays a link: bigjson writes the file that it points to. A file with several hard links is not saved in place, because Save would change only one of them: use **Save as…**.

What Save needs:

- Free disk space equal to the size of the new file.
- A folder that accepts a new file.
- Linux or macOS. On Windows bigjson cannot save in place yet: use **Save as…**.

A file that another program has changed in any other way than by adding lines at its end is never written over. The same holds for a file that only grew, when you have changed its last record and that had no line end yet.

On macOS and Windows only automated tests have saved files, also with **Save as…**. Nobody has tried it there by hand yet.

While a save runs, you can read and scroll, but not change. **Stop** ends it, and your changes stay pending.

## Save as

**Save as…** writes the file with its changes under another path, and opens that file in place of the old one. The old file stays as it was. bigjson asks before it replaces a file that exists. Where Save cannot work, the message offers it, and the dialog opens by itself with the reason: a file with a hard link, a write-protected file, a folder that takes no new file, a full disk, or a copy that bigjson deletes. After **Replace** to the question `Replace it?` the file that was there is gone.

A dropped file that was copied, and piped data, are copies of bigjson: **Save** refuses them when bigjson would delete them, and **Save as…** keeps your work. When you save piped data under a name, bigjson stops reading and deletes its copy: what is added after the save has begun is lost.

## When another program continues to write

A server may write its log while you edit it. bigjson asks first if the file has grown since you opened it. What was written until the save ends is in the new file. Most programs keep the old file open, so what they write after that goes into a file that nobody can open any more, and is lost. bigjson looks for this right after the save and once more 10 seconds later, and shows a warning. What comes later is not noticed.

Exports from the page have the pending changes in them, as they were when the export began, also when you save meanwhile. An export stops when its file is closed or read again. `bigjson export` on the command line reads the file on the disk and knows of no pending changes.

## When something goes wrong

| What happens | What you see, and what to do |
|---|---|
| Not enough free space | The message says how much is needed and how much is free. Free some space, or use **Save as…** to another disk |
| Another program changed the file | A message stands above the records, and Save refuses. Both offer **Export pending changes**, a list of your changes, and **Reload**, which discards them |
| Lines were added to the end of a JSONL file, and the program still writes | **Save anyway** is asked. What that program adds after the save is lost if it keeps the file open. A message above the records says so when it happens |
| Another tab saved or read the file again while you made a change | `The file was saved or read again, so nothing was changed. Try again.` |
| The write fails | `… was not saved`, with the reason. Your file is unchanged and your changes are pending |

**Export pending changes** downloads a JSON file with the changes, so that they are not lost when you have to reload. They cannot be applied to a file that has changed. When the file was changed in place, **Save as…** is not offered, because the old content is gone.
