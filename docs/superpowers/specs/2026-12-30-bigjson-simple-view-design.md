# The simple view: design

Date: 2026-12-30. **Approved by the owner on that day**, from a working preview: `design/parts/SimpleView.html`. **Not built.** It is built after the first release, together with the [filter popup](2026-12-30-bigjson-filter-popup-design.md). The points marked **[filled in]** settle what the preview left open.

The aim, in the owner's words: simple for a reader, to view and look at the data first.

When it is built, it replaces these parts of the [UI reference](2026-12-23-bigjson-ui-reference.md): "Filter bar", "Suggestion strip" and "View bar" in section 3, and the schema bar in section 6.

## 1. What it is

- One bar stands above the records: search, `Filter`, `Schema`, and a menu with three dots. `Schema` comes with the schema check in Release 3 and is not shown before.
- The strip of suggestions and the view bar go away. The records start 45px below the top bar instead of 110px.
- A second line comes only while a filter or a schema check is on.

## 2. The bar

| Part | What it does |
|---|---|
| Search | Plain text, in any letter case. Its text without a search is `Search the records` |
| Count, in the search field | `N match · P%`, or `N do not fit · P%` and `N fit · P%` in a schema check. Empty while nothing narrows the list. While it counts: `N so far` |
| The field, before the text | `colour ×`: the search looks in this field only. Its `×` looks everywhere again |
| `×` in the search field | Empties the search, and keeps the field |
| `Filter` | Opens the filter popup. It has the accent while a filter is applied |
| `Schema` | Turns the schema check on and off. It has the accent while it is on. The button comes with the schema check in Release 3 and is not shown before |
| Three dots, `More` | Opens the menu, see section 6 |

## 3. Search

- It searches the text of the record: names, values and numbers. In an object it finds a member by its key or by its value (the owner), and when only objects are in view, its text without a search is `Search the keys and values`.
- It starts 300ms after the last key. `Enter` starts it at once and goes to the records.
- What is found is marked, in an object also in the key. When a row is cut before it, the right of the row shows the first place: its path, and the value with the mark. The text there takes 45% of the row at most.
- **In one field (the owner).** The first button of a row looks for a text in the field of that value only: `Search in colour`. The field stands in the search before the text, until its `×`, or `Backspace` or `Esc` in the empty search, takes it away. An item stands for its list, and a field of an item for that field of all items. In an object the line of a key is that key alone. Only the value of the field is marked.
- **[filled in]** The field belongs to the search and is shared as it is. A session keeps it with the text, and not without one.
- It is not part of the filter, and the filter popup does not show it.
- **[filled in]** In a large file the count climbs while the file is read, as it does for a filter today. A new key stops the search before it.
- **[filled in]** The program gets the search as a condition of its own: a text search that ignores the case, joined to the filter with `and`. It looks in the text as it is written, and in the same text with every escape of JSON read. So `é` finds `\u00e9`, and what stands on the screen is found as it stands there.
- **Limit:** the page has the first 4 KiB of a record. When the first match lies behind them, the record is listed and counted, and the right of its row shows nothing.

## 4. Search, filter and schema together

- Each narrows the list further: a record is listed when it passes all that are on.
- This is new for the schema check, which hides the filter today.
- The button `Next stage` goes away, with its key `N` and the bar of the stages. **[filled in]** Stages that a session kept from an older version are read as one filter, joined with `and`.

## 5. The second line

| On | What it shows |
|---|---|
| Filter | `Filter`, the filter on one line in colours, and `×`. A click on the text opens the popup. When the draft differs: `Changes not applied` |
| Schema | `Schema`, `Does not fit` and `Fits`, the chosen kind with `×`, `Edit schema`, and `×` |

Both stand side by side where there is room, else one below the other. The reasons beside the records, the red dots and the drawer of the schema stay as section 6 of the UI reference has them.

## 6. The menu

| Entry | What it does |
|---|---|
| `Export…`, or `Export N records…` | Opens the export dialog, with what is listed |
| `Bulk edit`, or `Bulk edit N records` | Opens the four entries below it: `Set a field…`, `Remove a field…`, `Rename a field…`, `Delete these records…` |
| `Expand levels`: `1`, `2`, `3`, `All` | Opens every record to that depth |
| `Collapse all` | Closes every record to one line. The menu stays open (the owner), and the entry is off until a record is open again. `Close` is said of files only (the owner) |
| `Colours`, `Wrap long lines` | On or off |

- `Bulk edit` is off without a search or a filter, and says so: `search or filter first`. In a schema check it is off as well: `not in a schema check`.
- With nothing listed, `Export…` is off.
- **[filled in]** The dictionary said "fold, unfold". It says "collapse, expand" since package l6a.

## 7. The files in view

**Wish of the owner:** see one, some or all files without a change to anything on the right side. A click never asks for a second step.

**What a click does**

| Click on | What happens |
|---|---|
| The name of a file | Only this file is in view, however often it is clicked. `Shift`, `Ctrl` and `⌘` make no difference |
| The box at its start | The file is added to the view, or taken out of it |
| A box with `Shift` | Every file from the last clicked one to this one is added |
| The name `All files` | All files are in view |
| The box of `All files` | All files are in view. Once more: back to the files before |

The owner took the way back off the names on 2027-01-01: a name chooses, a box adds or takes out.

- One file always stays in view. A click on its box says so in the status bar: `One file always stays in view`.
- Search, filter, schema check, the chosen kind and an open filter popup with its draft stay as they are. What follows the files: the records, the counts, the list of fields, the suggested filters, and the inferred schema.

**What a row says**

