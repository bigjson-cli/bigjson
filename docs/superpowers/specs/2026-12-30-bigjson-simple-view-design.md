# The simple view: design

Date: 2026-12-30. **Approved by the owner on that day**, from a working preview: `design/parts/SimpleView.html`. **Not built.** It is built after the first release, together with the [filter popup](2026-12-30-bigjson-filter-popup-design.md). The points marked **[filled in]** settle what the preview left open.

The aim, in the owner's words: simple for a reader, to view and look at the data first.

When it is built, it replaces these parts of the [UI reference](2026-12-23-bigjson-ui-reference.md): "Filter bar", "Suggestion strip" and "View bar" in section 3, and the schema bar in section 6.

## 1. What it is

- One bar stands above the records: search, `Filter`, `Schema`, and a menu with three dots.
- The strip of suggestions and the view bar go away. The records start 45px below the top bar instead of 110px.
- A second line comes only while a filter or a schema check is on.

## 2. The bar

| Part | What it does |
|---|---|
| Search | Plain text, in any letter case. Its text without a search is `Search the records` |
| Count, in the search field | `N match · P%`, or `N do not fit · P%` and `N fit · P%` in a schema check. Empty while nothing narrows the list. While it counts: `N so far` |
| `×` in the search field | Empties the search |
| `Filter` | Opens the filter popup. It has the accent while a filter is applied |
| `Schema` | Turns the schema check on and off. It has the accent while it is on |
| Three dots, `More` | Opens the menu, see section 6 |

## 3. Search

- It searches the text of the record: names, values and numbers.
- It starts 300ms after the last key. `Enter` starts it at once and goes to the records.
- What is found is marked. When a row is cut before it, the right of the row shows the first place: its path, and the value with the mark. The text there takes 45% of the row at most.
- It is not part of the filter, and the filter popup does not show it.
- **[filled in]** In a large file the count climbs while the file is read, as it does for a filter today. A new key stops the search before it.
- **[filled in]** The program gets the search as a condition of its own: a text search that ignores the case, joined to the filter with `and`. Text that JSON writes with an escape, such as a line break, is found by what the reader sees.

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
| `Open levels`: `1`, `2`, `3`, `All` | Opens every record to that depth |
| `Close all records` | Closes every record to one line |
| `Colours`, `Wrap long lines` | On or off |

- `Bulk edit` is off without a search or a filter, and says so: `search or filter first`. In a schema check it is off as well: `not in a schema check`.
- With nothing listed, `Export…` is off.

## 7. Where the rest goes

- **The suggested filters** are in the filter popup.
- **A click on a field** in the sidebar opens the popup with a new row for that field, and the focus in its value. **[filled in]** In an object it goes to that member, as today.
- **The breadcrumb** comes back only inside a list of a record, as a line above the records. `Backspace` goes back, as today.
- **In an object container [filled in]** search, `Filter` and `Schema` are off. The line of the breadcrumb has a menu of the lists to zoom into.
- The top bar, the sidebar, the status bar and the bar of the pending changes stay as they are.

## 8. Keyboard

| Key | Where | Action |
|---|---|---|
| `/` | global | Go to the search, and select its text |
| `F` | global | Open the filter popup |
| `Enter` | search | Go to the records |
| `Esc` | search | Empty it; when it is empty, go to the records |
| `↑` `↓`, `Esc` | menu | Move, close |

`F` takes the place of `/` in section 9 of the filter popup.

## 9. Narrow windows

At 520px and less `Filter` and `Schema` show only their icons, and keep their names for screen readers. For a finger every button in the bar is 40px high.

## 10. How it is proved

1. In a real browser: search, filter and schema check in every combination list the same records as one filter with `and` on the command line.
2. With nothing on, the first record stands 45px below the top bar, and nothing but the bar is between them.
3. Everything that the old bars did can still be done, with the mouse and with the keyboard. A list of the old controls names the new place of each.
4. The checks for contrast, names and focus pass in both looks, at 1280px, 700px and 390px.