- Its name, and below it the size of the file as today: `5,000 records · 1.4 MB`.
- While something narrows the list, a line stands above that one, with the matches and their size: `84 match · 24 KB`. In a schema check it says `39 do not fit · 11 KB`.
- Every file has these lines, also one that is not in view, and `All files` has the sums. A file without a match is quieter, and says `0 match`.
- `All files` is the heading of the list: there is no other heading above it, and it stays at the top when the list scrolls.
- **[filled in]** With one open file there is nothing to choose: the heading is `File`, there is no `All files`, and the row has no box.

**The records of several files**

- They stand one file after the other, in the order of the list, with a thin line between two files and no line with a name.
- The status bar names the file and the record under the mouse, else that of the first row: `orders.jsonl · record 12`, or `orders.json · key number 2` when the file is one object.
- The title says `2 files` or `All 5 files`. The list of fields is headed `Fields of 2 files`, with the share of the records that have each field.
- When nothing matches in the files in view, the list says `No record matches in orders.json` or `No record matches in these 2 files`. If other files have matches, a button offers them: `Look in all files, 44 match`.
- In the schema panel a choice at the top names the file whose schema is shown.

**What the program needs**

- **[filled in]** One filter and one search for the whole view, where today each list of each file has its own. A list over several files.
- **[filled in]** The files in view are counted first, from that of the first row on, the others after them, in the background and up to 8 at a time. A count that is not known yet shows `…`, and it is kept until the filter or the file changes. A filter that an index answers is counted at once.
- **Decision (owner):** a file that is one object has a box as every other, and stands in the list with the others: its keys are its records. The sums say `records` when one of the files is a list, else `keys`.
- **[filled in]** To zoom into a list of a record leaves only that file in view. `Backspace` brings the files back.
- **[filled in]** Bulk edit and export take what is listed, from every file in view. A bulk edit is one step to undo. Whether an export makes one file or several is settled with the export to several files.
- **Release 1:** records are edited with several files in view. On 2027-01-01 the owner asked for it: "should also support edit when select mutltiple file, because it only mutate the original file". Each change goes to the file of its record. The bar, `Changes`, `Undo`, `Redo`, `Save` and `Discard all` are for all files in view: [UI reference](2026-12-23-bigjson-ui-reference.md), "Editing several files".
- **Release 1:** `Bulk edit…` and `Export…` are not in the menu while several files are in view, and nothing is said in their place. The owner, on 2027-01-01: "please also hide features that not ready". They come with Release 2.
- **Release 1:** after several files were opened at once, one of them is in view, and `All files` shows them all.
- **[filled in]** The session keeps which files are in view.
- A file that is one object has the same search and the same filter as all other files: a choice of files never changes them. Only a list inside of a file has its own. The session keeps the search and the filter once, for all files.
- The menu of a file stays at the end of its row.

## 7a. A click on a row

**The owner, 2027-01-01:** "when I click on row, it should expand instead of edit mode", and then: "double click can open expand and edit".

- A click on a line with an arrow expands or collapses it, and makes it the current line. A line without an arrow is only made current.
- A double click on a value opens its editor. On a collapsed record it expands the record and edits the value that was clicked first, in its own line.
- Selecting text expands nothing. `Enter` edits, and `→` and `←` expand and collapse, as before.
- The details are in the [UI reference](2026-12-23-bigjson-ui-reference.md), section 4, "Current line and pointer". **[filled in]** When the line of a clicked value is not on the screen, the first line of the record is the current one.

## 8. Where the rest goes

- **The suggested filters** are in the filter popup.
- **A click on a field** in the sidebar opens the popup with a new row for that field, and the focus in its value. **[filled in]** In an object it goes to that member, as today.
- **The breadcrumb** comes back only inside a list of a record, as a line above the records. `Backspace` goes back, as today.
- **In an object container** the search works as in a list (the owner), over the keys and the values. A file that is one object has the search and the filter of all files; only an object or a list inside of a file has its own. `Filter` has what it can do there: `$key startswith "user_"`. **[filled in]** `Schema` is off there from Release 3 on, with its reason. The line of the breadcrumb has a menu of the lists to zoom into.
- The top bar, the sidebar, the status bar and the bar of the pending changes stay as they are.

## 9. Keyboard

| Key | Where | Action |
|---|---|---|
| `/` | global | Go to the search, and select its text |
| `F` | global | Open the filter popup |
| `Enter` | search | Go to the records |
| `Esc` | search | Empty it; when it is empty, take its field away, and without one go to the records |
| `Backspace` | the empty search | Take its field away |
| `↑` `↓`, `Esc` | menu | Move, close |
| `↑` `↓` | files | Move, on the names or on the boxes |
| `Enter`, `Space` | the name of a file | View only this file |
| `Space` | the box of a file | Add it or take it out |
| `Ctrl+A`, `⌘A` | files | View all files |

`F` takes the place of `/` in section 9 of the filter popup.

## 10. Narrow windows

At 520px and less `Filter`, and `Schema` from Release 3 on, show only their icons, and keep their names for screen readers. For a finger every button in the bar is 40px high.

## 11. How it is proved

1. In a real browser: search, filter and schema check in every combination list the same records as one filter with `and` on the command line.
2. With nothing on, the first record stands 45px below the top bar, and nothing but the bar is between them.
3. Everything that the old bars did can still be done, with the mouse and with the keyboard. A list of the old controls names the new place of each.
4. One, some and all files: with each choice the list has the records that the command line gives for these files, and nothing that was typed is lost. The counts of the rows add up to that of `All files`.
5. The checks for contrast, names and focus pass in both looks, at 1280px, 700px and 390px.
